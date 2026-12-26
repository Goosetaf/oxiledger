use super::api::create_ledger;
use crate::{
    components::{
        currency::input::CurrencyInput,
        ui::{button, Button, Card, Field, Input, Notice, Select, Tone},
    },
    models::{
        currency::DEFAULT_CURRENCY,
        ledger::{LedgerKind, LedgerSummary},
    },
};
use dioxus::prelude::*;

#[component]
pub(super) fn CreateLedgerCard(
    on_created: EventHandler<LedgerSummary>,
    on_cancel: EventHandler<()>,
) -> Element {
    let mut name = use_signal(String::new);
    let mut kind = use_signal(|| LedgerKind::Personal);
    let currency = use_signal(|| DEFAULT_CURRENCY.to_string());
    let mut submitting = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);

    let on_submit = move |event: Event<FormData>| {
        event.prevent_default();
        if submitting() {
            return;
        }
        let next_name = name().trim().to_string();
        if next_name.is_empty() {
            error.set(Some("Enter a ledger name.".to_string()));
            return;
        }
        let next_kind = kind();
        let next_currency = currency();
        error.set(None);
        submitting.set(true);

        spawn(async move {
            match create_ledger(next_name, next_kind, next_currency).await {
                Ok(created) => on_created.call(created),
                Err(err) => error.set(Some(err.to_string())),
            }
            submitting.set(false);
        });
    };

    rsx! {
        Card { title: "Create ledger",
            if let Some(err) = error() {
                Notice { tone: Tone::Error, "{err}" }
            }

            form { class: "flex flex-col gap-4", onsubmit: on_submit,
                div { class: "grid gap-4 tablet:grid-cols-3",
                    Field { label: "Name", r#for: "new-ledger-name",
                        Input {
                            id: "new-ledger-name",
                            placeholder: "e.g. Household",
                            required: true,
                            disabled: submitting(),
                            value: name(),
                            oninput: move |v| name.set(v),
                        }
                    }

                    Field { label: "Type", r#for: "new-ledger-kind",
                        Select {
                            id: "new-ledger-kind",
                            disabled: submitting(),
                            onchange: move |v: String| {
                                if let Ok(parsed) = v.parse::<LedgerKind>() {
                                    kind.set(parsed);
                                }
                            },
                            for option_kind in [LedgerKind::Personal, LedgerKind::Shared] {
                                option {
                                    value: Into::<&'static str>::into(option_kind),
                                    selected: kind() == option_kind,
                                    "{option_kind.label()}"
                                }
                            }
                        }
                    }

                    Field { label: "Base currency", r#for: "new-ledger-currency",
                        CurrencyInput {
                            id: "new-ledger-currency",
                            value: currency,
                            disabled: submitting(),
                        }
                    }
                }

                p { class: "text-sm text-t3",
                    if kind() == LedgerKind::Shared {
                        "Shared ledgers let you invite other users with Viewer, Editor, or Owner access."
                    } else {
                        "Personal ledgers are private to your account."
                    }
                }

                div { class: "flex flex-wrap items-center gap-2",
                    Button {
                        r#type: "submit",
                        disabled: submitting() || name().trim().is_empty(),
                        if submitting() { "Creating..." } else { "Create ledger" }
                    }
                    Button {
                        kind: button::Kind::Secondary,
                        disabled: submitting(),
                        onclick: move |_| on_cancel.call(()),
                        "Cancel"
                    }
                }
            }
        }
    }
}
