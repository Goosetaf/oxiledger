use crate::components::ui::{ButtonLink, Notice, Page, Tone};
use crate::{
    components::accounts::form::AccountForm,
    layouts::signed_in::use_active_ledger,
    models::account::{Account, CreateAccountRequest},
};
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/ledgers/:ledger_id/accounts/:id")]
async fn get_account(ledger_id: Uuid, id: Uuid) -> Result<Account, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;

        return storage
            .accounts
            .find(access.ledger_id(), id)
            .await?
            .ok_or_else(|| ServerFnError::new("Account not found"));
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/accounts/:id")]
async fn update_account(
    ledger_id: Uuid,
    id: Uuid,
    req: CreateAccountRequest,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{
            models::ledger::LedgerRole,
            pages::accounts::new::{account_draft, account_save_error},
            server::auth::require_writable_ledger,
        };

        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Editor).await?;

        let draft = account_draft(req)?;

        let updated = storage
            .accounts
            .update(access.ledger_id(), id, draft)
            .await
            .map_err(account_save_error)?;

        if !updated {
            return Err(ServerFnError::new("Account not found"));
        }
    }

    Ok(())
}

#[component]
pub fn EditAccount(ledger_id: Uuid, id: Uuid) -> Element {
    if !use_active_ledger().can_write(ledger_id) {
        return rsx! {
            Page {
                Notice { "You have read-only access to this ledger." }
                ButtonLink { to: crate::Route::Accounts { ledger_id }, "Back to accounts" }
            }
        };
    }

    rsx! {
        EditAccountLoader { key: "{ledger_id}-{id}", ledger_id, id }
    }
}

#[component]
fn EditAccountLoader(ledger_id: Uuid, id: Uuid) -> Element {
    let account_resource =
        use_server_future(use_reactive!(|(ledger_id, id)| get_account(ledger_id, id)))?;

    let account = match account_resource() {
        Some(Ok(account)) => account,
        Some(Err(err)) => {
            return rsx! {
                Page {
                    Notice { tone: Tone::Error, "{err}" }
                }
            };
        }
        None => {
            return rsx! {
                Page {
                    Notice { "Loading account..." }
                }
            };
        }
    };

    rsx! {
        EditAccountForm { key: "{ledger_id}-{id}", ledger_id, id, account }
    }
}

#[component]
fn EditAccountForm(ledger_id: Uuid, id: Uuid, account: Account) -> Element {
    let nav = use_navigator();

    let name = use_signal(|| account.name.clone());
    let code = use_signal(|| account.code.clone().unwrap_or_default());
    let account_type = use_signal(|| account.account_type);
    let description = use_signal(|| account.description.clone().unwrap_or_default());
    let mut form_error = use_signal(|| None::<String>);
    let mut submitting = use_signal(|| false);

    let handle_submit = move |e: Event<FormData>| {
        e.prevent_default();
        async move {
            submitting.set(true);
            form_error.set(None);

            let req = CreateAccountRequest {
                name: name(),
                code: {
                    let value = code();
                    if value.trim().is_empty() {
                        None
                    } else {
                        Some(value)
                    }
                },
                account_type: account_type(),
                description: {
                    let value = description();
                    if value.trim().is_empty() {
                        None
                    } else {
                        Some(value)
                    }
                },
            };

            match update_account(ledger_id, id, req).await {
                Ok(_) => {
                    let _ = nav.push(crate::Route::Accounts { ledger_id });
                }
                Err(err) => form_error.set(Some(err.to_string())),
            }

            submitting.set(false);
        }
    };

    rsx! {
        AccountForm {
            heading: "Edit account".to_string(),
            subtitle: "Update the account details used throughout your chart of accounts.".to_string(),
            submit_label: "Save changes".to_string(),
            submitting_label: "Saving changes...".to_string(),
            name,
            code,
            account_type,
            description,
            form_error,
            submitting,
            onsubmit: handle_submit,
        }
    }
}
