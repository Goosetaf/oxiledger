use crate::{
    components::ui::{button, Button, Card, Chip, Heading, Notice, Page, PageHeader, Tone},
    layouts::signed_in::use_active_ledger,
    navigation::{Destination, NavPreferences, SHORTCUT_SLOTS},
    preferences::use_preferences,
    Route,
};
use dioxus::prelude::*;
use dioxus_free_icons::{
    icons::ld_icons::{
        LdBookOpen, LdChevronDown, LdChevronRight, LdChevronUp, LdEye, LdEyeOff, LdPlus,
    },
    Icon,
};

#[component]
pub fn Customize() -> Element {
    let store = use_preferences();
    let navigation = store.get().navigation;
    let shown = navigation.shown();

    rsx! {
        Page {
            PageHeader { title: "Customize" }

            if let Some(err) = store.save_error() {
                Notice { tone: Tone::Error, "Not saved, so the change was undone: {err}" }
            }

            LedgersSettingsEntry {}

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
fn LedgersSettingsEntry() -> Element {
    let active_ledger = use_active_ledger();
    let ledgers = active_ledger.ledgers();
    let active = active_ledger.for_id(active_ledger.active_id());
    let invite_count = active_ledger.pending_invitations();
    let summary = match (&active, ledgers.len()) {
        (Some(current), 1) => format!("{} ({})", current.name, current.base_currency),
        (Some(current), n) => format!("{} ({}) · {n} active", current.name, current.base_currency),
        (None, n) => format!("{n} active"),
    };

    rsx! {
        Link {
            to: Route::LedgersSettings {},
            class: "group flex items-center justify-between gap-3 rounded-card bg-s1 px-4 py-4 transition hover:bg-s2 focus-visible:outline-2 focus-visible:outline-sun tablet:px-6 tablet:py-5",
            div { class: "flex min-w-0 items-center gap-3.5",
                span { class: "grid size-10 shrink-0 place-items-center rounded-lg bg-s2 text-lilac group-hover:bg-s3",
                    Icon { class: "size-5", icon: LdBookOpen }
                }
                div { class: "min-w-0",
                    div { class: "font-semibold text-t1", "Ledgers" }
                    div { class: "truncate text-sm text-t2", "{summary}" }
                }
            }
            div { class: "flex shrink-0 items-center gap-2",
                if invite_count > 0 {
                    Chip { tone: Tone::Warning,
                        if invite_count == 1 {
                            "1 invite"
                        } else {
                            "{invite_count} invites"
                        }
                    }
                }
                Icon {
                    class: "size-5 text-t3 transition-transform group-hover:translate-x-0.5 group-hover:text-t1",
                    icon: LdChevronRight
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
