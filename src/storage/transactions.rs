use async_trait::async_trait;
use chrono::NaiveDate;
use uuid::Uuid;

use super::StorageResult;
use crate::models::transaction::{JournalEntryInput, Transaction};

#[derive(Debug, Clone, PartialEq)]
pub struct TransactionDraft {
    pub date: NaiveDate,
    pub description: String,
    pub reference: Option<String>,
    pub entries: Vec<JournalEntryInput>,
}

#[async_trait]
pub trait TransactionRepository: Send + Sync {
    async fn list(&self, ledger_id: Uuid) -> StorageResult<Vec<Transaction>>;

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
