use crate::components::{
    button::{Action, Button},
    card::PANEL,
    form::{CONTROL, FIELD, LABEL},
    layout::{Notice, Tone, HEADER, PAGE, TITLE},
};
use crate::models::account::AccountType;
use dioxus::prelude::*;

#[component]
pub fn AccountForm(
    heading: String,
    subtitle: String,
    submit_label: String,
    submitting_label: String,
    mut name: Signal<String>,
    mut code: Signal<String>,
    mut account_type: Signal<AccountType>,
    mut description: Signal<String>,
    form_error: ReadSignal<Option<String>>,
    submitting: ReadSignal<bool>,
    onsubmit: Callback<Event<FormData>>,
) -> Element {
    let button_label = if submitting() {
        submitting_label
    } else {
        submit_label
    };

    rsx! {
        div { class: PAGE,
            div { class: "flex flex-col gap-6",
                div { class: HEADER,
                    div {
                        h1 { class: TITLE, "{heading}" }
                        p { class: "mt-1.5 wrap-anywhere text-t2", "{subtitle}" }
                    }
                }

                section { class: "{PANEL} flex flex-col gap-4",
                    if let Some(err) = form_error() {
                        Notice { tone: Tone::Error, "{err}" }
                    }

                    form {
                        class: "flex flex-col gap-4",
                        onsubmit: move |event| onsubmit.call(event),
                        div { class: "grid gap-4 tablet:grid-cols-2",
                            div { class: FIELD,
                                label {
                                    class: LABEL,
                                    r#for: "account-code",
                                    "Code"
                                }
                                input {
                                    id: "account-code",
                                    class: CONTROL,
                                    r#type: "text",
                                    r#autocomplete: "off",
                                    placeholder: "1000",
                                    value: code,
                                    oninput: move |e| code.set(e.value()),
                                }
                                span { class: "text-sm text-t3", "Optional, but useful for clean reporting." }
                            }

                            div { class: FIELD,
                                label {
                                    class: LABEL,
                                    r#for: "account-name",
                                    "Name"
                                }
                                input {
                                    id: "account-name",
                                    class: CONTROL,
                                    r#type: "text",
                                    r#autocomplete: "off",
                                    placeholder: "Cash",
                                    value: name,
                                    oninput: move |e| name.set(e.value()),
                                    required: true,
                                }
                            }
                        }

                        div { class: "grid gap-4 tablet:grid-cols-2",
                            div { class: FIELD,
                                label {
                                    class: LABEL,
                                    r#for: "account-type",
                                    "Type"
                                }
                                select {
                                    id: "account-type",
                                    class: CONTROL,
                                    r#autocomplete: "off",
                                    onchange: move |e| {
                                        account_type
                                            .set(
                                                match e.value().as_str() {
                                                    "Asset" => AccountType::Asset,
                                                    "Liability" => AccountType::Liability,
                                                    "Equity" => AccountType::Equity,
                                                    "Revenue" => AccountType::Revenue,
                                                    "Expense" => AccountType::Expense,
                                                    _ => AccountType::Asset,
                                                },
                                            );
                                    },
                                    option {
                                        value: "Asset",
                                        selected: matches!(account_type(), AccountType::Asset),
                                        "Asset"
                                    }
                                    option {
                                        value: "Liability",
                                        selected: matches!(account_type(), AccountType::Liability),
                                        "Liability"
                                    }
                                    option {
                                        value: "Equity",
                                        selected: matches!(account_type(), AccountType::Equity),
                                        "Equity"
                                    }
                                    option {
                                        value: "Revenue",
                                        selected: matches!(account_type(), AccountType::Revenue),
                                        "Revenue"
                                    }
                                    option {
                                        value: "Expense",
                                        selected: matches!(account_type(), AccountType::Expense),
                                        "Expense"
                                    }
                                }
                            }

                            div { class: FIELD,
                                label { class: LABEL, "Default normal balance" }
                                div {
                                    class: "flex min-h-12 items-center rounded-md border-2 border-line px-3 text-t3",
                                    "{account_type().default_normal_balance()}"
                                }
                            }
                        }

                        div { class: FIELD,
                            label {
                                class: LABEL,
                                r#for: "account-description",
                                "Description"
                            }
                            textarea {
                                id: "account-description",
                                class: "{CONTROL} min-h-24 resize-y py-3",
                                r#autocomplete: "off",
                                placeholder: "Add a quick note about the account's purpose",
                                value: description,
                                oninput: move |e| description.set(e.value()),
                            }
                        }

                        div { class: "flex flex-wrap items-center justify-end gap-3",
                            Button {
                                class: Action::Primary.regular(),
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
}
