use crate::components::ui::{
    metrics, table, ButtonLink, Cell, Column, EmptyState, Heading, Metric, Metrics, Page,
    PageHeader, Row, Table,
};
use crate::layouts::signed_in::use_active_ledger;
use crate::models::{
    currency::Money,
    transaction::{net_position, AccountBalance},
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct DashboardBalances {
    currency: String,
    balances: Vec<AccountBalance>,
}

#[get("/api/ledgers/:ledger_id/balances")]
async fn get_account_balances(ledger_id: Uuid) -> Result<DashboardBalances, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;
        let balances = storage.accounts.balances(access.ledger_id()).await?;

        return Ok(DashboardBalances {
            currency: access.base_currency().to_string(),
            balances,
        });
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[component]
pub fn Dashboard(ledger_id: Uuid) -> Element {
    let active_ledger = use_active_ledger();
    let data = use_loader(use_reactive!(|ledger_id| get_account_balances(ledger_id)))?
        .read()
        .clone();
    let balances = data.balances;
    let can_write = active_ledger.can_write(ledger_id);

    let active_accounts = balances.len();
    let positive_accounts = balances
        .iter()
        .filter(|balance| balance.balance.amount >= 0)
        .count();
    let total_balance = if balances.is_empty() {
        Some(Money::zero(data.currency))
    } else {
        net_position(&balances)
    };
    let formatted_total = total_balance
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_else(|| "Overflow".to_string());

    let balance_tone = if total_balance.is_some_and(|total| total.amount >= 0) {
        metrics::Tone::Positive
    } else {
        metrics::Tone::Negative
    };

    rsx! {
        Page {
            PageHeader {
                title: "Dashboard",
                subtitle: "Overview of your account balances and metrics.",
                hide_subtitle_on_mobile: true,
            }

            Metrics {
                Metric { label: "Active Accounts", "{active_accounts}" }
                Metric { label: "Positive Balances", "{positive_accounts}" }
                Metric { label: "Net Position", tone: balance_tone, "{formatted_total}" }
            }

            section {
                Heading { class: "mb-4", "Account balances" }

                if balances.is_empty() {
                    EmptyState {
                        title: "No accounts yet",
                        description: "Create your first account to start seeing balances here.",
                        if can_write {
                            ButtonLink {
                                to: crate::Route::Accounts { ledger_id },
                                "Create an account"
                            }
                        }
                    }
                } else {
                    Table {
                        thead {
                            tr {
                                Column { "Code" }
                                Column { "Account" }
                                Column { right: true, "Balance" }
                            }
                        }
                        tbody {
                            for balance in balances {
                                Row {
                                    Cell { kind: table::Kind::Code,
                                        {balance.account_code.as_deref().unwrap_or("-")}
                                    }
                                    Cell { kind: table::Kind::Name,
                                        div { class: "flex flex-col gap-0.5 tablet:gap-2",
                                            span { class: "font-medium text-t1 wrap-anywhere", "{balance.account_name}" }
                                        }
                                    }
                                    Cell { kind: table::Kind::Amount,
                                        span { class: if balance.balance.amount >= 0 { "text-pos" } else { "text-neg" },
                                            "{balance.balance}"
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
}
