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
        use crate::{
            models::ledger::LedgerRole,
            server::auth::{auth_context, require_writable_ledger},
            storage::{
                bank_accounts::{BankAccountAssignmentTarget, BankAccountDetails},
                currencies::validate_currency_code,
            },
        };

        let (storage, user_id, assignment) = match (ledger_id, internal_account_id) {
            (Some(ledger_id), Some(internal_account_id)) => {
                let (storage, access) =
                    require_writable_ledger(ledger_id, LedgerRole::Editor).await?;
                (
                    storage,
                    access.user_id(),
                    Some(BankAccountAssignmentTarget {
                        ledger_id: access.ledger_id(),
                        internal_account_id,
                    }),
                )
            }
            (None, None) => {
                let (storage, user_id) = auth_context().await?;
                (storage, user_id, None)
            }
            _ => {
                return Err(ServerFnError::new(
                    "Both ledger and ledger account are required to assign a bank account",
                ));
            }
        };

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
