use crate::components::{
    button::{Button, ButtonKind, ButtonLink, ButtonSize},
    card::{Metric, FIGURE, METRICS},
    layout::{Notice, Tone, EMPTY, EMPTY_ICON, HEADER, HEADING, PAGE, TITLE},
    table::{CHEVRON, COLUMN, EXPAND, META, NAME, ROW, TABLE, VALUE},
};
use dioxus::prelude::*;
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::models::{
    account::Account,
    transaction::{EntryType, Transaction},
};

#[get("/api/transactions")]
async fn list_transactions() -> Result<Vec<Transaction>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        return Ok(storage.transactions.list(user_id).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[get("/api/transactions/accounts")]
pub async fn list_accounts_for_txn() -> Result<Vec<Account>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        return Ok(storage.accounts.list_active(user_id).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[post("/api/transactions/:id/delete")]
async fn delete_transaction(id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        if !storage.transactions.delete(user_id, id).await? {
            return Err(ServerFnError::new("Transaction not found"));
        }
    }

    Ok(())
}

fn entry_account_label(entry: &crate::models::transaction::JournalEntry) -> String {
    match (entry.account_code.as_deref(), entry.account_name.as_deref()) {
        (Some(code), Some(name)) => format!("{} - {}", code, name),
        (_, Some(name)) => name.to_string(),
        _ => "Unknown account".to_string(),
    }
}

fn transaction_total(txn: &Transaction) -> Decimal {
    txn.entries.iter().fold(Decimal::ZERO, |sum, entry| {
        if entry.entry_type == EntryType::Debit {
            sum + entry.amount
        } else {
            sum
        }
    })
}

#[component]
pub fn Transactions() -> Element {
    let mut txns_resource = use_loader(list_transactions)?;
    let accounts = use_loader(list_accounts_for_txn)?.read().clone();
    let mut action_error = use_signal(|| None::<String>);

    let handle_delete = move |id: Uuid| async move {
        action_error.set(None);
        match delete_transaction(id).await {
            Ok(_) => txns_resource.restart(),
            Err(err) => action_error.set(Some(err.to_string())),
        }
    };

    let txns = txns_resource.read().clone();

    let transaction_count = txns.len();
    let line_count: usize = txns.iter().map(|txn| txn.entries.len()).sum();
    let transaction_rows: Vec<_> = txns
        .iter()
        .map(|txn| (txn.id, txn.clone(), transaction_total(txn)))
        .collect();

    rsx! {
        div { class: PAGE,
            div { class: "flex flex-col gap-6",
                div { class: HEADER,
                    div {
                        h1 { class: TITLE, "Transactions" }
                        p { class: "mt-1.5 wrap-anywhere text-t2 max-tablet:hidden",
                            "Review activity and create manual entries."
                        }
                    }
                    // Phones use bottom bar instead
                    ButtonLink {
                        class: "max-tablet:hidden",
                        to: crate::Route::NewTransaction {},
                        "New transaction"
                    }
                }

                div { class: "{METRICS} max-tablet:hidden",
                    Metric { label: "Transactions",
                        p { class: FIGURE, "{transaction_count}" }
                    }
                    Metric { label: "Entry Lines",
                        p { class: FIGURE, "{line_count}" }
                    }
                    Metric { label: "Active Accounts",
                        p { class: FIGURE, "{accounts.len()}" }
                    }
                }

                section { class: "min-w-0 rounded-card bg-s1",

                    if let Some(err) = action_error() {
                        Notice { tone: Tone::Error, "{err}" }
                    }

                    if txns.is_empty() {
                        div { class: EMPTY,
                            div { class: EMPTY_ICON, "+" }
                            h3 { class: HEADING, "No transactions yet" }
                            p { class: "text-t2",
                                "Open the composer and post your first balanced transaction."
                            }
                        }
                    } else {
                        table { class: TABLE,
                            thead {
                                tr {
                                    th { class: "{COLUMN} text-left", "Date" }
                                    th { class: "{COLUMN} text-left", "Transaction" }
                                    th { class: "{COLUMN} text-left", "Reference" }
                                    th { class: "{COLUMN} text-right", "Amount" }
                                }
                            }
                            tbody {
                                for (txn_id , txn , total) in transaction_rows {
                                    tr { class: "{ROW} group max-tablet:pr-10 has-checked:bg-s2 has-checked:[&+tr]:bg-s2 tablet:has-checked:[&+tr]:table-row max-tablet:has-checked:[&+tr]:block",
                                        td { class: "{META} font-figures font-semibold tabular-nums tablet:text-t2 tablet:border-t tablet:border-line",
                                            label {
                                                class: "cursor-pointer tablet:block tablet:p-3",
                                                r#for: format!("txn-{}-toggle", txn_id),
                                                "{txn.date}"
                                            }
                                        }
                                        td { class: "{NAME} font-medium tablet:border-t tablet:border-line",
                                            label {
                                                class: "{EXPAND} cursor-pointer tablet:block tablet:p-3",
                                                r#for: format!("txn-{}-toggle", txn_id),
                                                "{txn.description}"
                                            }
                                        }
                                        td { class: "{META} tablet:text-t2 tablet:border-t tablet:border-line",
                                            label {
                                                class: "cursor-pointer tablet:block tablet:p-3",
                                                r#for: format!("txn-{}-toggle", txn_id),
                                                {txn.reference.clone().unwrap_or_else(|| "".to_string())}
                                            }
                                        }
                                        td { class: "{VALUE} {CHEVRON} font-figures font-semibold tabular-nums text-right tablet:border-t tablet:border-line",
                                            label {
                                                class: "cursor-pointer tablet:block tablet:p-3",
                                                r#for: format!("txn-{}-toggle", txn_id),
                                                "{total}"
                                            }
                                            input {
                                                id: format!("txn-{}-toggle", txn.id),

                                                r#type: "checkbox",
                                                r#autocomplete: "off",
                                                hidden: true,
                                            }
                                        }
                                    }

                                    tr { class: "hidden max-tablet:*:block",
                                        td { colspan: 4,
                                            div { class: "flex flex-col gap-3 px-4 pb-4 tablet:pt-3",
                                                table { class: "w-full text-sm tablet:text-base [&_td]:py-3 [&_td]:align-top [&_tr:not(:first-child)]:border-t [&_tr]:border-line",
                                                    thead {
                                                        tr {
                                                            th { class: "{COLUMN} text-left", "Account" }
                                                            th { class: "{COLUMN} text-right",
                                                                "Debit"
                                                            }
                                                            th { class: "{COLUMN} text-right",
                                                                "Credit"
                                                            }
                                                        }
                                                    }
                                                    tbody {
                                                        for entry in txn.entries {
                                                            tr {
                                                                td {
                                                                    div { class: "flex flex-col gap-0.5 tablet:gap-2",
                                                                        span {
                                                                            "{entry_account_label(&entry)}"
                                                                        }
                                                                        if let Some(memo) = entry.memo.clone() {
                                                                            span { class: "text-sm text-t3",
                                                                                "{memo}"
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                                td { class: "text-right font-figures tabular-nums font-semibold",
                                                                    if entry.entry_type == EntryType::Debit {
                                                                        "{entry.amount}"
                                                                    } else {
                                                                        ""
                                                                    }
                                                                }
                                                                td { class: "text-right font-figures tabular-nums font-semibold",
                                                                    if entry.entry_type == EntryType::Credit {
                                                                        "{entry.amount}"
                                                                    } else {
                                                                        ""
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                                div { class: "flex flex-wrap items-center gap-2 tablet:justify-end",
                                                    ButtonLink {
                                                        kind: ButtonKind::Secondary,
                                                        size: ButtonSize::Small,
                                                        to: crate::Route::EditTransaction {
                                                            id: txn.id,
                                                        },
                                                        "Edit"
                                                    }
                                                    Button {
                                                        kind: ButtonKind::Danger,
                                                        size: ButtonSize::Small,
                                                        class: "max-tablet:ml-auto",
                                                        onclick: move |_| handle_delete(txn.id),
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
            }
        }
    }
}
