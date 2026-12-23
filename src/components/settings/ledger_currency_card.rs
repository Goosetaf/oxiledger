use crate::components::{
    currency::input::CurrencyInput,
    ui::{button, Button, Card, Field, Notice, Tone},
};
use crate::models::currency::LedgerCurrencySettings;
use dioxus::prelude::*;

#[get("/api/settings/currency")]
pub async fn get_ledger_currency_settings() -> Result<LedgerCurrencySettings, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;
        return Ok(storage.currencies.user_settings(user_id).await?);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/settings/currency")]
pub async fn update_ledger_currency(currency: String) -> Result<String, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::currency::normalize_currency_code;
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;
        let normalized = normalize_currency_code(&currency)
            .ok_or_else(|| ServerFnError::new("Currency must be a 3-letter ISO code"))?;
        storage
            .currencies
            .set_for_user(user_id, &normalized)
            .await
            .map_err(|err| ServerFnError::new(err.to_string()))?;
        return Ok(normalized);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[component]
pub fn LedgerCurrencyCard() -> Element {
    let settings_resource = use_server_future(get_ledger_currency_settings)?;
    let mut currency = use_signal(String::new);
    let mut saved_currency = use_signal(String::new);
    let mut locked = use_signal(|| false);
    let mut initialized = use_signal(|| false);
    let mut saving = use_signal(|| false);
    let mut error_msg = use_signal(|| None::<String>);
    let mut saved_msg = use_signal(|| false);

    if let Some(Ok(settings)) = settings_resource.read().as_ref() {
        if !initialized() {
            currency.set(settings.currency.clone());
            saved_currency.set(settings.currency.clone());
            locked.set(settings.locked);
            initialized.set(true);
        }
    }

    let load_error = match settings_resource.read().as_ref() {
        Some(Err(err)) => Some(err.to_string()),
        _ => None,
    };

    let unchanged = currency().trim().eq_ignore_ascii_case(&saved_currency());

    let on_submit = move |event: Event<FormData>| {
        event.prevent_default();
        if locked() || saving() {
            return;
        }
        let next_currency = currency();
        error_msg.set(None);
        saved_msg.set(false);
        saving.set(true);

        spawn(async move {
            match update_ledger_currency(next_currency).await {
                Ok(updated) => {
                    currency.set(updated.clone());
                    saved_currency.set(updated);
                    saved_msg.set(true);
                }
                Err(err) => {
                    error_msg.set(Some(err.to_string()));
                }
            }
            saving.set(false);
        });
    };

    rsx! {
        Card { title: "Ledger currency",
            if let Some(err) = load_error {
                Notice { tone: Tone::Error, "Failed to load ledger currency: {err}" }
            } else if !initialized() {
                Notice { tone: Tone::Info, "Loading ledger currency..." }
            } else {
                if let Some(err) = error_msg() {
                    Notice { tone: Tone::Error, "{err}" }
                }
                if saved_msg() {
                    Notice { tone: Tone::Success, "Ledger currency updated to {saved_currency()}." }
                }

                form { class: "flex flex-col items-start gap-3", onsubmit: on_submit,
                    Field { label: "Currency", r#for: "ledger-currency",
                        CurrencyInput {
                            id: "ledger-currency",
                            value: currency,
                            disabled: locked() || saving(),
                        }
                        if locked() {
                            span { class: "text-sm text-t3",
                                "Locked because this ledger already has transactions."
                            }
                        } else {
                            span { class: "text-sm text-t3",
                                "Used for all journal entries in this ledger. Can be changed until your first transaction is posted."
                            }
                        }
                    }

                    if !locked() {
                        Button {
                            size: button::Size::Small,
                            r#type: "submit",
                            disabled: saving() || unchanged,
                            if saving() {
                                "Saving..."
                            } else {
                                "Save currency"
                            }
                        }
                    }
                }
            }
        }
    }
}
