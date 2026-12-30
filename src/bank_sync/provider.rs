use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::error::BankSyncError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderBankAccount {
    pub uid: String,
    pub name: Option<String>,
    pub iban: Option<String>,
    pub currency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderBalance {
    pub amount: Decimal,
    pub currency: String,
    pub balance_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderTransaction {
    pub external_id: Option<String>,
    pub date: NaiveDate,
    pub amount: Decimal,
    pub currency: String,
    pub original_amount: Option<Decimal>,
    pub original_currency: Option<String>,
    pub description: String,
    pub reference: Option<String>,
}

pub(crate) fn parse_original_purchase(
    booked_amount: Decimal,
    booked_currency: &str,
    original_amount: &str,
    original_currency: &str,
) -> (Option<Decimal>, Option<String>) {
    if booked_amount.is_zero() || original_currency.eq_ignore_ascii_case(booked_currency) {
        return (None, None);
    }
    let Ok(raw) = original_amount.parse::<Decimal>() else {
        return (None, None);
    };
    if raw.is_zero() {
        return (None, None);
    }
    let signed = if booked_amount.is_sign_negative() {
        -raw.abs()
    } else {
        raw.abs()
    };
    (Some(signed), Some(original_currency.to_string()))
}

#[allow(async_fn_in_trait)]
pub trait BankSyncProvider: Send + Sync {
    fn provider_id(&self) -> &str;

    fn display_name(&self) -> &str;

    async fn list_aspsps(&self, country: Option<&str>) -> Result<Vec<AspspInfo>, BankSyncError>;

    async fn start_authorization(
        &self,
        redirect_url: &str,
        state: &str,
        aspsp_name: &str,
        aspsp_country: &str,
    ) -> Result<String, BankSyncError>;

    async fn complete_authorization(
        &self,
        code: &str,
    ) -> Result<(String, Vec<ProviderBankAccount>), BankSyncError>;

    async fn get_balances(
        &self,
        session_id: &str,
        account_uid: &str,
    ) -> Result<Vec<ProviderBalance>, BankSyncError>;

    async fn fetch_transactions(
        &self,
        session_id: &str,
        account_uid: &str,
        since: Option<NaiveDate>,
    ) -> Result<Vec<ProviderTransaction>, BankSyncError>;

    async fn revoke_session(&self, session_id: &str) -> Result<(), BankSyncError>;
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AspspInfo {
    pub institution_id: Option<String>,
    pub name: String,
    pub country: String,
    pub logo_url: Option<String>,
}
