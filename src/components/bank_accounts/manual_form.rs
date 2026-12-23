use crate::components::{
    currency::input::CurrencyInput,
    ui::{Button, Field, Input, Notice, Select, Tone},
};
use crate::models::{account::Account, currency::DEFAULT_CURRENCY};
use dioxus::prelude::*;
use uuid::Uuid;

#[derive(Clone, PartialEq)]
pub struct ManualBankAccountFields {
    pub name: String,
    pub iban: Option<String>,
    pub currency: String,
    pub internal_account_id: Option<Uuid>,
}

#[component]
pub fn ManualBankAccountForm(
    internal_accounts: Vec<Account>,
    submitting: bool,
    onsubmit: EventHandler<ManualBankAccountFields>,
) -> Element {
    let mut name = use_signal(String::new);
    let mut iban = use_signal(String::new);
    let currency = use_signal(|| DEFAULT_CURRENCY.to_string());
    let mut internal_account_id_str = use_signal(String::new);
    let mut local_error = use_signal(|| None::<String>);

    let handle_submit = move |e: Event<FormData>| {
        e.prevent_default();
        local_error.set(None);

        let internal_account_id = if internal_account_id_str().is_empty() {
            None
        } else {
            match Uuid::parse_str(&internal_account_id_str()) {
                Ok(id) => Some(id),
                Err(_) => {
                    local_error.set(Some("Invalid ledger account selection.".to_string()));
                    return;
                }
            }
        };

        onsubmit.call(ManualBankAccountFields {
            name: name(),
            iban: {
                let value = iban();
                if value.trim().is_empty() {
                    None
                } else {
                    Some(value)
                }
            },
            currency: currency(),
            internal_account_id,
        });
    };

    rsx! {
        if let Some(err) = local_error() {
            Notice { tone: Tone::Error, "{err}" }
        }

        form { class: "flex flex-col gap-4", onsubmit: handle_submit,

            div { class: "grid gap-4 tablet:grid-cols-2",
                Field { label: "Account name", r#for: "ba-name",
                    Input {
                        id: "ba-name",
                        placeholder: "e.g. Main Checking",
                        required: true,
                        value: name,
                        oninput: move |value| name.set(value),
                    }
                }
                Field { label: "Currency", r#for: "ba-currency",
                    CurrencyInput { id: "ba-currency", value: currency }
                }
                Field { label: "IBAN (optional)", r#for: "ba-iban",
                    Input {
                        id: "ba-iban",
                        placeholder: "e.g. FI21 1234 5600 0007 85",
                        value: iban,
                        oninput: move |value| iban.set(value),
                    }
                }
                Field { label: "Ledger account (optional)", r#for: "ba-account",
                    Select {
                        id: "ba-account",
                        onchange: move |value| internal_account_id_str.set(value),
                        option {
                            value: "",
                            selected: internal_account_id_str().is_empty(),
                            "No linked account"
                        }
                        for acc in internal_accounts.iter() {
                            option {
                                value: "{acc.id}",
                                selected: internal_account_id_str() == acc.id.to_string(),
                                {
                                    match acc.code.as_deref() {
                                        Some(code) => format!("{} - {}", code, acc.name),
                                        None => acc.name.clone(),
                                    }
                                }
                            }
                        }
                    }
                }
            }

            div { class: "flex flex-wrap items-center justify-end gap-3",
                Button {
                    r#type: "submit",
                    disabled: submitting,
                    if submitting {
                        "Saving..."
                    } else {
                        "Save manual account"
                    }
                }
            }
        }
    }
}
