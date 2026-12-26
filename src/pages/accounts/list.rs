use crate::components::ui::{
    button, table, Button, ButtonLink, Cell, Chip, Column, EmptyState, Metric, Metrics, Notice,
    Page, PageHeader, Row, Table, Tone,
};
use crate::layouts::signed_in::use_active_ledger;
use dioxus::prelude::*;
use uuid::Uuid;

use crate::models::account::Account;

#[get("/api/ledgers/:ledger_id/accounts")]
async fn list_accounts(ledger_id: Uuid) -> Result<Vec<Account>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;

        return Ok(storage.accounts.list(access.ledger_id()).await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[post("/api/ledgers/:ledger_id/accounts/toggle")]
async fn toggle_account(ledger_id: Uuid, account_id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_writable_ledger;

        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Editor).await?;

        storage
            .accounts
            .toggle_active(access.ledger_id(), account_id)
            .await?;
    }

    Ok(())
}

#[post("/api/ledgers/:ledger_id/accounts/:id/delete")]
async fn delete_account(ledger_id: Uuid, id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{
            models::ledger::LedgerRole,
            server::auth::require_writable_ledger,
            storage::StorageError,
        };

        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Editor).await?;

        let deleted = storage
            .accounts
            .delete(access.ledger_id(), id)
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

#[component]
pub fn Accounts(ledger_id: Uuid) -> Element {
    let mut accounts_resource = use_loader(use_reactive!(|ledger_id| list_accounts(ledger_id)))?;
    let mut action_error = use_signal(|| None::<String>);
    let can_write = use_active_ledger().can_write(ledger_id);

    let handle_toggle = move |id: Uuid| async move {
        action_error.set(None);
        match toggle_account(ledger_id, id).await {
            Ok(_) => accounts_resource.restart(),
            Err(err) => action_error.set(Some(err.to_string())),
        }
    };

    let handle_delete = move |id: Uuid| async move {
        action_error.set(None);
        match delete_account(ledger_id, id).await {
            Ok(_) => accounts_resource.restart(),
            Err(err) => action_error.set(Some(err.to_string())),
        }
    };

    let accounts = accounts_resource.read().clone();

    let total_accounts = accounts.len();
    let active_accounts = accounts.iter().filter(|account| account.is_active).count();
    let inactive_accounts = total_accounts.saturating_sub(active_accounts);

    rsx! {
        Page {
            PageHeader {
                title: "Accounts",
                subtitle: "Manage your ledger accounts and their statuses.",
                hide_subtitle_on_mobile: true,
                if can_write {
                    ButtonLink {
                        to: crate::Route::NewAccount { ledger_id },
                        "New account"
                    }
                }
            }

            Metrics { class: "max-tablet:hidden",
                Metric { label: "Total accounts", "{total_accounts}" }
                Metric { label: "Active accounts", "{active_accounts}" }
                Metric { label: "Inactive accounts", "{inactive_accounts}" }
            }

            if let Some(err) = action_error() {
                Notice { tone: Tone::Error, "{err}" }
            }

            if accounts.is_empty() {
                EmptyState {
                    title: "No accounts created yet",
                    description: "Create your first ledger account to start recording activity.",
                }
            } else {
                Table {
                    thead {
                        tr {
                            Column { "Code" }
                            Column { "Name" }
                            Column { "Type" }
                            Column { "Normal" }
                            Column { "Status" }
                            if can_write {
                                Column { right: true, "Action" }
                            }
                        }
                    }
                    tbody {
                        for account in accounts {
                            Row { expansion: if can_write { table::Expansion::Actions } else { table::Expansion::None },
                                Cell { kind: table::Kind::Code,
                                    {account.code.as_deref().unwrap_or("-")}
                                }
                                Cell { kind: table::Kind::Name,
                                    div { class: "flex flex-col gap-0.5 tablet:gap-2",
                                        if can_write {
                                            label {
                                                class: "font-medium wrap-anywhere max-tablet:after:absolute max-tablet:after:inset-0 max-tablet:cursor-pointer",
                                                r#for: format!("account-{}-toggle", account.id),
                                                "{account.name}"
                                            }
                                        } else {
                                            span { class: "font-medium wrap-anywhere", "{account.name}" }
                                        }
                                        if let Some(description) = account.description.clone() {
                                            span { class: "text-sm text-t3", "{description}" }
                                        }
                                    }
                                }
                                Cell { kind: table::Kind::Meta, class: "tablet:text-t2 max-tablet:ml-13.5", "{account.account_type}" }
                                Cell { class: "text-t2 max-tablet:hidden", "{account.normal_balance}" }
                                Cell { kind: table::Kind::Value, expandable: can_write,
                                    Chip {
                                        tone: if account.is_active { Tone::Success } else { Tone::Warning },
                                        if account.is_active {
                                            "Active"
                                        } else {
                                            "Inactive"
                                        }
                                    }
                                    if can_write {
                                        input {
                                            id: "account-{account.id}-toggle",
                                            class: "sr-only tablet:hidden",
                                            aria_label: "Show actions for {account.name}",
                                            r#type: "checkbox",
                                            r#autocomplete: "off",
                                        }
                                    }
                                }
                                if can_write {
                                    Cell { kind: table::Kind::Actions, class: "max-tablet:relative max-tablet:z-1 max-tablet:hidden max-tablet:group-has-checked:block",
                                        div { class: "flex flex-wrap items-center gap-2 tablet:justify-end",
                                            ButtonLink {
                                                kind: button::Kind::Secondary,
                                                size: button::Size::Small,
                                                to: crate::Route::EditAccount {
                                                    ledger_id,
                                                    id: account.id,
                                                },
                                                "Edit"
                                            }
                                            Button {
                                                kind: button::Kind::Secondary,
                                                size: button::Size::Small,
                                                onclick: move |_| handle_toggle(account.id),
                                                if account.is_active {
                                                    "Deactivate"
                                                } else {
                                                    "Activate"
                                                }
                                            }
                                            Button {
                                                kind: button::Kind::Danger,
                                                size: button::Size::Small,
                                                class: "max-tablet:ml-auto",
                                                onclick: move |_| handle_delete(account.id),
                                                "Delete"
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
    }
}
