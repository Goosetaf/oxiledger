use crate::components::{
    button::ButtonLink,
    card::{self, Metric, Metrics},
    layout::{EmptyState, Heading, Page, PageHeader},
    table::{self, Cell, Column, Row, Table},
};
use crate::models::transaction::AccountBalance;
use dioxus::prelude::*;
use rust_decimal::Decimal;

#[get("/api/dashboard/balances")]
async fn get_account_balances() -> Result<Vec<AccountBalance>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        return Ok(storage.accounts.balances(user_id).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[component]
pub fn Dashboard() -> Element {
    let balances = use_loader(get_account_balances)?.read().clone();

    let active_accounts = balances.len();
    let positive_accounts = balances
        .iter()
        .filter(|balance| balance.balance >= Decimal::ZERO)
        .count();
    let total_balance = balances
        .iter()
        .fold(Decimal::ZERO, |acc, balance| acc + balance.balance);

    let balance_tone = if total_balance >= Decimal::ZERO {
        card::Tone::Positive
    } else {
        card::Tone::Negative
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
                Metric { label: "Net Position", tone: balance_tone, "{total_balance}" }
            }

            section {
                Heading { class: "mb-4", "Account balances" }

                if balances.is_empty() {
                    EmptyState {
                        title: "No accounts yet",
                        description: "Create your first account to start seeing balances here.",
                        ButtonLink {
                            to: crate::Route::Accounts {},
                            "Create an account"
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
                                        span { class: if balance.balance >= Decimal::ZERO { "text-pos" } else { "text-neg" },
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
