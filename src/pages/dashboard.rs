use crate::components::{
    currency::figure::AmountFigure,
    ui::{
        ButtonLink, Card, EmptyState, Fact, Facts, Heading, ListPanel, ListRow, Page, PageHeader,
    },
};
use crate::models::transaction::{net_position, AccountBalance};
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
    let total_balance = net_position(&balances);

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

            section { class: "max-w-6xl",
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
                    ListPanel {
                        for account in balances {
                            ListRow {
                                key: "{account.account_id}",
                                name: account.account_name,
                                code: account.account_code,
                                "{account.balance}"
                            }
                        }
                    }
                }
            }
        }
    }
}
