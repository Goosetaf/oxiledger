use std::{
    collections::HashMap,
    str::FromStr,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use chrono::NaiveDate;
use reqwest::Client;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::{
    error::BankSyncError,
    provider::{
        AspspInfo, BankSyncProvider, ProviderBalance, ProviderBankAccount, ProviderTransaction,
    },
};

const SANDBOX_BASE_URL: &str = "https://bankaccountdata.gocardless.com/api/v2";
const PRODUCTION_BASE_URL: &str = "https://bankaccountdata.gocardless.com/api/v2";

#[derive(Clone)]
pub struct GoCardlessProvider {
    base_url: String,
    secret_id: String,
    secret_key: String,
    http: Client,
}

#[derive(Clone)]
struct CachedAccessToken {
    value: String,
    expires_at: Instant,
}

#[derive(Clone, Default)]
struct CachedAuthState {
    refresh_token: Option<String>,
    access_token: Option<CachedAccessToken>,
}

static AUTH_CACHE: LazyLock<Mutex<HashMap<String, CachedAuthState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

impl GoCardlessProvider {
    pub async fn from_env() -> Result<Self, BankSyncError> {
        let secret_id = std::env::var("GOCARDLESS_SECRET_ID")
            .map_err(|_| BankSyncError::Config("GOCARDLESS_SECRET_ID is not set".into()))?;
        let secret_key = std::env::var("GOCARDLESS_SECRET_KEY")
            .map_err(|_| BankSyncError::Config("GOCARDLESS_SECRET_KEY is not set".into()))?;

        let env = std::env::var("GOCARDLESS_ENVIRONMENT").unwrap_or_else(|_| "SANDBOX".into());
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
            base_url,
            secret_id,
            secret_key,
            http,
        })
    }

    #[cfg(test)]
    pub fn for_test(base_url: &str) -> Self {
        Self {
            base_url: format!("{base_url}/gocardless"),
            secret_id: "test-id".to_string(),
            secret_key: "test-key".to_string(),
            http: Client::new(),
        }
    }

    pub fn is_configured() -> bool {
        std::env::var("GOCARDLESS_SECRET_ID").is_ok()
            && std::env::var("GOCARDLESS_SECRET_KEY").is_ok()
    }

    async fn new_refresh_token(
        http: &Client,
        base_url: &str,
        secret_id: &str,
        secret_key: &str,
    ) -> Result<String, BankSyncError> {
        let resp = http
            .post(format!("{base_url}/token/new/"))
            .json(&TokenNewRequest {
                secret_id,
                secret_key,
            })
            .send()
            .await
            .map_err(|e| BankSyncError::Http(e.to_string()))?;

        let resp = Self::check_response(resp).await?;
        let data: TokenNewResponse = resp
            .json()
            .await
            .map_err(|e| BankSyncError::Parse(e.to_string()))?;

        Ok(data.refresh)
    }

    async fn access_token(&self) -> Result<String, BankSyncError> {
        let cache_key = self.cache_key();

        {
            let cache = AUTH_CACHE.lock().map_err(|_| {
                BankSyncError::Provider("GoCardless token cache lock poisoned".into())
            })?;
            if let Some(cached) = cache
                .get(&cache_key)
                .and_then(|entry| entry.access_token.as_ref())
            {
                if Instant::now() < cached.expires_at {
                    return Ok(cached.value.clone());
                }
            }
        }

        let refresh_token = match self.cached_refresh_token(&cache_key)? {
            Some(refresh_token) => refresh_token,
            None => {
                let refresh_token = self.new_refresh_token_from_env().await?;
                self.store_refresh_token(&cache_key, refresh_token.clone())?;
                refresh_token
            }
        };

        let refresh_result = self.refresh_access_token(&refresh_token).await;
        let data = match refresh_result {
            Ok(data) => data,
            Err(BankSyncError::Auth(_)) | Err(BankSyncError::NotFound(_)) => {
                let refresh_token = self.new_refresh_token_from_env().await?;
                self.store_refresh_token(&cache_key, refresh_token.clone())?;
                self.refresh_access_token(&refresh_token).await?
            }
            Err(err) => return Err(err),
        };

        let mut cache = AUTH_CACHE
            .lock()
            .map_err(|_| BankSyncError::Provider("GoCardless token cache lock poisoned".into()))?;
        let ttl = data.access_expires.saturating_sub(60);
        let token = data.access.clone();
        let entry = cache.entry(cache_key).or_default();
        entry.access_token = Some(CachedAccessToken {
            value: data.access,
            expires_at: Instant::now() + Duration::from_secs(ttl.max(60)),
        });

        Ok(token)
    }

    fn cache_key(&self) -> String {
        format!("{}:{}", self.base_url, self.secret_id)
    }

    fn cached_refresh_token(&self, cache_key: &str) -> Result<Option<String>, BankSyncError> {
        let cache = AUTH_CACHE
            .lock()
            .map_err(|_| BankSyncError::Provider("GoCardless token cache lock poisoned".into()))?;
        Ok(cache
            .get(cache_key)
            .and_then(|entry| entry.refresh_token.clone()))
    }

    fn store_refresh_token(
        &self,
        cache_key: &str,
        refresh_token: String,
    ) -> Result<(), BankSyncError> {
        let mut cache = AUTH_CACHE
            .lock()
            .map_err(|_| BankSyncError::Provider("GoCardless token cache lock poisoned".into()))?;
        let entry = cache.entry(cache_key.to_string()).or_default();
        entry.refresh_token = Some(refresh_token);
        entry.access_token = None;
        Ok(())
    }

    async fn new_refresh_token_from_env(&self) -> Result<String, BankSyncError> {
        Self::new_refresh_token(
            &self.http,
            &self.base_url,
            &self.secret_id,
            &self.secret_key,
        )
        .await
    }

    async fn refresh_access_token(
        &self,
        refresh_token: &str,
    ) -> Result<TokenRefreshResponse, BankSyncError> {
        let resp = self
            .http
            .post(format!("{}/token/refresh/", self.base_url))
            .json(&TokenRefreshRequest {
                refresh: refresh_token,
            })
            .send()
            .await
            .map_err(|e| BankSyncError::Http(e.to_string()))?;

        let resp = Self::check_response(resp).await?;
        resp.json()
            .await
            .map_err(|e| BankSyncError::Parse(e.to_string()))
    }

    async fn authorized_get<T: for<'de> Deserialize<'de>>(
        &self,
        url: String,
    ) -> Result<T, BankSyncError> {
        let token = self.access_token().await?;
        let resp = self
            .http
            .get(url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| BankSyncError::Http(e.to_string()))?;

        let resp = Self::check_response(resp).await?;
        resp.json()
            .await
            .map_err(|e| BankSyncError::Parse(e.to_string()))
    }

    async fn authorized_post<B: Serialize + ?Sized, T: for<'de> Deserialize<'de>>(
        &self,
        url: String,
        body: &B,
    ) -> Result<T, BankSyncError> {
        let token = self.access_token().await?;
        let resp = self
            .http
            .post(url)
            .bearer_auth(token)
            .json(body)
            .send()
            .await
            .map_err(|e| BankSyncError::Http(e.to_string()))?;

        let resp = Self::check_response(resp).await?;
        resp.json()
            .await
            .map_err(|e| BankSyncError::Parse(e.to_string()))
    }

    async fn authorized_delete(&self, url: String) -> Result<(), BankSyncError> {
        let token = self.access_token().await?;
        let resp = self
            .http
            .delete(url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| BankSyncError::Http(e.to_string()))?;

        Self::check_response(resp).await?;
        Ok(())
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
}

#[derive(Serialize)]
struct TokenNewRequest<'a> {
    secret_id: &'a str,
    secret_key: &'a str,
}

#[derive(Deserialize)]
struct TokenNewResponse {
    refresh: String,
}

#[derive(Serialize)]
struct TokenRefreshRequest<'a> {
    refresh: &'a str,
}

#[derive(Deserialize)]
struct TokenRefreshResponse {
    access: String,
    access_expires: u64,
}

#[derive(Deserialize)]
struct InstitutionEntry {
    id: String,
    name: String,
    #[serde(default)]
    logo: Option<String>,
    #[serde(default)]
    countries: Vec<String>,
}

#[derive(Serialize)]
struct RequisitionRequest<'a> {
    redirect: &'a str,
    institution_id: &'a str,
    reference: &'a str,
}

#[derive(Deserialize)]
struct RequisitionResponse {
    id: String,
    #[serde(default)]
    link: String,
    #[serde(default)]
    accounts: Vec<String>,
}

#[derive(Deserialize)]
struct AccountDetailsResponse {
    account: AccountDetails,
}

#[derive(Deserialize)]
struct AccountDetails {
    #[serde(default, rename = "displayName")]
    display_name: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    iban: Option<String>,
    currency: String,
}

#[derive(Deserialize)]
struct BalancesResponse {
    balances: Vec<BalanceEntry>,
}

#[derive(Deserialize)]
struct BalanceEntry {
    #[serde(rename = "balanceAmount")]
    balance_amount: AmountValue,
    #[serde(rename = "balanceType")]
    balance_type: String,
}

#[derive(Deserialize, Clone)]
struct AmountValue {
    amount: String,
    currency: String,
}

#[derive(Deserialize)]
struct TransactionsResponse {
    transactions: TransactionLists,
}

#[derive(Deserialize)]
struct TransactionLists {
    #[serde(default)]
    booked: Vec<GoCardlessTransaction>,
}

#[derive(Deserialize)]
struct GoCardlessTransaction {
    #[serde(default, rename = "transactionId")]
    transaction_id: Option<String>,
    #[serde(default, rename = "internalTransactionId")]
    internal_transaction_id: Option<String>,
    #[serde(default, rename = "entryReference")]
    entry_reference: Option<String>,
    #[serde(rename = "transactionAmount")]
    transaction_amount: AmountValue,
    #[serde(default, rename = "currencyExchange")]
    currency_exchange: Option<serde_json::Value>,
    #[serde(default, rename = "bookingDate")]
    booking_date: Option<String>,
    #[serde(default, rename = "valueDate")]
    value_date: Option<String>,
    #[serde(default, rename = "remittanceInformationUnstructured")]
    remittance_information_unstructured: Option<String>,
    #[serde(default, rename = "remittanceInformationUnstructuredArray")]
    remittance_information_unstructured_array: Option<Vec<String>>,
    #[serde(default, rename = "additionalInformation")]
    additional_information: Option<String>,
    #[serde(default, rename = "endToEndId")]
    end_to_end_id: Option<String>,
}

impl GoCardlessTransaction {
    fn stable_id(&self) -> Option<String> {
        self.transaction_id
            .clone()
            .or_else(|| self.internal_transaction_id.clone())
            .or_else(|| self.entry_reference.clone())
    }

    fn date(&self) -> Option<NaiveDate> {
        self.booking_date
            .as_deref()
            .or(self.value_date.as_deref())
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
    }

    fn original_purchase(&self, booked_amount: Decimal) -> (Option<Decimal>, Option<String>) {
        let Some(exchange) = self.currency_exchange.as_ref() else {
            return (None, None);
        };
        let instructed = match exchange {
            serde_json::Value::Array(items) => items.iter().find_map(|v| v.get("instructedAmount")),
            serde_json::Value::Object(_) => exchange.get("instructedAmount"),
            _ => None,
        };
        let Some(instructed) = instructed else {
            return (None, None);
        };
        let Ok(instructed) = serde_json::from_value::<AmountValue>(instructed.clone()) else {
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
        if let Some(values) = self.remittance_information_unstructured_array.as_ref() {
            if !values.is_empty() {
                return values.join(" / ");
            }
        }

        self.remittance_information_unstructured
            .clone()
            .or_else(|| self.additional_information.clone())
            .unwrap_or_default()
    }
}

impl BankSyncProvider for GoCardlessProvider {
    fn provider_id(&self) -> &str {
        "gocardless"
    }

    fn display_name(&self) -> &str {
        "GoCardless Bank Account Data"
    }

    async fn list_aspsps(&self, country: Option<&str>) -> Result<Vec<AspspInfo>, BankSyncError> {
        let country = country.ok_or_else(|| {
            BankSyncError::Provider(
                "GoCardless requires a country filter to list institutions".into(),
            )
        })?;

        let entries: Vec<InstitutionEntry> = self
            .authorized_get(format!(
                "{}/institutions/?country={}",
                self.base_url, country
            ))
            .await?;

        Ok(entries
            .into_iter()
            .map(|entry| AspspInfo {
                institution_id: Some(entry.id),
                name: entry.name,
                country: entry
                    .countries
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| country.to_string()),
                logo_url: entry.logo,
            })
            .collect())
    }

    async fn start_authorization(
        &self,
        redirect_url: &str,
        state: &str,
        aspsp_name: &str,
        _aspsp_country: &str,
    ) -> Result<String, BankSyncError> {
        let data: RequisitionResponse = self
            .authorized_post(
                format!("{}/requisitions/", self.base_url),
                &RequisitionRequest {
                    redirect: redirect_url,
                    institution_id: aspsp_name,
                    reference: state,
                },
            )
            .await?;

        Ok(format!("{}|{}", data.id, data.link))
    }

    async fn complete_authorization(
        &self,
        code: &str,
    ) -> Result<(String, Vec<ProviderBankAccount>), BankSyncError> {
        let requisition: RequisitionResponse = self
            .authorized_get(format!("{}/requisitions/{code}/", self.base_url))
            .await?;

        let mut accounts = Vec::new();
        for account_id in requisition.accounts {
            let details: AccountDetailsResponse = self
                .authorized_get(format!("{}/accounts/{account_id}/details/", self.base_url))
                .await?;

            accounts.push(ProviderBankAccount {
                uid: account_id,
                name: details.account.display_name.or(details.account.name),
                iban: details.account.iban,
                currency: details.account.currency,
            });
        }

        Ok((code.to_string(), accounts))
    }

    async fn get_balances(
        &self,
        _session_id: &str,
        account_uid: &str,
    ) -> Result<Vec<ProviderBalance>, BankSyncError> {
        let data: BalancesResponse = self
            .authorized_get(format!(
                "{}/accounts/{account_uid}/balances/",
                self.base_url
            ))
            .await?;

        Ok(data
            .balances
            .into_iter()
            .filter_map(|balance| {
                let amount = Decimal::from_str(&balance.balance_amount.amount).ok()?;
                Some(ProviderBalance {
                    amount,
                    currency: balance.balance_amount.currency,
                    balance_type: balance.balance_type,
                })
            })
            .collect())
    }

    async fn fetch_transactions(
        &self,
        _session_id: &str,
        account_uid: &str,
        since: Option<NaiveDate>,
    ) -> Result<Vec<ProviderTransaction>, BankSyncError> {
        let mut url = format!("{}/accounts/{account_uid}/transactions/", self.base_url);
        if let Some(date) = since {
            url.push_str(&format!("?date_from={}", date.format("%Y-%m-%d")));
        }

        let data: TransactionsResponse = self.authorized_get(url).await?;

        let mut results = Vec::new();
        for txn in data.transactions.booked {
            let Some(date) = txn.date() else {
                continue;
            };
            let Ok(amount) = Decimal::from_str(&txn.transaction_amount.amount) else {
                continue;
            };

            let (original_amount, original_currency) = txn.original_purchase(amount);
            results.push(ProviderTransaction {
                external_id: txn.stable_id(),
                date,
                amount,
                currency: txn.transaction_amount.currency.clone(),
                original_amount,
                original_currency,
                description: txn.description(),
                reference: txn.end_to_end_id,
            });
        }

        Ok(results)
    }

    async fn revoke_session(&self, session_id: &str) -> Result<(), BankSyncError> {
        self.authorized_delete(format!("{}/requisitions/{session_id}/", self.base_url))
            .await
    }
}
