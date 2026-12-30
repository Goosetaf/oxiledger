use crate::components::{
    currency::figure::AmountFigure,
    ui::{Card, Fact, Facts, Page, PageHeader},
};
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
    let data = use_loader(use_reactive!(|ledger_id| get_account_balances(ledger_id)))?
        .read()
        .clone();
    let balances = data.balances;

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

    rsx! {
        Page {
            PageHeader {
                title: "Dashboard",
                subtitle: "Overview of your account balances and metrics.",
                hide_subtitle_on_mobile: true,
            }

            Card { class: "max-w-6xl gap-y-5 phone:flex-row phone:flex-wrap phone:items-end phone:justify-between phone:gap-x-12 phone:px-6",
                div {
                    h2 { class: "mb-1 text-sm font-medium text-t2", "Net position" }
                    if let Some(total) = total_balance {
                        AmountFigure { amount: total }
                    } else {
                        p { class: "text-3xl font-bold text-neg", "Overflow" }
                    }
                }
                div { class: "phone:w-80",
                    Facts {
                        Fact { label: "Active accounts", "{active_accounts}" }
                        Fact { label: "Positive balances", "{positive_accounts}" }
                    }
                }
            }
        }
    }
}
