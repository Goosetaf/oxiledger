use async_trait::async_trait;
use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

use super::StorageResult;
use crate::models::bank_sync::{
    BankTransaction, BankTransactionOverview, BankTransactionPrefill, SyncResult,
};
use crate::models::currency::Money;

#[derive(Debug, Clone, PartialEq)]
pub struct NewBankTransaction {
    pub external_id: String,
    pub date: NaiveDate,
    pub amount: Money,
    pub original: Option<Money>,
    pub description: String,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BankTransactionLinkInfo {
    pub id: Uuid,
    pub date: NaiveDate,
    pub amount: Money,
    pub status: String,
    pub internal_account_id: Option<Uuid>,
    pub linked_transaction_id: Option<Uuid>,
}

#[derive(Deserialize, JsonSchema, strum::Display)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum BankStatus {
    Pending,
    Linked,
    Dismissed,
}

pub struct BankSearch {
    pub user_id: Uuid,
    pub ledger_id: Uuid,
    pub bank_account_id: Option<Uuid>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub status: Option<BankStatus>,
    pub after: Option<(NaiveDate, Uuid)>,
    pub limit: i64,
}

pub struct BankTransactionSummary {
    pub mapped_account_id: Option<Uuid>,
    pub linked_entry_id: Option<Uuid>,
    pub id: Uuid,
    pub bank_account_id: Uuid,
    pub bank_account_name: Option<String>,
    pub date: NaiveDate,
    pub amount: Money,
    pub description: String,
    pub status: String,
}

#[async_trait]
pub trait BankTransactionRepository: Send + Sync {
    async fn list_pending(
        &self,
        user_id: Uuid,
        bank_account_id: Uuid,
    ) -> StorageResult<Vec<BankTransaction>>;

    async fn list_overview(
        &self,
        user_id: Uuid,
        bank_account_id: Uuid,
    ) -> StorageResult<Vec<BankTransactionOverview>>;

    async fn search(&self, query: BankSearch) -> StorageResult<Vec<BankTransactionSummary>>;

    async fn create(
        &self,
        user_id: Uuid,
        bank_account_id: Uuid,
        transaction: NewBankTransaction,
    ) -> StorageResult<()>;

    async fn import(
        &self,
        user_id: Uuid,
        bank_account_id: Uuid,
        expected_currency: &str,
        transactions: Vec<NewBankTransaction>,
        balance: Option<Money>,
        advance_sync_cursor: bool,
    ) -> StorageResult<SyncResult>;

    async fn dismiss(&self, user_id: Uuid, id: Uuid) -> StorageResult<bool>;

    async fn restore(&self, user_id: Uuid, id: Uuid) -> StorageResult<bool>;

    async fn find_pending_prefill(
        &self,
        ledger_id: Uuid,
        id: Uuid,
    ) -> StorageResult<Option<BankTransactionPrefill>>;

    async fn list_pending_prefills(
        &self,
        ledger_id: Uuid,
        date: NaiveDate,
    ) -> StorageResult<Vec<BankTransactionPrefill>>;

    async fn list_transfer_matches(
        &self,
        ledger_id: Uuid,
        id: Uuid,
    ) -> StorageResult<Vec<BankTransactionPrefill>>;

    async fn link_info(
        &self,
        ledger_id: Uuid,
        ids: Vec<Uuid>,
    ) -> StorageResult<Vec<BankTransactionLinkInfo>>;
}
