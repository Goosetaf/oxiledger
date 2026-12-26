use async_trait::async_trait;
use uuid::Uuid;

use super::StorageResult;
use crate::models::{
    account::{Account, AccountType, NormalBalance},
    transaction::AccountBalance,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountDraft {
    pub name: String,
    pub code: Option<String>,
    pub account_type: AccountType,
    pub normal_balance: NormalBalance,
    pub description: Option<String>,
}

#[async_trait]
pub trait AccountRepository: Send + Sync {
    async fn list(&self, ledger_id: Uuid) -> StorageResult<Vec<Account>>;

    async fn list_active(&self, ledger_id: Uuid) -> StorageResult<Vec<Account>>;

    async fn find(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<Option<Account>>;

    async fn create(&self, ledger_id: Uuid, draft: AccountDraft) -> StorageResult<Account>;

    async fn update(
        &self,
        ledger_id: Uuid,
        id: Uuid,
        draft: AccountDraft,
    ) -> StorageResult<bool>;

    async fn toggle_active(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<bool>;

    async fn delete(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<bool>;

    async fn balances(&self, ledger_id: Uuid) -> StorageResult<Vec<AccountBalance>>;

    async fn balance(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<i64>;
}
