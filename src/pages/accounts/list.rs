use crate::{
    components::ui::{
        button, icon, page_title, ButtonLink, Confirm, DetailCard, EmptyState, Fact, Facts, Icon,
        IconButton, IconLink, ListDetail, ListPanel, ListRow, Notice, Page, PageHeader, Tone,
    },
    models::account::Account,
    Route,
};
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/accounts")]
async fn list_accounts() -> Result<Vec<Account>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        return Ok(storage.accounts.list(user_id).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[post("/api/accounts/toggle")]
async fn toggle_account(account_id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        storage.accounts.toggle_active(user_id, account_id).await?;
    }

    Ok(())
}

#[post("/api/accounts/:id/delete")]
async fn delete_account(id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{
            server::auth::{extract_context, require_auth},
            storage::StorageError,
        };

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        let deleted = storage
            .accounts
            .delete(user_id, id)
            .await
            .map_err(|e| match e {
                StorageError::ForeignKeyViolation(_) => ServerFnError::new(
                    "This account is already used in journal entries and cannot be deleted.",
                ),
                other => other.into(),
            })?;

        if !deleted {
            return Err(ServerFnError::new("Account not found"));
        }
    }

    Ok(())
}

fn neighbour(accounts: &[Account], id: Uuid) -> Option<Uuid> {
    let next = accounts
        .iter()
        .skip_while(|account| account.id != id)
        .nth(1);
    next.or(accounts.iter().rev().nth(1))
        .map(|account| account.id)
}

#[component]
pub fn Accounts() -> Element {
    let mut accounts_resource = use_loader(list_accounts)?;
    let mut selected = use_signal(|| None::<Uuid>);
    let mut open = use_signal(|| false);
    let mut action_error = use_signal(|| None::<(Uuid, String)>);
    let mut confirming = use_signal(|| None::<Uuid>);
    let mut delete_button = use_signal(|| None);

    let handle_toggle = move |id: Uuid| async move {
        action_error.set(None);
        match toggle_account(id).await {
            Ok(_) => accounts_resource.restart(),
            Err(err) => action_error.set(Some((id, err.to_string()))),
        }
    };

    let handle_delete = move |id: Uuid| async move {
        action_error.set(None);
        match delete_account(id).await {
            Ok(_) => {
                if selected().is_none_or(|chosen| chosen == id) {
                    selected.set(neighbour(&accounts_resource.peek(), id));
                    open.set(false);
                }
                accounts_resource.restart();
            }
            Err(err) => action_error.set(Some((id, err.to_string()))),
        }
    };

    let accounts = accounts_resource.read();
    let total = accounts.len();
    let active = accounts.iter().filter(|account| account.is_active).count();

    let header = rsx! {
        PageHeader {
            title: "Accounts",
            size: page_title::Size::Small,
            subtitle: if total > 0 {
                format!("{total} {}, {active} active", if total == 1 { "account" } else { "accounts" })
            },
            ButtonLink { to: Route::NewAccount {}, size: button::Size::Small,
                Icon { kind: icon::Kind::Add, class: "size-4.5" }
                "New account"
            }
        }
    };

    let Some(account) = accounts
        .iter()
        .find(|account| Some(account.id) == selected())
        .or(accounts.first())
        .cloned()
    else {
        return rsx! {
            Page {
                {header}
                EmptyState {
                    title: "No accounts created yet",
                    description: "Create your first ledger account to start recording activity.",
                }
            }
        };
    };
    let id = account.id;

    rsx! {
        ListDetail {
            open,
            onclose: move |_| {
                action_error.set(None);
                confirming.set(None);
                open.set(false);
            },
            card: rsx! {
                DetailCard {
                    name: account.name.clone(),
                    code: account.code,
                    label: account.account_type.as_str(),
                    actions: rsx! {
                        IconLink { to: Route::EditAccount { id }, label: "Edit",
                            Icon { kind: icon::Kind::Edit }
                        }
                        IconButton {
                            label: if account.is_active { "Deactivate" } else { "Activate" },
                            onclick: move |_| handle_toggle(id),
                            Icon { kind: if account.is_active { icon::Kind::Archive } else { icon::Kind::Restore } }
                        }
                        IconButton {
                            label: "Delete",
                            onclick: move |_| {
                                action_error.set(None);
                                confirming.set(Some(id));
                            },
                            onmounted: move |event: MountedEvent| delete_button.set(Some(event.data())),
                            Icon { kind: icon::Kind::Delete }
                        }
                    },
                    if let Some((_, err)) = action_error().filter(|(account, _)| *account == id) {
                        Notice { tone: Tone::Error, "{err}" }
                    }
                    if confirming() == Some(id) {
                        Confirm {
                            question: "Delete {account.name}?",
                            action: "Confirm delete",
                            trigger: delete_button,
                            onconfirm: move |_| handle_delete(id),
                            onclose: move |_| confirming.set(None),
                        }
                    }
                    if let Some(description) = account.description {
                        p { class: "max-w-prose whitespace-pre-line wrap-anywhere text-t2", "{description}" }
                    }
                    Facts {
                        Fact { label: "Normal balance", "{account.normal_balance}" }
                        Fact { label: "Status", if account.is_active { "Active" } else { "Inactive" } }
                    }
                }
            },
            {header}
            for group in accounts.chunk_by(|a, b| a.account_type == b.account_type) {
                ListPanel { key: "{group[0].account_type}", title: group[0].account_type.plural(),
                    for row in group {
                        ListRow {
                            key: "{row.id}",
                            name: row.name.clone(),
                            code: row.code.clone(),
                            note: if !row.is_active { "Inactive" },
                            muted: !row.is_active,
                            selected: row.id == id,
                            onclick: {
                                let row_id = row.id;
                                move |_| {
                                    if row_id != id {
                                        action_error.set(None);
                                        confirming.set(None);
                                    }
                                    selected.set(Some(row_id));
                                    open.set(true);
                                }
                            },
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::account::AccountType;

    #[test]
    fn deleting_an_account_picks_the_next_one_or_the_previous_at_the_end() {
        let accounts = [1, 2, 3].map(|n| Account {
            id: Uuid::from_u128(n),
            user_id: Uuid::nil(),
            name: n.to_string(),
            code: None,
            account_type: AccountType::Asset,
            normal_balance: AccountType::Asset.default_normal_balance(),
            description: None,
            is_active: true,
        });
        let [first, second, third] = [1, 2, 3].map(Uuid::from_u128);

        assert_eq!(neighbour(&accounts, first), Some(second));
        assert_eq!(neighbour(&accounts, second), Some(third));
        assert_eq!(neighbour(&accounts, third), Some(second));
        assert_eq!(neighbour(&accounts[..1], first), None);
    }
}
