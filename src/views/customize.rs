use crate::components::{
    button::{self, Button},
    card::Card,
    layout::{self, Heading, Notice, Page, PageHeader},
};
use crate::{
    components::{currency_datalist::CurrencyInput, form::Field},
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
        Page {
            PageHeader { title: "Customize" }

            if let Some(err) = store.save_error() {
                Notice { tone: layout::Tone::Error, "Not saved, so the change was undone: {err}" }
            }

            LedgerCurrencyCard {}

            Card {
                div { class: "flex items-center justify-between gap-3",
                    Heading { "Navigation" }
                    Button {
                        kind: button::Kind::Secondary,
                        size: button::Size::Small,
                        aria_label: "Reset navigation",
                        disabled: navigation == NavPreferences::default(),
                        onclick: move |_| {
                            let mut next = store.get();
                            next.navigation = NavPreferences::default();
                            store.set(next);
                        },
                        "Reset"
                    }
                }

                div { class: "flex flex-col gap-2",
                    h3 { class: "text-sm font-medium text-t2", "Phone tab bar" }
                    div { class: "grid grid-cols-3 divide-x divide-line rounded-md border border-line bg-s2",
                        for slot in 0..SHORTCUT_SLOTS {
                            ShortcutSlot { key: "{slot}", slot }
                        }
                    }
                }

                div { class: "flex flex-col gap-2",
                    h3 { class: "text-sm font-medium text-t2", "Menu" }
                    ol { class: "rounded-md border border-line divide-y divide-line",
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
                    div { class: "flex flex-col gap-2",
                        h3 { class: "text-sm font-medium text-t2", "Hidden" }
                        ul { class: "rounded-md border border-line divide-y divide-line",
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
        Card { title: "Ledger currency",
            if let Some(err) = load_error {
                Notice { tone: layout::Tone::Error, "Failed to load ledger currency: {err}" }
            } else if !initialized() {
                Notice { tone: layout::Tone::Info, "Loading ledger currency..." }
            } else {
                if let Some(err) = error_msg() {
                    Notice { tone: layout::Tone::Error, "{err}" }
                }
                if saved_msg() {
                    Notice { tone: layout::Tone::Success, "Ledger currency updated to {saved_currency()}." }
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

#[component]
fn ShortcutSlot(slot: usize) -> Element {
    let store = use_preferences();
    let navigation = store.get().navigation;
    let chosen = navigation.shortcuts().get(slot).copied();
    // Slots fill from the left
    let reachable = slot <= navigation.shortcuts().len();

    rsx! {
        label { class: "relative flex min-h-16 flex-col items-center justify-center gap-1 px-1 py-2 text-xs font-medium has-disabled:opacity-35 has-focus-visible:outline-2 has-focus-visible:outline-sun has-focus-visible:-outline-offset-2 after:absolute after:top-2 after:right-2 after:size-1.5 after:rotate-45 after:border-r-2 after:border-b-2 after:border-t3 has-disabled:after:hidden",
            class: if chosen.is_some() { "text-sun" } else { "text-t3" },
            if let Some(destination) = chosen {
                {(destination.info().icon)()}
                span { class: "max-w-full truncate text-t1", "{destination.info().short_label}" }
            } else if reachable {
                Icon { class: "size-5 shrink-0", icon: LdPlus }
            }
            select {
                class: "absolute inset-0 size-full text-base opacity-0 cursor-pointer disabled:cursor-default",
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
    const ROW_BUTTON: &str = "grid size-10 place-items-center first:rounded-l-md last:rounded-r-md text-t3 cursor-pointer \
        enabled:hover:bg-s3 enabled:hover:text-t1 focus-visible:bg-s3 disabled:opacity-55 \
        disabled:cursor-default tablet:size-9";
    let info = destination.info();

    let edit = move |change: fn(&mut NavPreferences, Destination)| {
        let mut next = store.get();
        change(&mut next.navigation, destination);
        store.set(next);
    };

    rsx! {
        li { class: "flex min-h-13 items-center gap-3 p-2 pl-3 max-narrow:flex-wrap",
            class: if hidden { "*:not-last:opacity-45" },
            {(info.icon)()}
            span { class: "min-w-0 flex-auto wrap-anywhere", "{info.label}" }
            div { class: "flex flex-none justify-end divide-x divide-line rounded-md border border-line bg-s2 max-narrow:basis-full",
                if hidden {
                    button {
                        class: ROW_BUTTON,
                        r#type: "button",
                        "aria-label": "Show {info.label}",
                        onclick: move |_| edit(NavPreferences::show),
                        Icon { class: "size-5 shrink-0", icon: LdEyeOff }
                    }
                } else {
                    button {
                        class: ROW_BUTTON,
                        r#type: "button",
                        "aria-label": "Move {info.label} up",
                        disabled: first,
                        onclick: move |_| edit(NavPreferences::move_earlier),
                        Icon { class: "size-5 shrink-0", icon: LdChevronUp }
                    }
                    button {
                        class: ROW_BUTTON,
                        r#type: "button",
                        "aria-label": "Move {info.label} down",
                        disabled: last,
                        onclick: move |_| edit(NavPreferences::move_later),
                        Icon { class: "size-5 shrink-0", icon: LdChevronDown }
                    }
                    button {
                        class: ROW_BUTTON,
                        r#type: "button",
                        "aria-label": "Hide {info.label}",
                        onclick: move |_| edit(NavPreferences::hide),
                        Icon { class: "size-5 shrink-0", icon: LdEye }
                    }
                }
            }
        }
    }
}
