use std::collections::HashSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use diesel::dsl::exists;
use diesel::prelude::*;
use uuid::Uuid;

use super::connection::DbConnection;
use super::currencies::{user_currency, user_currency_for_posting};
use super::schema::{accounts, bank_transactions, journal_entries, transactions};
use super::types::{Id, MinorUnits, Timestamp};
use crate::models::currency::Money;
use crate::models::transaction::{EntryType, JournalEntry, JournalEntryInput, Transaction};
use crate::storage::transactions::{TransactionDraft, TransactionRepository};
use crate::storage::{StorageError, StorageResult};

super::store!(TransactionStore);

#[derive(Queryable, Selectable)]
#[diesel(table_name = transactions)]
struct TransactionRow {
    id: Id,
    user_id: Id,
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

type JoinedRow = (TransactionRow, EntryRow, String, Option<String>);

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

fn group_by_transaction(rows: Vec<JoinedRow>, currency: &str) -> Vec<Transaction> {
    let mut grouped: Vec<Transaction> = Vec::new();

    for (header, entry_row, account_name, account_code) in rows {
        let entry = entry(entry_row, account_name, account_code, currency);
        match grouped.last_mut() {
            Some(current) if current.id == header.id.0 => current.entries.push(entry),
            _ => grouped.push(Transaction {
                id: header.id.0,
                user_id: header.user_id.0,
                date: header.date,
                description: header.description,
                reference: header.reference,
                currency: currency.to_string(),
                entries: vec![entry],
            }),
        }
    }

    grouped
}

fn insert_entries(
    conn: &mut DbConnection,
    user_id: Uuid,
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
        .filter(accounts::user_id.eq(Id(user_id)))
        .filter(accounts::id.eq_any(&account_ids))
        .count()
        .get_result(conn)?;
    if owned_count as usize != account_ids.len() {
        return Err(StorageError::Conflict(
            "One or more accounts do not belong to the current user".to_string(),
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
                    .filter(bank_transactions::user_id.eq(Id(user_id)))
                    .filter(bank_transactions::status.eq("pending")),
            )
            .set(bank_transactions::status.eq("linked"))
            .execute(conn)?;

            if linked == 0 {
                return Err(StorageError::Conflict(
                    "A bank transaction is not available to link".to_string(),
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
    user_id: Uuid,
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
                .filter(bank_transactions::user_id.eq(Id(user_id)))
                .filter(bank_transactions::id.eq_any(linked_ids)),
        )
        .set(bank_transactions::status.eq("pending"))
        .execute(conn)?;
    }

    Ok(())
}

#[async_trait]
impl TransactionRepository for TransactionStore {
    async fn list(&self, user_id: Uuid) -> StorageResult<Vec<Transaction>> {
        self.db
            .run(move |conn| {
                let currency = user_currency(conn, user_id)?;
                let rows = transactions::table
                    .inner_join(journal_entries::table.inner_join(accounts::table))
                    .filter(transactions::user_id.eq(Id(user_id)))
                    .select((
                        TransactionRow::as_select(),
                        EntryRow::as_select(),
                        accounts::name,
                        accounts::code,
                    ))
                    .order((transactions::date.desc(), transactions::id.asc()))
                    .load::<JoinedRow>(conn)?;

                let mut transactions = group_by_transaction(rows, &currency);
                for transaction in &mut transactions {
                    transaction
                        .entries
                        .sort_by_key(|entry| entry.entry_type == EntryType::Credit);
                }
                Ok(transactions)
            })
            .await
    }

    async fn find(&self, user_id: Uuid, id: Uuid) -> StorageResult<Option<Transaction>> {
        self.db
            .run(move |conn| {
                let currency = user_currency(conn, user_id)?;
                let rows = transactions::table
                    .inner_join(journal_entries::table.inner_join(accounts::table))
                    .filter(transactions::id.eq(Id(id)))
                    .filter(transactions::user_id.eq(Id(user_id)))
                    .select((
                        TransactionRow::as_select(),
                        EntryRow::as_select(),
                        accounts::name,
                        accounts::code,
                    ))
                    .order((journal_entries::created_at.asc(), journal_entries::id.asc()))
                    .load::<JoinedRow>(conn)?;

                Ok(group_by_transaction(rows, &currency).pop())
            })
            .await
    }

    async fn create(&self, user_id: Uuid, draft: TransactionDraft) -> StorageResult<Uuid> {
        self.db
            .transaction(move |conn| {
                let ledger_currency = user_currency_for_posting(conn, user_id)?;
                let now = Timestamp::now();
                let id = Uuid::new_v4();

                diesel::insert_into(transactions::table)
                    .values((
                        transactions::id.eq(Id(id)),
                        transactions::user_id.eq(Id(user_id)),
                        transactions::date.eq(draft.date),
                        transactions::description.eq(draft.description),
                        transactions::reference.eq(draft.reference),
                        transactions::created_at.eq(now),
                        transactions::updated_at.eq(now),
                    ))
                    .execute(conn)?;

                insert_entries(conn, user_id, id, &ledger_currency, &draft.entries, now)?;
                Ok(id)
            })
            .await
    }

    async fn update(
        &self,
        user_id: Uuid,
        id: Uuid,
        draft: TransactionDraft,
    ) -> StorageResult<bool> {
        self.db
            .transaction(move |conn| {
                let ledger_currency = user_currency_for_posting(conn, user_id)?;
                let now = Timestamp::now();

                let updated = diesel::update(
                    transactions::table
                        .filter(transactions::id.eq(Id(id)))
                        .filter(transactions::user_id.eq(Id(user_id))),
                )
                .set((
                    transactions::date.eq(draft.date),
                    transactions::description.eq(draft.description),
                    transactions::reference.eq(draft.reference),
                    transactions::updated_at.eq(now),
                ))
                .execute(conn)?;

                if updated == 0 {
                    return Ok(false);
                }

                // The new entries link their bank transactions again.
                unlink_bank_transactions(conn, user_id, id)?;
                diesel::delete(
                    journal_entries::table.filter(journal_entries::transaction_id.eq(Id(id))),
                )
                .execute(conn)?;

                insert_entries(conn, user_id, id, &ledger_currency, &draft.entries, now)?;
                Ok(true)
            })
            .await
    }

    async fn delete(&self, user_id: Uuid, id: Uuid) -> StorageResult<bool> {
        self.db
            .transaction(move |conn| {
                let owned = transactions::table
                    .filter(transactions::id.eq(Id(id)))
                    .filter(transactions::user_id.eq(Id(user_id)));

                if !diesel::select(exists(owned.select(transactions::id))).get_result(conn)? {
                    return Ok(false);
                }

                unlink_bank_transactions(conn, user_id, id)?;
                diesel::delete(owned).execute(conn)?;
                Ok(true)
            })
            .await
    }
}
