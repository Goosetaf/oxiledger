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
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        return Ok(storage.accounts.list_active(user_id).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}
