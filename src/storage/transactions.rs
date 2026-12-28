use async_trait::async_trait;
use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::StorageResult;
use crate::models::account::AccountType;
use crate::models::transaction::{JournalEntryInput, Transaction};

#[derive(Debug, Clone, PartialEq)]
pub struct TransactionDraft {
    pub date: NaiveDate,
    pub description: String,
    pub reference: Option<String>,
    pub entries: Vec<JournalEntryInput>,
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
