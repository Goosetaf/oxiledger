use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use diesel::dsl::exists;
use diesel::prelude::*;
use uuid::Uuid;

use super::connection::{write_transaction, DbConnection};
use super::schema::{
    accounts, bank_account_assignments as baa, bank_accounts, bank_auth_states, bank_connections,
    ledger_members as lm, ledgers,
};
use super::types::{Id, Json, MinorUnits, Timestamp};
use crate::models::bank_sync::{BankAccountAssignment, BankAccountRecord, BankAccountSummary};
use crate::models::currency::Money;
use crate::models::ledger::LedgerRole;
use crate::storage::bank_accounts::{
    BankAccountAssignmentTarget, BankAccountDetails, BankAccountRepository, BankAccountUpdate,
    BankAuthState, BankConnectionDetails, NewBankConnection, ProviderAccount, ProviderSession,
    SyncCandidate, SyncableBankAccount,
};
use crate::storage::{StorageError, StorageResult};

super::store!(BankAccountStore);

diesel::define_sql_function! {
    #[sql_name = "coalesce"]
    fn coalesce_nullable(
        first: diesel::sql_types::Nullable<diesel::sql_types::Text>,
        second: diesel::sql_types::Nullable<diesel::sql_types::Text>,
    ) -> diesel::sql_types::Nullable<diesel::sql_types::Text>;
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = bank_accounts)]
struct BankAccountRow {
    id: Id,
    user_id: Id,
    bank_connection_id: Option<Id>,
    provider_account_uid: Option<String>,
    iban: Option<String>,
    name: Option<String>,
    currency: String,
    is_manual: bool,
    balance: Option<MinorUnits>,
    last_synced_at: Option<Timestamp>,
    created_at: Timestamp,
}

impl BankAccountRow {
    fn into_record(self, assignment: Option<BankAccountAssignment>) -> BankAccountRecord {
        let balance = self
            .balance
            .map(|money| Money::new(money.0, self.currency.clone()));
        BankAccountRecord {
            id: self.id.0,
            user_id: self.user_id.0,
            bank_connection_id: self.bank_connection_id.map(|id| id.0),
            assignment,
            provider_account_uid: self.provider_account_uid,
            iban: self.iban,
            name: self.name,
            currency: self.currency,
            is_manual: self.is_manual,
            balance,
            last_synced_at: self.last_synced_at.map(|at| at.0),
            created_at: self.created_at.0,
        }
    }
}

#[derive(Insertable)]
#[diesel(table_name = bank_accounts)]
struct NewBankAccountRow {
    id: Id,
    user_id: Id,
    bank_connection_id: Option<Id>,
    provider_account_uid: Option<String>,
    iban: Option<String>,
    name: Option<String>,
    currency: String,
    is_manual: bool,
    created_at: Timestamp,
}

type BankAuthStateRow = (
    Id,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<Id>,
    Timestamp,
);

type SummaryRow = (
    Id,
    Option<String>,
    Option<String>,
    String,
    bool,
    Option<Id>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<Timestamp>,
    Option<Timestamp>,
);

fn load_active_assignments(
    conn: &mut DbConnection,
    bank_account_ids: &[Id],
) -> QueryResult<HashMap<Uuid, BankAccountAssignment>> {
    if bank_account_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let rows = baa::table
        .inner_join(ledgers::table)
        .inner_join(accounts::table)
        .filter(baa::bank_account_id.eq_any(bank_account_ids))
        .filter(baa::effective_to.is_null())
        .select((
            baa::bank_account_id,
            baa::id,
            baa::ledger_id,
            ledgers::name,
            baa::internal_account_id,
            accounts::name,
        ))
        .load::<(Id, Id, Id, String, Id, String)>(conn)?;

    Ok(rows
        .into_iter()
        .map(
            |(bank_account_id, id, ledger_id, ledger_name, internal_account_id, internal_account_name)| {
                (
                    bank_account_id.0,
                    BankAccountAssignment {
                        id: id.0,
                        ledger_id: ledger_id.0,
                        ledger_name,
                        internal_account_id: internal_account_id.0,
                        internal_account_name,
                    },
                )
            },
        )
        .collect())
}

fn load_summaries(
    conn: &mut DbConnection,
    user_id: Uuid,
    id: Option<Uuid>,
) -> QueryResult<Vec<BankAccountSummary>> {
    let bank_name = coalesce_nullable(bank_connections::aspsp_name, bank_accounts::name);

    let mut query = bank_accounts::table
        .left_join(bank_connections::table)
        .filter(bank_accounts::user_id.eq(Id(user_id)))
        .select((
            bank_accounts::id,
            bank_accounts::name,
            bank_accounts::iban,
            bank_accounts::currency,
            bank_accounts::is_manual,
            bank_accounts::bank_connection_id,
            bank_accounts::provider_account_uid,
            bank_connections::aspsp_name.nullable(),
            bank_connections::aspsp_country.nullable(),
            bank_connections::provider_id.nullable(),
            bank_connections::access_valid_until.nullable(),
            bank_accounts::last_synced_at,
        ))
        .order((
            bank_name.is_null(),
            bank_name,
            bank_accounts::name.is_null(),
            bank_accounts::name,
        ))
        .into_boxed();

    if let Some(id) = id {
        query = query.filter(bank_accounts::id.eq(Id(id)));
    }

    let rows = query.load::<SummaryRow>(conn)?;
    let ids: Vec<Id> = rows.iter().map(|row| row.0).collect();
    let mut assignments = load_active_assignments(conn, &ids)?;

    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                name,
                iban,
                currency,
                is_manual,
                bank_connection_id,
                provider_account_uid,
                aspsp_name,
                aspsp_country,
                provider_id,
                access_valid_until,
                last_synced_at,
            )| BankAccountSummary {
                id: id.0,
                name,
                iban,
                currency,
                assignment: assignments.remove(&id.0),
                bank_connection_id: bank_connection_id.map(|id| id.0),
                provider_account_uid,
                aspsp_name,
                aspsp_country,
                provider_id,
                access_valid_until: access_valid_until.map(|at| at.0),
                last_synced_at: last_synced_at.map(|at| at.0),
                is_manual,
            },
        )
        .collect())
}

fn normalize_provider_currency(code: &str) -> StorageResult<String> {
    crate::models::currency::find_iso_currency(code)
        .map(|c| c.code.to_string())
        .ok_or_else(|| StorageError::Other(format!("Unsupported provider currency '{code}'")))
}

fn owned_currency(conn: &mut DbConnection, user_id: Uuid, id: Uuid) -> QueryResult<Option<String>> {
    bank_accounts::table
        .filter(bank_accounts::id.eq(Id(id)))
        .filter(bank_accounts::user_id.eq(Id(user_id)))
        .select(bank_accounts::currency)
        .first::<String>(conn)
        .optional()
}

fn ensure_currency_matches_active_ledger(
    conn: &mut DbConnection,
    bank_account_id: Uuid,
    currency: &str,
) -> StorageResult<()> {
    let active_ledger_id = baa::table
        .filter(baa::bank_account_id.eq(Id(bank_account_id)))
        .filter(baa::effective_to.is_null())
        .select(baa::ledger_id)
        .first::<Id>(conn)
        .optional()?;
    if let Some(ledger_id) = active_ledger_id {
        let (_, ledger_currency, _) = super::ledgers::lock_ledger_state(
            conn,
            ledger_id.0,
            super::ledgers::LockMode::Shared,
        )?;
        if ledger_currency != currency {
            return Err(StorageError::Conflict(format!(
                "Provider account currency ({currency}) does not match assigned ledger currency ({ledger_currency})"
            )));
        }
    }
    Ok(())
}

fn apply_assignment(
    conn: &mut DbConnection,
    user_id: Uuid,
    bank_account_id: Uuid,
    bank_currency: &str,
    target: Option<BankAccountAssignmentTarget>,
    now: Timestamp,
) -> StorageResult<()> {
    let active = baa::table
        .filter(baa::bank_account_id.eq(Id(bank_account_id)))
        .filter(baa::effective_to.is_null())
        .select((baa::ledger_id, baa::internal_account_id))
        .first::<(Id, Id)>(conn)
        .optional()?;

    let current = active.map(|(ledger_id, internal_account_id)| BankAccountAssignmentTarget {
        ledger_id: ledger_id.0,
        internal_account_id: internal_account_id.0,
    });
    if current == target {
        if target.is_some() {
            ensure_currency_matches_active_ledger(conn, bank_account_id, bank_currency)?;
        }
        return Ok(());
    }

    if let Some(target) = target {
        let (_, base_currency, archived_at) = super::ledgers::lock_ledger_state(
            conn,
            target.ledger_id,
            super::ledgers::LockMode::Shared,
        )
        .map_err(|err| match err {
            StorageError::Other(msg) if msg == "Ledger not found" => {
                StorageError::Conflict("Target ledger not found".to_string())
            }
            other => other,
        })?;
        if archived_at.is_some() {
            return Err(StorageError::Conflict(
                "Cannot assign a bank account to an archived ledger".to_string(),
            ));
        }

        let role = lm::table
            .filter(lm::ledger_id.eq(Id(target.ledger_id)))
            .filter(lm::user_id.eq(Id(user_id)))
            .filter(lm::left_at.is_null())
            .select(lm::role)
            .first::<LedgerRole>(conn)
            .optional()?;
        if role.is_none_or(|role| !role.can_edit()) {
            return Err(StorageError::Conflict(
                "You need editor or owner access to assign a bank account to this ledger"
                    .to_string(),
            ));
        }
        if base_currency != bank_currency {
            return Err(StorageError::Conflict(format!(
                "Bank account currency ({bank_currency}) does not match ledger currency ({base_currency})"
            )));
        }

        let account_in_ledger: bool = diesel::select(exists(
            accounts::table
                .filter(accounts::id.eq(Id(target.internal_account_id)))
                .filter(accounts::ledger_id.eq(Id(target.ledger_id)))
                .select(accounts::id),
        ))
        .get_result(conn)?;
        if !account_in_ledger {
            return Err(StorageError::Conflict(
                "Selected account does not belong to the chosen ledger".to_string(),
            ));
        }
    }

    diesel::update(
        baa::table
            .filter(baa::bank_account_id.eq(Id(bank_account_id)))
            .filter(baa::effective_to.is_null()),
    )
    .set(baa::effective_to.eq(Some(now)))
    .execute(conn)?;

    if let Some(target) = target {
        diesel::insert_into(baa::table)
            .values((
                baa::id.eq(Id::new()),
                baa::bank_account_id.eq(Id(bank_account_id)),
                baa::ledger_id.eq(Id(target.ledger_id)),
                baa::internal_account_id.eq(Id(target.internal_account_id)),
                baa::effective_from.eq(now),
                baa::effective_to.eq(None::<Timestamp>),
            ))
            .execute(conn)?;
    }

    Ok(())
}

fn lock_connection(
    conn: &mut DbConnection,
    user_id: Uuid,
    connection_id: Uuid,
    mode: super::ledgers::LockMode,
) -> QueryResult<Option<(String, String)>> {
    type Row = (String, String);
    match (conn, mode) {
        (DbConnection::Postgres(pg), super::ledgers::LockMode::Exclusive) => {
            bank_connections::table
                .filter(bank_connections::id.eq(Id(connection_id)))
                .filter(bank_connections::user_id.eq(Id(user_id)))
                .for_update()
                .select((
                    bank_connections::provider_id,
                    bank_connections::provider_session_id,
                ))
                .first::<Row>(pg)
                .optional()
        }
        (DbConnection::Postgres(pg), super::ledgers::LockMode::Shared) => bank_connections::table
            .filter(bank_connections::id.eq(Id(connection_id)))
            .filter(bank_connections::user_id.eq(Id(user_id)))
            .for_share()
            .select((
                bank_connections::provider_id,
                bank_connections::provider_session_id,
            ))
            .first::<Row>(pg)
            .optional(),
        (conn, _) => bank_connections::table
            .filter(bank_connections::id.eq(Id(connection_id)))
            .filter(bank_connections::user_id.eq(Id(user_id)))
            .select((
                bank_connections::provider_id,
                bank_connections::provider_session_id,
            ))
            .first::<Row>(conn)
            .optional(),
    }
}

fn reconcile_fallback_transaction_ids(
    conn: &mut DbConnection,
    bank_account_id: Uuid,
    old_uid: &str,
    new_uid: &str,
) -> QueryResult<()> {
    use super::schema::bank_transactions;

    let rows = bank_transactions::table
        .filter(bank_transactions::bank_account_id.eq(Id(bank_account_id)))
        .select((bank_transactions::id, bank_transactions::external_id))
        .load::<(Id, String)>(conn)?;

    let prefix = format!("{old_uid}_");
    let mut existing_ids: HashSet<String> = rows.iter().map(|(_, ext_id)| ext_id.clone()).collect();
    let mut renames = Vec::new();

    for (txn_id, ext_id) in rows {
        let Some(suffix) = ext_id.strip_prefix(&prefix) else {
            continue;
        };
        if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let renamed = format!("{new_uid}_{suffix}");
        if existing_ids.insert(renamed.clone()) {
            renames.push((txn_id, renamed));
        }
    }

    for (txn_id, renamed) in renames {
        diesel::update(bank_transactions::table.find(txn_id))
            .set(bank_transactions::external_id.eq(renamed))
            .execute(conn)?;
    }

    Ok(())
}

fn save_provider_account(
    conn: &mut DbConnection,
    user_id: Uuid,
    connection_id: Uuid,
    account: &ProviderAccount,
    assignment: Option<BankAccountAssignmentTarget>,
) -> StorageResult<Uuid> {
    if lock_connection(conn, user_id, connection_id, super::ledgers::LockMode::Shared)?.is_none() {
        return Err(StorageError::Other("Connection not found".into()));
    }
    let currency = normalize_provider_currency(&account.currency)?;
    let now = Timestamp::now();

    let existing = bank_accounts::table
        .filter(bank_accounts::bank_connection_id.eq(Id(connection_id)))
        .filter(bank_accounts::provider_account_uid.eq(&account.uid))
        .filter(bank_accounts::user_id.eq(Id(user_id)))
        .select(bank_accounts::id)
        .first::<Id>(conn)
        .optional()?;

    let bank_account_id = if let Some(id) = existing {
        diesel::update(
            bank_accounts::table
                .filter(bank_accounts::id.eq(id))
                .filter(bank_accounts::user_id.eq(Id(user_id))),
        )
        .set((
            bank_accounts::iban.eq(&account.iban),
            bank_accounts::name.eq(&account.name),
            bank_accounts::currency.eq(&currency),
            bank_accounts::is_manual.eq(false),
            bank_accounts::last_synced_at.eq(None::<Timestamp>),
            bank_accounts::balance.eq(None::<MinorUnits>),
        ))
        .execute(conn)?;
        id.0
    } else {
        let row = NewBankAccountRow {
            id: Id::new(),
            user_id: Id(user_id),
            bank_connection_id: Some(Id(connection_id)),
            provider_account_uid: Some(account.uid.clone()),
            iban: account.iban.clone(),
            name: account.name.clone(),
            currency: currency.clone(),
            is_manual: false,
            created_at: now,
        };

        diesel::insert_into(bank_accounts::table)
            .values(&row)
            .execute(conn)?;
        row.id.0
    };

    apply_assignment(conn, user_id, bank_account_id, &currency, assignment, now)?;
    Ok(bank_account_id)
}

#[async_trait]
impl BankAccountRepository for BankAccountStore {
    async fn list(&self, user_id: Uuid) -> StorageResult<Vec<BankAccountSummary>> {
        self.db
            .run(move |conn| Ok(load_summaries(conn, user_id, None)?))
            .await
    }

    async fn find_summary(
        &self,
        user_id: Uuid,
        id: Uuid,
    ) -> StorageResult<Option<BankAccountSummary>> {
        self.db
            .run(move |conn| Ok(load_summaries(conn, user_id, Some(id))?.pop()))
            .await
    }

    async fn find(&self, user_id: Uuid, id: Uuid) -> StorageResult<Option<BankAccountRecord>> {
        self.db
            .run(move |conn| {
                let row = bank_accounts::table
                    .filter(bank_accounts::id.eq(Id(id)))
                    .filter(bank_accounts::user_id.eq(Id(user_id)))
                    .select(BankAccountRow::as_select())
                    .first(conn)
                    .optional()?;
                let Some(row) = row else {
                    return Ok(None);
                };
                let assignment = load_active_assignments(conn, &[row.id])?.remove(&row.id.0);
                Ok(Some(row.into_record(assignment)))
            })
            .await
    }

    async fn list_for_connection(
        &self,
        user_id: Uuid,
        connection_id: Uuid,
    ) -> StorageResult<Vec<BankAccountRecord>> {
        self.db
            .run(move |conn| {
                let rows = bank_accounts::table
                    .filter(bank_accounts::bank_connection_id.eq(Id(connection_id)))
                    .filter(bank_accounts::user_id.eq(Id(user_id)))
                    .select(BankAccountRow::as_select())
                    .load(conn)?;
                let ids: Vec<Id> = rows.iter().map(|row| row.id).collect();
                let mut assignments = load_active_assignments(conn, &ids)?;
                Ok(rows
                    .into_iter()
                    .map(|row| {
                        let assignment = assignments.remove(&row.id.0);
                        row.into_record(assignment)
                    })
                    .collect())
            })
            .await
    }

    async fn count_for_connection(&self, connection_id: Uuid) -> StorageResult<i64> {
        self.db
            .run(move |conn| {
                Ok(bank_accounts::table
                    .filter(bank_accounts::bank_connection_id.eq(Id(connection_id)))
                    .count()
                    .get_result(conn)?)
            })
            .await
    }

    async fn create_manual(
        &self,
        user_id: Uuid,
        details: BankAccountDetails,
    ) -> StorageResult<Uuid> {
        self.db
            .run(move |conn| {
                write_transaction(conn, |conn| {
                    let now = Timestamp::now();
                    let row = NewBankAccountRow {
                        id: Id::new(),
                        user_id: Id(user_id),
                        bank_connection_id: None,
                        provider_account_uid: None,
                        iban: details.iban,
                        name: Some(details.name),
                        currency: details.currency.clone(),
                        is_manual: true,
                        created_at: now,
                    };

                    diesel::insert_into(bank_accounts::table)
                        .values(&row)
                        .execute(conn)?;
                    apply_assignment(conn, user_id, row.id.0, &details.currency, details.assignment, now)?;
                    Ok(row.id.0)
                })
            })
            .await
    }

    async fn update(
        &self,
        user_id: Uuid,
        id: Uuid,
        details: BankAccountUpdate,
    ) -> StorageResult<bool> {
        self.db
            .run(move |conn| {
                write_transaction(conn, |conn| {
                    let Some(currency) = owned_currency(conn, user_id, id)? else {
                        return Ok(false);
                    };

                    diesel::update(
                        bank_accounts::table
                            .filter(bank_accounts::id.eq(Id(id)))
                            .filter(bank_accounts::user_id.eq(Id(user_id))),
                    )
                    .set((
                        bank_accounts::name.eq(details.name),
                        bank_accounts::iban.eq(details.iban),
                    ))
                    .execute(conn)?;

                    apply_assignment(conn, user_id, id, &currency, details.assignment, Timestamp::now())?;
                    Ok(true)
                })
            })
            .await
    }

    async fn set_assignment(
        &self,
        user_id: Uuid,
        id: Uuid,
        assignment: Option<BankAccountAssignmentTarget>,
    ) -> StorageResult<bool> {
        self.db
            .run(move |conn| {
                write_transaction(conn, |conn| {
                    let Some(currency) = owned_currency(conn, user_id, id)? else {
                        return Ok(false);
                    };
                    apply_assignment(conn, user_id, id, &currency, assignment, Timestamp::now())?;
                    Ok(true)
                })
            })
            .await
    }

    async fn delete(&self, user_id: Uuid, id: Uuid) -> StorageResult<bool> {
        self.db
            .run(move |conn| {
                let deleted = diesel::delete(
                    bank_accounts::table
                        .filter(bank_accounts::id.eq(Id(id)))
                        .filter(bank_accounts::user_id.eq(Id(user_id))),
                )
                .execute(conn)?;
                Ok(deleted > 0)
            })
            .await
    }

    async fn map_provider_account(
        &self,
        user_id: Uuid,
        connection_id: Uuid,
        account: ProviderAccount,
        assignment: Option<BankAccountAssignmentTarget>,
    ) -> StorageResult<Uuid> {
        self.db
            .run(move |conn| {
                let mut attempt = || {
                    write_transaction(conn, |conn| {
                        save_provider_account(conn, user_id, connection_id, &account, assignment)
                    })
                };

                match attempt() {
                    Err(StorageError::UniqueViolation(_)) => attempt(),
                    result => result,
                }
            })
            .await
    }

    async fn connect_to_provider(
        &self,
        user_id: Uuid,
        id: Uuid,
        connection_id: Uuid,
        account: ProviderAccount,
    ) -> StorageResult<bool> {
        let keep_non_empty = |existing: Option<String>, incoming: Option<String>| {
            existing
                .filter(|value| !value.trim().is_empty())
                .or(incoming)
        };

        self.db
            .run(move |conn| {
                write_transaction(conn, |conn| {
                    if lock_connection(
                        conn,
                        user_id,
                        connection_id,
                        super::ledgers::LockMode::Shared,
                    )?
                    .is_none()
                    {
                        return Ok(false);
                    }
                    let currency = normalize_provider_currency(&account.currency)?;
                    let Some((was_manual, old_currency, existing_name, existing_iban, old_uid)) =
                        bank_accounts::table
                            .filter(bank_accounts::id.eq(Id(id)))
                            .filter(bank_accounts::user_id.eq(Id(user_id)))
                            .select((
                                bank_accounts::is_manual,
                                bank_accounts::currency,
                                bank_accounts::name,
                                bank_accounts::iban,
                                bank_accounts::provider_account_uid,
                            ))
                            .first::<(
                                bool,
                                String,
                                Option<String>,
                                Option<String>,
                                Option<String>,
                            )>(conn)
                            .optional()?
                    else {
                        return Ok(false);
                    };
                    ensure_currency_matches_active_ledger(conn, id, &currency)?;

                    let name = keep_non_empty(existing_name, account.name);
                    let iban = keep_non_empty(existing_iban, account.iban);
                    let reset_sync_state = was_manual || old_currency != currency;

                    let updated = if reset_sync_state {
                        diesel::update(
                            bank_accounts::table
                                .filter(bank_accounts::id.eq(Id(id)))
                                .filter(bank_accounts::user_id.eq(Id(user_id))),
                        )
                        .set((
                            bank_accounts::name.eq(name),
                            bank_accounts::iban.eq(iban),
                            bank_accounts::bank_connection_id.eq(Some(Id(connection_id))),
                            bank_accounts::provider_account_uid.eq(Some(&account.uid)),
                            bank_accounts::currency.eq(currency),
                            bank_accounts::is_manual.eq(false),
                            bank_accounts::last_synced_at.eq(None::<Timestamp>),
                            bank_accounts::balance.eq(None::<MinorUnits>),
                        ))
                        .execute(conn)?
                    } else {
                        diesel::update(
                            bank_accounts::table
                                .filter(bank_accounts::id.eq(Id(id)))
                                .filter(bank_accounts::user_id.eq(Id(user_id))),
                        )
                        .set((
                            bank_accounts::name.eq(name),
                            bank_accounts::iban.eq(iban),
                            bank_accounts::bank_connection_id.eq(Some(Id(connection_id))),
                            bank_accounts::provider_account_uid.eq(Some(&account.uid)),
                            bank_accounts::currency.eq(currency),
                            bank_accounts::is_manual.eq(false),
                        ))
                        .execute(conn)?
                    };

                    if updated > 0 {
                        if let Some(old_uid) = old_uid.filter(|old| old != &account.uid) {
                            reconcile_fallback_transaction_ids(conn, id, &old_uid, &account.uid)?;
                        }
                    }

                    Ok(updated > 0)
                })
            })
            .await
    }

    async fn disconnect_from_provider(&self, user_id: Uuid, id: Uuid) -> StorageResult<bool> {
        self.db
            .run(move |conn| {
                let updated = diesel::update(
                    bank_accounts::table
                        .filter(bank_accounts::id.eq(Id(id)))
                        .filter(bank_accounts::user_id.eq(Id(user_id))),
                )
                .set((
                    bank_accounts::bank_connection_id.eq(None::<Id>),
                    bank_accounts::provider_account_uid.eq(None::<String>),
                    bank_accounts::is_manual.eq(true),
                    bank_accounts::last_synced_at.eq(None::<Timestamp>),
                    bank_accounts::balance.eq(None::<MinorUnits>),
                ))
                .execute(conn)?;
                Ok(updated > 0)
            })
            .await
    }

    async fn find_syncable(
        &self,
        id: Uuid,
        user_id: Option<Uuid>,
    ) -> StorageResult<Option<SyncableBankAccount>> {
        type Row = (
            Id,
            Id,
            String,
            bool,
            Option<String>,
            Option<Timestamp>,
            Option<Id>,
            Option<String>,
            Option<String>,
        );

        self.db
            .run(move |conn| {
                let mut query = bank_accounts::table
                    .left_join(bank_connections::table)
                    .filter(bank_accounts::id.eq(Id(id)))
                    .select((
                        bank_accounts::id,
                        bank_accounts::user_id,
                        bank_accounts::currency,
                        bank_accounts::is_manual,
                        bank_accounts::provider_account_uid,
                        bank_accounts::last_synced_at,
                        bank_connections::id.nullable(),
                        bank_connections::provider_id.nullable(),
                        bank_connections::provider_session_id.nullable(),
                    ))
                    .into_boxed();

                if let Some(user_id) = user_id {
                    query = query.filter(bank_accounts::user_id.eq(Id(user_id)));
                }

                let row = query.first::<Row>(conn).optional()?;

                Ok(row.map(
                    |(
                        id,
                        user_id,
                        currency,
                        is_manual,
                        provider_account_uid,
                        last_synced_at,
                        connection_id,
                        provider_id,
                        provider_session_id,
                    )| SyncableBankAccount {
                        id: id.0,
                        user_id: user_id.0,
                        currency,
                        is_manual,
                        provider_account_uid,
                        last_synced_at: last_synced_at.map(|at| at.0),
                        session: match (connection_id, provider_id, provider_session_id) {
                            (Some(connection_id), Some(provider_id), Some(provider_session_id)) => {
                                Some(ProviderSession {
                                    connection_id: connection_id.0,
                                    provider_id,
                                    provider_session_id,
                                })
                            }
                            _ => None,
                        },
                    },
                ))
            })
            .await
    }

    async fn list_sync_candidates(&self) -> StorageResult<Vec<SyncCandidate>> {
        self.db
            .run(move |conn| {
                let rows = bank_accounts::table
                    .inner_join(bank_connections::table)
                    .filter(bank_accounts::is_manual.eq(false))
                    .filter(bank_accounts::bank_connection_id.is_not_null())
                    .filter(bank_accounts::provider_account_uid.is_not_null())
                    .select((
                        bank_accounts::id,
                        bank_accounts::last_synced_at,
                        bank_connections::id,
                        bank_connections::provider_session_id,
                        bank_accounts::provider_account_uid,
                    ))
                    .load::<(Id, Option<Timestamp>, Id, String, Option<String>)>(conn)?;

                Ok(rows
                    .into_iter()
                    .filter_map(
                        |(
                            id,
                            last_synced_at,
                            connection_id,
                            provider_session_id,
                            provider_account_uid,
                        )| {
                            Some(SyncCandidate {
                                id: id.0,
                                last_synced_at: last_synced_at.map(|at| at.0),
                                connection_id: connection_id.0,
                                provider_session_id,
                                provider_account_uid: provider_account_uid?,
                            })
                        },
                    )
                    .collect())
            })
            .await
    }

    async fn linked_provider_uids(
        &self,
        user_id: Uuid,
        uids: Vec<String>,
        outside_connection_id: Uuid,
    ) -> StorageResult<Vec<String>> {
        self.db
            .run(move |conn| {
                let linked = bank_accounts::table
                    .filter(bank_accounts::user_id.eq(Id(user_id)))
                    .filter(bank_accounts::provider_account_uid.eq_any(uids))
                    .filter(
                        bank_accounts::bank_connection_id
                            .is_null()
                            .or(bank_accounts::bank_connection_id.ne(Id(outside_connection_id))),
                    )
                    .select(bank_accounts::provider_account_uid)
                    .distinct()
                    .load::<Option<String>>(conn)?;

                Ok(linked.into_iter().flatten().collect())
            })
            .await
    }

    async fn create_connection(&self, connection: NewBankConnection) -> StorageResult<Uuid> {
        let provider_accounts = serde_json::to_value(&connection.provider_accounts)
            .map_err(|err| StorageError::Other(err.to_string()))?;

        self.db
            .run(move |conn| {
                let id = Uuid::new_v4();
                diesel::insert_into(bank_connections::table)
                    .values((
                        bank_connections::id.eq(Id(id)),
                        bank_connections::user_id.eq(Id(connection.user_id)),
                        bank_connections::provider_id.eq(connection.provider_id),
                        bank_connections::provider_session_id.eq(connection.provider_session_id),
                        bank_connections::aspsp_name.eq(connection.aspsp_name),
                        bank_connections::aspsp_country.eq(connection.aspsp_country),
                        bank_connections::access_valid_until
                            .eq(Some(Timestamp(connection.access_valid_until))),
                        bank_connections::provider_accounts_json.eq(Some(Json(provider_accounts))),
                        bank_connections::source_bank_account_id
                            .eq(connection.source_bank_account_id.map(Id)),
                        bank_connections::created_at.eq(Timestamp::now()),
                    ))
                    .execute(conn)?;
                Ok(id)
            })
            .await
    }

    async fn find_connection(
        &self,
        user_id: Uuid,
        id: Uuid,
    ) -> StorageResult<Option<BankConnectionDetails>> {
        self.db
            .run(move |conn| {
                let row = bank_connections::table
                    .filter(bank_connections::id.eq(Id(id)))
                    .filter(bank_connections::user_id.eq(Id(user_id)))
                    .select((
                        bank_connections::source_bank_account_id,
                        bank_connections::provider_accounts_json,
                    ))
                    .first::<(Option<Id>, Option<Json>)>(conn)
                    .optional()?;

                let Some((source_bank_account_id, provider_accounts)) = row else {
                    return Ok(None);
                };

                let provider_accounts = provider_accounts
                    .map(|json| serde_json::from_value(json.0))
                    .transpose()
                    .map_err(|err| StorageError::Other(err.to_string()))?
                    .unwrap_or_default();

                Ok(Some(BankConnectionDetails {
                    source_bank_account_id: source_bank_account_id.map(|id| id.0),
                    provider_accounts,
                }))
            })
            .await
    }

    async fn delete_connection(&self, user_id: Uuid, id: Uuid) -> StorageResult<bool> {
        self.db
            .run(move |conn| {
                let deleted = diesel::delete(
                    bank_connections::table
                        .filter(bank_connections::id.eq(Id(id)))
                        .filter(bank_connections::user_id.eq(Id(user_id))),
                )
                .execute(conn)?;
                Ok(deleted > 0)
            })
            .await
    }

    async fn delete_unused_connection(
        &self,
        user_id: Uuid,
        id: Uuid,
    ) -> StorageResult<Option<ProviderSession>> {
        self.db
            .run(move |conn| {
                write_transaction(conn, |conn| {
                    let Some(session) = lock_connection(
                        conn,
                        user_id,
                        id,
                        super::ledgers::LockMode::Exclusive,
                    )?
                    else {
                        return Ok(None);
                    };

                    let in_use: bool = diesel::select(exists(
                        bank_accounts::table
                            .filter(bank_accounts::bank_connection_id.eq(Some(Id(id))))
                            .select(bank_accounts::id),
                    ))
                    .get_result(conn)?;
                    if in_use {
                        return Ok(None);
                    }

                    diesel::delete(
                        bank_connections::table
                            .filter(bank_connections::id.eq(Id(id)))
                            .filter(bank_connections::user_id.eq(Id(user_id))),
                    )
                    .execute(conn)?;

                    Ok(Some(ProviderSession {
                        connection_id: id,
                        provider_id: session.0,
                        provider_session_id: session.1,
                    }))
                })
            })
            .await
    }

    async fn create_auth_state(&self, state: BankAuthState) -> StorageResult<()> {
        self.db
            .run(move |conn| {
                diesel::insert_into(bank_auth_states::table)
                    .values((
                        bank_auth_states::id.eq(Id::new()),
                        bank_auth_states::user_id.eq(Id(state.user_id)),
                        bank_auth_states::provider_id.eq(state.provider_id),
                        bank_auth_states::state.eq(state.state),
                        bank_auth_states::aspsp_name.eq(state.aspsp_name),
                        bank_auth_states::aspsp_country.eq(state.aspsp_country),
                        bank_auth_states::provider_reference.eq(state.provider_reference),
                        bank_auth_states::source_bank_account_id
                            .eq(state.source_bank_account_id.map(Id)),
                        bank_auth_states::expires_at.eq(Timestamp(state.expires_at)),
                        bank_auth_states::created_at.eq(Timestamp::now()),
                    ))
                    .execute(conn)?;
                Ok(())
            })
            .await
    }

    async fn consume_auth_state(
        &self,
        user_id: Uuid,
        state: &str,
    ) -> StorageResult<Option<BankAuthState>> {
        let state = state.to_string();
        self.db
            .run(move |conn| {
                let row = diesel::delete(
                    bank_auth_states::table
                        .filter(bank_auth_states::state.eq(state))
                        .filter(bank_auth_states::user_id.eq(Id(user_id)))
                        .filter(bank_auth_states::expires_at.gt(Timestamp::now())),
                )
                .returning((
                    bank_auth_states::user_id,
                    bank_auth_states::provider_id,
                    bank_auth_states::state,
                    bank_auth_states::aspsp_name,
                    bank_auth_states::aspsp_country,
                    bank_auth_states::provider_reference,
                    bank_auth_states::source_bank_account_id,
                    bank_auth_states::expires_at,
                ))
                .get_result::<BankAuthStateRow>(conn)
                .optional()?;

                Ok(row.map(
                    |(
                        user_id,
                        provider_id,
                        state,
                        aspsp_name,
                        aspsp_country,
                        provider_reference,
                        source_bank_account_id,
                        expires_at,
                    )| BankAuthState {
                        user_id: user_id.0,
                        provider_id,
                        state,
                        aspsp_name,
                        aspsp_country,
                        provider_reference,
                        source_bank_account_id: source_bank_account_id.map(|id| id.0),
                        expires_at: expires_at.0,
                    },
                ))
            })
            .await
    }
}
