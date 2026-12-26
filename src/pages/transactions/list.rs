use crate::{
    components::ui::{
        button, icon, Button, ButtonLink, EmptyState, Heading, Icon, Notice, Page, PageHeader, Tone,
    },
    layouts::signed_in::use_active_ledger,
    models::transaction::{EntryType, Transaction},
    Route,
};
use chrono::{Datelike, Local, NaiveDate, NaiveWeek, Weekday};
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/ledgers/:ledger_id/transactions")]
async fn list_transactions(ledger_id: Uuid) -> Result<Vec<Transaction>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;

        return Ok(storage.transactions.list(access.ledger_id()).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[post("/api/ledgers/:ledger_id/transactions/:id/delete")]
async fn delete_transaction(ledger_id: Uuid, id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_writable_ledger;

        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Editor).await?;

        if !storage.transactions.delete(access.ledger_id(), id).await? {
            return Err(ServerFnError::new("Transaction not found"));
        }
    }

    Ok(())
}

fn week_of(date: NaiveDate) -> NaiveWeek {
    date.week(Weekday::Mon)
}

#[derive(Clone, Copy, PartialEq)]
struct Today(NaiveDate);

impl Today {
    fn week_label(self, week: NaiveWeek) -> String {
        if week == week_of(self.0) {
            return "This week".to_string();
        }
        let (first, last) = (week.first_day(), week.last_day());
        if first.year() != last.year() {
            return format!(
                "{} – {}",
                first.format("%-d %b %Y"),
                last.format("%-d %b %Y")
            );
        }
        let dates = if first.month() == last.month() {
            format!("{}–{}", first.day(), last.format("%-d %b"))
        } else {
            format!("{} – {}", first.format("%-d %b"), last.format("%-d %b"))
        };
        if last.year() == self.0.year() {
            dates
        } else {
            format!("{dates} {}", last.year())
        }
    }

    fn day_label(self, date: NaiveDate) -> String {
        match (self.0 - date).num_days() {
            0 => "Today".to_string(),
            1 => "Yesterday".to_string(),
            _ => date.format("%-d %b").to_string(),
        }
    }
}

#[component]
pub fn Transactions(ledger_id: Uuid) -> Element {
    let mut transactions = use_loader(use_reactive!(|ledger_id| list_transactions(ledger_id)))?;
    let server_today = use_server_cached(|| Local::now().date_naive());
    let mut today = use_signal(|| server_today);

    use_effect(move || today.set(Local::now().date_naive()));

    let today = Today(today());
    let transactions_by_date = transactions.read();
    let count = transactions_by_date.len();
    let weeks = transactions_by_date
        .chunk_by(|a, b| week_of(a.date) == week_of(b.date))
        .map(|week| (week_of(week[0].date), week.to_vec()));

    rsx! {
        div { class: "max-w-4xl",
            Page {
                PageHeader {
                    title: "Transactions",
                    subtitle: (count > 0).then(|| format!("{count} in total")),
                }

                if count == 0 {
                    EmptyState {
                        title: "No transactions yet",
                        description: "Use New transaction to post your first balanced transaction.",
                    }
                }

                for (week , week_transactions) in weeks {
                    section { key: "{week.first_day()}",
                        Heading { class: "mb-2.5 px-1.5", {today.week_label(week)} }
                        ul { class: "rounded-card bg-s1 p-1.5 max-phone:p-1", role: "list",
                            for transaction in week_transactions {
                                TransactionRow {
                                    key: "{transaction.id}",
                                    ledger_id,
                                    transaction,
                                    today,
                                    ondeleted: move |_| transactions.restart(),
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn TransactionRow(
    ledger_id: Uuid,
    transaction: Transaction,
    today: Today,
    ondeleted: EventHandler,
) -> Element {
    let can_write = use_active_ledger().can_write(ledger_id);
    let mut expanded = use_signal(|| false);
    let mut delete_error = use_signal(|| None::<String>);

    let id = transaction.id;
    let total = transaction
        .total()
        .map_or_else(|| "Overflow".to_string(), |total| total.format_with_symbol());
    let sides = [EntryType::Debit, EntryType::Credit];

    let handle_delete = move |_| async move {
        delete_error.set(None);
        match delete_transaction(ledger_id, id).await {
            Ok(_) => ondeleted.call(()),
            Err(err) => delete_error.set(Some(err.to_string())),
        }
    };

    rsx! {
        li { class: "border-line not-first:border-t",
            button {
                class: "group/row flex min-h-18 w-full cursor-pointer items-center gap-4 rounded-lg px-3.5 py-2.5 text-left
                    -outline-offset-3 transition-colors not-aria-expanded:hover:bg-s2 max-phone:gap-3 max-phone:px-2.5",
                r#type: "button",
                aria_expanded: "{expanded}",
                aria_controls: "transaction-{id}",
                onclick: move |_| expanded.toggle(),
                span { class: "min-w-0 flex-1",
                    span { class: "line-clamp-2 leading-snug font-medium wrap-anywhere group-aria-expanded/row:line-clamp-none",
                        "{transaction.description}"
                    }
                    span { class: "mt-0.5 flex items-center gap-x-2 text-sm text-t2 max-phone:flex-wrap",
                        span { class: "truncate", {transaction.accounts_label()} }
                        if transaction.is_from_bank() {
                            span { class: "flex shrink-0 items-center gap-1 text-t3",
                                Icon { kind: icon::Kind::Import, class: "size-4" }
                                "From bank"
                            }
                        }
                    }
                }
                span { class: "shrink-0 text-right",
                    span { class: "block font-figures font-bold tabular-nums", "{total}" }
                    time { class: "block text-sm text-t3", datetime: "{transaction.date}",
                        {today.day_label(transaction.date)}
                    }
                }
                Icon {
                    kind: icon::Kind::Chevron,
                    class: "size-5.5 text-t2 transition-transform duration-500 ease-spring group-aria-expanded/row:rotate-180",
                }
            }
            div {
                id: "transaction-{id}",
                class: "grid transition-[grid-template-rows] duration-500 ease-settle",
                class: if expanded() { "grid-rows-[1fr]" } else { "grid-rows-[0fr]" },
                "inert": if !expanded() { "true" },
                div { class: "min-h-0 overflow-hidden",
                    div {
                        class: "mx-3.5 mb-3.5 rounded-lg bg-s2 px-4 pt-3.5 pb-3 transition duration-500 ease-spring
                            max-phone:mx-2 max-phone:mb-2.5 max-phone:p-3 max-narrow:mx-0",
                        class: if !expanded() { "-translate-y-2.5 scale-98 opacity-0" },
                        table { class: "w-full text-sm phone:text-base",
                            thead { class: "text-xs text-t3 *:*:pb-1.5 *:*:font-medium",
                                tr {
                                    th { class: "text-left", "Account" }
                                    for side in sides {
                                        th { class: "pl-2.5 text-right", "{side}" }
                                    }
                                }
                            }
                            tbody { class: "align-baseline",
                                for entry in &transaction.entries {
                                    tr { class: "border-t border-line",
                                        td { class: "py-2",
                                            div { class: "gap-x-2 wrap-anywhere phone:flex phone:items-baseline",
                                                if let Some(code) = &entry.account_code {
                                                    span { class: "shrink-0 font-figures text-xs font-semibold tabular-nums text-t3 max-phone:block", "{code}" }
                                                }
                                                {entry.account_display_name()}
                                            }
                                            if let Some(memo) = &entry.memo {
                                                p { class: "text-sm wrap-anywhere text-t2", "{memo}" }
                                            }
                                            if let Some(original) = entry.original_label() {
                                                p { class: "font-figures text-sm wrap-anywhere tabular-nums text-t3", "{original}" }
                                            }
                                        }
                                        for side in sides {
                                            td { class: "py-2 pl-2.5 text-right font-figures font-semibold tabular-nums phone:w-30 max-narrow:text-xs",
                                                if entry.entry_type == side {
                                                    {entry.amount.format_amount()}
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(error) = delete_error() {
                            Notice { tone: Tone::Error, class: "mt-2.5", "{error}" }
                        }
                        div { class: "mt-2.5 flex flex-wrap items-center gap-2.5",
                            if let Some(reference) = &transaction.reference {
                                p { class: "text-sm wrap-anywhere text-t2", "Reference {reference}" }
                            }
                            if can_write {
                                div { class: "ml-auto flex gap-2.5",
                                    ButtonLink {
                                        kind: button::Kind::Secondary,
                                        size: button::Size::Small,
                                        to: Route::EditTransaction { ledger_id, id },
                                        Icon { kind: icon::Kind::Edit, class: "size-4.5" }
                                        "Edit"
                                    }
                                    Button {
                                        kind: button::Kind::Danger,
                                        size: button::Size::Small,
                                        onclick: handle_delete,
                                        Icon { kind: icon::Kind::Delete, class: "size-4.5" }
                                        "Delete"
                                    }
                                }
                            }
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

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn weeks_run_from_monday_to_sunday() {
        assert!(week_of(date("2026-10-19")) == week_of(date("2026-10-25")));
        assert!(week_of(date("2026-10-25")) != week_of(date("2026-10-26")));
        assert!(week_of(date("2026-12-28")) == week_of(date("2027-01-03")));
    }

    #[test]
    fn week_headings_show_the_year_only_when_it_is_needed() {
        let today = Today(date("2026-10-26"));
        for (day, expected) in [
            ("2026-11-01", "This week"),
            ("2026-10-25", "19–25 Oct"),
            ("2026-10-01", "28 Sep – 4 Oct"),
            ("2027-01-01", "28 Dec 2026 – 3 Jan 2027"),
            ("2026-01-01", "29 Dec 2025 – 4 Jan 2026"),
            ("2025-10-26", "20–26 Oct 2025"),
            ("2025-10-01", "29 Sep – 5 Oct 2025"),
        ] {
            assert_eq!(today.week_label(week_of(date(day))), expected);
        }
        assert_eq!(
            Today(date("2026-12-28")).week_label(week_of(date("2027-01-03"))),
            "This week"
        );
    }
}
