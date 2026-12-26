use crate::components::ui::{ButtonLink, Notice, Page, Tone};
use crate::{
    components::transactions::form::{EntryRow, TransactionForm},
    layouts::signed_in::use_active_ledger,
    models::{
        account::Account,
        transaction::{CreateTransactionRequest, Transaction},
    },
    pages::transactions::new::list_pending_bank_transaction_prefills,
};
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/ledgers/:ledger_id/transactions/accounts/all")]
async fn list_accounts_for_edit(ledger_id: Uuid) -> Result<Vec<Account>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;

        let mut accounts = storage.accounts.list(access.ledger_id()).await?;
        accounts.sort_by_key(|account| !account.is_active);

        return Ok(accounts);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[get("/api/ledgers/:ledger_id/transactions/:id")]
async fn get_transaction(ledger_id: Uuid, id: Uuid) -> Result<Transaction, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;

        return storage
            .transactions
            .find(access.ledger_id(), id)
            .await?
            .ok_or_else(|| ServerFnError::new("Transaction not found"));
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/transactions/:id")]
async fn update_transaction(
    ledger_id: Uuid,
    id: Uuid,
    req: CreateTransactionRequest,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{
            models::ledger::LedgerRole,
            pages::transactions::new::{transaction_draft, transaction_save_error},
            server::auth::require_writable_ledger,
        };

        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Editor).await?;

        let draft = transaction_draft(&storage, req, &access, Some(id)).await?;

        let updated = storage
            .transactions
            .update(access.ledger_id(), id, draft)
            .await
            .map_err(transaction_save_error)?;

        if !updated {
            return Err(ServerFnError::new("Transaction not found"));
        }
    }

    Ok(())
}

#[component]
pub fn EditTransaction(ledger_id: Uuid, id: Uuid) -> Element {
    if !use_active_ledger().can_write(ledger_id) {
        return rsx! {
            Page {
                Notice { "You have read-only access to this ledger." }
                ButtonLink { to: crate::Route::Transactions { ledger_id }, "Back to transactions" }
            }
        };
    }

    rsx! {
        EditTransactionLoader { key: "{ledger_id}-{id}", ledger_id, id }
    }
}

#[component]
fn EditTransactionLoader(ledger_id: Uuid, id: Uuid) -> Element {
    let transaction_resource =
        use_server_future(use_reactive!(|(ledger_id, id)| get_transaction(ledger_id, id)))?;
    let accounts = use_loader(use_reactive!(|ledger_id| list_accounts_for_edit(ledger_id)))?
        .read()
        .clone();

    let transaction = match transaction_resource() {
        Some(Ok(transaction)) => transaction,
        Some(Err(err)) => {
            return rsx! {
                Page {
                    Notice { tone: Tone::Error, "{err}" }
                }
            };
        }
        None => {
            return rsx! {
                Page {
                    Notice { "Loading transaction..." }
                }
            };
        }
    };

    rsx! {
        EditTransactionForm { key: "{ledger_id}-{id}", ledger_id, id, transaction, accounts }
    }
}

#[component]
fn EditTransactionForm(
    ledger_id: Uuid,
    id: Uuid,
    transaction: Transaction,
    accounts: Vec<Account>,
) -> Element {
    let nav = use_navigator();
    let form_currency = transaction.currency.clone();
    let txn_date = use_signal(|| transaction.date.format("%Y-%m-%d").to_string());
    let txn_desc = use_signal(|| transaction.description.clone());
    let txn_ref = use_signal(|| transaction.reference.clone().unwrap_or_default());
    let entry_rows: Signal<Vec<EntryRow>> = use_signal(|| {
        transaction
            .entries
            .iter()
            .map(EntryRow::from_journal_entry)
            .collect()
    });
    let mut form_error = use_signal(|| None::<String>);
    let mut submitting = use_signal(|| false);
    let pending_bank_txns_resource = use_resource(use_reactive!(|ledger_id| async move {
        let date =
            chrono::NaiveDate::parse_from_str(&txn_date(), "%Y-%m-%d").unwrap_or(transaction.date);
        list_pending_bank_transaction_prefills(ledger_id, date.to_string()).await
    }));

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
                transaction.date,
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

            match update_transaction(ledger_id, id, req).await {
                Ok(_) => {
                    let _ = nav.push(crate::Route::Transactions { ledger_id });
                }
                Err(err) => form_error.set(Some(err.to_string())),
            }

            submitting.set(false);
        }
    };

    rsx! {
        TransactionForm {
            heading: "Edit transaction".to_string(),
            subtitle: "Adjust the transaction header and entry lines while keeping the journal balanced. Only same-date bank transactions can be linked together."
                .to_string(),
            submit_label: "Save changes".to_string(),
            submitting_label: "Saving changes...".to_string(),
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
