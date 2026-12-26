use crate::components::{
    currency::input::CurrencyInput,
    ui::{button, Button, ButtonLink, Card, Field, Input, Notice, Page, PageHeader, Tone},
};
use crate::models::bank_sync::BankAccountRecord;
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/bank-accounts/:id/edit")]
async fn get_bank_account_for_edit(id: Uuid) -> Result<BankAccountRecord, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        return storage
            .bank_accounts
            .find(user_id, id)
            .await?
            .ok_or_else(|| ServerFnError::new("Bank account not found"));
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/bank-accounts/:id/edit")]
async fn update_bank_account(
    id: Uuid,
    name: String,
    iban: Option<String>,
    ledger_id: Option<Uuid>,
    internal_account_id: Option<Uuid>,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::storage::bank_accounts::BankAccountUpdate;

        let (storage, user_id) = crate::server::auth::auth_context().await?;
        let existing = storage
            .bank_accounts
            .find(user_id, id)
            .await?
            .ok_or_else(|| ServerFnError::new("Bank account not found"))?;
        let assignment = super::resolve_assignment_target(
            &storage,
            user_id,
            ledger_id,
            internal_account_id,
            existing.assignment.as_ref(),
        )
        .await?;

        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err(ServerFnError::new("Bank account name cannot be empty"));
        }

        let details = BankAccountUpdate {
            name: trimmed_name.to_string(),
            iban: iban
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string),
            assignment,
        };

        if !storage.bank_accounts.update(user_id, id, details).await? {
            return Err(ServerFnError::new("Bank account not found"));
        }
    }

    Ok(())
}

#[component]
pub fn BankAccountEdit(id: Uuid) -> Element {
    let account_resource = use_server_future(use_reactive!(|id| get_bank_account_for_edit(id)))?;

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
                    Notice { "Loading bank account..." }
                }
            };
        }
    };

    rsx! {
        BankAccountEditForm { key: "{id}", id, account }
    }
}

#[component]
fn BankAccountEditForm(id: Uuid, account: BankAccountRecord) -> Element {
    let nav = use_navigator();

    let current_assignment = account.assignment.clone();
    let current_ledger_str = current_assignment
        .as_ref()
        .map(|a| a.ledger_id.to_string())
        .unwrap_or_default();
    let current_account_str = current_assignment
        .as_ref()
        .map(|a| a.internal_account_id.to_string())
        .unwrap_or_default();

    let mut name = use_signal(|| account.name.clone().unwrap_or_default());
    let mut iban = use_signal(|| account.iban.clone().unwrap_or_default());
    let currency = use_signal(|| account.currency.clone());
    let mut ledger_id = use_signal(|| current_ledger_str.clone());
    let mut internal_account_id = use_signal(|| current_account_str.clone());
    let mut form_error = use_signal(|| None::<String>);
    let mut submitting = use_signal(|| false);

    let handle_submit = move |event: Event<FormData>| {
        event.prevent_default();
        async move {
            submitting.set(true);
            form_error.set(None);

            let (selected_ledger, selected_internal_account) =
                match super::parse_assignment_selection(&ledger_id(), &internal_account_id()) {
                    Ok(selection) => selection,
                    Err(err) => {
                        form_error.set(Some(err));
                        submitting.set(false);
                        return;
                    }
                };

            let iban_value = {
                let value = iban();
                if value.trim().is_empty() {
                    None
                } else {
                    Some(value)
                }
            };

            match update_bank_account(
                id,
                name(),
                iban_value,
                selected_ledger,
                selected_internal_account,
            )
            .await
            {
                Ok(_) => {
                    let _ = nav.push(crate::Route::BankAccountDetail { id });
                }
                Err(err) => form_error.set(Some(err.to_string())),
            }

            submitting.set(false);
        }
    };

    let button_label = if submitting() {
        "Saving changes..."
    } else {
        "Save changes"
    };

    let reassignment_changed = current_assignment.is_some()
        && (ledger_id() != current_ledger_str || internal_account_id() != current_account_str);

    rsx! {
        Page {
            PageHeader {
                title: "Edit bank account",
                subtitle: "Update bank account details and choose which ledger receives synced transactions.",
            }

            Card {
                if let Some(err) = form_error() {
                    Notice { tone: Tone::Error, "{err}" }
                }

                form { class: "flex flex-col gap-4", onsubmit: handle_submit,
                    div { class: "grid gap-4 tablet:grid-cols-2",
                        Field { label: "Name", r#for: "bank-account-name",
                            Input {
                                id: "bank-account-name",
                                value: name,
                                oninput: move |value| name.set(value),
                                required: true,
                            }
                        }

                        Field { label: "Currency", r#for: "bank-account-currency",
                            CurrencyInput {
                                id: "bank-account-currency",
                                value: currency,
                                disabled: true,
                            }
                        }

                        Field { label: "IBAN", r#for: "bank-account-iban",
                            Input {
                                id: "bank-account-iban",
                                value: iban,
                                oninput: move |value| iban.set(value),
                            }
                        }
                    }

                    div { class: "grid gap-4 tablet:grid-cols-2",
                        super::AssignmentFields {
                            id_prefix: "bank-account".to_string(),
                            currency: currency(),
                            ledger_id: ledger_id(),
                            internal_account_id: internal_account_id(),
                            current_assignment: current_assignment.clone(),
                            on_ledger_change: move |value: String| {
                                if !current_ledger_str.is_empty() && value == current_ledger_str {
                                    internal_account_id.set(current_account_str.clone());
                                } else {
                                    internal_account_id.set(String::new());
                                }
                                ledger_id.set(value);
                            },
                            on_account_change: move |value| internal_account_id.set(value),
                        }
                    }

                    if reassignment_changed {
                        Notice {
                            "Changing the assignment only affects future synced transactions. Previously imported transactions stay in their original ledger."
                        }
                    }

                    div { class: "flex flex-wrap items-center justify-end gap-3",
                        ButtonLink {
                            kind: button::Kind::Secondary,
                            to: crate::Route::BankAccountDetail {
                                id,
                            },
                            "Cancel"
                        }
                        Button {
                            r#type: "submit",
                            disabled: submitting(),
                            "{button_label}"
                        }
                    }
                }
            }
        }
    }
}
