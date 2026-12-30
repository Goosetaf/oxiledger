use async_trait::async_trait;
use chrono::NaiveDate;
use diesel::{dsl::sql, prelude::*, sql_types::Nullable};
use uuid::Uuid;

use super::coalesce;
use super::connection::{on_backend, DbConnection};
use super::schema::{
    accounts, bank_account_assignments, bank_accounts, bank_transactions, journal_entries, ledgers,
};
use super::types::{DbUuid, Id, MinorUnits, Timestamp};
use crate::models::bank_sync::{
    BankTransaction, BankTransactionOverview, BankTransactionPrefill, SyncResult,
};
use crate::models::currency::Money;
use crate::storage::bank_transactions::{
    BankSearch, BankTransactionLinkInfo, BankTransactionRepository, BankTransactionSummary,
    ImportedTransaction, NewBankTransaction,
};
use crate::storage::{StorageError, StorageResult};

super::store!(BankTransactionStore);

fn original_money(amount: Option<MinorUnits>, currency: Option<String>) -> Option<Money> {
    amount
        .zip(currency)
        .map(|(amount, currency)| Money::new(amount.0, currency))
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = bank_transactions)]
struct BankTransactionRow {
    id: Id,
    bank_account_id: Id,
    user_id: Id,
    assignment_id: Option<Id>,
    ledger_id: Option<Id>,
    external_id: String,
    date: NaiveDate,
    amount: MinorUnits,
    currency: String,
    original_amount: Option<MinorUnits>,
    original_currency: Option<String>,
    description: String,
    reference: Option<String>,
    status: String,
    imported_at: Timestamp,
}

impl From<BankTransactionRow> for BankTransaction {
    fn from(row: BankTransactionRow) -> Self {
        BankTransaction {
            id: row.id.0,
            bank_account_id: row.bank_account_id.0,
            user_id: row.user_id.0,
            assignment_id: row.assignment_id.map(|id| id.0),
            ledger_id: row.ledger_id.map(|id| id.0),
            external_id: row.external_id,
            date: row.date,
            amount: Money::new(row.amount.0, row.currency),
            original: original_money(row.original_amount, row.original_currency),
            description: row.description,
            reference: row.reference,
            status: row.status,
            imported_at: row.imported_at.0,
        }
    }
}

#[derive(Insertable)]
#[diesel(table_name = bank_transactions)]
struct NewBankTransactionRow {
    id: Id,
    bank_account_id: Id,
    user_id: Id,
    assignment_id: Option<Id>,
    ledger_id: Option<Id>,
    external_id: String,
    date: NaiveDate,
    amount: MinorUnits,
    currency: String,
    original_amount: Option<MinorUnits>,
    original_currency: Option<String>,
    description: String,
    reference: Option<String>,
    status: &'static str,
    imported_at: Timestamp,
}

impl NewBankTransactionRow {
    fn pending(
        user_id: Uuid,
        bank_account_id: Uuid,
        stamp: Option<&(Id, Id, String)>,
        transaction: NewBankTransaction,
        imported_at: Timestamp,
    ) -> Self {
        let (assignment_id, ledger_id) = match stamp {
            Some((aid, lid, base_currency)) if transaction.amount.currency == *base_currency => {
                (Some(*aid), Some(*lid))
            }
            _ => (None, None),
        };
        let (original_amount, original_currency) = match transaction.original {
            Some(orig) => (Some(MinorUnits(orig.amount)), Some(orig.currency)),
            None => (None, None),
        };
        Self {
            id: Id::new(),
            bank_account_id: Id(bank_account_id),
            user_id: Id(user_id),
            assignment_id,
            ledger_id,
            external_id: transaction
                .external_id
                .unwrap_or_else(generated_external_id),
            date: transaction.date,
            amount: MinorUnits(transaction.amount.amount),
            currency: transaction.amount.currency,
            original_amount,
            original_currency,
            description: transaction.description,
            reference: transaction.reference,
            status: "pending",
            imported_at,
        }
    }
}

fn generated_external_id() -> String {
    format!("generated-{}", Uuid::new_v4())
}

fn imported_since(
    conn: &mut DbConnection,
    bank_account_id: Uuid,
    date: NaiveDate,
) -> QueryResult<Vec<ImportedTransaction>> {
    let rows = bank_transactions::table
        .filter(bank_transactions::bank_account_id.eq(Id(bank_account_id)))
        .filter(bank_transactions::date.ge(date))
        .order((bank_transactions::date, bank_transactions::id))
        .select((
            bank_transactions::external_id,
            bank_transactions::date,
            bank_transactions::amount,
            bank_transactions::currency,
            bank_transactions::description,
        ))
        .load::<(String, NaiveDate, MinorUnits, String, String)>(conn)?;

    Ok(rows
        .into_iter()
        .map(
            |(external_id, date, amount, currency, description)| ImportedTransaction {
                external_id,
                date,
                amount: Money::new(amount.0, currency),
                description,
            },
        )
        .collect())
}

fn active_assignment_stamp(
    conn: &mut DbConnection,
    bank_account_id: Uuid,
) -> QueryResult<Option<(Id, Id, String)>> {
    bank_account_assignments::table
        .inner_join(ledgers::table)
        .filter(bank_account_assignments::bank_account_id.eq(Id(bank_account_id)))
        .filter(bank_account_assignments::effective_to.is_null())
        .select((
            bank_account_assignments::id,
            bank_account_assignments::ledger_id,
            ledgers::base_currency,
        ))
        .first::<(Id, Id, String)>(conn)
        .optional()
}

type PrefillRow = (
    Id,
    Option<Id>,
    NaiveDate,
    MinorUnits,
    Option<MinorUnits>,
    Option<String>,
    String,
    Option<String>,
    Option<Id>,
    Option<String>,
    String,
);

type PrefillColumns = (
    bank_transactions::id,
    bank_transactions::ledger_id,
    bank_transactions::date,
    bank_transactions::amount,
    bank_transactions::original_amount,
    bank_transactions::original_currency,
    bank_transactions::description,
    bank_transactions::reference,
    diesel::dsl::Nullable<bank_account_assignments::internal_account_id>,
    diesel::dsl::Nullable<accounts::name>,
    bank_transactions::currency,
);

fn prefill_columns() -> PrefillColumns {
    (
        bank_transactions::id,
        bank_transactions::ledger_id,
        bank_transactions::date,
        bank_transactions::amount,
        bank_transactions::original_amount,
        bank_transactions::original_currency,
        bank_transactions::description,
        bank_transactions::reference,
        bank_account_assignments::internal_account_id.nullable(),
        accounts::name.nullable(),
        bank_transactions::currency,
    )
}

fn prefill(row: PrefillRow) -> BankTransactionPrefill {
    let (
        id,
        ledger_id,
        date,
        amount,
        original_amount,
        original_currency,
        description,
        reference,
        internal_account_id,
        internal_account_name,
        currency,
    ) = row;

    BankTransactionPrefill {
        bank_transaction_id: id.0,
        ledger_id: ledger_id.map(|id| id.0),
        date,
        amount: Money::new(amount.0, currency),
        original: original_money(original_amount, original_currency),
        description,
        reference,
        internal_account_id: internal_account_id.map(|id| id.0),
        internal_account_name,
    }
}

#[async_trait]
impl BankTransactionRepository for BankTransactionStore {
    async fn list_pending(
        &self,
        user_id: Uuid,
        bank_account_id: Uuid,
    ) -> StorageResult<Vec<BankTransaction>> {
        self.db
            .run(move |conn| {
                let rows = bank_transactions::table
                    .filter(bank_transactions::bank_account_id.eq(Id(bank_account_id)))
                    .filter(bank_transactions::user_id.eq(Id(user_id)))
                    .filter(bank_transactions::status.eq("pending"))
                    .select(BankTransactionRow::as_select())
                    .order((
                        bank_transactions::date.desc(),
                        bank_transactions::imported_at.desc(),
                    ))
                    .load(conn)?;
                Ok(rows.into_iter().map(BankTransaction::from).collect())
            })
            .await
    }

    async fn list_overview(
        &self,
        user_id: Uuid,
        bank_account_id: Uuid,
    ) -> StorageResult<Vec<BankTransactionOverview>> {
        type Row = (
            Id,
            Option<Id>,
            NaiveDate,
            MinorUnits,
            String,
            Option<MinorUnits>,
            Option<String>,
            String,
            Option<String>,
            String,
            Option<Id>,
            Timestamp,
        );

        self.db
            .run(move |conn| {
                let rows = bank_transactions::table
                    .left_join(journal_entries::table.on(
                        journal_entries::bank_transaction_id.eq(bank_transactions::id.nullable()),
                    ))
                    .filter(bank_transactions::bank_account_id.eq(Id(bank_account_id)))
                    .filter(bank_transactions::user_id.eq(Id(user_id)))
                    .select((
                        bank_transactions::id,
                        bank_transactions::ledger_id,
                        bank_transactions::date,
                        bank_transactions::amount,
                        bank_transactions::currency,
                        bank_transactions::original_amount,
                        bank_transactions::original_currency,
                        bank_transactions::description,
                        bank_transactions::reference,
                        bank_transactions::status,
                        journal_entries::transaction_id.nullable(),
                        bank_transactions::imported_at,
                    ))
                    .order((
                        bank_transactions::date.desc(),
                        bank_transactions::imported_at.desc(),
                    ))
                    .load::<Row>(conn)?;

                Ok(rows
                    .into_iter()
                    .map(
                        |(
                            id,
                            ledger_id,
                            date,
                            amount,
                            currency,
                            original_amount,
                            original_currency,
                            description,
                            reference,
                            status,
                            linked_transaction_id,
                            imported_at,
                        )| BankTransactionOverview {
                            id: id.0,
                            ledger_id: ledger_id.map(|id| id.0),
                            date,
                            amount: Money::new(amount.0, currency),
                            original: original_money(original_amount, original_currency),
                            description,
                            reference,
                            status,
                            linked_transaction_id: linked_transaction_id.map(|id| id.0),
                            imported_at: imported_at.0,
                        },
                    )
                    .collect())
            })
            .await
    }

    async fn search(&self, q: BankSearch) -> StorageResult<Vec<BankTransactionSummary>> {
        self.db
            .run(move |conn| {
                let mut query = bank_transactions::table
                    .inner_join(bank_accounts::table)
                    .filter(bank_transactions::ledger_id.eq(Some(Id(q.ledger_id))))
                    .filter(bank_transactions::user_id.eq(Id(q.user_id)))
                    .filter(bank_accounts::user_id.eq(Id(q.user_id)))
                    .select((
                        bank_transactions::id,
                        bank_accounts::id,
                        bank_accounts::name,
                        bank_transactions::date,
                        bank_transactions::amount,
                        bank_transactions::currency,
                        bank_transactions::description,
                        bank_transactions::status,
                        sql::<Nullable<DbUuid>>("(SELECT internal_account_id FROM bank_account_assignments WHERE id = bank_transactions.assignment_id AND ledger_id = bank_transactions.ledger_id AND bank_account_id = bank_transactions.bank_account_id)"),
                        sql::<Nullable<DbUuid>>("(SELECT id FROM journal_entries WHERE bank_transaction_id = bank_transactions.id AND ledger_id = bank_transactions.ledger_id)"),
                    ))
                    .order((bank_transactions::date.desc(), bank_transactions::id.desc()))
                    .limit(q.limit)
                    .into_boxed();
                if let Some(id) = q.bank_account_id {
                    query = query.filter(bank_accounts::id.eq(Id(id)));
                }
                if let Some(from) = q.from {
                    query = query.filter(bank_transactions::date.ge(from));
                }
                if let Some(to) = q.to {
                    query = query.filter(bank_transactions::date.le(to));
                }
                if let Some(status) = q.status {
                    query = query.filter(bank_transactions::status.eq(status.to_string()));
                }
                if let Some((date, id)) = q.after {
                    query = query.filter(
                        bank_transactions::date.lt(date).or(bank_transactions::date
                            .eq(date)
                            .and(bank_transactions::id.lt(Id(id)))),
                    );
                }
                type Row = (
                    Id,
                    Id,
                    Option<String>,
                    NaiveDate,
                    MinorUnits,
                    String,
                    String,
                    String,
                    Option<Id>,
                    Option<Id>,
                );
                Ok(query
                    .load::<Row>(conn)?
                    .into_iter()
                    .map(
                        |(
                            id,
                            account,
                            name,
                            date,
                            amount,
                            currency,
                            description,
                            status,
                            mapped,
                            linked,
                        )| {
                            BankTransactionSummary {
                                id: id.0,
                                mapped_account_id: mapped.map(|id| id.0),
                                linked_entry_id: linked.map(|id| id.0),
                                bank_account_id: account.0,
                                bank_account_name: name,
                                date,
                                amount: Money::new(amount.0, currency),
                                description,
                                status,
                            }
                        },
                    )
                    .collect())
            })
            .await
    }

    async fn create(
        &self,
        user_id: Uuid,
        bank_account_id: Uuid,
        transaction: NewBankTransaction,
    ) -> StorageResult<()> {
        self.db
            .run(move |conn| {
                let owns_account: bool = diesel::select(diesel::dsl::exists(
                    bank_accounts::table
                        .filter(bank_accounts::id.eq(Id(bank_account_id)))
                        .filter(bank_accounts::user_id.eq(Id(user_id)))
                        .select(bank_accounts::id),
                ))
                .get_result(conn)?;
                if !owns_account {
                    return Err(StorageError::Other("Bank account not found".into()));
                }
                let stamp = active_assignment_stamp(conn, bank_account_id)?;
                let row = NewBankTransactionRow::pending(
                    user_id,
                    bank_account_id,
                    stamp.as_ref(),
                    transaction,
                    Timestamp::now(),
                );
                diesel::insert_into(bank_transactions::table)
                    .values(&row)
                    .execute(conn)?;
                Ok(())
            })
            .await
    }

    async fn import(
        &self,
        user_id: Uuid,
        bank_account_id: Uuid,
        expected_currency: &str,
        transactions: Vec<NewBankTransaction>,
        balance: Option<Money>,
        advance_sync_cursor: bool,
    ) -> StorageResult<SyncResult> {
        if balance
            .as_ref()
            .is_some_and(|b| b.currency != expected_currency)
        {
            return Err(StorageError::Conflict(
                "Synced balance currency does not match bank account currency".to_string(),
            ));
        }

        let expected_currency = expected_currency.to_string();
        self.db
            .transaction(move |conn| {
                let now = Timestamp::now();
                let target = bank_accounts::table
                    .filter(bank_accounts::id.eq(Id(bank_account_id)))
                    .filter(bank_accounts::user_id.eq(Id(user_id)))
                    .filter(bank_accounts::currency.eq(&expected_currency));

                let balance_minor = balance.map(|b| MinorUnits(b.amount));
                let updated = if advance_sync_cursor {
                    diesel::update(target)
                        .set((
                            bank_accounts::balance.eq(balance_minor),
                            bank_accounts::last_synced_at.eq(Some(now)),
                        ))
                        .execute(conn)?
                } else {
                    diesel::update(target)
                        .set(bank_accounts::balance.eq(balance_minor))
                        .execute(conn)?
                };

                if updated == 0 {
                    return Err(StorageError::Conflict(
                        "Bank account currency changed during sync".to_string(),
                    ));
                }

                let stamp = active_assignment_stamp(conn, bank_account_id)?;
                let fetched_count = transactions.len();
                let new_transactions = match transactions.iter().map(|t| t.date).min() {
                    Some(first_date) => NewBankTransaction::without_imported(
                        transactions,
                        imported_since(conn, bank_account_id, first_date)?,
                    ),
                    None => transactions,
                };
                let result = SyncResult {
                    new_count: new_transactions.len() as u32,
                    skipped_count: (fetched_count - new_transactions.len()) as u32,
                    ..SyncResult::default()
                };

                for transaction in new_transactions {
                    let mut row = NewBankTransactionRow::pending(
                        user_id,
                        bank_account_id,
                        stamp.as_ref(),
                        transaction,
                        now,
                    );

                    let inserted =
                        on_backend!(conn, |c| diesel::insert_into(bank_transactions::table)
                            .values(&row)
                            .on_conflict((
                                bank_transactions::bank_account_id,
                                bank_transactions::external_id,
                            ))
                            .do_nothing()
                            .execute(c))?;

                    if inserted == 0 {
                        row.external_id = generated_external_id();
                        diesel::insert_into(bank_transactions::table)
                            .values(&row)
                            .execute(conn)?;
                    }
                }

                Ok(result)
            })
            .await
    }

    async fn dismiss(&self, user_id: Uuid, id: Uuid) -> StorageResult<bool> {
        self.set_status(user_id, id, "pending", "dismissed").await
    }

    async fn restore(&self, user_id: Uuid, id: Uuid) -> StorageResult<bool> {
        self.set_status(user_id, id, "dismissed", "pending").await
    }

    async fn find_pending_prefill(
        &self,
        ledger_id: Uuid,
        id: Uuid,
    ) -> StorageResult<Option<BankTransactionPrefill>> {
        self.db
            .run(move |conn| {
                let row = bank_transactions::table
                    .left_join(bank_account_assignments::table.left_join(accounts::table))
                    .filter(bank_transactions::id.eq(Id(id)))
                    .filter(bank_transactions::ledger_id.eq(Some(Id(ledger_id))))
                    .filter(bank_transactions::status.eq("pending"))
                    .select(prefill_columns())
                    .first::<PrefillRow>(conn)
                    .optional()?;
                Ok(row.map(prefill))
            })
            .await
    }

    async fn list_pending_prefills(
        &self,
        ledger_id: Uuid,
        date: NaiveDate,
    ) -> StorageResult<Vec<BankTransactionPrefill>> {
        self.db
            .run(move |conn| {
                let rows = bank_transactions::table
                    .left_join(bank_account_assignments::table.left_join(accounts::table))
                    .filter(bank_transactions::ledger_id.eq(Some(Id(ledger_id))))
                    .filter(bank_transactions::status.eq("pending"))
                    .filter(bank_transactions::date.eq(date))
                    .select(prefill_columns())
                    .order((
                        coalesce(accounts::code, ""),
                        coalesce(accounts::name.nullable(), ""),
                        bank_transactions::amount.desc(),
                        bank_transactions::imported_at.desc(),
                    ))
                    .load::<PrefillRow>(conn)?;
                Ok(rows.into_iter().map(prefill).collect())
            })
            .await
    }

    async fn list_transfer_matches(
        &self,
        ledger_id: Uuid,
        id: Uuid,
    ) -> StorageResult<Vec<BankTransactionPrefill>> {
        self.db
            .run(move |conn| {
                let source = bank_transactions::table
                    .filter(bank_transactions::id.eq(Id(id)))
                    .filter(bank_transactions::ledger_id.eq(Some(Id(ledger_id))))
                    .filter(bank_transactions::status.eq("pending"))
                    .select((
                        bank_transactions::bank_account_id,
                        bank_transactions::date,
                        bank_transactions::amount,
                        bank_transactions::currency,
                    ))
                    .first::<(Id, NaiveDate, MinorUnits, String)>(conn)
                    .optional()?;

                let Some((source_account_id, date, amount, currency)) = source else {
                    return Ok(Vec::new());
                };
                let Some(opposite) = amount.0.checked_neg().filter(|&v| v != 0) else {
                    return Ok(Vec::new());
                };

                let rows = bank_transactions::table
                    .left_join(bank_account_assignments::table.left_join(accounts::table))
                    .filter(bank_transactions::ledger_id.eq(Some(Id(ledger_id))))
                    .filter(bank_transactions::status.eq("pending"))
                    .filter(bank_transactions::id.ne(Id(id)))
                    .filter(bank_transactions::bank_account_id.ne(source_account_id))
                    .filter(bank_transactions::date.eq(date))
                    .filter(bank_transactions::currency.eq(currency))
                    .filter(bank_transactions::amount.eq(MinorUnits(opposite)))
                    .select(prefill_columns())
                    .order((
                        coalesce(accounts::code, ""),
                        coalesce(accounts::name.nullable(), ""),
                        bank_transactions::imported_at.desc(),
                    ))
                    .load::<PrefillRow>(conn)?;
                Ok(rows.into_iter().map(prefill).collect())
            })
            .await
    }

    async fn link_info(
        &self,
        ledger_id: Uuid,
        ids: Vec<Uuid>,
    ) -> StorageResult<Vec<BankTransactionLinkInfo>> {
        self.db
            .run(move |conn| link_info(conn, ledger_id, ids, None))
            .await
    }
}

pub(super) fn link_info(
    conn: &mut DbConnection,
    ledger_id: Uuid,
    ids: Vec<Uuid>,
    owner: Option<Uuid>,
) -> StorageResult<Vec<BankTransactionLinkInfo>> {
    type Row = (
        Id,
        NaiveDate,
        MinorUnits,
        String,
        String,
        Option<Id>,
        Option<Id>,
        Option<Id>,
    );

    let mut query = bank_transactions::table
        .left_join(bank_account_assignments::table)
        .left_join(
            journal_entries::table
                .on(journal_entries::bank_transaction_id.eq(bank_transactions::id.nullable())),
        )
        .filter(bank_transactions::id.eq_any(ids.into_iter().map(Id)))
        .filter(bank_transactions::ledger_id.eq(Some(Id(ledger_id))))
        .select((
            bank_transactions::id,
            bank_transactions::date,
            bank_transactions::amount,
            bank_transactions::currency,
            bank_transactions::status,
            bank_account_assignments::internal_account_id.nullable(),
            journal_entries::transaction_id.nullable(),
            journal_entries::account_id.nullable(),
        ))
        .into_boxed();
    if let Some(user) = owner {
        query = query
            .filter(bank_transactions::user_id.eq(Id(user)))
            .filter(
                bank_transactions::bank_account_id.eq_any(
                    bank_accounts::table
                        .filter(bank_accounts::user_id.eq(Id(user)))
                        .select(bank_accounts::id),
                ),
            )
            .filter(
                bank_account_assignments::ledger_id
                    .nullable()
                    .eq(Some(Id(ledger_id)))
                    .and(
                        bank_account_assignments::bank_account_id
                            .nullable()
                            .eq(bank_transactions::bank_account_id.nullable()),
                    )
                    .or(bank_transactions::assignment_id
                        .is_null()
                        .and(journal_entries::transaction_id.is_not_null())),
            );
    }
    let rows = query.load::<Row>(conn)?;

    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                date,
                amount,
                currency,
                status,
                internal_account_id,
                linked_transaction_id,
                linked_account_id,
            )| {
                BankTransactionLinkInfo {
                    id: id.0,
                    date,
                    amount: Money::new(amount.0, currency),
                    status,
                    internal_account_id: linked_account_id.or(internal_account_id).map(|id| id.0),
                    linked_transaction_id: linked_transaction_id.map(|id| id.0),
                }
            },
        )
        .collect())
}

impl BankTransactionStore {
    async fn set_status(
        &self,
        user_id: Uuid,
        id: Uuid,
        from: &'static str,
        to: &'static str,
    ) -> StorageResult<bool> {
        self.db
            .run(move |conn| {
                let updated = diesel::update(
                    bank_transactions::table
                        .filter(bank_transactions::id.eq(Id(id)))
                        .filter(bank_transactions::user_id.eq(Id(user_id)))
                        .filter(bank_transactions::status.eq(from)),
                )
                .set(bank_transactions::status.eq(to))
                .execute(conn)?;
                Ok(updated > 0)
            })
            .await
    }
}
