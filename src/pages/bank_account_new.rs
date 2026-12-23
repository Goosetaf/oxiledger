use dioxus::prelude::*;
use uuid::Uuid;

/// Server function: create a manual bank account (no external provider).
#[post("/api/bank-accounts/manual")]
pub async fn create_manual_bank_account(
    name: String,
    iban: Option<String>,
    currency: String,
    internal_account_id: Option<Uuid>,
) -> Result<Uuid, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{
            server::auth::{extract_context, require_auth},
            storage::{bank_accounts::BankAccountDetails, currencies::validate_currency_code},
        };

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        let name_trimmed = name.trim().to_string();
        if name_trimmed.is_empty() {
            return Err(ServerFnError::new("Account name is required"));
        }

        let currency_code =
            validate_currency_code(storage.currencies.as_ref(), &currency, "Currency")
                .await
                .map_err(ServerFnError::new)?;

        // Verify the selected ledger account belongs to this user (only when provided).
        if let Some(account_id) = internal_account_id {
            if storage.accounts.find(user_id, account_id).await?.is_none() {
                return Err(ServerFnError::new("Ledger account not found"));
            }
        }

        let details = BankAccountDetails {
            name: name_trimmed,
            iban: iban.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            currency: currency_code,
            internal_account_id,
        };

        return Ok(storage
            .bank_accounts
            .create_manual(user_id, details)
            .await?);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[component]
pub fn NewBankAccount() -> Element {
    rsx! {
        crate::pages::bank_connect::BankConnect { source_id: None }
    }
}
