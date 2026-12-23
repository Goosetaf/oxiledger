use crate::components::ui::{button, Button, Card, Heading, Notice, Page, PageHeader, Tone};
use crate::{
    components::settings::{
        destination_row::DestinationRow, ledger_currency_card::LedgerCurrencyCard,
        shortcut_slot::ShortcutSlot,
    },
    navigation::{NavPreferences, SHORTCUT_SLOTS},
    preferences::use_preferences,
};
use dioxus::prelude::*;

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
