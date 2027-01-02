use std::collections::HashSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use diesel::dsl::{exists, sql};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Text};
use uuid::Uuid;

use super::connection::DbConnection;
use super::ledgers::ledger_currency_for_posting;
use super::schema::{accounts, bank_transactions, journal_entries, ledgers, transactions};
use super::types::{Id, MinorUnits, Timestamp};
use crate::models::currency::Money;
use crate::models::transaction::{EntryType, JournalEntry, JournalEntryInput, Transaction};
use crate::storage::transactions::{
    Order, Position, PostedSearch, Sort, TransactionDraft, TransactionRepository,
};
use crate::storage::{StorageError, StorageResult};

super::store!(TransactionStore);

#[derive(Queryable, Selectable)]
#[diesel(table_name = transactions)]
struct TransactionRow {
    id: Id,
    ledger_id: Id,
    created_by_user_id: Option<Id>,
    date: NaiveDate,
    description: String,
    reference: Option<String>,
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = journal_entries)]
struct EntryRow {
    id: Id,
    transaction_id: Id,
    account_id: Id,
    entry_type: EntryType,
    amount: MinorUnits,
    original_amount: Option<MinorUnits>,
    original_currency: Option<String>,
    memo: Option<String>,
    bank_transaction_id: Option<Id>,
}

type JoinedRow = (TransactionRow, EntryRow, String, Option<String>, String);

fn signed_minor(entry_type: EntryType, amount: i64) -> StorageResult<i64> {
    if amount <= 0 {
        return Err(StorageError::Other(
            "Journal entry amount must be greater than zero".to_string(),
        ));
    }
    match entry_type {
        EntryType::Debit => Ok(amount),
        EntryType::Credit => amount
            .checked_neg()
            .ok_or_else(|| StorageError::Other("Journal entry amount out of range".to_string())),
    }
}

fn entry(
    row: EntryRow,
    account_name: String,
    account_code: Option<String>,
    currency: &str,
) -> JournalEntry {
    JournalEntry {
        id: row.id.0,
        transaction_id: row.transaction_id.0,
        account_id: row.account_id.0,
        account_name: Some(account_name),
        account_code,
        entry_type: row.entry_type,
        amount: Money::new(row.amount.0.saturating_abs(), currency),
        original: row
            .original_amount
            .zip(row.original_currency)
            .map(|(amount, currency)| Money::new(amount.0.saturating_abs(), currency)),
        memo: row.memo,
        bank_transaction_id: row.bank_transaction_id.map(|id| id.0),
    }
}

fn group_by_transaction(rows: Vec<JoinedRow>) -> Vec<Transaction> {
    let mut grouped: Vec<Transaction> = Vec::new();

    for (header, entry_row, account_name, account_code, currency) in rows {
        let entry = entry(entry_row, account_name, account_code, &currency);
        match grouped.last_mut() {
            Some(current) if current.id == header.id.0 => current.entries.push(entry),
            _ => grouped.push(Transaction {
                id: header.id.0,
                ledger_id: header.ledger_id.0,
                created_by_user_id: header.created_by_user_id.map(|id| id.0),
                date: header.date,
                description: header.description,
                reference: header.reference,
                currency,
                entries: vec![entry],
            }),
        }
    }

    grouped
}

fn insert_entries(
    conn: &mut DbConnection,
    ledger_id: Uuid,
    transaction_id: Uuid,
    ledger_currency: &str,
    entries: &[JournalEntryInput],
    now: Timestamp,
) -> StorageResult<()> {
    let account_ids: Vec<Id> = entries
        .iter()
        .map(|entry| Id(entry.account_id))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let owned_count: i64 = accounts::table
        .filter(accounts::ledger_id.eq(Id(ledger_id)))
        .filter(accounts::id.eq_any(&account_ids))
        .count()
        .get_result(conn)?;
    if owned_count as usize != account_ids.len() {
        return Err(StorageError::Conflict(
            "One or more accounts do not belong to the active ledger".to_string(),
        ));
    }

    for entry in entries {
        if entry.amount.currency != ledger_currency {
            return Err(StorageError::Conflict(format!(
                "Entry currency ({}) does not match ledger currency ({ledger_currency})",
                entry.amount.currency
            )));
        }

        if let Some(bank_transaction_id) = entry.bank_transaction_id {
            let linked = diesel::update(
                bank_transactions::table
                    .filter(bank_transactions::id.eq(Id(bank_transaction_id)))
                    .filter(bank_transactions::ledger_id.eq(Some(Id(ledger_id))))
                    .filter(bank_transactions::status.eq("pending")),
            )
            .set(bank_transactions::status.eq("linked"))
            .execute(conn)?;

            if linked == 0 {
                return Err(StorageError::Conflict(
                    "A bank transaction is not available to link in this ledger".to_string(),
                ));
            }
        }

        let entry_id = Id::new();
        let amount = MinorUnits(signed_minor(entry.entry_type, entry.amount.amount)?);
        let (original_amount, original_currency) = match &entry.original {
            Some(orig) => (
                Some(MinorUnits(signed_minor(entry.entry_type, orig.amount)?)),
                Some(orig.currency.as_str()),
            ),
            None => (None, None),
        };

        diesel::insert_into(journal_entries::table)
            .values((
                journal_entries::id.eq(entry_id),
                journal_entries::transaction_id.eq(Id(transaction_id)),
                journal_entries::ledger_id.eq(Id(ledger_id)),
                journal_entries::account_id.eq(Id(entry.account_id)),
                journal_entries::entry_type.eq(entry.entry_type),
                journal_entries::amount.eq(amount),
                journal_entries::original_amount.eq(original_amount),
                journal_entries::original_currency.eq(original_currency),
                journal_entries::memo.eq(&entry.memo),
                journal_entries::bank_transaction_id.eq(entry.bank_transaction_id.map(Id)),
                journal_entries::created_at.eq(now),
            ))
            .execute(conn)?;
    }

    Ok(())
}

fn unlink_bank_transactions(
    conn: &mut DbConnection,
    ledger_id: Uuid,
    transaction_id: Uuid,
) -> QueryResult<()> {
    let linked_ids: Vec<Id> = journal_entries::table
        .filter(journal_entries::transaction_id.eq(Id(transaction_id)))
        .select(journal_entries::bank_transaction_id)
        .load::<Option<Id>>(conn)?
        .into_iter()
        .flatten()
        .collect();

    if !linked_ids.is_empty() {
        diesel::update(
            bank_transactions::table
                .filter(bank_transactions::ledger_id.eq(Some(Id(ledger_id))))
                .filter(bank_transactions::id.eq_any(linked_ids))
                .filter(bank_transactions::status.eq("linked")),
        )
        .set(bank_transactions::status.eq("pending"))
        .execute(conn)?;
    }

    Ok(())
}

fn search_transactions(
    conn: &mut DbConnection,
    q: PostedSearch,
) -> StorageResult<(Vec<Transaction>, bool)> {
    conn.transaction(|conn| {
        if let DbConnection::Postgres(pg) = conn {
            diesel::sql_query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
                .execute(pg)?;
        }
        select_page(conn, q)
    })
}

fn select_page(
    conn: &mut DbConnection,
    q: PostedSearch,
) -> StorageResult<(Vec<Transaction>, bool)> {
    let ledger = Id(q.ledger_id);
    let total = || {
        sql::<BigInt>("(SELECT CAST(SUM(amount) AS BIGINT) FROM journal_entries WHERE transaction_id = transactions.id AND ledger_id = transactions.ledger_id AND amount > 0)")
    };
    let mut query = transactions::table
        .filter(transactions::ledger_id.eq(ledger))
        .select(transactions::id)
        .into_boxed();
    if let Some(ids) = q.transaction_ids {
        query = query.filter(transactions::id.eq_any(ids.into_iter().map(Id)));
    }
    let matches = journal_entries::table
        .inner_join(accounts::table)
        .filter(journal_entries::ledger_id.eq(ledger))
        .filter(accounts::ledger_id.eq(ledger))
        .select(journal_entries::transaction_id);
    query = match (q.account_ids, q.account_types) {
        (Some(ids), Some(types)) => query.filter(
            transactions::id.eq_any(
                matches
                    .filter(journal_entries::account_id.eq_any(ids.into_iter().map(Id)))
                    .filter(accounts::account_type.eq_any(types)),
            ),
        ),
        (Some(ids), None) => {
            query.filter(transactions::id.eq_any(
                matches.filter(journal_entries::account_id.eq_any(ids.into_iter().map(Id))),
            ))
        }
        (None, Some(types)) => query
            .filter(transactions::id.eq_any(matches.filter(accounts::account_type.eq_any(types)))),
        _ => query,
    };
    if let Some(from) = q.from {
        query = query.filter(transactions::date.ge(from));
    }
    if let Some(to) = q.to {
        query = query.filter(transactions::date.le(to));
    }
    if let Some(min) = q.min {
        query = query.filter(total().ge(min));
    }
    if let Some(max) = q.max {
        query = query.filter(total().le(max));
    }
    if let Some(text) = q.text {
        let pattern = format!(
            "%{}%",
            text.replace('!', "!!")
                .replace('%', "!%")
                .replace('_', "!_")
        );
        query = query.filter(
            sql::<Bool>("(lower(transactions.description) LIKE lower(")
                .bind::<Text, _>(pattern.clone())
                .sql(") ESCAPE '!' OR lower(transactions.reference) LIKE lower(")
                .bind::<Text, _>(pattern.clone())
                .sql(
                    ") ESCAPE '!' OR EXISTS (
                    SELECT 1 FROM journal_entries
                    JOIN accounts ON accounts.id = journal_entries.account_id
                        AND accounts.ledger_id = journal_entries.ledger_id
                    WHERE journal_entries.transaction_id = transactions.id
                        AND journal_entries.ledger_id = transactions.ledger_id
                        AND (lower(journal_entries.memo) LIKE lower(",
                )
                .bind::<Text, _>(pattern.clone())
                .sql(") ESCAPE '!' OR lower(accounts.name) LIKE lower(")
                .bind::<Text, _>(pattern)
                .sql(") ESCAPE '!')))"),
        );
    }
    match (q.order, q.after) {
        (Order::Asc, Some(Position::Date(date, id))) => {
            query = query.filter(
                transactions::date
                    .gt(date)
                    .or(transactions::date.eq(date).and(transactions::id.gt(Id(id)))),
            )
        }
        (Order::Desc, Some(Position::Date(date, id))) => {
            query = query.filter(
                transactions::date
                    .lt(date)
                    .or(transactions::date.eq(date).and(transactions::id.lt(Id(id)))),
            )
        }
        (Order::Asc, Some(Position::Amount(n, id))) => {
            query = query.filter(
                total()
                    .gt(n)
                    .or(total().eq(n).and(transactions::id.gt(Id(id)))),
            )
        }
        (Order::Desc, Some(Position::Amount(n, id))) => {
            query = query.filter(
                total()
                    .lt(n)
                    .or(total().eq(n).and(transactions::id.lt(Id(id)))),
            )
        }
        (_, None) => {}
    }
    query = match (q.sort, q.order) {
        (Sort::Date, Order::Asc) => query.order((transactions::date.asc(), transactions::id.asc())),
        (Sort::Date, Order::Desc) => {
            query.order((transactions::date.desc(), transactions::id.desc()))
        }
        (Sort::Amount, Order::Asc) => query.order((total().asc(), transactions::id.asc())),
        (Sort::Amount, Order::Desc) => query.order((total().desc(), transactions::id.desc())),
    };
    let mut ids = query.limit(q.limit + 1).load::<Id>(conn)?;
    let more = ids.len() > q.limit as usize;
    ids.truncate(q.limit as usize);
    Ok((load_page(conn, ledger, &ids)?, more))
}

pub(super) fn load_page(
    conn: &mut DbConnection,
    ledger: Id,
    ids: &[Id],
) -> StorageResult<Vec<Transaction>> {
    load_transactions(conn, ledger, TransactionSelection::Page(ids))
}

pub(super) fn create(
    conn: &mut DbConnection,
    ledger_id: Uuid,
    created_by_user_id: Uuid,
    draft: TransactionDraft,
) -> StorageResult<Uuid> {
    let ledger_currency = ledger_currency_for_posting(conn, ledger_id)?;
    let now = Timestamp::now();
    let id = Uuid::new_v4();

    diesel::insert_into(transactions::table)
        .values((
            transactions::id.eq(Id(id)),
            transactions::ledger_id.eq(Id(ledger_id)),
            transactions::created_by_user_id.eq(Some(Id(created_by_user_id))),
            transactions::date.eq(draft.date),
            transactions::description.eq(draft.description),
            transactions::reference.eq(draft.reference),
            transactions::created_at.eq(now),
            transactions::updated_at.eq(now),
        ))
        .execute(conn)?;

    insert_entries(conn, ledger_id, id, &ledger_currency, &draft.entries, now)?;
    Ok(id)
}

pub(super) fn update_header(
    conn: &mut DbConnection,
    ledger_id: Uuid,
    id: Uuid,
    draft: &TransactionDraft,
    now: Timestamp,
) -> StorageResult<bool> {
    let updated = diesel::update(
        transactions::table
            .filter(transactions::id.eq(Id(id)))
            .filter(transactions::ledger_id.eq(Id(ledger_id))),
    )
    .set((
        transactions::date.eq(draft.date),
        transactions::description.eq(&draft.description),
        transactions::reference.eq(&draft.reference),
        transactions::updated_at.eq(now),
    ))
    .execute(conn)?;

    Ok(updated != 0)
}

pub(super) fn update(
    conn: &mut DbConnection,
    ledger_id: Uuid,
    id: Uuid,
    draft: TransactionDraft,
) -> StorageResult<bool> {
    let ledger_currency = ledger_currency_for_posting(conn, ledger_id)?;
    let now = Timestamp::now();

    if !update_header(conn, ledger_id, id, &draft, now)? {
        return Ok(false);
    }

    unlink_bank_transactions(conn, ledger_id, id)?;
    diesel::delete(journal_entries::table.filter(journal_entries::transaction_id.eq(Id(id))))
        .execute(conn)?;

    insert_entries(conn, ledger_id, id, &ledger_currency, &draft.entries, now)?;
    Ok(true)
}

#[async_trait]
impl TransactionRepository for TransactionStore {
    async fn list(&self, ledger_id: Uuid) -> StorageResult<Vec<Transaction>> {
        self.db
            .run(move |conn| load_transactions(conn, Id(ledger_id), TransactionSelection::All))
            .await
    }

    async fn recent(&self, ledger_id: Uuid, through: NaiveDate) -> StorageResult<Vec<Transaction>> {
        self.db
            .run(move |conn| {
                load_transactions(conn, Id(ledger_id), TransactionSelection::Recent(through))
            })
            .await
    }

    async fn search(&self, query: PostedSearch) -> StorageResult<(Vec<Transaction>, bool)> {
        self.db
            .run(move |conn| search_transactions(conn, query))
            .await
    }

    async fn find(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<Option<Transaction>> {
        self.db
            .run(move |conn| {
                Ok(
                    load_transactions(conn, Id(ledger_id), TransactionSelection::One(Id(id)))?
                        .pop(),
                )
            })
            .await
    }

    async fn create(
        &self,
        ledger_id: Uuid,
        created_by_user_id: Uuid,
        draft: TransactionDraft,
    ) -> StorageResult<Uuid> {
        self.db
            .transaction(move |conn| create(conn, ledger_id, created_by_user_id, draft))
            .await
    }

    async fn update(
        &self,
        ledger_id: Uuid,
        id: Uuid,
        draft: TransactionDraft,
    ) -> StorageResult<bool> {
        self.db
            .transaction(move |conn| update(conn, ledger_id, id, draft))
            .await
    }

    async fn delete(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<bool> {
        self.db
            .transaction(move |conn| {
                ledger_currency_for_posting(conn, ledger_id)?;
                let owned = transactions::table
                    .filter(transactions::id.eq(Id(id)))
                    .filter(transactions::ledger_id.eq(Id(ledger_id)));

                if !diesel::select(exists(owned.select(transactions::id))).get_result(conn)? {
                    return Ok(false);
                }

                unlink_bank_transactions(conn, ledger_id, id)?;
                diesel::delete(owned).execute(conn)?;
                Ok(true)
            })
            .await
    }
}

enum TransactionSelection<'a> {
    All,
    Recent(NaiveDate),
    One(Id),
    Page(&'a [Id]),
}

fn load_transactions(
    conn: &mut DbConnection,
    ledger: Id,
    selection: TransactionSelection<'_>,
) -> StorageResult<Vec<Transaction>> {
    const MAX_PAGE_ENTRIES: i64 = 2000;
    let query = transactions::table
        .inner_join(ledgers::table)
        .inner_join(journal_entries::table.inner_join(accounts::table))
        .filter(transactions::ledger_id.eq(ledger))
        .filter(journal_entries::ledger_id.eq(ledger))
        .filter(accounts::ledger_id.eq(ledger))
        .select((
            TransactionRow::as_select(),
            EntryRow::as_select(),
            accounts::name,
            accounts::code,
            ledgers::base_currency,
        ))
        .order((
            transactions::id,
            journal_entries::created_at,
            journal_entries::id,
        ))
        .into_boxed();
    let query = match selection {
        TransactionSelection::All => query.order((transactions::date.desc(), transactions::id)),
        TransactionSelection::Recent(through) => {
            let recent = diesel::alias!(transactions as recent);
            let latest = recent
                .filter(recent.field(transactions::ledger_id).eq(ledger))
                .filter(recent.field(transactions::date).le(through))
                .order((
                    recent.field(transactions::date).desc(),
                    recent.field(transactions::id).desc(),
                ))
                .select(recent.field(transactions::id))
                .limit(5);
            query
                .filter(transactions::id.eq_any(latest))
                .order((
                    transactions::date.desc(),
                    transactions::id.desc(),
                    journal_entries::created_at,
                    journal_entries::id,
                ))
        }
        TransactionSelection::One(id) => query.filter(transactions::id.eq(id)),
        TransactionSelection::Page(ids) => query
            .filter(transactions::id.eq_any(ids))
            .limit(MAX_PAGE_ENTRIES + 1),
    };
    let rows = query.load::<JoinedRow>(conn)?;
    if matches!(selection, TransactionSelection::Page(_)) && rows.len() > MAX_PAGE_ENTRIES as usize
    {
        return Err(StorageError::Conflict(
            "MCP can read at most 2,000 journal entries per page. Reduce the page size or use the app for larger individual transactions.".into(),
        ));
    }
    let mut transactions = group_by_transaction(rows);
    match selection {
        TransactionSelection::All | TransactionSelection::Recent(_) => {
            for transaction in &mut transactions {
                transaction
                    .entries
                    .sort_by_key(|entry| entry.entry_type == EntryType::Credit);
            }
        }
        TransactionSelection::Page(ids) => {
            transactions.sort_by_key(|t| ids.iter().position(|id| id.0 == t.id))
        }
        TransactionSelection::One(_) => {}
    }
    Ok(transactions)
}

#[tokio::test]
async fn posted_page_uses_one_snapshot_during_edits() {
    use super::test_support::{postgres_schema, Cleanup};
    use crate::models::account::AccountType;
    use crate::storage::{
        tests::{account, day, draft, entry, user_ledger},
        Storage,
    };
    use diesel::connection::InstrumentationEvent;

    let path = std::env::temp_dir().join(format!("oxiledger-{}.db", Uuid::new_v4()));
    let sqlite = (path.display().to_string(), Cleanup::SqliteFile(path));
    for (url, _cleanup) in std::iter::once(sqlite).chain(postgres_schema()) {
        let db = Storage::connect(&url).await.unwrap();
        let (owner, ledger_id) = user_ledger(&db, "editor").await;
        let cash = account(&db, ledger_id, "Cash", AccountType::Asset).await;
        let food = account(&db, ledger_id, "Food", AccountType::Expense).await;
        for d in [2, 3] {
            let entries = vec![
                entry(cash, EntryType::Credit, "1"),
                entry(food, EntryType::Debit, "1"),
            ];
            db.transactions
                .create(ledger_id, owner, draft(day(d), "Lunch", entries))
                .await
                .unwrap();
        }
        let connect = || {
            if url.starts_with("postgres") {
                DbConnection::Postgres(diesel::PgConnection::establish(&url).unwrap())
            } else {
                DbConnection::Sqlite(diesel::SqliteConnection::establish(&url).unwrap())
            }
        };
        let mut reader = connect();
        let mut editor = connect();
        reader.set_instrumentation(move |event: InstrumentationEvent<'_>| {
            if let InstrumentationEvent::StartQuery { query, .. } = event {
                if query.to_string().contains("JOIN") {
                    diesel::update(transactions::table.filter(transactions::date.eq(day(3))))
                        .set(transactions::date.eq(day(1)))
                        .execute(&mut editor)
                        .unwrap();
                }
            }
        });
        let query = PostedSearch {
            ledger_id,
            transaction_ids: None,
            account_ids: None,
            account_types: None,
            from: None,
            to: None,
            text: None,
            min: None,
            max: None,
            sort: Sort::Date,
            order: Order::Desc,
            after: None,
            limit: 1,
        };
        let (page, more) = search_transactions(&mut reader, query).unwrap();
        assert!(more);
        assert_eq!(
            db.transactions.list(ledger_id).await.unwrap()[0].date,
            day(2)
        );
        assert_eq!(page[0].date, day(3));
    }
}
