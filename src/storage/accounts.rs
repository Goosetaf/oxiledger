use async_trait::async_trait;
use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::Deserialize;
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

pub struct AccountWithBalance {
    pub id: Uuid,
    pub name: String,
    pub code: Option<String>,
    pub account_type: AccountType,
    pub active: bool,
    pub amount: i64,
}

#[derive(Clone, Copy, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum Interval {
    #[default]
    Total,
    Day,
    Week,
    Month,
    Quarter,
    Year,
}

#[derive(Clone, Copy, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    #[default]
    Account,
    AccountType,
    Total,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Activity {
    pub ledger_id: Uuid,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub account_ids: Option<Vec<Uuid>>,
    pub account_types: Option<Vec<AccountType>>,
    #[serde(default)]
    pub interval: Interval,
    #[serde(default)]
    pub group_by: GroupBy,
}

pub struct ActivityBucket {
    pub account_id: Option<Uuid>,
    pub account_name: Option<String>,
    pub account_type: Option<AccountType>,
    pub period: Option<NaiveDate>,
    pub debits: i64,
    pub credits: i64,
    pub count: i64,
}

#[async_trait]
pub trait AccountRepository: Send + Sync {
    async fn list(&self, ledger_id: Uuid) -> StorageResult<Vec<Account>>;

    async fn list_active(&self, ledger_id: Uuid) -> StorageResult<Vec<Account>>;

    async fn find(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<Option<Account>>;

    async fn create(&self, ledger_id: Uuid, draft: AccountDraft) -> StorageResult<Account>;

    async fn update(&self, ledger_id: Uuid, id: Uuid, draft: AccountDraft) -> StorageResult<bool>;

    async fn toggle_active(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<bool>;

    async fn delete(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<bool>;

    async fn balances(&self, ledger_id: Uuid) -> StorageResult<Vec<AccountBalance>>;

    async fn list_with_balances(
        &self,
        ledger_id: Uuid,
        limit: i64,
    ) -> StorageResult<Vec<AccountWithBalance>>;

    async fn activity(&self, query: Activity) -> StorageResult<Vec<ActivityBucket>>;

    async fn balance(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<i64>;
}
