use super::form::EntryRow;
use crate::components::ui::{button, icon, input, Button, Icon, IconButton, Input, Select};
use crate::models::{
    account::Account, bank_sync::BankTransactionPrefill, currency::Money, transaction::EntryType,
};
use dioxus::prelude::*;
use uuid::Uuid;

const COLUMNS: &str =
    "@2xl:grid-cols-[minmax(0,7fr)_minmax(9rem,4fr)_minmax(9rem,4fr)_minmax(0,5fr)_2.5rem] gap-2.5 px-3";
const CARD: &str = "relative grid grid-cols-1 items-start rounded-lg py-3 @md:grid-cols-2";
const LABEL: &str = "text-sm font-medium text-t2";
const FIELD: &str = "grid min-w-0 grid-cols-[4rem_minmax(0,1fr)] items-center gap-2.5 @2xl:block";
const VALUE: &str =
    "flex min-h-12 min-w-0 items-center rounded-md bg-s2 px-3 py-2 font-medium wrap-anywhere";

#[component]
pub fn LineHeadings() -> Element {
    rsx! {
        div {
            class: "hidden pb-1.5 text-sm font-medium text-t3 @2xl:grid {COLUMNS}",
            aria_hidden: "true",
            span { "Account" }
            span { class: "pr-3.5 text-right", "Debit" }
            span { class: "pr-3.5 text-right", "Credit" }
            span { "Memo" }
        }
    }
}

#[component]
pub fn LineCard(
    index: usize,
    mut rows: Signal<Vec<EntryRow>>,
    accounts: Vec<Account>,
    currency: String,
    pending_bank_txns: Resource<Result<Vec<BankTransactionPrefill>, ServerFnError>>,
    show_original: bool,
    removable: bool,
    onlink: EventHandler<BankTransactionPrefill>,
    onremove: EventHandler,
    onmounted: EventHandler<MountedEvent>,
) -> Element {
    let row = rows.read()[index].clone();
    let amount_placeholder = Money::zero(&currency).input_amount();

    rsx! {
        div {
            class: "bg-s2 {CARD} {COLUMNS}",
            role: "group",
            aria_label: "Line {index + 1}",
            tabindex: "-1",
            onmounted: move |event| onmounted.call(event),
            div { class: "col-span-full row-start-1 mr-12.5 min-w-0 @2xl:col-span-1 @2xl:mr-0",
                Select {
                    aria_label: "Account",
                    r#autocomplete: "off",
                    onchange: move |value| rows.write()[index].account_id_str = value,
                    option {
                        value: "",
                        disabled: true,
                        selected: row.account_id_str.is_empty(),
                        "Select an account"
                    }
                    for account in accounts.iter() {
                        option {
                            value: "{account.id}",
                            selected: row.account_id_str == account.id.to_string(),
                            "{account.label()}"
                        }
                    }
                }
            }
            label { class: FIELD,
                span { class: "{LABEL} @2xl:sr-only",
                    "Debit"
                    span { class: "sr-only", " ({currency})" }
                }
                Input {
                    kind: input::Kind::Amount,
                    r#autocomplete: "off",
                    placeholder: "{amount_placeholder}",
                    value: row.debit_amount_str,
                    oninput: move |value: String| {
                        let mut rows = rows.write();
                        if !value.trim().is_empty() {
                            rows[index].credit_amount_str.clear();
                        }
                        rows[index].debit_amount_str = value;
                    },
                }
            }
            label { class: FIELD,
                span { class: "{LABEL} @md:text-right @2xl:sr-only",
                    "Credit"
                    span { class: "sr-only", " ({currency})" }
                }
                Input {
                    kind: input::Kind::Amount,
                    r#autocomplete: "off",
                    placeholder: "{amount_placeholder}",
                    value: row.credit_amount_str,
                    oninput: move |value: String| {
                        let mut rows = rows.write();
                        if !value.trim().is_empty() {
                            rows[index].debit_amount_str.clear();
                        }
                        rows[index].credit_amount_str = value;
                    },
                }
            }
            label { class: "col-span-full @2xl:col-span-1 {FIELD}",
                span { class: "{LABEL} @2xl:sr-only", "Memo" }
                Input {
                    r#autocomplete: "off",
                    placeholder: "Optional note",
                    value: row.memo,
                    oninput: move |value| rows.write()[index].memo = value,
                }
            }
            div { class: "-col-end-1 row-start-1 mt-1 justify-self-end max-phone:mt-0.5",
                IconButton {
                    label: "Remove line {index + 1}",
                    disabled: !removable,
                    onclick: move |_| onremove.call(()),
                    Icon { kind: icon::Kind::Delete, class: "size-4.5" }
                }
            }
            div { class: "col-span-full flex flex-wrap items-center gap-x-4 gap-y-2.5",
                div { class: "min-w-0 flex-1 basis-60 @2xl:max-w-80",
                    BankLink {
                        account_id: row.account_id_str,
                        currency,
                        rows,
                        pending_bank_txns,
                        onlink,
                    }
                }
                if show_original {
                    div { class: "flex min-w-0 flex-wrap items-center gap-2.5 max-phone:w-full @2xl:ml-auto",
                        span { class: "{LABEL} max-phone:w-full", "Original receipt" }
                        div { class: "max-phone:flex-1 phone:w-32",
                            Input {
                                kind: input::Kind::Amount,
                                r#autocomplete: "off",
                                placeholder: "Amount",
                                aria_label: "Original amount",
                                value: row.original_amount_str,
                                oninput: move |value| rows.write()[index].original_amount_str = value,
                            }
                        }
                        div { class: "w-24",
                            Input {
                                r#autocomplete: "off",
                                list: "entry-original-currency-options",
                                maxlength: 3,
                                placeholder: "USD",
                                aria_label: "Original currency",
                                value: row.original_currency,
                                oninput: move |value: String| {
                                    rows.write()[index].original_currency = value.to_uppercase();
                                },
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn LockedLineCard(
    index: usize,
    row: EntryRow,
    accounts: Vec<Account>,
    currency: String,
    onunlink: EventHandler,
    onmounted: EventHandler<MountedEvent>,
) -> Element {
    let account = accounts
        .iter()
        .find(|account| account.id.to_string() == row.account_id_str)
        .map_or_else(|| "Unknown account".to_string(), Account::label);
    let (side, column, amount) = if row.debit_amount_str.is_empty() {
        (
            EntryType::Credit,
            "@md:col-start-2 @md:text-right @2xl:col-start-3",
            &row.credit_amount_str,
        )
    } else {
        (EntryType::Debit, "@2xl:col-start-2", &row.debit_amount_str)
    };

    rsx! {
        div {
            class: "mt-3 inset-ring-2 inset-ring-line {CARD} {COLUMNS}",
            role: "group",
            aria_label: "Line {index + 1}",
            tabindex: "-1",
            onmounted: move |event| onmounted.call(event),
            span { class: "absolute -top-3 right-3.5 inline-flex h-6 items-center gap-1 rounded-full bg-lilac px-2.5 text-xs font-semibold text-dk",
                Icon { kind: icon::Kind::Lock, class: "size-4" }
                "From bank"
            }
            div { class: "col-span-full @2xl:col-span-1 {VALUE}",
                span { class: "sr-only", "Account" }
                "{account}"
            }
            div { class: "{column} {FIELD}",
                span { class: "{LABEL} @2xl:sr-only",
                    "{side}"
                    span { class: "sr-only", " ({currency})" }
                }
                div { class: "justify-end font-figures font-semibold tabular-nums {VALUE}",
                    "{amount}"
                }
            }
            if !row.memo.is_empty() {
                div { class: "col-span-full @2xl:col-start-4 {FIELD}",
                    span { class: "{LABEL} @2xl:sr-only", "Memo" }
                    div { class: VALUE, "{row.memo}" }
                }
            }
            div { class: "col-span-full flex flex-wrap items-center justify-between gap-x-4 gap-y-2.5",
                Button {
                    kind: button::Kind::Neutral,
                    size: button::Size::Small,
                    onclick: move |_| onunlink.call(()),
                    "Unlink"
                }
                if row.has_original_input() {
                    p { class: LABEL,
                        "Original receipt "
                        span { class: "font-figures font-semibold text-t1 tabular-nums",
                            "{row.original_amount_str}\u{a0}{row.original_currency}"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn BankLink(
    account_id: String,
    currency: String,
    rows: ReadSignal<Vec<EntryRow>>,
    pending_bank_txns: Resource<Result<Vec<BankTransactionPrefill>, ServerFnError>>,
    onlink: EventHandler<BankTransactionPrefill>,
) -> Element {
    let matches: Vec<BankTransactionPrefill> = match &*pending_bank_txns.read() {
        None => return bank_status("text-t3", "Loading bank transactions..."),
        Some(Err(_)) => return bank_status("text-neg", "Bank transaction lookup failed"),
        Some(Ok(txns)) => {
            let rows = rows.read();
            txns.iter()
                .filter(|txn| {
                    txn.amount.currency == currency
                        && txn
                            .internal_account_id
                            .is_some_and(|id| id.to_string() == account_id)
                        && !rows.iter().any(|row| {
                            row.locked_bank_transaction_id == Some(txn.bank_transaction_id)
                        })
                })
                .cloned()
                .collect()
        }
    };
    if matches.is_empty() {
        return bank_status("text-t3", "No same-date bank transactions");
    }

    let options = matches.clone();
    rsx! {
        Select {
            aria_label: "Bank transaction",
            r#autocomplete: "off",
            onchange: move |value: String| {
                let selected = Uuid::parse_str(&value)
                    .ok()
                    .and_then(|id| matches.iter().find(|txn| txn.bank_transaction_id == id));
                if let Some(selected) = selected {
                    onlink.call(selected.clone());
                }
            },
            option { value: "", selected: true, "Link bank transaction" }
            for txn in options {
                option { value: "{txn.bank_transaction_id}", "{txn.amount} - {txn.description}" }
            }
        }
    }
}

fn bank_status(color: &str, text: &str) -> Element {
    rsx! {
        p { class: "flex items-center gap-2 px-1 text-sm {color}",
            Icon { kind: icon::Kind::Link, class: "size-4.5" }
            "{text}"
        }
    }
}
