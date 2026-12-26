use crate::components::ui::{
    metrics, table, ButtonLink, Cell, Column, EmptyState, Heading, Metric, Metrics, Page,
    PageHeader, Row, Table,
};
use crate::layouts::signed_in::use_active_ledger;
use crate::models::{
    currency::{Money, DEFAULT_CURRENCY},
    transaction::AccountBalance,
};
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/ledgers/:ledger_id/balances")]
async fn get_account_balances(ledger_id: Uuid) -> Result<Vec<AccountBalance>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;

        return Ok(storage.accounts.balances(access.ledger_id()).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[component]
pub fn Dashboard(ledger_id: Uuid) -> Element {
    let active_ledger = use_active_ledger();
    let balances = use_loader(use_reactive!(|ledger_id| get_account_balances(ledger_id)))?
        .read()
        .clone();
    let can_write = active_ledger.can_write(ledger_id);

    let active_accounts = balances.len();
    let positive_accounts = balances
        .iter()
        .filter(|balance| balance.balance.amount >= 0)
        .count();
    let fallback_currency = active_ledger
        .for_id(ledger_id)
        .map(|l| l.base_currency)
        .unwrap_or_else(|| DEFAULT_CURRENCY.to_string());
    let display_currency = balances
        .first()
        .map(|balance| balance.balance.currency.as_str())
        .unwrap_or(fallback_currency.as_str());
    let total_balance = balances
        .iter()
        .try_fold(Money::zero(display_currency), |acc, balance| {
            acc.checked_add(&balance.balance)
        });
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
