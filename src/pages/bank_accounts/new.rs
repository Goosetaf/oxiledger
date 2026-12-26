use dioxus::prelude::*;
use uuid::Uuid;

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
            models::ledger::LedgerRole,
            server::auth::default_ledger_access,
            storage::{
                bank_accounts::{BankAccountAssignmentTarget, BankAccountDetails},
                currencies::validate_currency_code,
            },
        };

        let (storage, access) = default_ledger_access(LedgerRole::Editor).await?;

        let name_trimmed = name.trim().to_string();
        if name_trimmed.is_empty() {
            return Err(ServerFnError::new("Account name is required"));
        }

        let currency_code =
            validate_currency_code(storage.currencies.as_ref(), &currency, "Currency")
                .await
                .map_err(ServerFnError::new)?;

        let assignment = internal_account_id.map(|internal_account_id| {
            BankAccountAssignmentTarget {
                ledger_id: access.ledger_id(),
                internal_account_id,
            }
        });

        let details = BankAccountDetails {
            name: name_trimmed,
            iban: iban.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            currency: currency_code,
            assignment,
        };

        return Ok(storage
            .bank_accounts
            .create_manual(access.user_id(), details)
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
