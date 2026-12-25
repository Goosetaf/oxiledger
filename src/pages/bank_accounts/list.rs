use super::layout::BankAccountsContext;
use crate::components::ui::{
    button, icon, page_title, ButtonLink, EmptyState, Icon, ListPanel, ListRow, PageHeader,
};
use crate::models::bank_sync::{BankAccountSummary, SyncResult};
use crate::Route;
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/bank-accounts")]
pub async fn list_bank_accounts() -> Result<Vec<BankAccountSummary>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        return Ok(storage.bank_accounts.list(user_id).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[post("/api/bank-accounts/:id/sync")]
pub async fn sync_bank_account(id: Uuid, force: Option<bool>) -> Result<SyncResult, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        return crate::server::bank_sync_cache::sync_bank_account_for_user(
            &storage,
            user_id,
            id,
            force.unwrap_or(false),
        )
        .await
        .map_err(ServerFnError::new);
    }

    #[allow(unreachable_code)]
    Ok(SyncResult::default())
}

#[post("/api/bank-accounts/:id/delete")]
pub async fn delete_bank_account(id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        if !storage.bank_accounts.delete(user_id, id).await? {
            return Err(ServerFnError::new("Bank account not found"));
        }
    }

    Ok(())
}

#[component]
pub fn BankAccounts(selected: Option<Uuid>) -> Element {
    let BankAccountsContext { accounts, .. } = use_context();
    let accounts = accounts.read();

    rsx! {
        PageHeader {
            title: "Bank accounts",
            size: page_title::Size::Small,
            subtitle: match accounts.len() {
                0 => None,
                1 => Some("1 account".to_string()),
                count => Some(format!("{count} accounts")),
            },
            ButtonLink {
                size: button::Size::Small,
                to: Route::BankConnect {
                    source_id: None,
                },
                Icon { kind: icon::Kind::Add, class: "size-4.5" }
                "Connect bank"
            }
        }

        if accounts.is_empty() {
            EmptyState {
                title: "No bank accounts connected",
                description: "Connect a bank account to start importing transactions.",
            }
        } else {
            ListPanel {
                for account in accounts.iter() {
                    ListRow {
                        key: "{account.id}",
                        name: account.display_name(),
                        code: account.name.as_ref().and(account.iban.as_deref()).map(last_digits),
                        icon: rsx! {
                            Icon { kind: icon::Kind::Bank }
                        },
                        selected: selected == Some(account.id),
                        to: Route::BankAccountDetail {
                            id: account.id,
                        },
                        span {
                            class: "block font-body text-sm",
                            class: if account.is_expired() { "text-warn" } else { "text-t2" },
                            "{account.status()}"
                        }
                        if let Some(bank) = account.aspsp_name.as_deref() {
                            span { class: "block max-w-20 truncate phone:max-w-32 font-body text-xs text-t3",
                                "{bank}"
                            }
                        }
                    }
                }
            }
        }
    }
}

fn last_digits(iban: &str) -> String {
    let digits: Vec<char> = iban.chars().filter(|c| !c.is_whitespace()).collect();
    let last: String = digits[digits.len().saturating_sub(4)..].iter().collect();
    format!("•••• {last}")
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::last_digits;

    #[test]
    fn last_digits_ignore_the_spaces_in_an_iban() {
        assert_eq!(last_digits("FI21 1234 5600 0007 85"), "•••• 0785");
        assert_eq!(last_digits("SE3550000000054910000003"), "•••• 0003");
        assert_eq!(last_digits("85"), "•••• 85");
    }
}
