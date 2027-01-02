use super::layout::{BankAccountsContext, SyncAllState};
use crate::components::ui::{
    button, icon, page_title, Button, ButtonLink, EmptyState, Icon, ListPanel, ListRow, Notice,
    PageHeader,
};
use crate::models::bank_sync::{
    AccountSyncResult, BankAccountSummary, LazySyncOutcome, SyncResult,
};
use crate::Route;
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/bank-accounts")]
pub async fn list_bank_accounts() -> Result<Vec<BankAccountSummary>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        return Ok(storage.bank_accounts.list(user_id).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[post("/api/bank-accounts/sync-all")]
pub async fn sync_all_bank_accounts() -> Result<Vec<AccountSyncResult>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;
        return crate::server::bank_sync_cache::sync_all_for_user(&storage, user_id)
            .await
            .map_err(ServerFnError::new);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[post("/api/bank-accounts/:id/sync")]
pub async fn sync_bank_account(id: Uuid, force: Option<bool>) -> Result<SyncResult, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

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

#[post("/api/bank-accounts/:id/lazy-sync")]
pub async fn lazy_sync_bank_account(id: Uuid) -> Result<LazySyncOutcome, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        return crate::server::bank_sync_cache::maybe_lazy_sync_for_user(&storage, user_id, id)
            .await
            .map_err(ServerFnError::new);
    }

    #[allow(unreachable_code)]
    Ok(LazySyncOutcome::Skipped)
}

#[post("/api/bank-accounts/:id/delete")]
pub async fn delete_bank_account(id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        if !storage.bank_accounts.delete(user_id, id).await? {
            return Err(ServerFnError::new("Bank account not found"));
        }
    }

    Ok(())
}

#[component]
pub fn BankAccounts(selected: Option<Uuid>) -> Element {
    let context = use_context::<BankAccountsContext>();
    let accounts = context.accounts.read();
    let sync_all_state = context.sync_all_state.read();
    let syncing_all = matches!(*sync_all_state, SyncAllState::Running);

    rsx! {
        PageHeader {
            title: "Bank accounts",
            size: page_title::Size::Small,
            subtitle: match accounts.len() {
                0 => None,
                1 => Some("1 account".to_string()),
                count => Some(format!("{count} accounts")),
            },
            div { class: "flex flex-wrap items-center gap-2",
                if accounts.iter().any(BankAccountSummary::can_sync) {
                    Button {
                        kind: button::Kind::Neutral,
                        size: button::Size::Small,
                        disabled: context.busy(),
                        onclick: move |_| context.sync_all.call(()),
                        Icon {
                            kind: icon::Kind::Sync,
                            class: if syncing_all { "size-4.5 animate-[spin_1s_linear_infinite_reverse]" } else { "size-4.5" },
                        }
                        if syncing_all { "Syncing..." } else { "Sync all" }
                    }
                }
                ButtonLink {
                    size: button::Size::Small,
                    to: Route::BankConnect {
                        source_id: None,
                    },
                    Icon { kind: icon::Kind::Add, class: "size-4.5" }
                    "Connect bank"
                }
            }
        }

        if let SyncAllState::Finished(notice) = &*sync_all_state {
            div { role: "status",
                Notice { tone: notice.tone, "{notice.message}" }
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
                    {
                        let syncing = context.is_syncing(account.id);
                        rsx! {
                            ListRow {
                                key: "{account.id}",
                                name: account.display_name(),
                                code: account.secondary_iban().map(last_digits),
                                icon: rsx! {
                                    Icon { kind: icon::Kind::Bank }
                                },
                                selected: selected == Some(account.id),
                                to: Route::BankAccountDetail {
                                    id: account.id,
                                },
                                span {
                                    class: "block font-body text-sm",
                                    class: if syncing {
                                        "text-lilac"
                                    } else if account.is_expired() {
                                        "text-warn"
                                    } else {
                                        "text-t2"
                                    },
                                    if syncing {
                                        "Syncing..."
                                    } else {
                                        "{account.status()}"
                                    }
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
