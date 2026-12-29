use crate::{
    components::{
        accounts::form::AccountForm,
        ui::{ButtonLink, Notice, Page},
    },
    layouts::signed_in::use_active_ledger,
    models::account::{Account, CreateAccountRequest},
};
use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
use crate::storage::{accounts::AccountDraft, StorageError};

#[cfg(feature = "server")]
pub(crate) fn account_draft(req: CreateAccountRequest) -> Result<AccountDraft, ServerFnError> {
    AccountDraft::try_from(req).map_err(ServerFnError::new)
}

#[cfg(feature = "server")]
pub(crate) fn account_save_error(err: StorageError) -> ServerFnError {
    match err {
        StorageError::UniqueViolation(_) => {
            ServerFnError::new("An account with that code already exists")
        }
        other => other.into(),
    }
}

#[post("/api/ledgers/:ledger_id/accounts")]
pub async fn create_account(
    ledger_id: Uuid,
    req: CreateAccountRequest,
) -> Result<Account, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_writable_ledger;

        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Editor).await?;

        let draft = account_draft(req)?;

        return storage
            .accounts
            .create(access.ledger_id(), draft)
            .await
            .map_err(account_save_error);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[component]
pub fn NewAccount(ledger_id: Uuid) -> Element {
    let nav = use_navigator();
    let can_write = use_active_ledger().can_write(ledger_id);
    let new_name = use_signal(String::new);
    let new_code = use_signal(String::new);
    let new_type = use_signal(|| crate::models::account::AccountType::Asset);
    let new_desc = use_signal(String::new);
    let mut form_error = use_signal(|| None::<String>);
    let mut submitting = use_signal(|| false);

    if !can_write {
        return rsx! {
            Page {
                Notice { "You have read-only access to this ledger." }
                ButtonLink { to: crate::Route::Accounts { ledger_id }, "Back to accounts" }
            }
        };
    }

    let handle_create = move |e: Event<FormData>| {
        e.prevent_default();
        async move {
            submitting.set(true);
            form_error.set(None);

            let req = CreateAccountRequest {
                name: new_name(),
                code: {
                    let code = new_code();
                    if code.trim().is_empty() {
                        None
                    } else {
                        Some(code)
                    }
                },
                account_type: new_type(),
                description: {
                    let desc = new_desc();
                    if desc.trim().is_empty() {
                        None
                    } else {
                        Some(desc)
                    }
                },
            };

            match create_account(ledger_id, req).await {
                Ok(_) => {
                    let _ = nav.push(crate::Route::Accounts { ledger_id });
                }
                Err(e) => form_error.set(Some(e.to_string())),
            }

            submitting.set(false);
        }
    };

    rsx! {
        AccountForm {
            heading: "Add an account".to_string(),
            subtitle: "Use clear codes and descriptions to keep reporting tidy later.".to_string(),
            submit_label: "Add account".to_string(),
            submitting_label: "Adding account...".to_string(),
            name: new_name,
            code: new_code,
            account_type: new_type,
            description: new_desc,
            form_error,
            submitting,
            onsubmit: handle_create,
        }
    }
}
