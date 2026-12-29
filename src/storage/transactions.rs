use async_trait::async_trait;
use chrono::{Datelike, NaiveDate};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{bank_transactions::BankTransactionLinkInfo, StorageError, StorageResult};
use crate::models::account::AccountType;
use crate::models::transaction::{JournalEntryInput, Transaction};
use crate::models::{
    currency::normalize_currency_code,
    transaction::{CreateTransactionRequest, EntryType},
};

#[derive(Debug, Clone, PartialEq)]
pub struct TransactionDraft {
    pub date: NaiveDate,
    pub description: String,
    pub reference: Option<String>,
    pub entries: Vec<JournalEntryInput>,
}

impl TransactionDraft {
    pub fn prepare(mut req: CreateTransactionRequest, currency: &str) -> StorageResult<Self> {
        if !(1..=9999).contains(&req.date.year()) {
            return Err(StorageError::Conflict(
                "Use a date between 0001-01-01 and 9999-12-31".into(),
            ));
        }
        if req.description.trim().is_empty()
            || req
                .reference
                .as_ref()
                .is_some_and(|s| s.trim().chars().count() > 100)
        {
            return Err(StorageError::Conflict(
                "Provide a description and limit the reference to 100 characters".into(),
            ));
        }
        if req.description.contains('\0')
            || req
                .reference
                .iter()
                .chain(req.entries.iter().filter_map(|e| e.memo.as_ref()))
                .any(|s| s.contains('\0'))
        {
            return Err(StorageError::Conflict(
                "Remove null characters from the transaction".into(),
            ));
        }
        if req.entries.len() < 2 || !req.is_balanced() {
            return Err(StorageError::Conflict("Use at least two positive entries with equal debit and credit totals in one currency".into()));
        }
        let clean = |s: Option<String>| s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        for entry in &mut req.entries {
            if entry.amount.currency != currency {
                return Err(StorageError::Conflict(
                    "Entry currency must match the ledger".into(),
                ));
            }
            if let Some(original) = &mut entry.original {
                original.currency =
                    normalize_currency_code(&original.currency).ok_or_else(|| {
                        StorageError::Conflict("Use a three-letter original currency".into())
                    })?;
                if original.amount <= 0 || original.currency == currency {
                    return Err(StorageError::Conflict(
                        "Use a positive original amount in a different currency".into(),
                    ));
                }
            }
            entry.memo = clean(entry.memo.take());
        }
        Ok(Self {
            date: req.date,
            description: req.description.trim().to_owned(),
            reference: clean(req.reference),
            entries: req.entries,
        })
    }

    pub fn bank_ids(&self) -> Vec<Uuid> {
        self.entries
            .iter()
            .filter_map(|e| e.bank_transaction_id)
            .collect()
    }

    pub fn validate_links(
        &self,
        rows: Vec<BankTransactionLinkInfo>,
        current: Option<Uuid>,
    ) -> StorageResult<()> {
        let mut imports: std::collections::HashMap<_, _> =
            rows.into_iter().map(|r| (r.id, r)).collect();
        for entry in &self.entries {
            let Some(id) = entry.bank_transaction_id else {
                continue;
            };
            let row = imports
                .remove(&id)
                .filter(|r| {
                    (r.status == "pending" && r.linked_transaction_id.is_none())
                        || (r.status == "linked"
                            && current.is_some()
                            && current == r.linked_transaction_id)
                })
                .ok_or_else(|| {
                    StorageError::Conflict(
                        "Use each available bank import only once in its assigned ledger".into(),
                    )
                })?;
            if row.date != self.date
                || row
                    .internal_account_id
                    .is_some_and(|id| id != entry.account_id)
            {
                return Err(StorageError::Conflict(
                    "Use the bank import date and mapped account".into(),
                ));
            }
            let direction = if row.amount.amount > 0 {
                EntryType::Debit
            } else {
                EntryType::Credit
            };
            if entry.entry_type != direction
                || entry.amount.currency != row.amount.currency
                || Some(entry.amount.amount) != row.amount.amount.checked_abs()
            {
                return Err(StorageError::Conflict(
                    "Match the bank import amount, direction and currency".into(),
                ));
            }
        }
        Ok(())
    }
}

#[derive(Default, Deserialize, JsonSchema, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    Date,
    Amount,
}

#[derive(Default, Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    Asc,
    #[default]
    Desc,
}

#[derive(Serialize, Deserialize)]
pub enum Position {
    Date(NaiveDate, Uuid),
    Amount(i64, Uuid),
}

pub struct PostedSearch {
    pub ledger_id: Uuid,
    pub transaction_ids: Option<Vec<Uuid>>,
    pub account_ids: Option<Vec<Uuid>>,
    pub account_types: Option<Vec<AccountType>>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub text: Option<String>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub sort: Sort,
    pub order: Order,
    pub after: Option<Position>,
    pub limit: i64,
}

#[async_trait]
pub trait TransactionRepository: Send + Sync {
    async fn list(&self, ledger_id: Uuid) -> StorageResult<Vec<Transaction>>;

    async fn search(&self, query: PostedSearch) -> StorageResult<(Vec<Transaction>, bool)>;

    async fn find(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<Option<Transaction>>;

    async fn create(
        &self,
        ledger_id: Uuid,
        created_by_user_id: Uuid,
        draft: TransactionDraft,
    ) -> StorageResult<Uuid>;

    async fn update(
        &self,
        ledger_id: Uuid,
        id: Uuid,
        draft: TransactionDraft,
    ) -> StorageResult<bool>;

    async fn delete(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<bool>;
}
