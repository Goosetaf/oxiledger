use chrono::NaiveDate;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use reqwest::Client;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::{str::FromStr, time::Duration};

use super::{
    error::BankSyncError,
    provider::{
        AspspInfo, BankSyncProvider, ProviderBalance, ProviderBankAccount, ProviderTransaction,
    },
};

const SANDBOX_BASE_URL: &str = "https://api.enablebanking.com";
const PRODUCTION_BASE_URL: &str = "https://api.enablebanking.com";

const FIRST_EMPTY_PAGE_DELAY: Duration = Duration::from_secs(1);
const LONGEST_EMPTY_PAGE_DELAY: Duration = Duration::from_secs(30);
const ALL_PAGES_TIMEOUT: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Serialize)]
struct JwtClaims {
    iss: String,
    aud: String,
    iat: u64,
    exp: u64,
}

pub struct EnableBankingProvider {
    app_id: String,
    encoding_key: EncodingKey,
    base_url: String,
    http: Client,
}

impl EnableBankingProvider {
    pub fn from_env() -> Result<Self, BankSyncError> {
        let app_id = std::env::var("ENABLE_BANKING_APP_ID")
            .map_err(|_| BankSyncError::Config("ENABLE_BANKING_APP_ID is not set".into()))?;

        let key_path = std::env::var("ENABLE_BANKING_PRIVATE_KEY_PATH").map_err(|_| {
            BankSyncError::Config("ENABLE_BANKING_PRIVATE_KEY_PATH is not set".into())
        })?;

        let pem = std::fs::read(&key_path).map_err(|e| {
            BankSyncError::Config(format!("Cannot read private key at {key_path}: {e}"))
        })?;

        let encoding_key = EncodingKey::from_rsa_pem(&pem)
            .map_err(|e| BankSyncError::Config(format!("Invalid RSA private key: {e}")))?;

        let env = std::env::var("ENABLE_BANKING_ENVIRONMENT").unwrap_or_else(|_| "SANDBOX".into());
        let base_url = if env.eq_ignore_ascii_case("PRODUCTION") {
            PRODUCTION_BASE_URL.to_string()
        } else {
            SANDBOX_BASE_URL.to_string()
        };

        let http = Client::builder()
            .connect_timeout(crate::bank_sync::CONNECT_TIMEOUT)
            .timeout(crate::bank_sync::REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| BankSyncError::Http(e.to_string()))?;

        Ok(Self {
            app_id,
            encoding_key,
            base_url,
            http,
        })
    }

    #[cfg(test)]
    pub fn for_test(base_url: &str) -> Self {
        Self {
            app_id: "test-app".to_string(),
            encoding_key: EncodingKey::from_rsa_der(include_bytes!(
                "../testing/bank_signing_key.der"
            )),
            base_url: base_url.to_string(),
            http: Client::new(),
        }
    }

    pub fn is_configured() -> bool {
        std::env::var("ENABLE_BANKING_APP_ID").is_ok()
            && std::env::var("ENABLE_BANKING_PRIVATE_KEY_PATH").is_ok()
    }

    fn make_jwt(&self) -> Result<String, BankSyncError> {
        let now = jsonwebtoken::get_current_timestamp();
        let claims = JwtClaims {
            iss: "enablebanking.com".into(),
            aud: "api.enablebanking.com".into(),
            iat: now,
            exp: now + 300,
        };
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(self.app_id.clone());

        encode(&header, &claims, &self.encoding_key)
            .map_err(|e| BankSyncError::Auth(format!("JWT signing failed: {e}")))
    }

    async fn check_response(resp: reqwest::Response) -> Result<reqwest::Response, BankSyncError> {
        let status = resp.status();
        if status.is_success() {
            return Ok(resp);
        }
        let body = resp.text().await.unwrap_or_default();
        match status.as_u16() {
            401 | 403 => Err(BankSyncError::Auth(body)),
            404 => Err(BankSyncError::NotFound(body)),
            429 => Err(BankSyncError::RateLimit),
            _ => Err(BankSyncError::Provider(format!("HTTP {status}: {body}"))),
        }
    }

    async fn fetch_page(
        &self,
        session_id: &str,
        account_uid: &str,
        query: &TransactionsQuery,
    ) -> Result<TransactionsResponse, BankSyncError> {
        let jwt = self.make_jwt()?;
        let resp = self
            .http
            .get(format!(
                "{}/accounts/{account_uid}/transactions",
                self.base_url
            ))
            .query(query)
            .bearer_auth(&jwt)
            .header("Session-Id", session_id)
            .send()
            .await
            .map_err(|e| BankSyncError::Http(e.to_string()))?;

        Self::check_response(resp)
            .await?
            .json()
            .await
            .map_err(|e| BankSyncError::Parse(e.to_string()))
    }

    async fn fetch_all_pages(
        &self,
        session_id: &str,
        account_uid: &str,
        since: Option<NaiveDate>,
    ) -> Result<Vec<EnableBankingTransaction>, BankSyncError> {
        let mut query = TransactionsQuery {
            transaction_status: "BOOK",
            date_from: since,
            continuation_key: None,
        };
        let mut transactions = Vec::new();
        let mut empty_page_delay = FIRST_EMPTY_PAGE_DELAY;

        loop {
            let page = self.fetch_page(session_id, account_uid, &query).await?;
            let is_empty = page.transactions.is_empty();
            transactions.extend(page.transactions);

            query.continuation_key = page.continuation_key;
            if query.continuation_key.is_none() {
                return Ok(transactions);
            }

            if is_empty {
                tokio::time::sleep(empty_page_delay).await;
                empty_page_delay = (empty_page_delay * 2).min(LONGEST_EMPTY_PAGE_DELAY);
            } else {
                empty_page_delay = FIRST_EMPTY_PAGE_DELAY;
            }
        }
    }
}

#[derive(Deserialize)]
struct AspspListResponse {
    aspsps: Vec<AspspEntry>,
}

#[derive(Deserialize)]
struct AspspEntry {
    name: String,
    country: String,
    #[serde(default)]
    logo: Option<String>,
}

#[derive(Serialize)]
struct StartAuthRequest<'a> {
    access: AccessSpec,
    aspsp: AspspRef<'a>,
    state: &'a str,
    redirect_url: &'a str,
}

#[derive(Serialize)]
struct AccessSpec {
    valid_until: String,
}

#[derive(Serialize)]
struct AspspRef<'a> {
    name: &'a str,
    country: &'a str,
}

#[derive(Deserialize)]
struct StartAuthResponse {
    url: String,
}

#[derive(Serialize)]
struct CompleteAuthRequest<'a> {
    code: &'a str,
}

#[derive(Deserialize)]
struct SessionAccount {
    uid: Option<String>,
    #[serde(default)]
    account_id: Option<AccountId>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    currency: Option<String>,
}

#[derive(Deserialize)]
struct AccountId {
    #[serde(default)]
    iban: Option<String>,
}

#[derive(Deserialize)]
struct CompleteAuthResponse {
    session_id: String,
    #[serde(default)]
    accounts: Vec<SessionAccount>,
}

#[derive(Deserialize)]
struct BalancesResponse {
    balances: Vec<BalanceEntry>,
}

#[derive(Deserialize)]
struct BalanceEntry {
    balance_amount: AmountValue,
    balance_type: Option<String>,
}

#[derive(Deserialize)]
struct AmountValue {
    amount: String,
    currency: String,
}

#[derive(Serialize)]
struct TransactionsQuery {
    transaction_status: &'static str,
    date_from: Option<NaiveDate>,
    continuation_key: Option<String>,
}

#[derive(Deserialize)]
struct TransactionsResponse {
    #[serde(default)]
    transactions: Vec<EnableBankingTransaction>,
    #[serde(default)]
    continuation_key: Option<String>,
}

#[derive(Deserialize)]
enum TransactionDirection {
    #[serde(rename = "DBIT")]
    Debit,
    #[serde(rename = "CRDT")]
    Credit,
    #[serde(other)]
    Other,
}

impl TransactionDirection {
    fn apply_sign(&self, amount: Decimal) -> Decimal {
        match self {
            TransactionDirection::Debit => -amount.abs(),
            TransactionDirection::Credit => amount.abs(),
            TransactionDirection::Other => amount,
        }
    }
}

#[derive(Deserialize)]
struct EnableBankingTransaction {
    #[serde(default)]
    entry_reference: Option<String>,
    transaction_amount: AmountValue,
    #[serde(default)]
    instructed_amount: Option<serde_json::Value>,
    #[serde(default)]
    credit_debit_indicator: Option<TransactionDirection>,
    #[serde(default)]
    booking_date: Option<String>,
    #[serde(default)]
    value_date: Option<String>,
    #[serde(default)]
    remittance_information: Vec<String>,
    #[serde(default)]
    reference_number: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

impl EnableBankingTransaction {
    fn date(&self) -> Option<NaiveDate> {
        self.booking_date
            .as_deref()
            .or(self.value_date.as_deref())
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
    }

    fn signed_amount(&self) -> Option<Decimal> {
        let raw = Decimal::from_str(&self.transaction_amount.amount).ok()?;
        let signed = match &self.credit_debit_indicator {
            Some(direction) => direction.apply_sign(raw),
            None => raw,
        };
        Some(signed)
    }

    fn original_purchase(&self, booked_amount: Decimal) -> (Option<Decimal>, Option<String>) {
        let Some(instructed) = self
            .instructed_amount
            .clone()
            .and_then(|value| serde_json::from_value::<AmountValue>(value).ok())
        else {
            return (None, None);
        };
        super::provider::parse_original_purchase(
            booked_amount,
            &self.transaction_amount.currency,
            &instructed.amount,
            &instructed.currency,
        )
    }

    fn description(&self) -> String {
        if !self.remittance_information.is_empty() {
            self.remittance_information.join(" / ")
        } else if let Some(note) = &self.note {
            note.clone()
        } else {
            String::new()
        }
    }
}

impl BankSyncProvider for EnableBankingProvider {
    fn provider_id(&self) -> &str {
        "enable_banking"
    }

    fn display_name(&self) -> &str {
        "Enable Banking"
    }

    async fn list_aspsps(&self, country: Option<&str>) -> Result<Vec<AspspInfo>, BankSyncError> {
        let jwt = self.make_jwt()?;
        let mut url = format!("{}/aspsps", self.base_url);
        if let Some(c) = country {
            url.push_str(&format!("?country={c}"));
        }

        let resp = self
            .http
            .get(&url)
            .bearer_auth(&jwt)
            .send()
            .await
            .map_err(|e| BankSyncError::Http(e.to_string()))?;

        let resp = Self::check_response(resp).await?;
        let data: AspspListResponse = resp
            .json()
            .await
            .map_err(|e| BankSyncError::Parse(e.to_string()))?;

        Ok(data
            .aspsps
            .into_iter()
            .map(|a| AspspInfo {
                institution_id: None,
                name: a.name,
                country: a.country,
                logo_url: a.logo,
            })
            .collect())
    }

    async fn start_authorization(
        &self,
        redirect_url: &str,
        state: &str,
        aspsp_name: &str,
        aspsp_country: &str,
    ) -> Result<String, BankSyncError> {
        let jwt = self.make_jwt()?;

        let valid_until = (chrono::Utc::now() + chrono::Duration::days(90))
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();

        let body = StartAuthRequest {
            access: AccessSpec { valid_until },
            aspsp: AspspRef {
                name: aspsp_name,
                country: aspsp_country,
            },
            state,
            redirect_url,
        };

        let resp = self
            .http
            .post(&format!("{}/auth", self.base_url))
            .bearer_auth(&jwt)
            .json(&body)
            .send()
            .await
            .map_err(|e| BankSyncError::Http(e.to_string()))?;

        let resp = Self::check_response(resp).await?;
        let data: StartAuthResponse = resp
            .json()
            .await
            .map_err(|e| BankSyncError::Parse(e.to_string()))?;

        Ok(data.url)
    }

    async fn complete_authorization(
        &self,
        code: &str,
    ) -> Result<(String, Vec<ProviderBankAccount>), BankSyncError> {
        let jwt = self.make_jwt()?;
        let body = CompleteAuthRequest { code };

        let resp = self
            .http
            .post(&format!("{}/sessions", self.base_url))
            .bearer_auth(&jwt)
            .json(&body)
            .send()
            .await
            .map_err(|e| BankSyncError::Http(e.to_string()))?;

        let resp = Self::check_response(resp).await?;
        let data: CompleteAuthResponse = resp
            .json()
            .await
            .map_err(|e| BankSyncError::Parse(e.to_string()))?;

        let accounts = data
            .accounts
            .into_iter()
            .filter_map(|a| {
                let uid = a.uid?;
                Some(ProviderBankAccount {
                    iban: a.account_id.and_then(|id| id.iban),
                    name: a.name,
                    currency: a.currency.unwrap_or_else(|| "EUR".into()),
                    uid,
                })
            })
            .collect();

        Ok((data.session_id, accounts))
    }

    async fn get_balances(
        &self,
        session_id: &str,
        account_uid: &str,
    ) -> Result<Vec<ProviderBalance>, BankSyncError> {
        let jwt = self.make_jwt()?;
        let url = format!("{}/accounts/{}/balances", self.base_url, account_uid);

        let resp = self
            .http
            .get(&url)
            .bearer_auth(&jwt)
            .header("Session-Id", session_id)
            .send()
            .await
            .map_err(|e| BankSyncError::Http(e.to_string()))?;

        let resp = Self::check_response(resp).await?;
        let data: BalancesResponse = resp
            .json()
            .await
            .map_err(|e| BankSyncError::Parse(e.to_string()))?;

        let balances = data
            .balances
            .into_iter()
            .filter_map(|b| {
                let amount = Decimal::from_str(&b.balance_amount.amount).ok()?;
                Some(ProviderBalance {
                    amount,
                    currency: b.balance_amount.currency,
                    balance_type: b.balance_type.unwrap_or_else(|| "UNKNOWN".into()),
                })
            })
            .collect();

        Ok(balances)
    }

    async fn fetch_transactions(
        &self,
        session_id: &str,
        account_uid: &str,
        since: Option<NaiveDate>,
    ) -> Result<Vec<ProviderTransaction>, BankSyncError> {
        let transactions = tokio::time::timeout(
            ALL_PAGES_TIMEOUT,
            self.fetch_all_pages(session_id, account_uid, since),
        )
        .await
        .map_err(|_| {
            BankSyncError::Provider("The bank took too long to return every transaction".into())
        })??;

        let mut results = Vec::new();
        for t in transactions {
            let date = match t.date() {
                Some(d) => d,
                None => continue,
            };
            let amount = match t.signed_amount() {
                Some(a) => a,
                None => continue,
            };
            let (original_amount, original_currency) = t.original_purchase(amount);
            results.push(ProviderTransaction {
                external_id: t.entry_reference.clone(),
                date,
                amount,
                currency: t.transaction_amount.currency.clone(),
                original_amount,
                original_currency,
                description: t.description(),
                reference: t.reference_number.clone(),
            });
        }

        Ok(results)
    }

    async fn revoke_session(&self, session_id: &str) -> Result<(), BankSyncError> {
        let jwt = self.make_jwt()?;
        let url = format!("{}/sessions/{}", self.base_url, session_id);

        let resp = self
            .http
            .delete(&url)
            .bearer_auth(&jwt)
            .send()
            .await
            .map_err(|e| BankSyncError::Http(e.to_string()))?;

        Self::check_response(resp).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_instructed_amount_falls_back_to_none_without_failing_response() {
        let payload = r#"{
            "transactions": [
                {
                    "transaction_id": "tx-malformed-receipt",
                    "booking_date": "2026-04-01",
                    "credit_debit_indicator": "DBIT",
                    "transaction_amount": { "amount": "575.00", "currency": "SEK" },
                    "instructed_amount": { "amount": 50.0 }
                },
                {
                    "transaction_id": "tx-valid-receipt",
                    "booking_date": "2026-04-01",
                    "credit_debit_indicator": "DBIT",
                    "transaction_amount": { "amount": "575.00", "currency": "SEK" },
                    "instructed_amount": { "amount": "50.00", "currency": "EUR" }
                }
            ]
        }"#;

        let parsed: TransactionsResponse = serde_json::from_str(payload).unwrap();
        assert_eq!(parsed.transactions.len(), 2);

        let first = &parsed.transactions[0];
        let first_amt = first.signed_amount().unwrap();
        assert_eq!(first_amt, Decimal::new(-57500, 2));
        assert_eq!(first.original_purchase(first_amt), (None, None));

        let second = &parsed.transactions[1];
        let second_amt = second.signed_amount().unwrap();
        assert_eq!(
            second.original_purchase(second_amt),
            (Some(Decimal::new(-5000, 2)), Some("EUR".to_string()))
        );
    }
}
