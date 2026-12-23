use async_trait::async_trait;
use uuid::Uuid;

use super::{StorageError, StorageResult};
use crate::models::currency::{normalize_currency_code, Currency, LedgerCurrencySettings};

#[async_trait]
pub trait CurrencyRepository: Send + Sync {
    async fn list_active(&self) -> StorageResult<Vec<Currency>>;

    async fn find(&self, code: &str) -> StorageResult<Option<Currency>>;

    async fn for_user(&self, user_id: Uuid) -> StorageResult<String>;

    async fn user_settings(&self, user_id: Uuid) -> StorageResult<LedgerCurrencySettings>;

    async fn set_for_user(&self, user_id: Uuid, code: &str) -> StorageResult<()>;
}

pub async fn validate_currency_code(
    repo: &dyn CurrencyRepository,
    raw: &str,
    label: &str,
) -> Result<String, String> {
    let code = normalize_currency_code(raw)
        .ok_or_else(|| format!("{label} must be a 3-letter ISO code"))?;
    match repo.find(&code).await {
        Ok(Some(_)) => Ok(code),
        Ok(None) => Err(format!(
            "Unsupported {} '{code}'",
            label.to_ascii_lowercase()
        )),
        Err(StorageError::Other(msg)) => Err(msg),
        Err(err) => Err(err.to_string()),
    }
}
