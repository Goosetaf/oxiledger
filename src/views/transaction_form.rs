use crate::components::{
    button::{self, Button},
    card::Card,
    currency_datalist::CurrencyDatalist,
    form::{self, Field, Input, Select},
    layout::{self, Notice, Page, PageHeader},
    table::Column,
};
use crate::models::{
    account::Account,
    bank_sync::BankTransactionPrefill,
    currency::{format_minor, minor_unit_for, normalize_currency_code, parse_minor, Money},
    transaction::{EntryType, JournalEntry},
};
use dioxus::prelude::*;
use uuid::Uuid;

#[derive(Clone, PartialEq)]
pub struct EntryRow {
    pub account_id_str: String,
    pub memo: String,
    pub debit_amount_str: String,
    pub credit_amount_str: String,
    pub original_amount_str: String,
    pub original_currency: String,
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
            original_amount_str: String::new(),
            original_currency: String::new(),
            locked_bank_transaction_id: None,
        }
    }

    pub fn from_journal_entry(entry: &JournalEntry) -> Self {
        let amount_str = entry.amount.format_amount();
        let (debit_amount_str, credit_amount_str) = match entry.entry_type {
            EntryType::Debit => (amount_str, String::new()),
            EntryType::Credit => (String::new(), amount_str),
        };
        let (original_amount_str, original_currency) = match &entry.original {
            Some(orig) => (orig.format_amount(), orig.currency.clone()),
            None => (String::new(), String::new()),
        };

        Self {
            account_id_str: entry.account_id.to_string(),
            memo: entry.memo.clone().unwrap_or_default(),
            debit_amount_str,
            credit_amount_str,
            original_amount_str,
            original_currency,
            locked_bank_transaction_id: entry.bank_transaction_id,
        }
    }

    pub fn from_bank_prefill(prefill: &BankTransactionPrefill) -> Self {
        let amount_str = prefill.amount.abs().format_amount();
        let (debit_amount_str, credit_amount_str) = if prefill.amount.amount >= 0 {
            (amount_str, String::new())
        } else {
            (String::new(), amount_str)
        };
        let (original_amount_str, original_currency) = match &prefill.original {
            Some(orig) => (orig.abs().format_amount(), orig.currency.clone()),
            None => (String::new(), String::new()),
        };

        Self {
            account_id_str: prefill
                .internal_account_id
                .map(|id| id.to_string())
                .unwrap_or_default(),
            memo: prefill.description.clone(),
            debit_amount_str,
            credit_amount_str,
            original_amount_str,
            original_currency,
            locked_bank_transaction_id: Some(prefill.bank_transaction_id),
        }
    }

    pub fn is_locked(&self) -> bool {
        self.locked_bank_transaction_id.is_some()
    }

    pub fn has_original_input(&self) -> bool {
        !self.original_amount_str.trim().is_empty() || !self.original_currency.trim().is_empty()
    }

    pub fn parse_amount(amount_str: &str, minor_unit: u32) -> Option<i64> {
        parse_minor(amount_str, minor_unit)
            .ok()
            .filter(|&amount| amount > 0)
    }

    pub fn debit_amount(&self, minor_unit: u32) -> Option<i64> {
        Self::parse_amount(&self.debit_amount_str, minor_unit)
    }

    pub fn credit_amount(&self, minor_unit: u32) -> Option<i64> {
        Self::parse_amount(&self.credit_amount_str, minor_unit)
    }

    pub fn has_invalid_amount(&self, minor_unit: u32) -> bool {
        (!self.debit_amount_str.trim().is_empty() && self.debit_amount(minor_unit).is_none())
            || (!self.credit_amount_str.trim().is_empty()
                && self.credit_amount(minor_unit).is_none())
    }

    pub fn journal_entry(&self, minor_unit: u32) -> Option<(EntryType, i64)> {
        match (
            self.debit_amount(minor_unit),
            self.credit_amount(minor_unit),
        ) {
            (Some(amount), None) => Some((EntryType::Debit, amount)),
            (None, Some(amount)) => Some((EntryType::Credit, amount)),
            _ => None,
        }
    }

    pub fn has_conflicting_amounts(&self, minor_unit: u32) -> bool {
        self.debit_amount(minor_unit).is_some() && self.credit_amount(minor_unit).is_some()
    }

    pub fn is_incomplete(&self, minor_unit: u32) -> bool {
        let has_account = Uuid::parse_str(&self.account_id_str).is_ok();
        let has_entry = self.journal_entry(minor_unit).is_some();
        (self.has_original_input() && !has_entry) || (has_entry && !has_account)
    }

    pub fn original_purchase(&self, booked_currency: &str) -> Result<Option<Money>, String> {
        let amt_str = self.original_amount_str.trim();
        let curr_str = self.original_currency.trim();
        if amt_str.is_empty() && curr_str.is_empty() {
            return Ok(None);
        }
        if amt_str.is_empty() || curr_str.is_empty() {
            return Err("Original amount and currency must both be provided".to_string());
        }
        let currency = normalize_currency_code(curr_str)
            .ok_or_else(|| "Original currency must be a 3-letter ISO code".to_string())?;
        if currency.eq_ignore_ascii_case(booked_currency) {
            return Err("Original currency must differ from the ledger currency".to_string());
        }
        let minor = parse_minor(amt_str, minor_unit_for(&currency))?;
        if minor <= 0 {
            return Err("Original amount must be greater than zero".to_string());
        }
        Ok(Some(Money::new(minor, currency)))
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
    currency: String,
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
    let minor_unit = minor_unit_for(&currency);
    let amount_placeholder = format_minor(0, minor_unit);
    let mut show_original_currency =
        use_signal(|| entry_rows.read().iter().any(EntryRow::has_original_input));

    let rows = entry_rows();
    let has_locked_original = rows
        .iter()
        .any(|row| row.is_locked() && row.has_original_input());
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
                    txn.amount.currency == currency
                        && txn
                            .internal_account_id
                            .map(|id| id.to_string() == row.account_id_str)
                            .unwrap_or(false)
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
            .filter_map(|row| row.debit_amount(minor_unit))
            .try_fold(0i64, i64::checked_add)
    });

    let credit_total = use_memo(move || {
        entry_rows()
            .iter()
            .filter_map(|row| row.credit_amount(minor_unit))
            .try_fold(0i64, i64::checked_add)
    });

    let valid_entry_count = use_memo(move || {
        entry_rows()
            .iter()
            .filter(|row| row.journal_entry(minor_unit).is_some() && !row.account_id_str.is_empty())
            .count()
    });

    let has_conflicting_rows = use_memo(move || {
        entry_rows()
            .iter()
            .any(|row| row.has_conflicting_amounts(minor_unit))
    });

    let has_invalid_amounts = use_memo(move || {
        entry_rows()
            .iter()
            .any(|row| row.has_invalid_amount(minor_unit))
    });

    let currency_for_original = currency.clone();
    let has_invalid_original = use_memo(move || {
        entry_rows()
            .iter()
            .any(|row| row.original_purchase(&currency_for_original).is_err())
    });

    let has_incomplete_rows =
        use_memo(move || entry_rows().iter().any(|row| row.is_incomplete(minor_unit)));

    let is_balanced = use_memo(move || {
        !has_conflicting_rows()
            && !has_invalid_amounts()
            && !has_invalid_original()
            && !has_incomplete_rows()
            && valid_entry_count() >= 2
            && matches!((debit_total(), credit_total()), (Some(d), Some(c)) if d == c && d > 0)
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
        button::Kind::Primary
    } else {
        button::Kind::Secondary
    };

    let button_label = if submitting() {
        submitting_label
    } else {
        submit_label
    };

    let format_total = |amount: Option<i64>| {
        amount
            .map(|total| Money::new(total, &currency).to_string())
            .unwrap_or_else(|| "Overflow".to_string())
    };
    let show_original = show_original_currency() || has_locked_original;

    rsx! {
        Page {
            PageHeader {
                title: "{heading}",
                subtitle: "{subtitle}",
            }

            Card { class: "@container",
                if accounts.is_empty() {
                    Notice {
                        "You need at least one account before posting a transaction."
                    }
                } else {
                    form {
                        class: "flex flex-col gap-4",
                        onsubmit: move |event| onsubmit.call(event),
                        if let Some(err) = form_error() {
                            Notice { tone: layout::Tone::Error, "{err}" }
                        }

                        div { class: "grid gap-4 wide:grid-cols-3",
                            Field { label: "Date", r#for: "txn-date",
                                Input { kind: form::Kind::Date,
                                    id: "txn-date",
                                    r#autocomplete: "off",
                                    value: txn_date,
                                    oninput: move |value| txn_date.set(value),
                                    required: true,
                                }
                            }
                            Field { label: "Description", r#for: "txn-description",
                                Input {
                                    id: "txn-description",
                                    r#autocomplete: "off",
                                    placeholder: "Monthly office rent",
                                    value: txn_desc,
                                    oninput: move |value| txn_desc.set(value),
                                    required: true,
                                }
                            }
                            Field { label: "Reference", r#for: "txn-reference",
                                Input {
                                    id: "txn-reference",
                                    r#autocomplete: "off",
                                    placeholder: "Optional external reference",
                                    value: txn_ref,
                                    oninput: move |value| txn_ref.set(value),
                                }
                            }
                        }

                        div { class: "flex flex-wrap gap-2 @max-editor:order-1",
                            Button {
                                kind: button::Kind::Secondary,
                                size: button::Size::Small,
                                onclick: handle_add_row,
                                "+ Add line"
                            }
                            if !has_locked_original {
                                Button {
                                    kind: button::Kind::Secondary,
                                    size: button::Size::Small,
                                    onclick: move |_| {
                                        if show_original {
                                            let mut rows = entry_rows.write();
                                            for row in rows.iter_mut() {
                                                if !row.is_locked() {
                                                    row.original_amount_str.clear();
                                                    row.original_currency.clear();
                                                }
                                            }
                                            show_original_currency.set(false);
                                        } else {
                                            show_original_currency.set(true);
                                        }
                                    },
                                    if show_original {
                                        "Clear & hide foreign receipt"
                                    } else {
                                        "+ Foreign receipt"
                                    }
                                }
                            }
                        }

                        if show_original {
                            CurrencyDatalist { id: "entry-original-currency-options" }
                        }

                        table { class: "w-full border-separate border-spacing-0 @max-editor:block @max-editor:[&>tbody]:block",
                            thead { class: "@max-editor:hidden",
                                tr {
                                    Column { "Account" }
                                    Column { "Bank txn" }
                                    Column { "Memo" }
                                    Column { "Debit ({currency})" }
                                    Column { "Credit ({currency})" }
                                    if show_original {
                                        Column { "Original receipt" }
                                    }
                                    Column { "Actions" }
                                }
                            }
                            for (index , row) in rows.iter().cloned().enumerate() {
                                tr { class: "group @max-editor:grid @max-editor:grid-cols-2 @max-editor:gap-3 @max-editor:rounded-lg @max-editor:p-3 @max-editor:not-last:mb-3",
                                    class: if row.is_locked() { "bg-warning-soft" } else { "@max-editor:bg-s2" },
                                    td {
                                        class: "{ENTRY_CELL} @max-editor:col-span-full @max-editor:row-start-1",
                                        "data-label": "Account",
                                        Select {
                                            r#autocomplete: "off",
                                            disabled: row.is_locked(),
                                            aria_label: "Account",
                                            onchange: move |value: String| {
                                                if !entry_rows.read()[index].is_locked() {
                                                    entry_rows.write()[index].account_id_str = value;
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
                                                    Select {
                                                        aria_label: "Bank transaction",
                                                        r#autocomplete: "off",
                                                        onchange: move |value: String| {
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
                                                            let mut prefilled = EntryRow::from_bank_prefill(&selected);
                                                            if prefilled.has_original_input() {
                                                                show_original_currency.set(true);
                                                            }
                                                            let mut rows = entry_rows.write();
                                                            if !rows[index].memo.trim().is_empty() {
                                                                prefilled.memo = rows[index].memo.clone();
                                                            }
                                                            rows[index] = prefilled;
                                                        },
                                                        option { value: "", selected: true, "Link bank transaction" }
                                                        for txn in options {
                                                            option { value: "{txn.bank_transaction_id}", "{txn.amount} - {txn.description}" }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }

                                    td {
                                        class: "{ENTRY_CELL} @max-editor:col-span-full @max-editor:row-start-3 @max-editor:before:hidden",
                                        "data-label": "Memo",
                                        Input {
                                            r#autocomplete: "off",
                                            placeholder: "Optional note",
                                            aria_label: "Memo",
                                            value: row.memo.clone(),
                                            readonly: row.is_locked(),
                                            disabled: row.is_locked(),
                                            oninput: move |value| {
                                                if !entry_rows.read()[index].is_locked() {
                                                    entry_rows.write()[index].memo = value;
                                                }
                                            },
                                        }
                                    }

                                    td {
                                        class: "{ENTRY_CELL} @max-editor:row-start-2 @max-editor:col-start-1",
                                        "data-label": "Debit ({currency})",
                                        Input { kind: form::Kind::Amount,
                                            r#autocomplete: "off",
                                            placeholder: "{amount_placeholder}",
                                            value: row.debit_amount_str.clone(),
                                            aria_label: "Debit ({currency})",
                                            readonly: row.is_locked(),
                                            disabled: row.is_locked(),
                                            oninput: move |value| {
                                                if entry_rows.read()[index].is_locked() {
                                                    return;
                                                }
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
                                        "data-label": "Credit ({currency})",
                                        Input { kind: form::Kind::Amount,
                                            r#autocomplete: "off",
                                            placeholder: "{amount_placeholder}",
                                            value: row.credit_amount_str.clone(),
                                            aria_label: "Credit ({currency})",
                                            readonly: row.is_locked(),
                                            disabled: row.is_locked(),
                                            oninput: move |value| {
                                                if entry_rows.read()[index].is_locked() {
                                                    return;
                                                }
                                                let mut rows = entry_rows.write();
                                                rows[index].credit_amount_str = value;
                                                if !rows[index].credit_amount_str.trim().is_empty() {
                                                    rows[index].debit_amount_str.clear();
                                                }
                                            },
                                        }
                                    }

                                    if show_original {
                                        td {
                                            class: "{ENTRY_CELL} @max-editor:col-span-full",
                                            "data-label": "Original receipt",
                                            div { class: "flex gap-2 @editor:flex-col",
                                                Input {
                                                    kind: form::Kind::Amount,
                                                    r#autocomplete: "off",
                                                    placeholder: "Orig. amount",
                                                    aria_label: "Original amount",
                                                    value: row.original_amount_str.clone(),
                                                    readonly: row.is_locked(),
                                                    disabled: row.is_locked(),
                                                    oninput: move |value: String| {
                                                        if !entry_rows.read()[index].is_locked() {
                                                            entry_rows.write()[index].original_amount_str = value;
                                                        }
                                                    },
                                                }
                                                Input {
                                                    class: "@max-editor:max-w-22",
                                                    r#autocomplete: "off",
                                                    list: "entry-original-currency-options",
                                                    maxlength: 3,
                                                    placeholder: "USD",
                                                    aria_label: "Original currency",
                                                    value: row.original_currency.clone(),
                                                    readonly: row.is_locked(),
                                                    disabled: row.is_locked(),
                                                    oninput: move |value: String| {
                                                        if !entry_rows.read()[index].is_locked() {
                                                            entry_rows.write()[index].original_currency = value.to_uppercase();
                                                        }
                                                    },
                                                }
                                            }
                                        }
                                    }

                                    td { class: "@editor:border-t @editor:border-line @editor:p-3 @editor:align-top @max-editor:col-span-full @max-editor:row-start-4 @max-editor:self-end @max-editor:justify-self-end @max-compact:group-has-[td:nth-child(2)_select]:row-start-5",
                                        Button {
                                            kind: if row.is_locked() { button::Kind::Warning } else { button::Kind::Danger },
                                            size: button::Size::Small,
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
                                    span { class: "font-figures font-bold tabular-nums wrap-anywhere", {format_total(debit_total())} }
                                }
                                div { class: "rounded-sm bg-s2 px-3 py-2",
                                    span { class: "block mb-1 text-sm font-medium text-t2", "Credits" }
                                    span { class: "font-figures font-bold tabular-nums wrap-anywhere", {format_total(credit_total())} }
                                }
                                div { class: "col-span-full rounded-sm px-3 py-2",
                                    class: if is_balanced() { "bg-positive-soft text-pos" } else { "bg-negative-soft text-neg" },
                                    span { class: "block mb-1 text-sm font-medium text-t2", "Status" }
                                    span { class: "font-bold",
                                        if has_conflicting_rows() {
                                            "One side per line"
                                        } else if has_invalid_amounts() {
                                            "Invalid amount"
                                        } else if has_invalid_original() {
                                            "Check original currency"
                                        } else if has_incomplete_rows() {
                                            "Incomplete line"
                                        } else if debit_total().is_none() || credit_total().is_none() {
                                            "Total overflow"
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
