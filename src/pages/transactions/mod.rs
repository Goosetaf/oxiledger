use crate::models::account::Account;
use dioxus::prelude::*;

use uuid::Uuid;

pub mod edit;
pub mod from_bank;
pub mod list;
pub mod new;

#[get("/api/ledgers/:ledger_id/transactions/accounts")]
pub async fn list_accounts_for_txn(ledger_id: Uuid) -> Result<Vec<Account>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;

        return Ok(storage.accounts.list_active(access.ledger_id()).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

pub(super) fn build_transaction_request(
    rows: &[crate::components::transactions::form::EntryRow],
    currency: &str,
    date_text: &str,
    description: String,
    reference: String,
) -> Result<crate::models::transaction::CreateTransactionRequest, String> {
    let entries = new::entry_rows_to_inputs(rows, currency)?;
    let date = chrono::NaiveDate::parse_from_str(date_text.trim(), "%Y-%m-%d")
        .map_err(|_| "Enter a valid transaction date".to_string())?;
    let reference = (!reference.trim().is_empty()).then_some(reference);
    Ok(crate::models::transaction::CreateTransactionRequest {
        date,
        description,
        reference,
        entries,
    })
}
