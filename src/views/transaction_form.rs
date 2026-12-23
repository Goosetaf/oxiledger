use crate::components::{
    button::{Button, ButtonKind, ButtonSize},
    card::PANEL,
    form::{CONTROL, FIELD, LABEL},
    layout::{Notice, Tone, HEADER, PAGE, TITLE},
    table::COLUMN,
};
use crate::models::{
    account::Account,
    bank_sync::BankTransactionPrefill,
    transaction::{EntryType, JournalEntry},
};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use std::str::FromStr;
use uuid::Uuid;

#[derive(Clone, PartialEq)]
pub struct EntryRow {
    pub account_id_str: String,
    pub memo: String,
    pub debit_amount_str: String,
    pub credit_amount_str: String,
    /// When `Some`, this row is locked — it came from an imported bank transaction
    /// and cannot be edited by the user. It can only be removed (with confirmation),
    /// which unlinks the bank transaction and resets it to `pending`.
    pub locked_bank_transaction_id: Option<Uuid>,
}

impl EntryRow {
    pub fn new() -> Self {
        Self {
            account_id_str: String::new(),
            memo: String::new(),
            debit_amount_str: String::new(),
            credit_amount_str: String::new(),
            locked_bank_transaction_id: None,
        }
    }

    pub fn from_journal_entry(entry: &JournalEntry) -> Self {
        match entry.entry_type {
            EntryType::Debit => Self {
                account_id_str: entry.account_id.to_string(),
                memo: entry.memo.clone().unwrap_or_default(),
                debit_amount_str: entry.amount.to_string(),
                credit_amount_str: String::new(),
                locked_bank_transaction_id: entry.bank_transaction_id,
            },
            EntryType::Credit => Self {
                account_id_str: entry.account_id.to_string(),
                memo: entry.memo.clone().unwrap_or_default(),
                debit_amount_str: String::new(),
                credit_amount_str: entry.amount.to_string(),
                locked_bank_transaction_id: entry.bank_transaction_id,
            },
        }
    }

    pub fn is_locked(&self) -> bool {
        self.locked_bank_transaction_id.is_some()
    }

    pub fn parse_amount(amount_str: &str) -> Option<Decimal> {
        Decimal::from_str(amount_str)
            .ok()
            .filter(|amount| *amount > Decimal::ZERO)
    }

    pub fn debit_amount(&self) -> Option<Decimal> {
        Self::parse_amount(&self.debit_amount_str)
    }

    pub fn credit_amount(&self) -> Option<Decimal> {
        Self::parse_amount(&self.credit_amount_str)
    }

    pub fn journal_entry(&self) -> Option<(EntryType, Decimal)> {
        match (self.debit_amount(), self.credit_amount()) {
            (Some(amount), None) => Some((EntryType::Debit, amount)),
            (None, Some(amount)) => Some((EntryType::Credit, amount)),
            _ => None,
        }
    }

    pub fn has_conflicting_amounts(&self) -> bool {
        self.debit_amount().is_some() && self.credit_amount().is_some()
    }
}

fn account_option_label(account: &Account) -> String {
    match account.code.as_deref() {
        Some(code) => format!("{} - {}", code, account.name),
        None => account.name.clone(),
    }
}

#[component]
pub fn TransactionForm(
    heading: String,
    subtitle: String,
    submit_label: String,
    submitting_label: String,
    accounts: Vec<Account>,
    pending_bank_txns: Resource<Result<Vec<BankTransactionPrefill>, ServerFnError>>,
    mut txn_date: Signal<String>,
    mut txn_desc: Signal<String>,
    mut txn_ref: Signal<String>,
    mut entry_rows: Signal<Vec<EntryRow>>,
    form_error: ReadSignal<Option<String>>,
    submitting: ReadSignal<bool>,
    onsubmit: Callback<Event<FormData>>,
) -> Element {
    let rows = entry_rows();
    let pending_bank_txn_state = pending_bank_txns();
    let pending_bank_txn_list = match pending_bank_txn_state.clone() {
        Some(Ok(txns)) => txns,
        _ => vec![],
    };

    let selected_bank_txn_ids: Vec<Uuid> = rows
        .iter()
        .filter_map(|row| row.locked_bank_transaction_id)
        .collect();

    let available_bank_txns_by_row: Vec<Vec<BankTransactionPrefill>> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            pending_bank_txn_list
                .iter()
                .filter(|txn| {
                    // A txn with no linked account is eligible for any row;
                    // otherwise it must match the row's selected account.
                    txn.internal_account_id
                        .map(|id| id.to_string() == row.account_id_str)
                        .unwrap_or(true)
                        && !selected_bank_txn_ids.iter().any(|selected_id| {
                            *selected_id == txn.bank_transaction_id
                                && row.locked_bank_transaction_id != Some(txn.bank_transaction_id)
                        })
                })
                .filter(|txn| {
                    rows.iter().enumerate().all(|(other_index, other_row)| {
                        other_index == index
                            || other_row.locked_bank_transaction_id != Some(txn.bank_transaction_id)
                    })
                })
                .cloned()
                .collect()
        })
        .collect();

    let debit_total = use_memo(move || {
        entry_rows()
            .iter()
            .filter_map(EntryRow::debit_amount)
            .fold(Decimal::ZERO, |sum, amount| sum + amount)
    });

    let credit_total = use_memo(move || {
        entry_rows()
            .iter()
            .filter_map(EntryRow::credit_amount)
            .fold(Decimal::ZERO, |sum, amount| sum + amount)
    });

    let valid_entry_count = use_memo(move || {
        entry_rows()
            .iter()
            .filter(|row| row.journal_entry().is_some() && !row.account_id_str.is_empty())
            .count()
    });

    let has_conflicting_rows =
        use_memo(move || entry_rows().iter().any(EntryRow::has_conflicting_amounts));

    let is_balanced = use_memo(move || {
        !has_conflicting_rows()
            && valid_entry_count() >= 2
            && debit_total() == credit_total()
            && debit_total() > Decimal::ZERO
    });

    let handle_add_row = move |_| {
        entry_rows.write().push(EntryRow::new());
    };

    let mut handle_remove_row = move |index: usize| {
        let rows = entry_rows.read();
        let is_locked = rows.get(index).map(|r| r.is_locked()).unwrap_or(false);
        drop(rows);
        if is_locked {
            // Locked rows require confirmation before unlinking.
            let confirmed = web_sys_confirm(
                "This row is linked to a bank transaction. Removing it will unlink the bank transaction and reset it to pending. Continue?",
            );
            if !confirmed {
                return;
            }
            // Reset to a blank unlocked row rather than removing it, so the
            // form always keeps at least two lines available.
            let mut rows = entry_rows.write();
            rows[index] = EntryRow::new();
        } else {
            // Unlocked rows are physically removed only when more than 2 exist.
            let mut rows = entry_rows.write();
            if rows.len() > 2 {
                rows.remove(index);
            }
        }
    };

    const ENTRY_CELL: &str = "min-w-0 @editor:border-t @editor:border-line @editor:p-3 @editor:align-top \
        @max-editor:before:block @max-editor:before:mb-1.5 @max-editor:before:text-t3 \
        @max-editor:before:text-xs @max-editor:before:font-medium @max-editor:before:content-[attr(data-label)]";

    let submit_kind = if is_balanced() {
        ButtonKind::Primary
    } else {
        ButtonKind::Secondary
    };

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

                section { class: "{PANEL} @container",
                    if accounts.is_empty() {
                        Notice {
                            "You need at least one account before posting a transaction."
                        }
                    } else {
                        form {
                            class: "flex flex-col gap-4",
                            onsubmit: move |event| onsubmit.call(event),
                            if let Some(err) = form_error() {
                                Notice { tone: Tone::Error, "{err}" }
                            }

                            div { class: "grid gap-4 wide:grid-cols-3",
                                div { class: FIELD,
                                    label {
                                        class: LABEL,
                                        r#for: "txn-date",
                                        "Date"
                                    }
                                    input {
                                        id: "txn-date",
                                        class: "{CONTROL} max-tablet:appearance-none max-tablet:[&::-webkit-date-and-time-value]:text-left",
                                        r#type: "date",
                                        r#autocomplete: "off",
                                        value: txn_date,
                                        oninput: move |e| txn_date.set(e.value()),
                                        required: true,
                                    }
                                }
                                div { class: FIELD,
                                    label {
                                        class: LABEL,
                                        r#for: "txn-description",
                                        "Description"
                                    }
                                    input {
                                        id: "txn-description",
                                        class: CONTROL,
                                        r#type: "text",
                                        r#autocomplete: "off",
                                        placeholder: "Monthly office rent",
                                        value: txn_desc,
                                        oninput: move |e| txn_desc.set(e.value()),
                                        required: true,
                                    }
                                }
                                div { class: FIELD,
                                    label {
                                        class: LABEL,
                                        r#for: "txn-reference",
                                        "Reference"
                                    }
                                    input {
                                        id: "txn-reference",
                                        class: CONTROL,
                                        r#type: "text",
                                        r#autocomplete: "off",
                                        placeholder: "Optional external reference",
                                        value: txn_ref,
                                        oninput: move |e| txn_ref.set(e.value()),
                                    }
                                }
                            }

                            Button {
                                kind: ButtonKind::Secondary,
                                size: ButtonSize::Small,
                                class: "@max-editor:order-1",
                                onclick: handle_add_row,
                                "+ Add line"
                            }

                            table { class: "w-full border-separate border-spacing-0 @max-editor:block @max-editor:[&>tbody]:block",
                                thead { class: "@max-editor:hidden",
                                    tr {
                                        th { class: "{COLUMN} text-left", "Account" }
                                        th { class: "{COLUMN} text-left", "Bank txn" }
                                        th { class: "{COLUMN} text-left", "Memo" }
                                        th { class: "{COLUMN} text-left", "Debit" }
                                        th { class: "{COLUMN} text-left", "Credit" }
                                        th { class: "{COLUMN} text-left", "Actions" }
                                    }
                                }
                                for (index , row) in rows.iter().cloned().enumerate() {
                                    tr { class: "group @max-editor:grid @max-editor:grid-cols-2 @max-editor:gap-3 @max-editor:rounded-lg @max-editor:p-3 @max-editor:not-last:mb-3",
                                        class: if row.is_locked() { "bg-warning-soft" } else { "@max-editor:bg-s2" },
                                        td {
                                            class: "{ENTRY_CELL} @max-editor:col-span-full @max-editor:row-start-1",
                                            "data-label": "Account",
                                            select {
                                                class: CONTROL,
                                                r#autocomplete: "off",
                                                disabled: row.is_locked(),
                                                aria_label: "Account",
                                                onchange: move |e| {
                                                    if !entry_rows.read()[index].is_locked() {
                                                        entry_rows.write()[index].account_id_str = e.value();
                                                    }
                                                },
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
                                                        "{account_option_label(account)}"
                                                    }
                                                }
                                            }
                                        }

                                        td {
                                            class: "{ENTRY_CELL} @max-editor:col-span-full @max-editor:row-start-4 @max-editor:pr-26 @max-compact:has-[select]:pr-0",
                                            "data-label": "Bank transaction",
                                            {
                                                let available_bank_txns = available_bank_txns_by_row[index].clone();
                                                let options = available_bank_txns.clone();
                                                rsx! {
                                                    if row.is_locked() {
                                                        span { class: "text-sm text-t3", "Linked" }
                                                    } else if pending_bank_txn_state.is_none() {
                                                        span { class: "text-sm text-t3", "Loading..." }
                                                    } else if pending_bank_txn_state.as_ref().is_some_and(Result::is_err) {
                                                        span { class: "text-sm text-neg", "Lookup failed" }
                                                    } else if available_bank_txns.is_empty() {
                                                        span { class: "text-sm text-t3", "No same-date matches" }
                                                    } else {
                                                        select {
                                                            class: CONTROL,
                                                            aria_label: "Bank transaction",
                                                            r#autocomplete: "off",
                                                            onchange: move |e| {
                                                                let value = e.value();
                                                                if value.is_empty() {
                                                                    return;
                                                                }
                                                                let Ok(bank_txn_id) = Uuid::parse_str(&value) else {
                                                                    return;
                                                                };
                                                                let Some(selected) = available_bank_txns
                                                                    .iter()
                                                                    .find(|txn| txn.bank_transaction_id == bank_txn_id)


                                                                    .cloned() else {
                                                                    return;
                                                                };
                                                                let (debit_amount_str, credit_amount_str) = if selected.amount >= Decimal::ZERO {
                                                                    (selected.amount.abs().to_string(), String::new())
                                                                } else {
                                                                    (String::new(), selected.amount.abs().to_string())
                                                                };
                                                                let mut rows = entry_rows.write();
                                                                rows[index].account_id_str = selected
                                                                    .internal_account_id
                                                                    .map(|id| id.to_string())
                                                                    .unwrap_or_default();
                                                                if rows[index].memo.trim().is_empty() {
                                                                    rows[index].memo = selected.description;
                                                                }
                                                                rows[index].debit_amount_str = debit_amount_str;
                                                                rows[index].credit_amount_str = credit_amount_str;
                                                                rows[index].locked_bank_transaction_id = Some(selected.bank_transaction_id);
                                                            },
                                                            option { value: "", selected: true, "Link bank transaction" }
                                                            for txn in options {
                                                                option { value: "{txn.bank_transaction_id}", "{txn.amount} {txn.currency} - {txn.description}" }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }

                                        td {
                                            class: "{ENTRY_CELL} @max-editor:col-span-full @max-editor:row-start-3 @max-editor:before:hidden",
                                            "data-label": "Memo",
                                            input {
                                                class: CONTROL,
                                                r#type: "text",
                                                r#autocomplete: "off",
                                                placeholder: "Optional note",
                                                aria_label: "Memo",
                                                value: row.memo.clone(),
                                                readonly: row.is_locked(),
                                                disabled: row.is_locked(),
                                                oninput: move |e| {
                                                    if !entry_rows.read()[index].is_locked() {
                                                        entry_rows.write()[index].memo = e.value();
                                                    }
                                                },
                                            }
                                        }

                                        td {
                                            class: "{ENTRY_CELL} @max-editor:row-start-2 @max-editor:col-start-1",
                                            "data-label": "Debit",
                                            input {
                                                class: "{CONTROL} text-right font-figures tabular-nums",
                                                r#type: "text",
                                                r#autocomplete: "off",
                                                inputmode: "decimal",
                                                placeholder: "0.00",
                                                value: row.debit_amount_str.clone(),
                                                aria_label: "Debit",
                                                readonly: row.is_locked(),
                                                disabled: row.is_locked(),
                                                oninput: move |e| {
                                                    if entry_rows.read()[index].is_locked() {
                                                        return;
                                                    }
                                                    let value = e.value();
                                                    let mut rows = entry_rows.write();
                                                    rows[index].debit_amount_str = value;
                                                    if !rows[index].debit_amount_str.trim().is_empty() {
                                                        rows[index].credit_amount_str.clear();
                                                    }
                                                },
                                            }
                                        }

                                        td {
                                            class: "{ENTRY_CELL} @max-editor:row-start-2 @max-editor:col-start-2",
                                            "data-label": "Credit",
                                            input {
                                                class: "{CONTROL} text-right font-figures tabular-nums",
                                                r#type: "text",
                                                r#autocomplete: "off",
                                                inputmode: "decimal",
                                                placeholder: "0.00",
                                                value: row.credit_amount_str.clone(),
                                                aria_label: "Credit",
                                                readonly: row.is_locked(),
                                                disabled: row.is_locked(),
                                                oninput: move |e| {
                                                    if entry_rows.read()[index].is_locked() {
                                                        return;
                                                    }
                                                    let value = e.value();
                                                    let mut rows = entry_rows.write();
                                                    rows[index].credit_amount_str = value;
                                                    if !rows[index].credit_amount_str.trim().is_empty() {
                                                        rows[index].debit_amount_str.clear();
                                                    }
                                                },
                                            }
                                        }

                                        td { class: "@editor:border-t @editor:border-line @editor:p-3 @editor:align-top @max-editor:col-span-full @max-editor:row-start-4 @max-editor:self-end @max-editor:justify-self-end @max-compact:group-has-[td:nth-child(2)_select]:row-start-5",
                                            Button {
                                                kind: if row.is_locked() { ButtonKind::Warning } else { ButtonKind::Danger },
                                                size: ButtonSize::Small,
                                                aria_label: "Remove entry row".to_string(),
                                                onclick: move |_| handle_remove_row(index),
                                                if row.is_locked() {
                                                    "Unlink"
                                                } else {
                                                    "Remove"
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            div { class: "flex flex-wrap gap-3 @max-editor:order-2 @max-editor:flex-col @editor:items-center @editor:justify-between",
                                div { class: "grid grid-cols-2 gap-2 @editor:flex @editor:flex-wrap",
                                    div { class: "rounded-sm bg-s2 px-3 py-2",
                                        span { class: "block mb-1 text-sm font-medium text-t2", "Debits" }
                                        span { class: "font-figures font-bold tabular-nums", "{debit_total}" }
                                    }
                                    div { class: "rounded-sm bg-s2 px-3 py-2",
                                        span { class: "block mb-1 text-sm font-medium text-t2", "Credits" }
                                        span { class: "font-figures font-bold tabular-nums", "{credit_total}" }
                                    }
                                    div { class: "col-span-full rounded-sm px-3 py-2",
                                        class: if is_balanced() { "bg-positive-soft text-pos" } else { "bg-negative-soft text-neg" },
                                        span { class: "block mb-1 text-sm font-medium text-t2", "Status" }
                                        span { class: "font-bold",
                                            if has_conflicting_rows() {
                                                "One side per line"
                                            } else if is_balanced() {
                                                "Balanced"
                                            } else {
                                                "Not balanced"
                                            }
                                        }
                                    }
                                }
                                Button {
                                    kind: submit_kind,
                                    r#type: "submit",
                                    disabled: !is_balanced() || submitting() || accounts.is_empty(),
                                    "{button_label}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Show a browser confirm dialog; returns `true` if the user clicked OK.
/// Returns `true` unconditionally outside the web feature (e.g. SSR).
fn web_sys_confirm(message: &str) -> bool {
    #[cfg(feature = "web")]
    {
        use web_sys::window;
        if let Some(win) = window() {
            return win.confirm_with_message(message).unwrap_or(false);
        }
    }
    let _ = message;
    true
}
