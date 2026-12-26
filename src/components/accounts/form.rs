use crate::components::ui::{
    Button, Card, Field, Input, Notice, Page, PageHeader, Select, TextArea, Tone,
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
        Page {
            PageHeader {
                title: "{heading}",
                subtitle: "{subtitle}",
            }

            Card { class: "max-w-editor",
                if let Some(err) = form_error() {
                    Notice { tone: Tone::Error, "{err}" }
                }

                form {
                    class: "flex flex-col gap-5",
                    onsubmit: move |event| onsubmit.call(event),
                    div { class: "grid gap-x-4 gap-y-5 phone:grid-cols-[1fr_2fr]",
                        Field { label: "Code", r#for: "account-code",
                            Input {
                                id: "account-code",
                                r#autocomplete: "off",
                                placeholder: "1000",
                                value: code,
                                oninput: move |value| code.set(value),
                            }
                            span { class: "text-sm text-t3", "Optional, but useful for clean reporting." }
                        }

                        Field { label: "Name", r#for: "account-name",
                            Input {
                                id: "account-name",
                                r#autocomplete: "off",
                                placeholder: "Cash",
                                value: name,
                                oninput: move |value| name.set(value),
                                required: true,
                            }
                        }

                        Field { label: "Type", r#for: "account-type",
                            Select {
                                id: "account-type",
                                r#autocomplete: "off",
                                onchange: move |value: String| {
                                    account_type
                                        .set(
                                            match value.as_str() {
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

                        Field { label: "Default normal balance",
                            p { class: "flex items-center font-medium phone:min-h-12", "{account_type().default_normal_balance()}" }
                        }
                    }

                    Field { label: "Description", r#for: "account-description",
                        TextArea {
                            id: "account-description",
                            r#autocomplete: "off",
                            placeholder: "Add a quick note about the account's purpose",
                            value: description,
                            oninput: move |value| description.set(value),
                        }
                    }

                    div { class: "flex justify-end border-t border-line pt-5",
                        Button {
                            class: "max-phone:flex-1",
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
