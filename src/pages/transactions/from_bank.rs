use crate::components::ui::{button, Button, ButtonLink, Notice, Page, Tone};
use crate::{
    components::transactions::form::{EntryRow, TransactionForm},
    layouts::signed_in::use_active_ledger,
    models::{currency::DEFAULT_CURRENCY, transaction::CreateTransactionRequest},
    pages::transactions::{
        list_accounts_for_txn,
        new::{
            create_transaction, entry_rows_to_inputs, get_bank_transaction_prefill,
            pending_bank_transactions_for_date, suggest_transfer_matches,
        },
    },
};
use dioxus::prelude::*;
use uuid::Uuid;

fn transfer_description(from_account: &str, to_account: &str) -> String {
    format!("Transfer: {} -> {}", from_account, to_account)
}

#[component]
pub fn NewTransactionFromBank(ledger_id: Uuid, bank_txn_id: Uuid) -> Element {
    let nav = use_navigator();
    let active_ledger = use_active_ledger();
    let can_write = active_ledger.can_write(ledger_id);
    let accounts = use_loader(use_reactive!(|ledger_id| list_accounts_for_txn(ledger_id)))?
        .read()
        .clone();
    let ledger_currency = active_ledger
        .for_id(ledger_id)
        .map(|l| l.base_currency)
        .unwrap_or_else(|| DEFAULT_CURRENCY.to_string());

    let prefill_resource = use_server_future(use_reactive!(|(ledger_id, bank_txn_id)| {
        get_bank_transaction_prefill(ledger_id, bank_txn_id)
    }))?;

    if !can_write {
        return rsx! {
            Page {
                Notice { "You have read-only access to this ledger." }
                ButtonLink { to: crate::Route::Transactions { ledger_id }, "Back to transactions" }
            }
        };
    }

    let prefill = match prefill_resource() {
        Some(Ok(p)) => p,
        Some(Err(err)) => {
            return rsx! {
                Page {
                    Notice { tone: Tone::Error, "Failed to load bank transaction: {err}" }
                }
            };
        }
        None => {
            return rsx! {
                Page {
                    Notice { "Loading bank transaction..." }
                }
            };
        }
    };

    if prefill.amount.currency != ledger_currency {
        return rsx! {
            Page {
                Notice { tone: Tone::Error,
                    "This bank transaction is in {prefill.amount.currency}, which does not match your ledger currency ({ledger_currency})."
                }
            }
        };
    }

    let form_currency = ledger_currency;
    let locked_row = EntryRow::from_bank_prefill(&prefill);

    let txn_date = use_signal(|| prefill.date.format("%Y-%m-%d").to_string());
    let mut txn_desc = use_signal(|| prefill.description.clone());
    let txn_ref = use_signal(|| prefill.reference.clone().unwrap_or_default());
    let mut entry_rows: Signal<Vec<EntryRow>> = use_signal(|| vec![locked_row, EntryRow::new()]);
    let mut form_error = use_signal(|| None::<String>);
    let mut submitting = use_signal(|| false);
    let pending_bank_txns_resource = use_resource(use_reactive!(|ledger_id| {
        pending_bank_transactions_for_date(ledger_id, &txn_date())
    }));
    let transfer_suggestions_resource = use_resource(use_reactive!(|(ledger_id, bank_txn_id)| {
        suggest_transfer_matches(ledger_id, bank_txn_id)
    }));
    let source_account_name = prefill.internal_account_name.clone().unwrap_or_default();
    let selected_bank_txn_ids: Vec<Uuid> = entry_rows()
        .iter()
        .filter_map(|row| row.locked_bank_transaction_id)
        .collect();
    let transfer_suggestions: Vec<_> = transfer_suggestions_resource()
        .and_then(Result::ok)
        .unwrap_or_default()
        .into_iter()
        .filter(|suggestion| !selected_bank_txn_ids.contains(&suggestion.bank_transaction_id))
        .collect();

    let currency_for_submit = form_currency.clone();
    let handle_submit = move |e: Event<FormData>| {
        e.prevent_default();
        let nav = nav.clone();
        let currency_for_submit = currency_for_submit.clone();
        async move {
            submitting.set(true);
            form_error.set(None);

            let entries = match entry_rows_to_inputs(&entry_rows(), &currency_for_submit) {
                Ok(entries) => entries,
                Err(err) => {
                    form_error.set(Some(err));
                    submitting.set(false);
                    return;
                }
            };

            let date = chrono::NaiveDate::parse_from_str(&txn_date(), "%Y-%m-%d")
                .unwrap_or_else(|_| chrono::Local::now().date_naive());

            let req = CreateTransactionRequest {
                date,
                description: txn_desc(),
                reference: if txn_ref().trim().is_empty() {
                    None
                } else {
                    Some(txn_ref())
                },
                entries,
            };

            match create_transaction(ledger_id, req).await {
                Ok(_) => {
                    let _ = nav.push(crate::Route::Transactions { ledger_id });
                }
                Err(e) => form_error.set(Some(e.to_string())),
            }

            submitting.set(false);
        }
    };

    rsx! {
        div { class: "flex flex-col gap-6",
            for suggestion in transfer_suggestions {
                Page {
                    Notice {
                        div { class: "flex flex-wrap items-center gap-3",
                            div { class: "flex flex-col gap-2",
                                strong { "Possible internal transfer" }
                                span { class: "text-t2",
                                    "Match {suggestion.internal_account_name.as_deref().unwrap_or(\"Unknown account\")} {suggestion.amount} on {suggestion.date}"
                                }
                            }
                            Button {
                                kind: button::Kind::Secondary,
                                size: button::Size::Small,
                                onclick: {
                                    let source_account_name = source_account_name.clone();
                                    let suggestion = suggestion.clone();
                                    move |_| {
                                        let prefilled = EntryRow::from_bank_prefill(&suggestion);
                                        let mut rows = entry_rows.write();
                                        if let Some(blank_row) = rows
                                            .iter_mut()
                                            .find(|row| {
                                                !row.is_locked() && row.account_id_str.is_empty()
                                                    && row.memo.trim().is_empty()
                                                    && row.debit_amount_str.trim().is_empty()
                                                    && row.credit_amount_str.trim().is_empty()
                                                    && !row.has_original_input()
                                            })
                                        {
                                            *blank_row = prefilled;
                                        } else {
                                            rows.push(prefilled);
                                        }
                                        txn_desc
                                            .set(
                                                transfer_description(
                                                    &source_account_name,
                                                    suggestion
                                                        .internal_account_name
                                                        .as_deref()
                                                        .unwrap_or("Unknown account"),
                                                ),
                                            );
                                    }
                                },
                                "Match as transfer"
                            }
                        }
                    }
                }
            }

            TransactionForm {
                heading: "New transaction from bank".to_string(),
                subtitle: "The highlighted row is linked to a bank transaction and is read-only. Only same-date bank transactions can be linked together."
                    .to_string(),
                submit_label: "Save transaction".to_string(),
                submitting_label: "Saving transaction...".to_string(),
                currency: form_currency,
                accounts,
                pending_bank_txns: pending_bank_txns_resource,
                txn_date,
                txn_desc,
                txn_ref,
                entry_rows,
                form_error,
                submitting,
                onsubmit: handle_submit,
            }
        }
    }
}
