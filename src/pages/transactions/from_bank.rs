use crate::components::ui::{button, icon, Button, ButtonLink, Icon, Notice, Page, Tone};
use crate::{
    components::transactions::form::{EntryRow, TransactionForm},
    layouts::signed_in::use_active_ledger,
    pages::transactions::{
        list_accounts_for_txn,
        new::{
            create_transaction, get_bank_transaction_prefill, pending_bank_transactions_for_date,
            suggest_transfer_matches,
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
    let active_ledger = use_active_ledger();
    let Some(ledger) = active_ledger.for_id(ledger_id).filter(|l| l.can_write()) else {
        return rsx! {
            Page {
                Notice { "You have read-only access to this ledger." }
                ButtonLink { to: crate::Route::Transactions { ledger_id }, "Back to transactions" }
            }
        };
    };

    rsx! {
        NewTransactionFromBankLoader {
            key: "{ledger_id}-{bank_txn_id}",
            ledger_id,
            bank_txn_id,
            ledger_currency: ledger.base_currency,
        }
    }
}

#[component]
fn NewTransactionFromBankLoader(
    ledger_id: Uuid,
    bank_txn_id: Uuid,
    ledger_currency: String,
) -> Element {
    let accounts = use_loader(use_reactive!(|ledger_id| list_accounts_for_txn(ledger_id)))?
        .read()
        .clone();
    let prefill_resource = use_server_future(use_reactive!(|(ledger_id, bank_txn_id)| {
        get_bank_transaction_prefill(ledger_id, bank_txn_id)
    }))?;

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

    rsx! {
        NewTransactionFromBankForm {
            key: "{ledger_id}-{bank_txn_id}",
            ledger_id,
            bank_txn_id,
            form_currency: ledger_currency,
            accounts,
            prefill,
        }
    }
}

#[component]
fn NewTransactionFromBankForm(
    ledger_id: Uuid,
    bank_txn_id: Uuid,
    form_currency: String,
    accounts: Vec<crate::models::account::Account>,
    prefill: crate::models::bank_sync::BankTransactionPrefill,
) -> Element {
    let nav = use_navigator();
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
        let currency_for_submit = currency_for_submit.clone();
        async move {
            submitting.set(true);
            form_error.set(None);

            let req = match super::build_transaction_request(
                &entry_rows(),
                &currency_for_submit,
                &txn_date(),
                txn_desc(),
                txn_ref(),
            ) {
                Ok(req) => req,
                Err(err) => {
                    form_error.set(Some(err));
                    submitting.set(false);
                    return;
                }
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
            ledger_id,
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
