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
            pg.batch_execute(&format!("SELECT pg_advisory_lock({MIGRATION_LOCK})"))?;
            let migrated = adopt_sqlx_history(pg).and_then(|()| {
                pg.run_pending_migrations(POSTGRES)
                    .map(drop)
                    .map_err(failed)
            });
            pg.batch_execute(&format!("SELECT pg_advisory_unlock({MIGRATION_LOCK})"))?;
            migrated
        }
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
    use diesel::{Connection, PgConnection, SqliteConnection};

    use diesel_migrations::MigrationHarness;

    use crate::storage::diesel_store::test_support;
    use crate::storage::Storage;

    #[tokio::test]
    async fn stored_balances_keep_their_last_sync_as_age() {
        let user = uuid::Uuid::new_v4();
        let [synced, never, missing] = [(); 3].map(|()| uuid::Uuid::new_v4());
        let seed = format!(
            "INSERT INTO users (id, username, email, password_hash, created_at, updated_at) VALUES
                ('{user}', 'ada', 'ada@example.com', 'hash', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
             INSERT INTO bank_accounts (id, user_id, name, currency, is_manual, balance, last_synced_at, created_at) VALUES
                ('{synced}', '{user}', 'Synced', 'EUR', TRUE, 100, '2026-02-01T00:00:00Z', '2026-01-01T00:00:00Z'),
                ('{never}', '{user}', 'Never', 'EUR', TRUE, 100, NULL, '2026-01-01T00:00:00Z'),
                ('{missing}', '{user}', 'Missing', 'EUR', TRUE, NULL, '2026-02-01T00:00:00Z', '2026-01-01T00:00:00Z');"
        );
        let path = std::env::temp_dir().join(format!("oxiledger-mig-{}.db", uuid::Uuid::new_v4()));
        let _sqlite = test_support::Cleanup::SqliteFile(path.clone());
        let mut databases = vec![format!("sqlite://{}", path.display())];
        let mut sqlite = SqliteConnection::establish(&path.to_string_lossy()).unwrap();
        for _ in 0..9 {
            sqlite.run_next_migration(super::SQLITE).unwrap();
        }
        sqlite.batch_execute(&seed).unwrap();
        drop(sqlite);
        let postgres = test_support::postgres_schema();
        if let Some((url, _)) = &postgres {
            let mut pg = PgConnection::establish(url).unwrap();
            for _ in 0..11 {
                pg.run_next_migration(super::POSTGRES).unwrap();
            }
            pg.batch_execute(&seed).unwrap();
            databases.push(url.clone());
        }
        for url in databases {
            let storage = Storage::connect(&url).await.unwrap();
            for (id, has_balance, has_age) in [
                (synced, true, true),
                (never, true, false),
                (missing, false, false),
            ] {
                let record = storage.bank_accounts.find(user, id).await.unwrap().unwrap();
                assert_eq!(record.balance.is_some(), has_balance);
                let expected = record.last_synced_at.filter(|_| has_age);
                assert_eq!(record.balance_synced_at, expected);
                assert_eq!(record.balance_synced_at.is_some(), has_age);
            }
        }
    }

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
        let eur_diverge_txn = uuid::Uuid::new_v4();
        let eur_diverge_d1 = uuid::Uuid::new_v4();
        let eur_diverge_d2 = uuid::Uuid::new_v4();
        let eur_diverge_c = uuid::Uuid::new_v4();
        let eur_diverge_bank_txn = uuid::Uuid::new_v4();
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
        let _storage_again = Storage::connect(&url).await.unwrap();

        let eur_ledgers = storage.ledgers.list_for_user(eur_user, false).await.unwrap();
        let jpy_ledgers = storage.ledgers.list_for_user(jpy_user, false).await.unwrap();
        assert_eq!(eur_ledgers.len(), 1);
        assert_eq!(jpy_ledgers.len(), 1);
        let eur_ledger = eur_ledgers[0].id;
        let jpy_ledger = jpy_ledgers[0].id;
        assert_eq!(eur_ledgers[0].base_currency, "EUR");
        assert_eq!(jpy_ledgers[0].base_currency, "JPY");

        let eur_ba = storage
            .bank_accounts
            .find(eur_user, eur_bank)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(eur_ba.currency, "EUR");
        assert_eq!(eur_ba.balance, Some(Money::new(10050, "EUR")));
        let eur_assignment = eur_ba.assignment.expect("EUR bank account should be assigned");
        assert_eq!(eur_assignment.ledger_id, eur_ledger);
        assert_eq!(eur_assignment.internal_account_id, eur_cash);

        let jpy_ba = storage
            .bank_accounts
            .find(jpy_user, jpy_bank)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(jpy_ba.currency, "JPY");
        assert_eq!(jpy_ba.balance, Some(Money::new(2500, "JPY")));
        let jpy_assignment = jpy_ba.assignment.expect("JPY bank account should be assigned");
        assert_eq!(jpy_assignment.ledger_id, jpy_ledger);
        assert_eq!(jpy_assignment.internal_account_id, jpy_cash);

        for (ledger_id, split_txn_id) in [
            (jpy_ledger, jpy_neg_delta_txn),
            (jpy_ledger, jpy_pos_delta_txn),
            (eur_ledger, eur_diverge_txn),
            (eur_ledger, eur_prefer_unlinked_txn),
        ] {
            let txn = storage
                .transactions
                .find(ledger_id, split_txn_id)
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

        assert_eq!(
            storage.accounts.balance(eur_ledger, eur_food).await.unwrap(),
            1338
        );
        assert_eq!(
            storage.accounts.balance(eur_ledger, eur_cash).await.unwrap(),
            -1338
        );
        assert_eq!(
            storage.accounts.balance(jpy_ledger, jpy_food).await.unwrap(),
            1508
        );
        assert_eq!(
            storage.accounts.balance(jpy_ledger, jpy_cash).await.unwrap(),
            -1508
        );

        let eur_found = storage
            .transactions
            .find(eur_ledger, eur_txn)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(eur_found.currency, "EUR");
        assert_eq!(eur_found.created_by_user_id, Some(eur_user));
        let linked = eur_found
            .entries
            .iter()
            .find(|e| e.id == eur_je_credit)
            .unwrap();
        assert_eq!(linked.amount, Money::new(1234, "EUR"));
        assert_eq!(linked.bank_transaction_id, Some(eur_bank_txn));

        let diverged = storage
            .transactions
            .find(eur_ledger, eur_diverge_txn)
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

        let preferred = storage
            .transactions
            .find(eur_ledger, eur_prefer_unlinked_txn)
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
        assert_eq!(jpy_pending[0].ledger_id, Some(jpy_ledger));
        assert_eq!(jpy_pending[0].assignment_id, Some(jpy_assignment.id));
    }

    #[tokio::test]
    async fn sqlite_migration_0003_skips_mismatched_bank_assignment_and_enforces_composite_fks() {
        let path =
            std::env::temp_dir().join(format!("oxiledger-mig0003-{}.db", uuid::Uuid::new_v4()));
        let url = format!("sqlite://{}", path.display());
        let _cleanup = test_support::Cleanup::SqliteFile(path.clone());

        let alice = uuid::Uuid::new_v4();
        let bob = uuid::Uuid::new_v4();
        let alice_cash = uuid::Uuid::new_v4();
        let alice_food = uuid::Uuid::new_v4();
        let bob_cash = uuid::Uuid::new_v4();
        let eur_bank = uuid::Uuid::new_v4();
        let usd_bank = uuid::Uuid::new_v4();
        let eur_bank_txn = uuid::Uuid::new_v4();
        let usd_bank_txn = uuid::Uuid::new_v4();
        let alice_txn = uuid::Uuid::new_v4();
        let je_d = uuid::Uuid::new_v4();
        let je_c = uuid::Uuid::new_v4();

        {
            let mut conn = SqliteConnection::establish(path.to_str().unwrap()).unwrap();
            conn.batch_execute(include_str!(
                "../../../migrations/sqlite/0001_initial/up.sql"
            ))
            .unwrap();
            conn.batch_execute(include_str!(
                "../../../migrations/sqlite/0002_currencies_and_minor_units/up.sql"
            ))
            .unwrap();
            conn.batch_execute(
                "CREATE TABLE __diesel_schema_migrations (
                    version VARCHAR(50) PRIMARY KEY NOT NULL,
                    run_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
                );
                INSERT INTO __diesel_schema_migrations (version) VALUES ('0001'), ('0002');",
            )
            .unwrap();

            let seed = format!(
                "INSERT INTO users (id, username, email, password_hash, currency, created_at, updated_at) VALUES
                    ('{alice}', 'alice', 'alice@example.com', 'hash', 'EUR', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'),
                    ('{bob}', 'bob', 'bob@example.com', 'hash', 'EUR', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                 INSERT INTO accounts (id, user_id, name, account_type, normal_balance, is_active, created_at, updated_at) VALUES
                    ('{alice_cash}', '{alice}', 'Cash', 'Asset', 'Debit', 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'),
                    ('{alice_food}', '{alice}', 'Food', 'Expense', 'Debit', 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'),
                    ('{bob_cash}', '{bob}', 'Bob Cash', 'Asset', 'Debit', 1, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                 INSERT INTO bank_accounts (id, user_id, internal_account_id, name, currency, is_manual, created_at) VALUES
                    ('{eur_bank}', '{alice}', '{alice_cash}', 'EUR Checking', 'EUR', 1, '2026-01-01T00:00:00Z'),
                    ('{usd_bank}', '{alice}', '{alice_cash}', 'USD Checking', 'USD', 1, '2026-01-01T00:00:00Z');
                 INSERT INTO transactions (id, user_id, date, description, created_at, updated_at) VALUES
                    ('{alice_txn}', '{alice}', '2026-03-01', 'Lunch', '2026-03-01T12:00:00Z', '2026-03-01T12:00:00Z');
                 INSERT INTO journal_entries (id, transaction_id, account_id, entry_type, amount, created_at) VALUES
                    ('{je_d}', '{alice_txn}', '{alice_food}', 'Debit', 1000, '2026-03-01T12:00:00Z'),
                    ('{je_c}', '{alice_txn}', '{alice_cash}', 'Credit', -1000, '2026-03-01T12:00:00Z');
                 INSERT INTO bank_transactions (id, bank_account_id, user_id, external_id, date, amount, currency, description, status, imported_at) VALUES
                    ('{eur_bank_txn}', '{eur_bank}', '{alice}', 'ext-eur', '2026-03-01', -1000, 'EUR', 'Lunch', 'pending', '2026-03-01T12:00:00Z'),
                    ('{usd_bank_txn}', '{usd_bank}', '{alice}', 'ext-usd', '2026-03-01', -1000, 'USD', 'Coffee', 'pending', '2026-03-01T12:00:00Z');"
            );
            conn.batch_execute(&seed).unwrap();
        }

        let storage = Storage::connect(&url).await.unwrap();
        let alice_ledger = storage.ledgers.list_for_user(alice, false).await.unwrap()[0].id;

        let eur_ba = storage.bank_accounts.find(alice, eur_bank).await.unwrap().unwrap();
        let eur_assignment = eur_ba.assignment.expect("matching currency should be assigned");
        assert_eq!(eur_assignment.ledger_id, alice_ledger);
        assert_eq!(eur_assignment.internal_account_id, alice_cash);

        let usd_ba = storage.bank_accounts.find(alice, usd_bank).await.unwrap().unwrap();
        assert!(usd_ba.assignment.is_none());

        let eur_txns = storage.bank_transactions.list_pending(alice, eur_bank).await.unwrap();
        assert_eq!(eur_txns[0].ledger_id, Some(alice_ledger));
        assert_eq!(eur_txns[0].assignment_id, Some(eur_assignment.id));

        let usd_txns = storage.bank_transactions.list_pending(alice, usd_bank).await.unwrap();
        assert_eq!(usd_txns[0].ledger_id, None);
        assert_eq!(usd_txns[0].assignment_id, None);

        drop(storage);

        let mut raw = SqliteConnection::establish(path.to_str().unwrap()).unwrap();
        raw.batch_execute("PRAGMA foreign_keys = ON;").unwrap();
        let bad_je = uuid::Uuid::new_v4();
        let cross_ledger_insert = format!(
            "INSERT INTO journal_entries (id, transaction_id, ledger_id, account_id, entry_type, amount, created_at)
             VALUES ('{bad_je}', '{alice_txn}', '{alice_ledger}', '{bob_cash}', 'Debit', 500, '2026-03-01T12:00:00Z');"
        );
        assert!(raw.batch_execute(&cross_ledger_insert).is_err());
    }
}
