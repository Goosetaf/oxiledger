use crate::models::{
    currency::{Money, DEFAULT_CURRENCY},
    transaction::AccountBalance,
};
use dioxus::prelude::*;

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
        .filter(|balance| balance.balance.amount >= 0)
        .count();
    let display_currency = balances
        .first()
        .map(|balance| balance.balance.currency.as_str())
        .unwrap_or(DEFAULT_CURRENCY);
    let total_balance = balances
        .iter()
        .try_fold(Money::zero(display_currency), |acc, balance| {
            acc.checked_add(&balance.balance)
        });
    let formatted_total = total_balance
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_else(|| "Overflow".to_string());

    let balance_tone = match &total_balance {
        Some(total) if total.amount >= 0 => "metric-value text-positive",
        _ => "metric-value text-negative",
    };

    rsx! {
        div { class: "app-container",
            div { class: "page-stack",
                div { class: "section-header",
                    div {
                        h1 { class: "section-title", "Dashboard" }
                        p { class: "section-subtitle hide-on-mobile",
                            "Overview of your account balances and metrics."
                        }
                    }
                }

                div { class: "metric-grid",
                    article { class: "metric-card",
                        p { class: "metric-label", "Active Accounts" }
                        p { class: "metric-value", "{active_accounts}" }
                    }
                    article { class: "metric-card",
                        p { class: "metric-label", "Positive Balances" }
                        p { class: "metric-value", "{positive_accounts}" }
                    }
                    article { class: "metric-card",
                        p { class: "metric-label", "Net Position" }
                        p { class: "{balance_tone}", "{formatted_total}" }
                    }
                }

                section {
                    div { class: "section-header",
                        div {
                            h2 { class: "section-title", "Account balances" }
                        }
                    }

                    if balances.is_empty() {
                        div { class: "empty-state",
                            div { class: "empty-icon", "+" }
                            h3 { class: "section-title", "No accounts yet" }
                            p { class: "supporting-text",
                                "Create your first account to start seeing balances here."
                            }
                            Link {
                                to: crate::Route::Accounts {},
                                class: "btn btn-primary",
                                "Create an account"
                            }
                        }
                    } else {
                        table { class: "glass-card data-table stack-rows",
                            thead {
                                tr {
                                    th { "Code" }
                                    th { "Account" }
                                    th { class: "col-right", "Balance" }
                                }
                            }
                            tbody {
                                for balance in balances {
                                    tr {
                                        td { class: "mono muted m-lead",
                                            {balance.account_code.as_deref().unwrap_or("-")}
                                        }
                                        td { class: "m-title",
                                            div { class: "stack-sm",
                                                span { class: "label-strong", "{balance.account_name}" }
                                            }
                                        }
                                        td { class: "col-right mono m-value",
                                            span { class: if balance.balance.amount >= 0 { "text-positive" } else { "text-negative" },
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
