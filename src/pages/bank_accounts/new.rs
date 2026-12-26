use dioxus::prelude::*;
use uuid::Uuid;

#[post("/api/bank-accounts/manual")]
pub async fn create_manual_bank_account(
    name: String,
    iban: Option<String>,
    currency: String,
    ledger_id: Option<Uuid>,
    internal_account_id: Option<Uuid>,
) -> Result<Uuid, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::storage::{
            bank_accounts::BankAccountDetails, currencies::validate_currency_code,
        };

        let (storage, user_id) = crate::server::auth::auth_context().await?;
        let assignment =
            super::resolve_assignment_target(&storage, user_id, ledger_id, internal_account_id, None)
                .await?;

        let name_trimmed = name.trim().to_string();
        if name_trimmed.is_empty() {
            return Err(ServerFnError::new("Account name is required"));
        }

        let currency_code =
            validate_currency_code(storage.currencies.as_ref(), &currency, "Currency")
                .await
                .map_err(ServerFnError::new)?;

        let details = BankAccountDetails {
            name: name_trimmed,
            iban: iban.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            currency: currency_code,
            assignment,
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
        super::connect::BankConnect { source_id: None }
    }
}
