use super::{
    balance_panel::BalancePanel,
    line_card::{LineCard, LineHeadings, LockedLineCard},
};
use crate::components::{
    currency::input::CurrencyDatalist,
    ui::{
        button, icon, input, Button, ButtonLink, Field, Heading, Icon, Input, Notice, Page,
        PageHeader, Tone,
    },
};
use crate::models::{
    account::Account,
    bank_sync::BankTransactionPrefill,
    currency::{normalize_currency_code, Money},
    transaction::{EntryType, JournalEntry},
};
use crate::Route;
use dioxus::{
    html::{ScrollBehavior, ScrollLogicalPosition, ScrollToOptions},
    prelude::*,
};
use uuid::Uuid;

#[derive(Clone, PartialEq)]
pub struct EntryRow {
    pub account_id_str: String,
    pub memo: String,
    pub debit_amount_str: String,
    pub credit_amount_str: String,
    pub original_amount_str: String,
    pub original_currency: String,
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
        let amount_str = entry.amount.input_amount();
        let (debit_amount_str, credit_amount_str) = match entry.entry_type {
            EntryType::Debit => (amount_str, String::new()),
            EntryType::Credit => (String::new(), amount_str),
        };
        let (original_amount_str, original_currency) = match &entry.original {
            Some(orig) => (orig.input_amount(), orig.currency.clone()),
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
        let amount_str = prefill.amount.abs().input_amount();
        let (debit_amount_str, credit_amount_str) = if prefill.amount.amount >= 0 {
            (amount_str, String::new())
        } else {
            (String::new(), amount_str)
        };
        let (original_amount_str, original_currency) = match &prefill.original {
            Some(orig) => (orig.abs().input_amount(), orig.currency.clone()),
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

    pub fn parse_amount(amount_str: &str, currency: &str) -> Option<Money> {
        Money::parse(amount_str, currency)
            .ok()
            .filter(|money| money.amount > 0)
    }

    pub fn debit_amount(&self, currency: &str) -> Option<Money> {
        Self::parse_amount(&self.debit_amount_str, currency)
    }

    pub fn credit_amount(&self, currency: &str) -> Option<Money> {
        Self::parse_amount(&self.credit_amount_str, currency)
    }

    pub fn has_invalid_amount(&self, currency: &str) -> bool {
        (!self.debit_amount_str.trim().is_empty() && self.debit_amount(currency).is_none())
            || (!self.credit_amount_str.trim().is_empty() && self.credit_amount(currency).is_none())
    }

    pub fn journal_entry(&self, currency: &str) -> Option<(EntryType, Money)> {
        match (self.debit_amount(currency), self.credit_amount(currency)) {
            (Some(amount), None) => Some((EntryType::Debit, amount)),
            (None, Some(amount)) => Some((EntryType::Credit, amount)),
            _ => None,
        }
    }

    pub fn has_conflicting_amounts(&self, currency: &str) -> bool {
        self.debit_amount(currency).is_some() && self.credit_amount(currency).is_some()
    }

    pub fn is_incomplete(&self, currency: &str) -> bool {
        let has_account = Uuid::parse_str(&self.account_id_str).is_ok();
        let has_entry = self.journal_entry(currency).is_some();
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
        let original = Money::parse(amt_str, currency)?;
        if original.amount <= 0 {
            return Err("Original amount must be greater than zero".to_string());
        }
        Ok(Some(original))
    }
}

fn balance_problem(
    rows: &[EntryRow],
    currency: &str,
    debit: Option<&Money>,
    credit: Option<&Money>,
) -> Option<String> {
    let any = |check: fn(&EntryRow, &str) -> bool| rows.iter().any(|row| check(row, currency));
    let entry_count = rows
        .iter()
        .filter(|row| row.journal_entry(currency).is_some() && !row.account_id_str.is_empty())
        .count();

    let problem = if any(EntryRow::has_conflicting_amounts) {
        "One side per line"
    } else if any(EntryRow::has_invalid_amount) {
        "Invalid amount"
    } else if rows
        .iter()
        .any(|row| row.original_purchase(currency).is_err())
    {
        "Check original currency"
    } else if any(EntryRow::is_incomplete) {
        "Incomplete line"
    } else {
        let difference = debit
            .zip(credit)
            .and_then(|(debit, credit)| debit.checked_sub(credit));
        match difference {
            None => "Total overflow",
            Some(difference) if difference.amount != 0 => {
                return Some(format!("Out of balance by {}", difference.abs()));
            }
            Some(_) if entry_count >= 2 => return None,
            Some(_) => "Not balanced",
        }
    };
    Some(problem.to_string())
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
    source: Option<Element>,
) -> Element {
    let mut show_original_currency =
        use_signal(|| entry_rows.read().iter().any(EntryRow::has_original_input));
    let mut is_ready = use_signal(|| false);
    use_effect(move || is_ready.set(true));

    let rows = entry_rows();
    let has_locked_original = rows
        .iter()
        .any(|row| row.is_locked() && row.has_original_input());
    let show_original = show_original_currency() || has_locked_original;
    let removable = rows.len() > 2;

    let total = |amount: fn(&EntryRow, &str) -> Option<Money>| {
        rows.iter()
            .filter_map(|row| amount(row, &currency))
            .try_fold(Money::zero(&currency), |total, amount| {
                total.checked_add(&amount)
            })
    };
    let debit = total(EntryRow::debit_amount);
    let credit = total(EntryRow::credit_amount);
    let problem = balance_problem(&rows, &currency, debit.as_ref(), credit.as_ref());
    let is_balanced = problem.is_none();

    let focus_new_line = move |event: MountedEvent| async move {
        if *is_ready.peek() {
            let _ = event.set_focus(true).await;
        }
    };

    let show_error = move |event: MountedEvent| async move {
        let _ = event
            .scroll_to_with_options(ScrollToOptions {
                behavior: ScrollBehavior::Instant,
                vertical: ScrollLogicalPosition::Nearest,
                horizontal: ScrollLogicalPosition::Nearest,
            })
            .await;
    };

    let mut link_line = move |index: usize, txn: BankTransactionPrefill| {
        let mut linked = EntryRow::from_bank_prefill(&txn);
        if linked.has_original_input() {
            show_original_currency.set(true);
        }
        let mut rows = entry_rows.write();
        if !rows[index].memo.trim().is_empty() {
            linked.memo = rows[index].memo.clone();
        }
        rows[index] = linked;
    };

    let mut unlink_line = move |index: usize| {
        let confirmed = web_sys_confirm(
            "This row is linked to a bank transaction. Removing it will unlink the bank transaction and reset it to pending. Continue?",
        );
        if confirmed {
            entry_rows.write()[index] = EntryRow::new();
        }
    };

    let mut remove_line = move |index: usize| {
        let mut rows = entry_rows.write();
        if rows.len() > 2 {
            rows.remove(index);
        }
    };

    rsx! {
        Page {
            PageHeader { title: heading, subtitle }

            if accounts.is_empty() {
                Notice { "You need at least one account before posting a transaction." }
            } else {
                div { class: "@container",
                    form {
                        class: "grid grid-cols-1 overflow-clip rounded-card bg-s1 phone:rounded-4xl @5xl:grid-cols-[minmax(0,1fr)_20rem] @7xl:grid-cols-[minmax(0,1fr)_26rem] max-phone:**:scroll-mb-20",
                        onsubmit: move |event| onsubmit.call(event),
                        div { class: "@container min-w-0 px-4 py-5 phone:p-6",
                            {source}
                            div { class: "grid gap-4 @xl:grid-cols-[10.5rem_minmax(0,1fr)_12.5rem]",
                                Field { label: "Date", r#for: "txn-date",
                                    Input {
                                        kind: input::Kind::Date,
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
                                Field { label: "Reference (optional)", r#for: "txn-reference",
                                    Input {
                                        id: "txn-reference",
                                        r#autocomplete: "off",
                                        value: txn_ref,
                                        oninput: move |value| txn_ref.set(value),
                                    }
                                }
                            }

                            div { class: "mt-6 mb-4 flex items-baseline justify-between gap-4",
                                Heading { class: "text-lg", "Lines" }
                                span { class: "text-sm text-t3", "Amounts in {currency}" }
                            }
                            if show_original {
                                CurrencyDatalist { id: "entry-original-currency-options" }
                            }
                            LineHeadings {}
                            div { class: "flex flex-col gap-3.5",
                                for (index , row) in rows.into_iter().enumerate() {
                                    if row.is_locked() {
                                        LockedLineCard {
                                            index,
                                            row,
                                            accounts: accounts.clone(),
                                            currency: currency.clone(),
                                            onunlink: move |_| unlink_line(index),
                                            onmounted: focus_new_line,
                                        }
                                    } else {
                                        LineCard {
                                            index,
                                            row,
                                            rows: entry_rows,
                                            accounts: accounts.clone(),
                                            currency: currency.clone(),
                                            pending_bank_txns,
                                            show_original,
                                            removable,
                                            onlink: move |txn| link_line(index, txn),
                                            onremove: move |_| remove_line(index),
                                            onmounted: focus_new_line,
                                        }
                                    }
                                }
                            }
                            div { class: "mt-4 flex flex-wrap gap-3",
                                Button {
                                    kind: button::Kind::Neutral,
                                    size: button::Size::Small,
                                    onclick: move |_| entry_rows.write().push(EntryRow::new()),
                                    Icon { kind: icon::Kind::Add, class: "size-4.5" }
                                    "Add line"
                                }
                                if !has_locked_original {
                                    Button {
                                        kind: button::Kind::Neutral,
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
                                            }
                                            show_original_currency.set(!show_original);
                                        },
                                        if show_original {
                                            Icon { kind: icon::Kind::Close, class: "size-4.5" }
                                            "Clear & hide foreign receipt"
                                        } else {
                                            Icon { kind: icon::Kind::Add, class: "size-4.5" }
                                            "Foreign receipt"
                                        }
                                    }
                                }
                            }
                        }

                        BalancePanel { debit, credit, currency: currency.clone(), problem }

                        if let Some(err) = form_error() {
                            div {
                                class: "col-span-full border-t border-line px-4 py-3 phone:px-6 phone:py-5",
                                role: "alert",
                                onmounted: show_error,
                                Notice { tone: Tone::Error, "{err}" }
                            }
                        }

                        div { class: "col-span-full flex justify-end gap-3 border-t border-line bg-s1 px-4 pt-3 pb-6 phone:px-6 phone:py-5
                                max-phone:sticky max-phone:bottom-[calc(4.75rem+env(safe-area-inset-bottom))] max-phone:z-10",
                            ButtonLink {
                                to: Route::Transactions {},
                                kind: button::Kind::Neutral,
                                class: "max-phone:flex-1 max-phone:px-3",
                                "Cancel"
                            }
                            Button {
                                r#type: "submit",
                                class: "max-phone:flex-auto max-phone:px-3",
                                disabled: !is_balanced || submitting(),
                                Icon { kind: icon::Kind::Check }
                                if submitting() {
                                    "{submitting_label}"
                                } else {
                                    "{submit_label}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn row(debit: &str, credit: &str) -> EntryRow {
        EntryRow {
            account_id_str: Uuid::nil().to_string(),
            debit_amount_str: debit.to_string(),
            credit_amount_str: credit.to_string(),
            ..EntryRow::new()
        }
    }

    fn problem(rows: &[EntryRow], debit: Option<i64>, credit: Option<i64>) -> Option<String> {
        let [debit, credit] =
            [debit, credit].map(|total| total.map(|amount| Money::new(amount, "SEK")));
        balance_problem(rows, "SEK", debit.as_ref(), credit.as_ref())
    }

    #[test]
    fn the_first_problem_in_the_lines_is_reported() {
        let balanced = [row("10", ""), row("", "10")];
        assert_eq!(problem(&balanced, Some(1000), Some(1000)), None);

        let mut half_receipt = row("10", "");
        half_receipt.original_amount_str = "2".to_string();
        let mut no_account = row("10", "");
        no_account.account_id_str.clear();

        for (first, expected) in [
            (row("10", "10"), "One side per line"),
            (row("ten", ""), "Invalid amount"),
            (half_receipt, "Check original currency"),
            (no_account, "Incomplete line"),
        ] {
            let rows = [first, row("", "10")];
            assert_eq!(
                problem(&rows, Some(1000), Some(1000)).as_deref(),
                Some(expected)
            );
        }
        assert_eq!(
            problem(&balanced, None, Some(1000)).as_deref(),
            Some("Total overflow")
        );
        assert_eq!(
            problem(&balanced, Some(1000), Some(21250)).as_deref(),
            Some("Out of balance by 202,50\u{a0}SEK")
        );
        assert_eq!(
            problem(&[EntryRow::new(), EntryRow::new()], Some(0), Some(0)).as_deref(),
            Some("Not balanced")
        );
    }
}
