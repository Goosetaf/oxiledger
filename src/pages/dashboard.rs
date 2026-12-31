mod activity;
#[cfg(feature = "server")]
mod data;
mod month;
mod position;
mod spending;

use crate::{
    components::ui::{ButtonLink, EmptyState, Notice, Page, PageHeader, Tone},
    layouts::signed_in::use_active_ledger,
    models::currency::Money,
    Route,
};
use activity::{Expiry, RecentTransactions, ToPost};
use chrono::{DateTime, Local, NaiveDate, TimeZone, Utc};
use dioxus::prelude::*;
use month::Month;
use position::Position;
use serde::{Deserialize, Serialize};
use spending::Spending;
use uuid::Uuid;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct DashboardData {
    ledger_id: Uuid,
    today: NaiveDate,
    has_accounts: bool,
    summary: Option<Summary>,
    recent: Vec<Recent>,
    imports: Vec<Import>,
    renewal: Option<Renewal>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Summary {
    daily: Vec<Money>,
    income: Money,
    spent: Money,
    kept: Money,
    categories: Vec<Category>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Category {
    id: Uuid,
    name: String,
    amount: Money,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum RecentKind {
    Income,
    Expense(usize),
    Other,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Recent {
    id: Uuid,
    kind: RecentKind,
    date: NaiveDate,
    description: String,
    accounts: String,
    amount: Option<Money>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Import {
    id: Uuid,
    bank: Option<String>,
    date: NaiveDate,
    description: String,
    amount: Money,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Renewal {
    id: Uuid,
    name: String,
    until: DateTime<Utc>,
}

impl Renewal {
    fn days(&self, now: DateTime<impl TimeZone>) -> i64 {
        if self.until <= now {
            return -1;
        }
        let expiry = self.until.with_timezone(&now.timezone()).date_naive();
        (expiry - now.date_naive()).num_days()
    }
}

#[get("/api/ledgers/:ledger_id/dashboard/:today")]
async fn get_dashboard(ledger_id: Uuid, today: NaiveDate) -> Result<DashboardData, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{models::ledger::LedgerRole, server::auth::require_ledger_role};
        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;
        return Ok(data::load(&storage, &access, today).await?);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[component]
pub fn Dashboard(ledger_id: Uuid) -> Element {
    let can_write = use_active_ledger().can_write(ledger_id);
    let initial = use_server_cached(|| Local::now().fixed_offset());
    let mut local = use_signal(|| None);
    use_effect(move || local.set(Some(Local::now())));
    let date = use_memo(move || local().map_or(initial.date_naive(), |now| now.date_naive()));
    let data = use_loader(use_reactive!(|ledger_id| get_dashboard(ledger_id, date())))?
        .read()
        .clone();
    if data.ledger_id != ledger_id {
        return rsx! { Page { Notice { "Loading page..." } } };
    }
    let today = data.today;
    let renewal = data.renewal.and_then(|renewal| {
        let days = match local() {
            Some(now) => renewal.days(now),
            None => renewal.days(initial),
        };
        (days <= 14).then_some((renewal, days))
    });
    let show_bank = can_write && (renewal.is_some() || !data.imports.is_empty());
    rsx! {
        Page {
            PageHeader { title: "Dashboard", subtitle: today.format("%A %-d %B").to_string() }
            if !data.has_accounts {
                EmptyState {
                    title: "No accounts yet",
                    description: "Create your first account to start seeing balances here.",
                    if can_write {
                        ButtonLink { to: Route::NewAccount { ledger_id }, "Create an account" }
                    }
                }
            } else if let Some(summary) = data.summary {
                div { class: "@container/dashboard",
                    div { class: "grid grid-cols-1 items-start gap-5.5 xl:grid-cols-[minmax(0,1fr)_22.5rem] xl:gap-x-6.5 min-[1600px]:grid-cols-[minmax(0,1fr)_25rem]",
                        div { class: "contents xl:flex xl:min-w-0 xl:flex-col xl:gap-5.5 xl:@container/main",
                            Position { today, daily: summary.daily }
                            div { class: "contents xl:flex xl:flex-col xl:gap-5.5 @min-[1000px]/main:grid @min-[1000px]/main:grid-cols-[1.12fr_1fr] @min-[1000px]/main:items-start",
                                div { class: "order-4 min-w-0",
                                    Spending { spent: summary.spent.clone(), categories: summary.categories }
                                }
                                div { class: "order-5 min-w-0",
                                    RecentTransactions { ledger_id, today, rows: data.recent }
                                }
                            }
                        }
                        div {
                            class: "order-2 grid min-w-0 items-start gap-5.5",
                            class: if show_bank { "@min-[760px]/dashboard:max-xl:grid-cols-2" },
                            Month { today, income: summary.income, spent: summary.spent, kept: summary.kept }
                            if show_bank {
                                div { class: "flex min-w-0 flex-col gap-5.5",
                                    if let Some((renewal, days)) = renewal { Expiry { renewal, days } }
                                    if !data.imports.is_empty() { ToPost { ledger_id, imports: data.imports } }
                                }
                            }
                        }
                    }
                }
            } else {
                Notice { tone: Tone::Error, "The ledger totals are too large to display." }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renewal_uses_the_local_calendar_across_utc_midnight() {
        let renewal = Renewal {
            id: Uuid::nil(),
            name: String::new(),
            until: "2027-01-01T08:00:00Z".parse().unwrap(),
        };
        for (now, days) in [
            ("2027-01-01T00:30:00+01:00", 0),
            ("2026-12-31T23:30:00-03:00", 1),
            ("2027-01-01T09:00:00+01:00", -1),
        ] {
            assert_eq!(
                renewal.days(DateTime::parse_from_rfc3339(now).unwrap()),
                days
            );
        }
    }
}
