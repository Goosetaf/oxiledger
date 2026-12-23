use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text};
use diesel::PgConnection;
use diesel_migrations::{embed_migrations, EmbeddedMigrations, MigrationHarness};

use super::connection::DbConnection;
use crate::storage::{StorageError, StorageResult};

const POSTGRES: EmbeddedMigrations = embed_migrations!("migrations/postgres");
const SQLITE: EmbeddedMigrations = embed_migrations!("migrations/sqlite");

const MIGRATION_LOCK: i64 = 0x6f78_696c_6564_6765;

#[derive(QueryableByName)]
struct ForeignKeyViolationRow {
    #[diesel(sql_type = Text)]
    table: String,
    #[diesel(sql_type = Nullable<BigInt>)]
    rowid: Option<i64>,
    #[diesel(sql_type = Text)]
    parent: String,
}

pub fn run(conn: &mut DbConnection) -> StorageResult<()> {
    match conn {
        DbConnection::Postgres(pg) => {
            // Keeps instances that start together from migrating at the same time.
            pg.batch_execute(&format!("SELECT pg_advisory_lock({MIGRATION_LOCK})"))?;
            let migrated = adopt_sqlx_history(pg).and_then(|()| {
                pg.run_pending_migrations(POSTGRES)
                    .map(drop)
                    .map_err(failed)
            });
            pg.batch_execute(&format!("SELECT pg_advisory_unlock({MIGRATION_LOCK})"))?;
            migrated
        }
        // SQLite requires foreign_keys = OFF outside the transaction when migrations rebuild
        // referenced tables; PRAGMA foreign_key_check verifies integrity before committing.
        DbConnection::Sqlite(sqlite) => {
            if !sqlite.has_pending_migration(SQLITE).map_err(failed)? {
                return Ok(());
            }
            sqlite.batch_execute("PRAGMA foreign_keys = OFF;")?;
            let migrated = sqlite.immediate_transaction(|sqlite| {
                let applied = sqlite.run_pending_migrations(SQLITE).map_err(failed)?;
                if !applied.is_empty() {
                    let violations: Vec<ForeignKeyViolationRow> =
                        diesel::sql_query("PRAGMA foreign_key_check").load(sqlite)?;
                    if let Some(first) = violations.first() {
                        return Err(StorageError::Other(format!(
                            "Foreign key check failed after SQLite migration: table={} rowid={:?} parent={}",
                            first.table, first.rowid, first.parent
                        )));
                    }
                }
                Ok(())
            });
            let restore = sqlite.batch_execute("PRAGMA foreign_keys = ON;");
            migrated?;
            restore?;
            Ok(())
        }
    }
}

fn failed(err: Box<dyn std::error::Error + Send + Sync>) -> StorageError {
    StorageError::Other(format!("Failed to run database migrations: {err}"))
}

/// Databases created before the move to Diesel recorded their migrations in sqlx's table.
/// Copies that record over, so those migrations are not run a second time.
fn adopt_sqlx_history(pg: &mut PgConnection) -> StorageResult<()> {
    pg.batch_execute(
        r#"
        DO $$
        BEGIN
            IF to_regclass('_sqlx_migrations') IS NOT NULL THEN
                CREATE TABLE IF NOT EXISTS __diesel_schema_migrations (
                    version VARCHAR(50) PRIMARY KEY NOT NULL,
                    run_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
                );
                INSERT INTO __diesel_schema_migrations (version)
                SELECT lpad(version::text, 4, '0') FROM _sqlx_migrations WHERE success
                ON CONFLICT (version) DO NOTHING;
            END IF;
        END
        $$;
        "#,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use diesel::connection::SimpleConnection;
    use diesel::{Connection, PgConnection};

    use crate::storage::diesel_store::test_support;
    use crate::storage::Storage;

    #[tokio::test]
    async fn instances_starting_together_on_a_new_sqlite_file_all_start() {
        let path = std::env::temp_dir().join(format!("oxiledger-test-{}.db", uuid::Uuid::new_v4()));
        let url = format!("sqlite://{}", path.display());
        let _cleanup = test_support::Cleanup::SqliteFile(path);

        let starts = (0..6).map(|_| {
            let url = url.clone();
            tokio::spawn(async move { Storage::connect(&url).await })
        });

        for start in starts.collect::<Vec<_>>() {
            start.await.unwrap().unwrap();
        }
    }

    #[tokio::test]
    async fn a_database_migrated_by_sqlx_keeps_its_data_and_is_not_migrated_again() {
        let Some((url, _cleanup)) = test_support::postgres_schema() else {
            return;
        };

        let mut conn = PgConnection::establish(&url).unwrap();
        for migration in [
            include_str!("../../../migrations/postgres/0001_initial/up.sql"),
            include_str!("../../../migrations/postgres/0002_oidc/up.sql"),
            include_str!("../../../migrations/postgres/0003_bank_sync/up.sql"),
            include_str!("../../../migrations/postgres/0004_user_preferences/up.sql"),
        ] {
            conn.batch_execute(migration).unwrap();
        }
        conn.batch_execute(
            "CREATE TABLE _sqlx_migrations (
                version BIGINT PRIMARY KEY,
                description TEXT NOT NULL,
                installed_on TIMESTAMPTZ NOT NULL DEFAULT now(),
                success BOOLEAN NOT NULL,
                checksum BYTEA NOT NULL,
                execution_time BIGINT NOT NULL
            );
            INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
            VALUES (1, 'initial', TRUE, '', 0), (2, 'oidc', TRUE, '', 0),
                   (3, 'bank sync', TRUE, '', 0), (4, 'user preferences', TRUE, '', 0);
            INSERT INTO users (username, email, password_hash)
            VALUES ('ada', 'ada@example.com', 'hash');",
        )
        .unwrap();
        drop(conn);

        let storage = Storage::connect(&url).await.unwrap();
        Storage::connect(&url).await.unwrap();

        let credentials = storage
            .users
            .find_credentials("ada")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(credentials.password_hash.as_deref(), Some("hash"));
        let current = storage
            .users
            .find_current(credentials.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            current.preferences,
            crate::preferences::Preferences::default()
        );
    }

    #[tokio::test]
    async fn sqlite_migration_0002_backfills_minor_units_and_bank_links_accurately() {
        use crate::models::currency::Money;
        use crate::models::transaction::EntryType;
        use diesel::SqliteConnection;

        let path = std::env::temp_dir().join(format!("oxiledger-mig-{}.db", uuid::Uuid::new_v4()));
        let url = format!("sqlite://{}", path.display());
        let _cleanup = test_support::Cleanup::SqliteFile(path.clone());

        let eur_user = uuid::Uuid::new_v4();
        let jpy_user = uuid::Uuid::new_v4();
        let eur_cash = uuid::Uuid::new_v4();
        let eur_food = uuid::Uuid::new_v4();
        let jpy_cash = uuid::Uuid::new_v4();
        let jpy_food = uuid::Uuid::new_v4();
        let eur_bank = uuid::Uuid::new_v4();
        let jpy_bank = uuid::Uuid::new_v4();
        let eur_txn = uuid::Uuid::new_v4();
        let jpy_txn = uuid::Uuid::new_v4();
        let eur_je_credit = uuid::Uuid::new_v4();
        let eur_je_debit = uuid::Uuid::new_v4();
        let jpy_je_credit = uuid::Uuid::new_v4();
        let jpy_je_debit = uuid::Uuid::new_v4();
        let eur_bank_txn = uuid::Uuid::new_v4();
        let eur_bank_txn_dup = uuid::Uuid::new_v4();
        let jpy_bank_txn = uuid::Uuid::new_v4();
        let jpy_tiny_txn = uuid::Uuid::new_v4();
        let jpy_tiny_debit = uuid::Uuid::new_v4();
        let jpy_tiny_credit = uuid::Uuid::new_v4();
        let jpy_neg_delta_txn = uuid::Uuid::new_v4();
        let jpy_neg_delta_d1 = uuid::Uuid::new_v4();
        let jpy_neg_delta_d2 = uuid::Uuid::new_v4();
        let jpy_neg_delta_c = uuid::Uuid::new_v4();
        let jpy_pos_delta_txn = uuid::Uuid::new_v4();
        let jpy_pos_delta_d1 = uuid::Uuid::new_v4();
        let jpy_pos_delta_d2 = uuid::Uuid::new_v4();
        let jpy_pos_delta_c = uuid::Uuid::new_v4();
        // EUR linked credit 0.008 (80) with two 0.004 (40) debits -> bank debit rounds to -1c,
        // journal credit adjusts to -2c to stay balanced, so the stale link must be unlinked.
        let eur_diverge_txn = uuid::Uuid::new_v4();
        let eur_diverge_d1 = uuid::Uuid::new_v4();
        let eur_diverge_d2 = uuid::Uuid::new_v4();
        let eur_diverge_c = uuid::Uuid::new_v4();
        let eur_diverge_bank_txn = uuid::Uuid::new_v4();
        // Debits 0.506 + 0.506 (51c + 51c = 102c) vs linked credit 1.000 (100c) + unlinked
        // credit 0.012 (1c): delta = +1c must be absorbed by the unlinked credit so the
        // linked credit stays at 100c and keeps its bank link.
        let eur_prefer_unlinked_txn = uuid::Uuid::new_v4();
        let eur_prefer_d1 = uuid::Uuid::new_v4();
        let eur_prefer_d2 = uuid::Uuid::new_v4();
        let eur_prefer_c_linked = uuid::Uuid::new_v4();
        let eur_prefer_c_unlinked = uuid::Uuid::new_v4();
        let eur_prefer_bank_txn = uuid::Uuid::new_v4();

        {
            let mut conn = SqliteConnection::establish(path.to_str().unwrap()).unwrap();
            conn.batch_execute(include_str!(
                "../../../migrations/sqlite/0001_initial/up.sql"
            ))
            .unwrap();
            conn.batch_execute(
                "CREATE TABLE __diesel_schema_migrations (
                    version VARCHAR(50) PRIMARY KEY NOT NULL,
                    run_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
                );
                INSERT INTO __diesel_schema_migrations (version) VALUES ('0001');",
            )
            .unwrap();

            // v1 SQLite stored amounts scaled by 10,000 (e.g. 12.34 EUR = 123400, 1500 JPY = 15000000).
            // Also test sub-minor-unit legacy rounding (0.40 JPY = 4000 -> clamped to 1 JPY),
            // split-line rounding balance preservation (both negative and positive deltas),
            // preference for unlinked entries during balance adjustment, unlinking diverged bank links,
            // and duplicate legacy bank_transactions.linked_journal_entry_id cleanup.
            let seed = format!(
                "INSERT INTO users (id, username, email, password_hash, created_at, updated_at) VALUES
                    ('{eur_user}', 'eur_user', 'eur@example.com', 'hash', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'),
                    ('{jpy_user}', 'jpy_user', 'jpy@example.com', 'hash', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                 INSERT INTO accounts (id, user_id, name, account_type, normal_balance, is_active, created_at, updated_at) VALUES
                    ('{eur_cash}', '{eur_user}', 'Cash', 'Asset', 'Debit', 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'),
                    ('{eur_food}', '{eur_user}', 'Food', 'Expense', 'Debit', 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'),
                    ('{jpy_cash}', '{jpy_user}', 'Cash', 'Asset', 'Debit', 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'),
                    ('{jpy_food}', '{jpy_user}', 'Food', 'Expense', 'Debit', 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                 INSERT INTO bank_accounts (id, user_id, internal_account_id, name, currency, is_manual, balance, created_at) VALUES
                    ('{eur_bank}', '{eur_user}', '{eur_cash}', 'Checking', 'eur', 1, 1005000, '2026-01-01T00:00:00Z'),
                    ('{jpy_bank}', '{jpy_user}', '{jpy_cash}', 'Yen Wallet', 'JPY', 1, 25000000, '2026-01-01T00:00:00Z');
                 INSERT INTO transactions (id, user_id, date, description, created_at, updated_at) VALUES
                    ('{eur_txn}', '{eur_user}', '2026-03-01', 'Lunch', '2026-03-01T12:00:00Z', '2026-03-01T12:00:00Z'),
                    ('{eur_diverge_txn}', '{eur_user}', '2026-03-06', 'Sub-cent split', '2026-03-06T12:00:00Z', '2026-03-06T12:00:00Z'),
                    ('{eur_prefer_unlinked_txn}', '{eur_user}', '2026-03-07', 'Prefer unlinked', '2026-03-07T12:00:00Z', '2026-03-07T12:00:00Z'),
                    ('{jpy_txn}', '{jpy_user}', '2026-03-02', 'Ramen', '2026-03-02T12:00:00Z', '2026-03-02T12:00:00Z'),
                    ('{jpy_tiny_txn}', '{jpy_user}', '2026-03-03', 'Rounding', '2026-03-03T12:00:00Z', '2026-03-03T12:00:00Z'),
                    ('{jpy_neg_delta_txn}', '{jpy_user}', '2026-03-04', 'Split down', '2026-03-04T12:00:00Z', '2026-03-04T12:00:00Z'),
                    ('{jpy_pos_delta_txn}', '{jpy_user}', '2026-03-05', 'Split up', '2026-03-05T12:00:00Z', '2026-03-05T12:00:00Z');
                 INSERT INTO journal_entries (id, transaction_id, account_id, entry_type, amount, created_at) VALUES
                    ('{eur_je_debit}', '{eur_txn}', '{eur_food}', 'Debit', 123400, '2026-03-01T12:00:00Z'),
                    ('{eur_je_credit}', '{eur_txn}', '{eur_cash}', 'Credit', 123400, '2026-03-01T12:00:00Z'),
                    ('{eur_diverge_d1}', '{eur_diverge_txn}', '{eur_food}', 'Debit', 40, '2026-03-06T12:00:00Z'),
                    ('{eur_diverge_d2}', '{eur_diverge_txn}', '{eur_food}', 'Debit', 40, '2026-03-06T12:00:00Z'),
                    ('{eur_diverge_c}', '{eur_diverge_txn}', '{eur_cash}', 'Credit', 80, '2026-03-06T12:00:00Z'),
                    ('{eur_prefer_d1}', '{eur_prefer_unlinked_txn}', '{eur_food}', 'Debit', 5060, '2026-03-07T12:00:00Z'),
                    ('{eur_prefer_d2}', '{eur_prefer_unlinked_txn}', '{eur_food}', 'Debit', 5060, '2026-03-07T12:00:00Z'),
                    ('{eur_prefer_c_linked}', '{eur_prefer_unlinked_txn}', '{eur_cash}', 'Credit', 10000, '2026-03-07T12:00:00Z'),
                    ('{eur_prefer_c_unlinked}', '{eur_prefer_unlinked_txn}', '{eur_cash}', 'Credit', 120, '2026-03-07T12:00:00Z'),
                    ('{jpy_je_debit}', '{jpy_txn}', '{jpy_food}', 'Debit', 15000000, '2026-03-02T12:00:00Z'),
                    ('{jpy_je_credit}', '{jpy_txn}', '{jpy_cash}', 'Credit', 15000000, '2026-03-02T12:00:00Z'),
                    ('{jpy_tiny_debit}', '{jpy_tiny_txn}', '{jpy_food}', 'Debit', 4000, '2026-03-03T12:00:00Z'),
                    ('{jpy_tiny_credit}', '{jpy_tiny_txn}', '{jpy_cash}', 'Credit', 4000, '2026-03-03T12:00:00Z'),
                    ('{jpy_neg_delta_d1}', '{jpy_neg_delta_txn}', '{jpy_food}', 'Debit', 14000, '2026-03-04T12:00:00Z'),
                    ('{jpy_neg_delta_d2}', '{jpy_neg_delta_txn}', '{jpy_food}', 'Debit', 14000, '2026-03-04T12:00:00Z'),
                    ('{jpy_neg_delta_c}', '{jpy_neg_delta_txn}', '{jpy_cash}', 'Credit', 28000, '2026-03-04T12:00:00Z'),
                    ('{jpy_pos_delta_d1}', '{jpy_pos_delta_txn}', '{jpy_food}', 'Debit', 16000, '2026-03-05T12:00:00Z'),
                    ('{jpy_pos_delta_d2}', '{jpy_pos_delta_txn}', '{jpy_food}', 'Debit', 16000, '2026-03-05T12:00:00Z'),
                    ('{jpy_pos_delta_c}', '{jpy_pos_delta_txn}', '{jpy_cash}', 'Credit', 32000, '2026-03-05T12:00:00Z');
                 INSERT INTO bank_transactions (id, bank_account_id, user_id, external_id, date, amount, currency, description, status, linked_journal_entry_id, imported_at) VALUES
                    ('{eur_bank_txn}', '{eur_bank}', '{eur_user}', 'ext-eur-1', '2026-03-01', -123400, 'eur', 'Lunch', 'linked', '{eur_je_credit}', '2026-03-01T12:00:00Z'),
                    ('{eur_bank_txn_dup}', '{eur_bank}', '{eur_user}', 'ext-eur-dup', '2026-03-01', -123400, 'eur', 'Lunch dup', 'linked', '{eur_je_credit}', '2026-03-01T13:00:00Z'),
                    ('{eur_diverge_bank_txn}', '{eur_bank}', '{eur_user}', 'ext-eur-div', '2026-03-06', -80, 'eur', 'Sub-cent split', 'linked', '{eur_diverge_c}', '2026-03-06T12:00:00Z'),
                    ('{eur_prefer_bank_txn}', '{eur_bank}', '{eur_user}', 'ext-eur-pref', '2026-03-07', -10000, 'eur', 'Prefer unlinked', 'linked', '{eur_prefer_c_linked}', '2026-03-07T12:00:00Z'),
                    ('{jpy_bank_txn}', '{jpy_bank}', '{jpy_user}', 'ext-jpy-1', '2026-03-02', -15000000, 'JPY', 'Ramen', 'pending', NULL, '2026-03-02T12:00:00Z');"
            );
            conn.batch_execute(&seed).unwrap();
        }

        let storage = Storage::connect(&url).await.unwrap();
        // Reconnecting when already up to date succeeds cleanly.
        let _storage_again = Storage::connect(&url).await.unwrap();

        assert_eq!(storage.currencies.for_user(eur_user).await.unwrap(), "EUR");
        assert_eq!(storage.currencies.for_user(jpy_user).await.unwrap(), "JPY");

        let eur_ba = storage
            .bank_accounts
            .find(eur_user, eur_bank)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(eur_ba.currency, "EUR");
        assert_eq!(eur_ba.balance, Some(Money::new(10050, "EUR")));

        let jpy_ba = storage
            .bank_accounts
            .find(jpy_user, jpy_bank)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(jpy_ba.currency, "JPY");
        assert_eq!(jpy_ba.balance, Some(Money::new(2500, "JPY")));

        // Verify split-line rounded transactions stayed strictly balanced (debits == credits).
        for (owner, split_txn_id) in [
            (jpy_user, jpy_neg_delta_txn),
            (jpy_user, jpy_pos_delta_txn),
            (eur_user, eur_diverge_txn),
            (eur_user, eur_prefer_unlinked_txn),
        ] {
            let txn = storage
                .transactions
                .find(owner, split_txn_id)
                .await
                .unwrap()
                .unwrap();
            let debit_sum: i64 = txn
                .entries
                .iter()
                .filter(|e| e.entry_type == EntryType::Debit)
                .map(|e| e.amount.amount)
                .sum();
            let credit_sum: i64 = txn
                .entries
                .iter()
                .filter(|e| e.entry_type == EntryType::Credit)
                .map(|e| e.amount.amount)
                .sum();
            assert_eq!(debit_sum, credit_sum);
            assert!(txn.entries.iter().all(|e| e.amount.amount > 0));
        }

        // 1234 + 2 + 102 = 1338 cents across the three balanced EUR transactions.
        assert_eq!(
            storage.accounts.balance(eur_user, eur_food).await.unwrap(),
            1338
        );
        assert_eq!(
            storage.accounts.balance(eur_user, eur_cash).await.unwrap(),
            -1338
        );
        // 1500 + 1 + 3 + 4 = 1508 JPY across all four balanced JPY transactions.
        assert_eq!(
            storage.accounts.balance(jpy_user, jpy_food).await.unwrap(),
            1508
        );
        assert_eq!(
            storage.accounts.balance(jpy_user, jpy_cash).await.unwrap(),
            -1508
        );

        let eur_found = storage
            .transactions
            .find(eur_user, eur_txn)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(eur_found.currency, "EUR");
        let linked = eur_found
            .entries
            .iter()
            .find(|e| e.id == eur_je_credit)
            .unwrap();
        assert_eq!(linked.amount, Money::new(1234, "EUR"));
        assert_eq!(linked.bank_transaction_id, Some(eur_bank_txn));

        // Diverged linked credit (2c journal vs 1c bank) must have been unlinked.
        let diverged = storage
            .transactions
            .find(eur_user, eur_diverge_txn)
            .await
            .unwrap()
            .unwrap();
        let diverged_credit = diverged
            .entries
            .iter()
            .find(|e| e.id == eur_diverge_c)
            .unwrap();
        assert_eq!(diverged_credit.amount, Money::new(2, "EUR"));
        assert_eq!(diverged_credit.bank_transaction_id, None);

        // When an unlinked credit is available, it absorbs the residual so the linked credit stays intact.
        let preferred = storage
            .transactions
            .find(eur_user, eur_prefer_unlinked_txn)
            .await
            .unwrap()
            .unwrap();
        let kept_linked = preferred
            .entries
            .iter()
            .find(|e| e.id == eur_prefer_c_linked)
            .unwrap();
        let absorbed_unlinked = preferred
            .entries
            .iter()
            .find(|e| e.id == eur_prefer_c_unlinked)
            .unwrap();
        assert_eq!(kept_linked.amount, Money::new(100, "EUR"));
        assert_eq!(kept_linked.bank_transaction_id, Some(eur_prefer_bank_txn));
        assert_eq!(absorbed_unlinked.amount, Money::new(2, "EUR"));

        // Duplicate legacy link and diverged bank link must both be reset to pending.
        let eur_pending_ids: Vec<uuid::Uuid> = storage
            .bank_transactions
            .list_pending(eur_user, eur_bank)
            .await
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(eur_pending_ids.len(), 2);
        assert!(eur_pending_ids.contains(&eur_bank_txn_dup));
        assert!(eur_pending_ids.contains(&eur_diverge_bank_txn));

        let jpy_pending = storage
            .bank_transactions
            .list_pending(jpy_user, jpy_bank)
            .await
            .unwrap();
        assert_eq!(jpy_pending.len(), 1);
        assert_eq!(jpy_pending[0].amount, Money::new(-1500, "JPY"));
    }
}
