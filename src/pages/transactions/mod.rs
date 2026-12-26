use crate::models::account::Account;
use dioxus::prelude::*;

pub mod edit;
pub mod from_bank;
pub mod list;
pub mod new;

#[get("/api/transactions/accounts")]
pub async fn list_accounts_for_txn() -> Result<Vec<Account>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::default_ledger_access;

        let (storage, access) = default_ledger_access(LedgerRole::Viewer).await?;

        return Ok(storage.accounts.list_active(access.ledger_id()).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}
