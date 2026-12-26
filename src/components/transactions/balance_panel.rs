use super::{crab::Crab, form::EntryRow};
use crate::components::ui::{icon, Heading, Icon, Notice, Tone};
use crate::models::currency::Money;
use dioxus::prelude::*;

const FIGURE: &str = "font-figures text-lg font-bold tabular-nums wrap-anywhere";

#[derive(Clone, PartialEq)]
pub struct Balance {
    currency: String,
    debit: Option<Money>,
    credit: Option<Money>,
    problem: Option<String>,
}

impl Balance {
    pub fn new(rows: &[EntryRow], currency: &str) -> Self {
        let total = |amount: fn(&EntryRow, &str) -> Option<Money>| {
            rows.iter()
                .filter_map(|row| amount(row, currency))
                .try_fold(Money::zero(currency), |total, amount| {
                    total.checked_add(&amount)
                })
        };
        let debit = total(EntryRow::debit_amount);
        let credit = total(EntryRow::credit_amount);
        let difference = debit
            .as_ref()
            .zip(credit.as_ref())
            .and_then(|(debit, credit)| debit.checked_sub(credit));

        Self {
            currency: currency.to_string(),
            debit,
            credit,
            problem: first_problem(rows, currency, difference),
        }
    }

    pub fn is_balanced(&self) -> bool {
        self.problem.is_none()
    }

    pub fn totals(&self) -> Option<(i64, i64)> {
        Some((self.debit.as_ref()?.amount, self.credit.as_ref()?.amount))
    }
}

fn first_problem(rows: &[EntryRow], currency: &str, difference: Option<Money>) -> Option<String> {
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
pub fn BalancePanel(balance: Balance) -> Element {
    let format_total = |total: &Option<Money>| {
        total
            .as_ref()
            .map_or_else(|| "Overflow".to_string(), Money::format_amount)
    };
    let (tone, icon, verdict) = match &balance.problem {
        Some(problem) => (Tone::Error, icon::Kind::Alert, problem.as_str()),
        None => (Tone::Success, icon::Kind::Check, "Balanced"),
    };

    rsx! {
        section { class: "bg-s2 px-4 py-5 phone:p-6",
            div { class: "grid gap-4 gap-x-8 @xl:grid-cols-2 @xl:items-center @5xl:sticky @5xl:top-6 @5xl:grid-cols-1",
                div { class: "col-span-full flex items-baseline justify-between gap-4",
                    Heading { "Balance" }
                    span { class: "text-sm text-t3", "{balance.currency}" }
                }
                Crab { balance: balance.clone() }
                div { class: "flex min-w-0 flex-col gap-4",
                    dl { class: "flex flex-wrap justify-between gap-x-4 gap-y-2",
                        div {
                            dt { class: "text-sm text-t2", "Debit" }
                            dd { class: FIGURE, {format_total(&balance.debit)} }
                        }
                        div { class: "ml-auto text-right",
                            dt { class: "text-sm text-t2", "Credit" }
                            dd { class: FIGURE, {format_total(&balance.credit)} }
                        }
                    }
                    div { role: "status",
                        Notice { tone,
                            Icon { kind: icon }
                            span { class: "min-w-0 flex-1 font-medium", "{verdict}" }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn row(debit: &str, credit: &str) -> EntryRow {
        EntryRow {
            account_id_str: Uuid::nil().to_string(),
            debit_amount_str: debit.to_string(),
            credit_amount_str: credit.to_string(),
            ..EntryRow::new()
        }
    }

    #[test]
    fn the_first_problem_in_the_lines_is_reported() {
        let mut half_receipt = row("10", "");
        half_receipt.original_amount_str = "2".to_string();
        let mut no_account = row("10", "");
        no_account.account_id_str.clear();
        let largest = "92233720368547758.07";

        for (rows, expected) in [
            ([row("10", ""), row("", "10")], None),
            ([row("10", "10"), row("", "10")], Some("One side per line")),
            ([row("ten", ""), row("", "10")], Some("Invalid amount")),
            (
                [half_receipt, row("", "10")],
                Some("Check original currency"),
            ),
            ([no_account, row("", "10")], Some("Incomplete line")),
            ([row(largest, ""), row(largest, "")], Some("Total overflow")),
            (
                [row("10", ""), row("", "212.50")],
                Some("Out of balance by 202,50\u{a0}SEK"),
            ),
            ([EntryRow::new(), EntryRow::new()], Some("Not balanced")),
        ] {
            let balance = Balance::new(&rows, "SEK");
            assert_eq!(balance.problem.as_deref(), expected);
            assert_eq!(balance.is_balanced(), expected.is_none());
        }
    }
}
