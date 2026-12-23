use crate::{
    components::{button::Button, currency_datalist::CurrencyDatalist},
    models::{
        account::Account,
        bank_sync::BankTransactionPrefill,
        currency::{format_minor, minor_unit_for, normalize_currency_code, parse_minor, Money},
        transaction::{EntryType, JournalEntry},
    },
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
        (self.has_original_input() && (!has_account || !has_entry)) || (has_entry && !has_account)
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

    let submit_button_class = if is_balanced() {
        "btn btn-primary"
    } else {
        "btn btn-secondary"
    };

    let button_label = if submitting() {
        submitting_label
    } else {
        submit_label
    };

    let show_original = show_original_currency() || has_locked_original;

    rsx! {
        div { class: "app-container",
            div { class: "page-stack",
                div { class: "section-header",
                    div {
                        h1 { class: "section-title", "{heading}" }
                        p { class: "section-subtitle", "{subtitle}" }
                    }
                }

                section { class: "editor-shell",
                    if accounts.is_empty() {
                        div { class: "message message-info",
                            "You need at least one account before posting a transaction."
                        }
                    } else {
                        form {
                            class: "stack-lg",
                            onsubmit: move |event| onsubmit.call(event),
                            if let Some(err) = form_error() {
                                div { class: "message message-error", "{err}" }
                            }

                            div { class: "form-grid three-up",
                                div { class: "field-block",
                                    label {
                                        class: "field-label",
                                        r#for: "txn-date",
                                        "Date"
                                    }
                                    input {
                                        id: "txn-date",
                                        class: "input",
                                        r#type: "date",
                                        r#autocomplete: "off",
                                        value: txn_date,
                                        oninput: move |e| txn_date.set(e.value()),
                                        required: true,
                                    }
                                }
                                div { class: "field-block",
                                    label {
                                        class: "field-label",
                                        r#for: "txn-description",
                                        "Description"
                                    }
                                    input {
                                        id: "txn-description",
                                        class: "input",
                                        r#type: "text",
                                        r#autocomplete: "off",
                                        placeholder: "Monthly office rent",
                                        value: txn_desc,
                                        oninput: move |e| txn_desc.set(e.value()),
                                        required: true,
                                    }
                                }
                                div { class: "field-block",
                                    label {
                                        class: "field-label",
                                        r#for: "txn-reference",
                                        "Reference"
                                    }
                                    input {
                                        id: "txn-reference",
                                        class: "input",
                                        r#type: "text",
                                        r#autocomplete: "off",
                                        placeholder: "Optional external reference",
                                        value: txn_ref,
                                        oninput: move |e| txn_ref.set(e.value()),
                                    }
                                }
                            }

                            div { class: "actions-row",
                                Button {
                                    r#type: "button",
                                    class: "btn btn-secondary btn-sm entry-add".to_string(),
                                    onclick: handle_add_row,
                                    "+ Add line"
                                }
                                if !has_locked_original {
                                    Button {
                                        r#type: "button",
                                        class: "btn btn-secondary btn-sm".to_string(),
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

                            table { class: "data-table entry-table",
                                thead {
                                    tr {
                                        th { "Account" }
                                        th { "Bank txn" }
                                        th { "Memo" }
                                        th { "Debit ({currency})" }
                                        th { "Credit ({currency})" }
                                        if show_original {
                                            th { "Original receipt" }
                                        }
                                        th { class: "col-actions", "Actions" }
                                    }
                                }
                                for (index , row) in rows.iter().cloned().enumerate() {
                                    tr { class: if row.is_locked() { "entry-row-locked" } else { "" },
                                        td {
                                            class: "entry-account",
                                            "data-label": "Account",
                                            select {
                                                class: "select",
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
                                            class: "entry-bank",
                                            "data-label": "Bank transaction",
                                            {
                                                let available_bank_txns = available_bank_txns_by_row[index].clone();
                                                let options = available_bank_txns.clone();
                                                rsx! {
                                                    if row.is_locked() {
                                                        span { class: "tiny-text muted", "Linked" }
                                                    } else if pending_bank_txn_state.is_none() {
                                                        span { class: "tiny-text muted", "Loading..." }
                                                    } else if pending_bank_txn_state.as_ref().is_some_and(Result::is_err) {
                                                        span { class: "tiny-text text-negative", "Lookup failed" }
                                                    } else if available_bank_txns.is_empty() {
                                                        span { class: "tiny-text muted", "No same-date matches" }
                                                    } else {
                                                        select {
                                                            class: "select",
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
                                                                let prefilled = EntryRow::from_bank_prefill(&selected);
                                                                let has_original = prefilled.has_original_input();
                                                                let mut rows = entry_rows.write();
                                                                rows[index].account_id_str = prefilled.account_id_str;
                                                                if rows[index].memo.trim().is_empty() {
                                                                    rows[index].memo = prefilled.memo;
                                                                }
                                                                rows[index].debit_amount_str = prefilled.debit_amount_str;
                                                                rows[index].credit_amount_str = prefilled.credit_amount_str;
                                                                rows[index].original_amount_str = prefilled.original_amount_str;
                                                                rows[index].original_currency = prefilled.original_currency;
                                                                rows[index].locked_bank_transaction_id = prefilled.locked_bank_transaction_id;
                                                                if has_original {
                                                                    show_original_currency.set(true);
                                                                }
                                                            },
                                                            option { value: "", selected: true, "Link bank transaction" }
                                                            for txn in options {
                                                                option {
                                                                    value: "{txn.bank_transaction_id}",
                                                                    "{txn.amount} - {txn.description}"
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }

                                        td {
                                            class: "entry-memo",
                                            "data-label": "Memo",
                                            input {
                                                class: "input",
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
                                            class: "entry-debit",
                                            "data-label": "Debit",
                                            input {
                                                class: "input",
                                                r#type: "text",
                                                r#autocomplete: "off",
                                                inputmode: "decimal",
                                                placeholder: "{amount_placeholder}",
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
                                            class: "entry-credit",
                                            "data-label": "Credit",
                                            input {
                                                class: "input",
                                                r#type: "text",
                                                r#autocomplete: "off",
                                                inputmode: "decimal",
                                                placeholder: "{amount_placeholder}",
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

                                        if show_original {
                                            td {
                                                class: "entry-original",
                                                "data-label": "Original receipt",
                                                div { class: "actions-row",
                                                    input {
                                                        class: "input",
                                                        r#type: "text",
                                                        r#autocomplete: "off",
                                                        inputmode: "decimal",
                                                        placeholder: "Orig. amount",
                                                        aria_label: "Original amount",
                                                        value: row.original_amount_str.clone(),
                                                        readonly: row.is_locked(),
                                                        disabled: row.is_locked(),
                                                        oninput: move |e| {
                                                            if !entry_rows.read()[index].is_locked() {
                                                                entry_rows.write()[index].original_amount_str = e.value();
                                                            }
                                                        },
                                                    }
                                                    input {
                                                        class: "input",
                                                        style: "max-width: 5.5rem;",
                                                        r#type: "text",
                                                        r#autocomplete: "off",
                                                        list: "entry-original-currency-options",
                                                        maxlength: 3,
                                                        placeholder: "USD",
                                                        aria_label: "Original currency",
                                                        value: row.original_currency.clone(),
                                                        readonly: row.is_locked(),
                                                        disabled: row.is_locked(),
                                                        oninput: move |e| {
                                                            if !entry_rows.read()[index].is_locked() {
                                                                entry_rows.write()[index].original_currency = e.value().to_uppercase();
                                                            }
                                                        },
                                                    }
                                                }
                                            }
                                        }

                                        td { class: "align-end entry-remove",
                                            Button {
                                                r#type: "button",
                                                class: if row.is_locked() { "btn btn-warning btn-sm".to_string() } else { "btn btn-danger btn-sm".to_string() },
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

                            div { class: "composer-summary",
                                div { class: "summary-metrics",
                                    div { class: "summary-pill",
                                        span { class: "summary-pill-label", "Debits" }
                                        span { class: "summary-pill-value mono",
                                            {
                                                debit_total()
                                                    .map(|total| Money::new(total, &currency).to_string())
                                                    .unwrap_or_else(|| "Overflow".to_string())
                                            }
                                        }
                                    }
                                    div { class: "summary-pill",
                                        span { class: "summary-pill-label", "Credits" }
                                        span { class: "summary-pill-value mono",
                                            {
                                                credit_total()
                                                    .map(|total| Money::new(total, &currency).to_string())
                                                    .unwrap_or_else(|| "Overflow".to_string())
                                            }
                                        }
                                    }
                                    div { class: if is_balanced() { "summary-pill chip-positive" } else { "summary-pill chip-negative" },
                                        span { class: "summary-pill-label", "Status" }
                                        span { class: "summary-pill-value",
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
                                    class: submit_button_class.to_string(),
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
