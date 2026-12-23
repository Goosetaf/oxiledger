use crate::components::{
    button::Action,
    card::{Metric, FIGURE, METRICS},
    layout::{EMPTY, EMPTY_ICON, HEADER, HEADING, PAGE, TITLE},
    table::{CELL, COLUMN, NAME, ROW, TABLE, VALUE},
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
        "text-pos"
    } else {
        "text-neg"
    };

    rsx! {
        div { class: PAGE,
            div { class: "flex flex-col gap-6",
                div { class: HEADER,
                    div {
                        h1 { class: TITLE, "Dashboard" }
                        p { class: "mt-1.5 wrap-anywhere text-t2 max-tablet:hidden",
                            "Overview of your account balances and metrics."
                        }
                    }
                }

                div { class: METRICS,
                    Metric { label: "Active Accounts",
                        p { class: FIGURE, "{active_accounts}" }
                    }
                    Metric { label: "Positive Balances",
                        p { class: FIGURE, "{positive_accounts}" }
                    }
                    Metric { label: "Net Position",
                        p { class: "{FIGURE} {balance_tone}", "{total_balance}" }
                    }
                }

                section {
                    div { class: HEADER,
                        div {
                            h2 { class: "{HEADING} mb-4", "Account balances" }
                        }
                    }

                    if balances.is_empty() {
                        div { class: EMPTY,
                            div { class: EMPTY_ICON, "+" }
                            h3 { class: HEADING, "No accounts yet" }
                            p { class: "text-t2",
                                "Create your first account to start seeing balances here."
                            }
                            Link {
                                to: crate::Route::Accounts {},
                                class: Action::Primary.regular(),
                                "Create an account"
                            }
                        }
                    } else {
                        table { class: TABLE,
                            thead {
                                tr {
                                    th { class: "{COLUMN} text-left", "Code" }
                                    th { class: "{COLUMN} text-left", "Account" }
                                    th { class: "{COLUMN} text-right", "Balance" }
                                }
                            }
                            tbody {
                                for balance in balances {
                                    tr { class: ROW,
                                        td { class: "{CELL} font-figures tabular-nums font-semibold text-t2 max-tablet:min-w-11 max-tablet:text-sm",
                                            {balance.account_code.as_deref().unwrap_or("-")}
                                        }
                                        td { class: "{CELL} {NAME}",
                                            div { class: "flex flex-col gap-0.5 tablet:gap-2",
                                                span { class: "font-medium text-t1 wrap-anywhere", "{balance.account_name}" }
                                            }
                                        }
                                        td { class: "{CELL} {VALUE} text-right font-figures tabular-nums font-semibold",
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
}
