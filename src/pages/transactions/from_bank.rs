use crate::components::ui::{button, icon, Button, Icon, Notice, Page, Tone};
use crate::{
    components::transactions::form::{EntryRow, TransactionForm},
    models::transaction::CreateTransactionRequest,
    pages::transactions::{
        list_accounts_for_txn,
        new::{
            create_transaction, entry_rows_to_inputs, get_bank_transaction_prefill,
            get_ledger_currency, pending_bank_transactions_for_date, suggest_transfer_matches,
        },
    },
};
use dioxus::prelude::*;
use uuid::Uuid;

fn transfer_description(from_account: &str, to_account: &str) -> String {
    format!("Transfer: {} -> {}", from_account, to_account)
}

#[component]
pub fn NewTransactionFromBank(bank_txn_id: Uuid) -> Element {
    let nav = use_navigator();
    let accounts = use_loader(list_accounts_for_txn)?.read().clone();
    let ledger_currency = use_loader(get_ledger_currency)?.read().clone();

    let prefill_resource = use_server_future(move || get_bank_transaction_prefill(bank_txn_id))?;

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
    let pending_bank_txns_resource =
        use_resource(move || pending_bank_transactions_for_date(&txn_date()));
    let transfer_suggestions_resource = use_resource(move || suggest_transfer_matches(bank_txn_id));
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

            match create_transaction(req).await {
                Ok(_) => {
                    let _ = nav.push(crate::Route::Transactions {});
                }
                Err(e) => form_error.set(Some(e.to_string())),
            }

            submitting.set(false);
        }
    };

    let source = rsx! {
        div { class: "mb-6 flex flex-col gap-2.5",
            SourceStrip {
                icon: icon::Kind::Bank,
                title: prefill.description,
                note: prefill.internal_account_name.map(|account| format!("{account},")),
                date: prefill.date,
                span { class: "ml-auto font-figures font-bold tabular-nums", "{prefill.amount}" }
            }
            for suggestion in transfer_suggestions {
                SourceStrip {
                    icon: icon::Kind::Link,
                    title: "Possible internal transfer",
                    note: format!(
                        "Match {} {} on",
                        suggestion.internal_account_name.as_deref().unwrap_or("Unknown account"),
                        suggestion.amount,
                    ),
                    date: suggestion.date,
                    Button {
                        kind: button::Kind::Secondary,
                        size: button::Size::Small,
                        onclick: {
                            let source_account_name = source_account_name.clone();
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
    };

    rsx! {
        TransactionForm {
            heading: "New transaction from bank".to_string(),
            subtitle: "The line marked From bank is linked to a bank transaction and is read-only. Only same-date bank transactions can be linked together."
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
            source,
        }
    }
}

#[component]
fn SourceStrip(
    icon: icon::Kind,
    title: String,
    note: Option<String>,
    date: chrono::NaiveDate,
    children: Element,
) -> Element {
    rsx! {
        div { class: "flex flex-wrap items-center gap-x-3.5 gap-y-2.5 rounded-lg bg-s2 px-3.5 py-3",
            span { class: "grid size-10 shrink-0 place-items-center rounded-sm bg-s3 text-t2",
                Icon { kind: icon }
            }
            div { class: "min-w-0 flex-1 basis-28",
                p { class: "font-medium wrap-anywhere", "{title}" }
                p { class: "text-sm text-t2 wrap-anywhere",
                    if let Some(note) = note {
                        "{note} "
                    }
                    span { class: "whitespace-nowrap", "{date}" }
                }
            }
            {children}
        }
    }
}
