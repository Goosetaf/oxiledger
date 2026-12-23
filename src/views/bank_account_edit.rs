use crate::components::{
    button::{self, Button, ButtonLink},
    card::Card,
    currency_datalist::CurrencyInput,
    form::{Field, Input, Select},
    layout::{self, Notice, Page, PageHeader},
};
use crate::{models::account::Account, models::bank_sync::BankAccountRecord};
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/bank-accounts/:id/edit")]
async fn get_bank_account_for_edit(id: Uuid) -> Result<BankAccountRecord, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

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
    currency: String,
    internal_account_id: Option<Uuid>,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{
            server::auth::{extract_context, require_auth},
            storage::{bank_accounts::BankAccountDetails, currencies::validate_currency_code},
        };

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err(ServerFnError::new("Bank account name cannot be empty"));
        }

        let currency_code =
            validate_currency_code(storage.currencies.as_ref(), &currency, "Currency")
                .await
                .map_err(ServerFnError::new)?;

        if let Some(account_id) = internal_account_id {
            if storage.accounts.find(user_id, account_id).await?.is_none() {
                return Err(ServerFnError::new("Ledger account not found"));
            }
        }

        let details = BankAccountDetails {
            name: trimmed_name.to_string(),
            iban: iban
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string),
            currency: currency_code,
            internal_account_id,
        };

        if !storage.bank_accounts.update(user_id, id, details).await? {
            return Err(ServerFnError::new("Bank account not found"));
        }
    }

    Ok(())
}

#[component]
pub fn BankAccountEdit(id: Uuid) -> Element {
    let nav = use_navigator();
    let account_resource = use_server_future(move || get_bank_account_for_edit(id))?;
    let internal_accounts_resource = use_loader(crate::views::transactions::list_accounts_for_txn)?;

    let account = match account_resource() {
        Some(Ok(account)) => account,
        Some(Err(err)) => {
            return rsx! {
                Page {
                    Notice { tone: layout::Tone::Error, "{err}" }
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

    let internal_accounts: Vec<Account> = internal_accounts_resource.read().clone();
    let mut name = use_signal(|| account.name.clone().unwrap_or_default());
    let mut iban = use_signal(|| account.iban.clone().unwrap_or_default());
    let currency = use_signal(|| account.currency.clone());
    let mut internal_account_id = use_signal(|| {
        account
            .internal_account_id
            .map(|id| id.to_string())
            .unwrap_or_default()
    });
    let mut form_error = use_signal(|| None::<String>);
    let mut submitting = use_signal(|| false);

    let handle_submit = move |event: Event<FormData>| {
        event.prevent_default();
        let nav = nav.clone();
        async move {
            submitting.set(true);
            form_error.set(None);

            let selected_internal_account = if internal_account_id().trim().is_empty() {
                None
            } else {
                match Uuid::parse_str(&internal_account_id()) {
                    Ok(value) => Some(value),
                    Err(_) => {
                        form_error.set(Some("Invalid ledger account selection".to_string()));
                        submitting.set(false);
                        return;
                    }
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
                currency(),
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

    rsx! {
        Page {
            PageHeader {
                title: "Edit bank account",
                subtitle: "Update the imported bank account details and linked ledger account.",
            }

            Card {
                if let Some(err) = form_error() {
                    Notice { tone: layout::Tone::Error, "{err}" }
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
                            CurrencyInput { id: "bank-account-currency", value: currency }
                        }
                    }

                    div { class: "grid gap-4 tablet:grid-cols-2",
                        Field { label: "IBAN", r#for: "bank-account-iban",
                            Input {
                                id: "bank-account-iban",
                                value: iban,
                                oninput: move |value| iban.set(value),
                            }
                        }

                        Field { label: "Linked ledger account", r#for: "bank-account-linked-account",
                            Select {
                                id: "bank-account-linked-account",
                                value: internal_account_id,
                                onchange: move |value| internal_account_id.set(value),
                                option {
                                    value: "",
                                    selected: internal_account_id().is_empty(),
                                    "No linked account"
                                }
                                for account in internal_accounts.iter() {
                                    option {
                                        value: "{account.id}",
                                        selected: internal_account_id() == account.id.to_string(),
                                        {
                                            match account.code.as_deref() {
                                                Some(code) => format!("{} - {}", code, account.name),
                                                None => account.name.clone(),
                                            }
                                        }
                                    }
                                }
                            }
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
