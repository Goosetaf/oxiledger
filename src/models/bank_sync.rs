use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankAccountRecord {
    pub id: Uuid,
    pub user_id: Uuid,
    pub bank_connection_id: Option<Uuid>,
    pub internal_account_id: Option<Uuid>,
    pub provider_account_uid: Option<String>,
    pub iban: Option<String>,
    pub name: Option<String>,
    pub currency: String,
    pub is_manual: bool,
    pub balance: Option<i64>,
    pub last_synced_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankAccountSummary {
    pub id: Uuid,
    pub name: Option<String>,
    pub iban: Option<String>,
    pub currency: String,
    pub internal_account_id: Option<Uuid>,
    pub internal_account_name: Option<String>,
    pub aspsp_name: Option<String>,
    pub aspsp_country: Option<String>,
    pub provider_id: Option<String>,
    pub access_valid_until: Option<DateTime<Utc>>,
    pub last_synced_at: Option<DateTime<Utc>>,
    pub is_manual: bool,
}

impl BankAccountSummary {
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
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankTransaction {
    pub id: Uuid,
    pub bank_account_id: Uuid,
    pub user_id: Uuid,
    pub external_id: String,
    pub date: NaiveDate,
    pub amount: i64,
    pub currency: String,
    pub original_amount: Option<i64>,
    pub original_currency: Option<String>,
    pub description: String,
    pub reference: Option<String>,
    pub status: String,
    pub imported_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SyncResult {
    pub new_count: u32,
    pub skipped_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankTransactionOverview {
    pub id: Uuid,
    pub date: NaiveDate,
    pub amount: i64,
    pub currency: String,
    pub original_amount: Option<i64>,
    pub original_currency: Option<String>,
    pub description: String,
    pub reference: Option<String>,
    pub status: String,
    pub linked_transaction_id: Option<Uuid>,
    pub imported_at: DateTime<Utc>,
}

impl BankTransactionOverview {
    pub fn is_inflow(&self) -> bool {
        self.amount >= 0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankTransactionPrefill {
    pub bank_transaction_id: Uuid,
    pub date: NaiveDate,
    pub amount: i64,
    pub original_amount: Option<i64>,
    pub original_currency: Option<String>,
    pub description: String,
    pub reference: Option<String>,
    pub internal_account_id: Option<Uuid>,
    pub internal_account_name: Option<String>,
    pub currency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BankAccountBalanceComparison {
    pub bank_account_id: Uuid,
    pub internal_balance: i64,
    pub internal_balance_currency: String,
    pub bank_balance: Option<i64>,
    pub bank_balance_currency: Option<String>,
    pub difference: Option<i64>,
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
