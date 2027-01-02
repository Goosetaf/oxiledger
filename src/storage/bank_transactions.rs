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
    pub external_id: Option<String>,
    pub date: NaiveDate,
    pub amount: Money,
    pub original: Option<Money>,
    pub description: String,
    pub reference: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FetchedTransactions {
    pub since: NaiveDate,
    pub transactions: Vec<NewBankTransaction>,
}

impl FetchedTransactions {
    pub fn first_date(&self) -> NaiveDate {
        let dates = self.transactions.iter().map(|transaction| transaction.date);
        dates.fold(self.since, NaiveDate::min)
    }
}

pub struct ImportedTransaction {
    pub external_id: String,
    pub date: NaiveDate,
    pub amount: Money,
    pub description: String,
}

type Match = fn(&ImportedTransaction, &NewBankTransaction) -> bool;

/* Banks may omit, change or reuse transaction references, so a reference alone cannot tell whether
 * a fetched transaction is already imported. Each rule pairs fetched transactions with stored ones
 * one to one, strictest first, so that identical purchases on the same day are all kept.
 * https://enablebanking.com/blog/2024/10/29/how-to-sync-account-transactions-from-open-banking-apis-without-unique-transaction-ids */
const MATCHES_BY_CERTAINTY: [Match; 4] = [
    |old, new| new.has_id_of(old) && new.has_booking_of(old) && new.has_text_of(old),
    |old, new| new.has_booking_of(old) && new.has_text_of(old),
    |old, new| new.has_id_of(old) && new.has_booking_of(old),
    |old, new| new.has_id_of(old) && new.amount == old.amount,
];

impl NewBankTransaction {
    fn has_id_of(&self, imported: &ImportedTransaction) -> bool {
        self.external_id.as_ref() == Some(&imported.external_id)
    }

    fn has_booking_of(&self, imported: &ImportedTransaction) -> bool {
        self.date == imported.date && self.amount == imported.amount
    }

    fn has_text_of(&self, imported: &ImportedTransaction) -> bool {
        self.description == imported.description
    }

    pub fn without_imported(
        mut fetched: Vec<Self>,
        mut imported: Vec<ImportedTransaction>,
    ) -> Vec<Self> {
        for matches in MATCHES_BY_CERTAINTY {
            fetched.retain(|new| {
                let found = imported.iter().position(|old| matches(old, new));
                found.map(|index| imported.remove(index)).is_none()
            });
        }

        let is_reworded = |new: &Self| {
            let same_booking = fetched
                .iter()
                .filter(|other| new.date == other.date && new.amount == other.amount);
            let candidates = imported.iter().filter(|old| new.has_booking_of(old));
            new.external_id.is_none() && same_booking.count() <= candidates.count()
        };
        fetched
            .iter()
            .filter(|new| !is_reworded(new))
            .cloned()
            .collect()
    }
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

#[derive(Clone, Copy, Deserialize, JsonSchema, strum::Display)]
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

pub struct TransferMatch {
    pub id: Uuid,
    pub bank_account_id: Uuid,
    pub mapped_account_id: Option<Uuid>,
}

pub struct BankTransactionSummary {
    pub transfer_matches: Vec<TransferMatch>,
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
        fetched: FetchedTransactions,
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
        owner: Option<Uuid>,
    ) -> StorageResult<Vec<BankTransactionLinkInfo>>;
}
