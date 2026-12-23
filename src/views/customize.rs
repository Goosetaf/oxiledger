use crate::{
    components::{button::Button, currency_datalist::CurrencyInput},
    models::currency::LedgerCurrencySettings,
    navigation::{Destination, NavPreferences, SHORTCUT_SLOTS},
    preferences::use_preferences,
};
use dioxus::prelude::*;
use dioxus_free_icons::{
    icons::ld_icons::{LdChevronDown, LdChevronUp, LdEye, LdEyeOff, LdPlus},
    Icon,
};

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
pub fn Customize() -> Element {
    let store = use_preferences();
    let navigation = store.get().navigation;
    let shown = navigation.shown();

    rsx! {
        div { class: "app-container",
            div { class: "page-stack",
                div { class: "section-header",
                    h1 { class: "section-title", "Customize" }
                }

                if let Some(err) = store.save_error() {
                    div { class: "message message-error", "Not saved, so the change was undone: {err}" }
                }

                LedgerCurrencyCard {}

                section { class: "section-card",
                    div { class: "pref-header",
                        h2 { class: "section-title", "Navigation" }
                        button {
                            class: "btn btn-secondary btn-sm",
                            r#type: "button",
                            "aria-label": "Reset navigation",
                            disabled: navigation == NavPreferences::default(),
                            onclick: move |_| {
                                let mut next = store.get();
                                next.navigation = NavPreferences::default();
                                store.set(next);
                            },
                            "Reset"
                        }
                    }

                    div { class: "pref-group",
                        h3 { class: "field-label", "Phone tab bar" }
                        div { class: "slot-bar",
                            for slot in 0..SHORTCUT_SLOTS {
                                ShortcutSlot { key: "{slot}", slot }
                            }
                        }
                    }

                    div { class: "pref-group",
                        h3 { class: "field-label", "Menu" }
                        ol { class: "pref-list",
                            for destination in shown.iter().copied() {
                                DestinationRow {
                                    key: "{destination:?}",
                                    destination,
                                    first: shown.first() == Some(&destination),
                                    last: shown.last() == Some(&destination),
                                }
                            }
                        }
                    }

                    if !navigation.hidden().is_empty() {
                        div { class: "pref-group",
                            h3 { class: "field-label", "Hidden" }
                            ul { class: "pref-list",
                                for destination in navigation.hidden().iter().copied() {
                                    DestinationRow {
                                        key: "{destination:?}",
                                        destination,
                                        hidden: true,
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn LedgerCurrencyCard() -> Element {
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
        section { class: "section-card",
            div { class: "pref-header",
                h2 { class: "section-title", "Ledger currency" }
            }

            if let Some(err) = load_error {
                div { class: "message message-error", "Failed to load ledger currency: {err}" }
            } else if !initialized() {
                div { class: "message message-info", "Loading ledger currency..." }
            } else {
                if let Some(err) = error_msg() {
                    div { class: "message message-error", "{err}" }
                }
                if saved_msg() {
                    div { class: "message message-success", "Ledger currency updated to {saved_currency()}." }
                }

                form { class: "pref-group", onsubmit: on_submit,
                    div { class: "field-block",
                        label {
                            class: "field-label",
                            r#for: "ledger-currency",
                            "Currency"
                        }
                        CurrencyInput {
                            id: "ledger-currency",
                            value: currency,
                            disabled: locked() || saving(),
                        }
                        if locked() {
                            span { class: "field-note",
                                "Locked because this ledger already has transactions."
                            }
                        } else {
                            span { class: "field-note",
                                "Used for all journal entries in this ledger. Can be changed until your first transaction is posted."
                            }
                        }
                    }

                    if !locked() {
                        div { style: "margin-top: 0.75rem;",
                            Button {
                                class: "btn btn-primary btn-sm".to_string(),
                                r#type: "submit".to_string(),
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
}

#[component]
fn ShortcutSlot(slot: usize) -> Element {
    let store = use_preferences();
    let navigation = store.get().navigation;
    let chosen = navigation.shortcuts().get(slot).copied();
    // Slots fill from the left
    let reachable = slot <= navigation.shortcuts().len();

    rsx! {
        label { class: if chosen.is_some() { "slot" } else { "slot is-empty" },
            if let Some(destination) = chosen {
                {(destination.info().icon)()}
                span { class: "slot-label", "{destination.info().short_label}" }
            } else if reachable {
                Icon { class: "icon", icon: LdPlus }
            }
            select {
                class: "slot-select",
                "aria-label": "Tab bar slot {slot + 1}",
                disabled: !reachable,
                onchange: move |event| {
                    let choice = event
                        .value()
                        .parse::<usize>()
                        .ok()
                        .and_then(|index| Destination::ALL.get(index).copied());
                    let mut next = store.get();
                    next.navigation.set_shortcut(slot, choice);
                    store.set(next);
                },
                option { value: "", selected: chosen.is_none(), "Empty" }
                for (index , destination) in Destination::ALL.iter().copied().enumerate() {
                    // Free slots only offer what isn't in the bar yet
                    if navigation.shown().contains(&destination)
                        && (chosen.is_some() || !navigation.shortcuts().contains(&destination))
                    {
                        option {
                            value: "{index}",
                            selected: chosen == Some(destination),
                            "{destination.info().label}"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn DestinationRow(
    destination: Destination,
    #[props(default)] hidden: bool,
    #[props(default)] first: bool,
    #[props(default)] last: bool,
) -> Element {
    let store = use_preferences();
    let info = destination.info();

    let edit = move |change: fn(&mut NavPreferences, Destination)| {
        let mut next = store.get();
        change(&mut next.navigation, destination);
        store.set(next);
    };

    rsx! {
        li { class: if hidden { "pref-row is-hidden" } else { "pref-row" },
            {(info.icon)()}
            span { class: "pref-label", "{info.label}" }
            div { class: "pref-actions",
                if hidden {
                    button {
                        class: "btn btn-icon",
                        r#type: "button",
                        "aria-label": "Show {info.label}",
                        onclick: move |_| edit(NavPreferences::show),
                        Icon { class: "icon", icon: LdEyeOff }
                    }
                } else {
                    button {
                        class: "btn btn-icon",
                        r#type: "button",
                        "aria-label": "Move {info.label} up",
                        disabled: first,
                        onclick: move |_| edit(NavPreferences::move_earlier),
                        Icon { class: "icon", icon: LdChevronUp }
                    }
                    button {
                        class: "btn btn-icon",
                        r#type: "button",
                        "aria-label": "Move {info.label} down",
                        disabled: last,
                        onclick: move |_| edit(NavPreferences::move_later),
                        Icon { class: "icon", icon: LdChevronDown }
                    }
                    button {
                        class: "btn btn-icon",
                        r#type: "button",
                        "aria-label": "Hide {info.label}",
                        onclick: move |_| edit(NavPreferences::hide),
                        Icon { class: "icon", icon: LdEye }
                    }
                }
            }
        }
    }
}
