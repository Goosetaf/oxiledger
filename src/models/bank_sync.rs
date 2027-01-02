use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::currency::Money;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct BankAccountAssignmentTarget {
    pub ledger_id: Uuid,
    pub internal_account_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BankAccountAssignment {
    pub id: Uuid,
    pub ledger_id: Uuid,
    pub ledger_name: String,
    pub internal_account_id: Uuid,
    pub internal_account_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankAccountRecord {
    pub id: Uuid,
    pub user_id: Uuid,
    pub bank_connection_id: Option<Uuid>,
    pub assignment: Option<BankAccountAssignment>,
    pub provider_account_uid: Option<String>,
    pub iban: Option<String>,
    pub name: Option<String>,
    pub currency: String,
    pub is_manual: bool,
    pub balance: Option<Money>,
    pub balance_synced_at: Option<DateTime<Utc>>,
    pub last_synced_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankAccountSummary {
    pub id: Uuid,
    pub name: Option<String>,
    pub iban: Option<String>,
    pub currency: String,
    pub assignment: Option<BankAccountAssignment>,
    pub bank_connection_id: Option<Uuid>,
    pub provider_account_uid: Option<String>,
    pub aspsp_name: Option<String>,
    pub aspsp_country: Option<String>,
    pub provider_id: Option<String>,
    pub access_valid_until: Option<DateTime<Utc>>,
    pub last_synced_at: Option<DateTime<Utc>>,
    pub is_manual: bool,
}

impl BankAccountSummary {
    pub fn can_sync(&self) -> bool {
        !self.is_manual
            && self.bank_connection_id.is_some()
            && self.provider_id.is_some()
            && self.provider_account_uid.is_some()
    }

    pub fn is_expired(&self) -> bool {
        if self.is_manual {
            return false;
        }
        match self.access_valid_until {
            Some(until) => Utc::now() >= until,
            None => false,
        }
    }

    pub fn display_name(&self) -> &str {
        self.name
            .as_deref()
            .or(self.iban.as_deref())
            .unwrap_or("Unnamed account")
    }

    pub fn secondary_iban(&self) -> Option<&str> {
        self.name.as_ref().and(self.iban.as_deref())
    }

    pub fn status(&self) -> &'static str {
        if self.is_manual {
            "Manual"
        } else if self.is_expired() {
            "Expired"
        } else {
            "Active"
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankTransaction {
    pub id: Uuid,
    pub bank_account_id: Uuid,
    pub user_id: Uuid,
    pub assignment_id: Option<Uuid>,
    pub ledger_id: Option<Uuid>,
    pub external_id: String,
    pub date: NaiveDate,
    pub amount: Money,
    pub original: Option<Money>,
    pub description: String,
    pub reference: Option<String>,
    pub status: String,
    pub imported_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncResult {
    pub new_count: u32,
    pub skipped_count: u32,
    #[serde(default)]
    pub rejected_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountSyncResult {
    pub id: Uuid,
    pub result: Result<SyncResult, String>,
}

impl SyncResult {
    pub fn summary_message(&self) -> String {
        if self.rejected_count > 0 {
            format!(
                "Sync finished with warnings: {} new transaction(s), {} already imported, {} rejected (unknown currency or out-of-range amount). Last sync time was not advanced.",
                self.new_count, self.skipped_count, self.rejected_count
            )
        } else {
            format!(
                "Sync complete: {} new transaction(s), {} already imported.",
                self.new_count, self.skipped_count
            )
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankTransactionOverview {
    pub id: Uuid,
    pub ledger_id: Option<Uuid>,
    pub date: NaiveDate,
    pub amount: Money,
    pub original: Option<Money>,
    pub description: String,
    pub reference: Option<String>,
    pub status: String,
    pub linked_transaction_id: Option<Uuid>,
    pub imported_at: DateTime<Utc>,
}

impl BankTransactionOverview {
    pub fn is_inflow(&self) -> bool {
        self.amount.amount >= 0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankTransactionPrefill {
    pub bank_transaction_id: Uuid,
    pub ledger_id: Option<Uuid>,
    pub date: NaiveDate,
    pub amount: Money,
    pub original: Option<Money>,
    pub description: String,
    pub reference: Option<String>,
    pub internal_account_id: Option<Uuid>,
    pub internal_account_name: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum LazySyncState {
    #[default]
    Idle,
    Stale,
    InProgress,
}

impl LazySyncState {
    pub fn should_refresh(self) -> bool {
        matches!(self, Self::Stale | Self::InProgress)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum LazySyncOutcome {
    Synced(SyncResult),
    RefreshedElsewhere {
        #[serde(default)]
        rejected_count: u32,
    },
    FailedElsewhere(String),
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankAccountBalanceComparison {
    pub bank_account_id: Uuid,
    pub internal_balance: Money,
    pub bank_balance: Option<Money>,
    pub difference: Option<Money>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankAccountBalanceView {
    pub comparison: BankAccountBalanceComparison,
    pub last_synced_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub lazy_sync: LazySyncState,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderBankAccountInfo {
    pub uid: String,
    pub name: Option<String>,
    pub iban: Option<String>,
    pub currency: String,
    #[serde(default)]
    pub already_linked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConnectionMappingData {
    pub connection_id: Uuid,
    pub source_bank_account_id: Option<Uuid>,
    pub provider_accounts: Vec<ProviderBankAccountInfo>,
    pub existing_accounts: Vec<BankAccountSummary>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinkExistingResult {
    pub cleanup_warning: Option<String>,
}

#[cfg(feature = "server")]
pub use crate::bank_sync::provider::AspspInfo;

#[cfg(not(feature = "server"))]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AspspInfo {
    pub institution_id: Option<String>,
    pub name: String,
    pub country: String,
    pub logo_url: Option<String>,
}
