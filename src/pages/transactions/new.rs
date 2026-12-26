use crate::{
    components::{
        transactions::form::{EntryRow, TransactionForm},
        ui::{ButtonLink, Notice, Page},
    },
    layouts::signed_in::use_active_ledger,
    models::bank_sync::BankTransactionPrefill,
    models::currency::{minor_unit_for, Money},
    models::transaction::{CreateTransactionRequest, JournalEntryInput},
    pages::transactions::list_accounts_for_txn,
};
use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
use crate::storage::{transactions::TransactionDraft, Storage, StorageError};

#[cfg(feature = "server")]
pub(crate) async fn transaction_draft(
    storage: &Storage,
    req: CreateTransactionRequest,
    access: crate::server::auth::LedgerAccess,
    current_transaction_id: Option<Uuid>,
) -> Result<TransactionDraft, ServerFnError> {
    use crate::storage::currencies::validate_currency_code;

    if req.entries.len() < 2 {
        return Err(ServerFnError::new(
            "A transaction requires at least two journal entry lines",
        ));
    }

    if !req.is_balanced() {
        return Err(ServerFnError::new(
            "Transaction is not balanced: sum of debits must equal sum of credits",
        ));
    }

    let ledger_currency = storage
        .ledgers
        .find_summary(access.user_id(), access.ledger_id())
        .await?
        .ok_or_else(|| ServerFnError::new("Ledger not found"))?
        .base_currency;
    for entry in &req.entries {
        if entry.amount.currency != ledger_currency {
            return Err(ServerFnError::new(format!(
                "Entry currency ({}) does not match ledger currency ({ledger_currency})",
                entry.amount.currency
            )));
        }
    }

    validate_linked_bank_transactions(
        storage,
        &req,
        access.ledger_id(),
        &ledger_currency,
        current_transaction_id,
    )
    .await?;

    let non_empty = |value: Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };

    let mut entries = Vec::with_capacity(req.entries.len());
    for entry in req.entries {
        let original = match entry.original {
            None => None,
            Some(orig) => {
                if orig.amount <= 0 {
                    return Err(ServerFnError::new(
                        "Original amount must be greater than zero",
                    ));
                }
                let normalized = validate_currency_code(
                    storage.currencies.as_ref(),
                    &orig.currency,
                    "Original currency",
                )
                .await
                .map_err(ServerFnError::new)?;
                if normalized == ledger_currency {
                    return Err(ServerFnError::new(
                        "Original currency must differ from the ledger currency",
                    ));
                }
                Some(Money::new(orig.amount, normalized))
            }
        };

        entries.push(JournalEntryInput {
            memo: non_empty(entry.memo),
            original,
            ..entry
        });
    }

    Ok(TransactionDraft {
        date: req.date,
        description: req.description.trim().to_string(),
        reference: non_empty(req.reference),
        entries,
    })
}

#[cfg(feature = "server")]
pub(crate) fn transaction_save_error(err: StorageError) -> ServerFnError {
    match err {
        StorageError::Conflict(msg) => ServerFnError::new(msg),
        other => other.into(),
    }
}

#[cfg(feature = "server")]
async fn validate_linked_bank_transactions(
    storage: &Storage,
    req: &CreateTransactionRequest,
    ledger_id: Uuid,
    ledger_currency: &str,
    current_transaction_id: Option<Uuid>,
) -> Result<(), ServerFnError> {
    use crate::models::transaction::EntryType;
    use std::collections::{HashMap, HashSet};

    let mut entry_by_bank_txn = HashMap::new();
    let mut bank_txn_ids = Vec::new();
    let mut seen_ids = HashSet::new();

    for entry in &req.entries {
        if let Some(bank_txn_id) = entry.bank_transaction_id {
            if !seen_ids.insert(bank_txn_id) {
                return Err(ServerFnError::new(
                    "The same bank transaction cannot be linked more than once",
                ));
            }
            bank_txn_ids.push(bank_txn_id);
            entry_by_bank_txn.insert(bank_txn_id, entry);
        }
    }

    if bank_txn_ids.is_empty() {
        return Ok(());
    }

    let expected_count = bank_txn_ids.len();
    let rows = storage
        .bank_transactions
        .link_info(ledger_id, bank_txn_ids)
        .await?;

    if rows.len() != expected_count {
        return Err(ServerFnError::new(
            "One or more linked bank transactions could not be found",
        ));
    }

    for row in rows {
        let Some(entry) = entry_by_bank_txn.get(&row.id) else {
            continue;
        };

        if row.amount.currency != ledger_currency {
            return Err(ServerFnError::new(format!(
                "Linked bank transaction currency ({}) does not match ledger currency ({ledger_currency})",
                row.amount.currency
            )));
        }

        if row.date != req.date {
            return Err(ServerFnError::new(
                "Linked bank transactions must have the same date as the journal transaction",
            ));
        }

        if let Some(expected_id) = row.internal_account_id {
            if entry.account_id != expected_id {
                return Err(ServerFnError::new(
                    "A linked bank transaction must use its mapped internal account",
                ));
            }
        }

        let expected_entry_type = if row.amount.amount >= 0 {
            EntryType::Debit
        } else {
            EntryType::Credit
        };
        let Some(expected_amount) = row.amount.amount.checked_abs() else {
            return Err(ServerFnError::new(
                "Linked bank transaction amount is out of range",
            ));
        };

        if entry.entry_type != expected_entry_type
            || entry.amount.amount != expected_amount
            || entry.amount.currency != row.amount.currency
        {
            return Err(ServerFnError::new(
                "A linked bank transaction line must match the imported amount and direction",
            ));
        }

        let is_available = row.status == "pending"
            || current_transaction_id
                .is_some_and(|txn_id| row.linked_transaction_id == Some(txn_id));

        if !is_available {
            return Err(ServerFnError::new(
                "One or more bank transactions are already linked elsewhere",
            ));
        }
    }

    Ok(())
}

pub(crate) fn entry_rows_to_inputs(
    rows: &[EntryRow],
    currency: &str,
) -> Result<Vec<JournalEntryInput>, String> {
    let minor_unit = minor_unit_for(currency);
    let mut inputs = Vec::new();
    for row in rows {
        if row.has_conflicting_amounts(minor_unit) {
            return Err("An entry line cannot have both a debit and a credit amount".to_string());
        }
        if row.has_invalid_amount(minor_unit) {
            return Err("One or more entry lines have an invalid amount".to_string());
        }

        let account_id = Uuid::parse_str(&row.account_id_str).ok();
        let entry = row.journal_entry(minor_unit);
        let original = row.original_purchase(currency)?;

        match (account_id, entry) {
            (Some(account_id), Some((entry_type, amount))) => {
                inputs.push(JournalEntryInput {
                    account_id,
                    entry_type,
                    amount: Money::new(amount, currency),
                    original,
                    memo: if row.memo.trim().is_empty() {
                        None
                    } else {
                        Some(row.memo.clone())
                    },
                    bank_transaction_id: row.locked_bank_transaction_id,
                });
            }
            _ if original.is_some() || row.has_original_input() => {
                return Err(
                    "An entry line with original receipt details must have an account and a booked amount"
                        .to_string(),
                );
            }
            (None, Some(_)) => {
                return Err(
                    "Every entry line with an amount must have an account selected".to_string(),
                );
            }
            _ => continue,
        }
    }
    Ok(inputs)
}

pub(super) fn pending_bank_transactions_for_date(
    ledger_id: Uuid,
    date_text: &str,
) -> impl std::future::Future<Output = Result<Vec<BankTransactionPrefill>, ServerFnError>> + 'static
{
    let date_text = date_text.to_string();
    async move { list_pending_bank_transaction_prefills(ledger_id, date_text).await }
}

#[get("/api/ledgers/:ledger_id/transactions/currency")]
pub async fn get_ledger_currency(ledger_id: Uuid) -> Result<String, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;

        return Ok(storage
            .ledgers
            .find_summary(access.user_id(), access.ledger_id())
            .await?
            .ok_or_else(|| ServerFnError::new("Ledger not found"))?
            .base_currency);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/transactions")]
pub async fn create_transaction(
    ledger_id: Uuid,
    req: CreateTransactionRequest,
) -> Result<Uuid, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_writable_ledger;

        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Editor).await?;

        let draft = transaction_draft(&storage, req, access, None).await?;

        return storage
            .transactions
            .create(access.ledger_id(), access.user_id(), draft)
            .await
            .map_err(transaction_save_error);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[get("/api/ledgers/:ledger_id/bank-sync/transactions/:bank_txn_id/prefill")]
pub async fn get_bank_transaction_prefill(
    ledger_id: Uuid,
    bank_txn_id: Uuid,
) -> Result<BankTransactionPrefill, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;

        return storage
            .bank_transactions
            .find_pending_prefill(access.ledger_id(), bank_txn_id)
            .await?
            .ok_or_else(|| {
                ServerFnError::new("Bank transaction not found or already linked/dismissed")
            });
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[get("/api/ledgers/:ledger_id/bank-sync/transactions/pending/:date_text")]
pub async fn list_pending_bank_transaction_prefills(
    ledger_id: Uuid,
    date_text: String,
) -> Result<Vec<BankTransactionPrefill>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let date = chrono::NaiveDate::parse_from_str(&date_text, "%Y-%m-%d")
            .map_err(|_| ServerFnError::new("Invalid transaction date"))?;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;

        return Ok(storage
            .bank_transactions
            .list_pending_prefills(access.ledger_id(), date)
            .await?);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[get("/api/ledgers/:ledger_id/bank-sync/transactions/:bank_txn_id/transfer-suggestions")]
pub async fn suggest_transfer_matches(
    ledger_id: Uuid,
    bank_txn_id: Uuid,
) -> Result<Vec<BankTransactionPrefill>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;

        return Ok(storage
            .bank_transactions
            .list_transfer_matches(access.ledger_id(), bank_txn_id)
            .await?);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[component]
pub fn NewTransaction(ledger_id: Uuid) -> Element {
    let nav = use_navigator();
    let can_write = use_active_ledger().can_write(ledger_id);
    let accounts = use_loader(use_reactive!(|ledger_id| list_accounts_for_txn(ledger_id)))?
        .read()
        .clone();
    let ledger_currency = use_loader(use_reactive!(|ledger_id| get_ledger_currency(ledger_id)))?
        .read()
        .clone();

    let txn_date = use_signal(|| chrono::Local::now().format("%Y-%m-%d").to_string());
    let txn_desc = use_signal(String::new);
    let txn_ref = use_signal(String::new);
    let entry_rows: Signal<Vec<EntryRow>> = use_signal(|| vec![EntryRow::new(), EntryRow::new()]);
    let mut form_error = use_signal(|| None::<String>);
    let mut submitting = use_signal(|| false);
    let pending_bank_txns_resource = use_resource(use_reactive!(|ledger_id| {
        pending_bank_transactions_for_date(ledger_id, &txn_date())
    }));

    if !can_write {
        return rsx! {
            Page {
                Notice { "You have read-only access to this ledger." }
                ButtonLink { to: crate::Route::Transactions { ledger_id }, "Back to transactions" }
            }
        };
    }

    let currency_for_submit = ledger_currency.clone();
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
        TransactionForm {
            heading: "New transaction".to_string(),
            subtitle: "Build a balanced entry with two or more lines before saving. Only same-date bank transactions can be linked together."
                .to_string(),
            submit_label: "Save transaction".to_string(),
            submitting_label: "Saving transaction...".to_string(),
            currency: ledger_currency,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn complete_row(account_id: Uuid, debit: &str, credit: &str) -> EntryRow {
        let mut row = EntryRow::new();
        row.account_id_str = account_id.to_string();
        row.debit_amount_str = debit.to_string();
        row.credit_amount_str = credit.to_string();
        row
    }

    #[test]
    fn entry_rows_to_inputs_ignores_blank_rows_and_rejects_incomplete_receipt_rows() {
        let cash = Uuid::new_v4();
        let food = Uuid::new_v4();
        let balanced = vec![
            complete_row(food, "10.00", ""),
            complete_row(cash, "", "10.00"),
            EntryRow::new(),
        ];

        assert!(!balanced.iter().any(|r| r.is_incomplete(2)));
        let parsed = entry_rows_to_inputs(&balanced, "EUR").unwrap();
        assert_eq!(parsed.len(), 2);

        let mut orphan_receipt = EntryRow::new();
        orphan_receipt.original_amount_str = "10".to_string();
        orphan_receipt.original_currency = "USD".to_string();
        assert!(orphan_receipt.is_incomplete(2));

        let with_orphan_receipt = vec![
            complete_row(food, "10.00", ""),
            complete_row(cash, "", "10.00"),
            orphan_receipt,
        ];
        assert!(entry_rows_to_inputs(&with_orphan_receipt, "EUR").is_err());

        let mut missing_account = EntryRow::new();
        missing_account.debit_amount_str = "5.00".to_string();
        assert!(missing_account.is_incomplete(2));

        let with_missing_account = vec![
            complete_row(food, "10.00", ""),
            complete_row(cash, "", "10.00"),
            missing_account,
        ];
        assert!(entry_rows_to_inputs(&with_missing_account, "EUR").is_err());
    }
}
