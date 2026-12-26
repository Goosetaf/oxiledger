use super::list_accounts_for_txn;
use crate::components::ui::{
    button, table, Button, ButtonLink, Cell, Column, EmptyState, Metric, Metrics, Notice, Page,
    PageHeader, Row, Table, Tone,
};
use dioxus::prelude::*;
use uuid::Uuid;

use crate::layouts::signed_in::use_active_ledger;
use crate::models::{
    currency::Money,
    transaction::{EntryType, JournalEntry, Transaction},
};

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

fn entry_account_label(entry: &JournalEntry) -> String {
    match (entry.account_code.as_deref(), entry.account_name.as_deref()) {
        (Some(code), Some(name)) => format!("{} - {}", code, name),
        (_, Some(name)) => name.to_string(),
        _ => "Unknown account".to_string(),
    }
}

fn transaction_total(txn: &Transaction) -> Option<Money> {
    txn.entries
        .iter()
        .filter(|entry| entry.entry_type == EntryType::Debit)
        .try_fold(Money::zero(&txn.currency), |acc, entry| {
            acc.checked_add(&entry.amount)
        })
}

fn entry_original_label(entry: &JournalEntry) -> Option<String> {
    let orig = entry.original.as_ref()?;
    Some(entry.amount.format_receipt("Original:", orig))
}

#[component]
pub fn Transactions(ledger_id: Uuid) -> Element {
    let can_write = use_active_ledger().can_write(ledger_id);
    let mut txns_resource = use_loader(use_reactive!(|ledger_id| list_transactions(ledger_id)))?;
    let accounts = use_loader(use_reactive!(|ledger_id| list_accounts_for_txn(ledger_id)))?
        .read()
        .clone();
    let mut action_error = use_signal(|| None::<String>);

    let handle_delete = move |id: Uuid| async move {
        action_error.set(None);
        match delete_transaction(ledger_id, id).await {
            Ok(_) => txns_resource.restart(),
            Err(err) => action_error.set(Some(err.to_string())),
        }
    };

    let txns = txns_resource.read().clone();

    let transaction_count = txns.len();
    let line_count: usize = txns.iter().map(|txn| txn.entries.len()).sum();
    let transaction_rows: Vec<_> = txns
        .iter()
        .map(|txn| {
            let formatted_total = transaction_total(txn)
                .map(|money| money.to_string())
                .unwrap_or_else(|| "Overflow".to_string());
            (txn.id, txn.clone(), formatted_total)
        })
        .collect();

    rsx! {
        Page {
            PageHeader {
                title: "Transactions",
                subtitle: "Review activity and create manual entries.",
                hide_subtitle_on_mobile: true,
                if can_write {
                    ButtonLink {
                        class: "max-tablet:hidden",
                        to: crate::Route::NewTransaction { ledger_id },
                        "New transaction"
                    }
                }
            }

            Metrics { class: "max-tablet:hidden",
                Metric { label: "Transactions", "{transaction_count}" }
                Metric { label: "Entry Lines", "{line_count}" }
                Metric { label: "Active Accounts", "{accounts.len()}" }
            }

            section { class: "min-w-0 rounded-card bg-s1",

                if let Some(err) = action_error() {
                    Notice { tone: Tone::Error, "{err}" }
                }

                if txns.is_empty() {
                    EmptyState {
                        title: "No transactions yet",
                        description: "Open the composer and post your first balanced transaction.",
                    }
                } else {
                    Table {
                        thead {
                            tr {
                                Column { "Date" }
                                Column { "Transaction" }
                                Column { "Reference" }
                                Column { right: true, "Amount" }
                            }
                        }
                        tbody {
                            for (txn_id , txn , total) in transaction_rows {
                                Row { expansion: table::Expansion::Details,
                                    Cell {
                                        kind: table::Kind::Date,
                                        toggle: "txn-{txn_id}-toggle",
                                        "{txn.date}"
                                    }
                                    Cell {
                                        kind: table::Kind::Name,
                                        toggle: "txn-{txn_id}-toggle",
                                        "{txn.description}"
                                    }
                                    Cell {
                                        kind: table::Kind::Meta,
                                        toggle: "txn-{txn_id}-toggle",
                                        class: "tablet:text-t2",
                                        {txn.reference.clone().unwrap_or_else(|| "".to_string())}
                                    }
                                    Cell {
                                        kind: table::Kind::Amount,
                                        toggle: "txn-{txn_id}-toggle",
                                        expandable: true,
                                        "{total}"
                                        input {
                                            id: "txn-{txn_id}-toggle",
                                            class: "sr-only",
                                            aria_label: "Show details for {txn.description}",
                                            r#type: "checkbox",
                                            r#autocomplete: "off",
                                        }
                                    }
                                }

                                tr { class: "hidden max-tablet:*:block",
                                    td { colspan: 4,
                                        div { class: "flex flex-col gap-3 px-4 pb-4 tablet:pt-3",
                                            table { class: "w-full text-sm tablet:text-base [&_td]:py-3 [&_td]:align-top [&_tr:not(:first-child)]:border-t [&_tr]:border-line",
                                                thead {
                                                    tr {
                                                        Column { "Account" }
                                                        Column { right: true,
                                                            "Debit"
                                                        }
                                                        Column { right: true,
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
                                                                    if let Some(original) = entry_original_label(&entry) {
                                                                        span { class: "text-sm text-t3 font-figures tabular-nums",
                                                                            "{original}"
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                            td { class: "text-right font-figures tabular-nums font-semibold",
                                                                if entry.entry_type == EntryType::Debit {
                                                                    "{entry.amount.format_amount()}"
                                                                } else {
                                                                    ""
                                                                }
                                                            }
                                                            td { class: "text-right font-figures tabular-nums font-semibold",
                                                                if entry.entry_type == EntryType::Credit {
                                                                    "{entry.amount.format_amount()}"
                                                                } else {
                                                                    ""
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            if can_write {
                                                div { class: "flex flex-wrap items-center gap-2 tablet:justify-end",
                                                    ButtonLink {
                                                        kind: button::Kind::Secondary,
                                                        size: button::Size::Small,
                                                        to: crate::Route::EditTransaction {
                                                            ledger_id,
                                                            id: txn.id,
                                                        },
                                                        "Edit"
                                                    }
                                                    Button {
                                                        kind: button::Kind::Danger,
                                                        size: button::Size::Small,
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
