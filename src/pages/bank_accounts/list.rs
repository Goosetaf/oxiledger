use crate::components::ui::{
    button, table, Button, ButtonLink, Cell, Chip, Column, EmptyState, Notice, Page, PageHeader,
    Row, Table, Tone,
};
use crate::models::bank_sync::{BankAccountSummary, SyncResult};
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
pub fn BankAccounts() -> Element {
    let mut accounts_resource = use_loader(list_bank_accounts)?;
    let mut action_error = use_signal(|| None::<String>);
    let mut action_warning = use_signal(|| None::<String>);
    let mut action_success = use_signal(|| None::<String>);
    let mut syncing = use_signal(|| None::<Uuid>);

    let handle_sync = move |id: Uuid| async move {
        action_error.set(None);
        action_warning.set(None);
        action_success.set(None);
        syncing.set(Some(id));

        match sync_bank_account(id, Some(true)).await {
            Ok(result) => {
                if result.rejected_count > 0 {
                    action_warning.set(Some(result.summary_message()));
                } else {
                    action_success.set(Some(result.summary_message()));
                }
                accounts_resource.restart();
            }
            Err(err) => action_error.set(Some(err.to_string())),
        }

        syncing.set(None);
    };

    let handle_delete = move |id: Uuid| async move {
        action_error.set(None);
        action_warning.set(None);
        action_success.set(None);
        match delete_bank_account(id).await {
            Ok(_) => accounts_resource.restart(),
            Err(err) => action_error.set(Some(err.to_string())),
        }
    };

    let accounts = accounts_resource.read().clone();

    rsx! {
        Page {
            PageHeader {
                title: "Bank Accounts",
                subtitle: "Connected bank accounts and their sync status.",
                hide_subtitle_on_mobile: true,
                ButtonLink {
                    to: crate::Route::BankConnect {
                        source_id: None,
                    },
                    "Connect bank"
                }
            }

            if let Some(err) = action_error() {
                Notice { tone: Tone::Error, "{err}" }
            }
            if let Some(warn) = action_warning() {
                Notice { tone: Tone::Warning, "{warn}" }
            }
            if let Some(msg) = action_success() {
                Notice { tone: Tone::Success, "{msg}" }
            }

            if accounts.is_empty() {
                EmptyState {
                    title: "No bank accounts connected",
                    description: "Connect a bank account to start importing transactions.",
                }
            } else {
                Table {
                    thead {
                        tr {
                            Column { "Bank" }
                            Column { "Account" }
                            Column { "Linked to" }
                            Column { "Last synced" }
                            Column { "Status" }
                            Column { right: true, "Actions" }
                        }
                    }
                    tbody {
                        for account in accounts {
                            Row {
                                Cell {
                                    kind: table::Kind::Meta,
                                    class: if account.is_manual { "max-tablet:hidden" } else { "max-tablet:basis-full" },
                                    div { class: "flex flex-col gap-0.5 tablet:gap-2",
                                        if account.is_manual {
                                            Chip { "Manual" }
                                        } else {
                                            span { class: "font-medium text-t1 wrap-anywhere",
                                                {account.aspsp_name.as_deref().unwrap_or("Unknown bank")}
                                            }
                                            if let Some(country) = account.aspsp_country.as_deref() {
                                                span { class: "text-sm text-t3",
                                                    "{country}"
                                                }
                                            }
                                        }
                                    }
                                }
                                Cell { kind: table::Kind::Name,
                                    div { class: "flex flex-col gap-0.5 tablet:gap-2",
                                        span { class: "font-medium text-t1 wrap-anywhere", {account.display_name()} }
                                        if let Some(iban) = account.iban.as_deref() {
                                            span { class: "text-sm text-t3 font-figures font-semibold tabular-nums wrap-anywhere",
                                                "{iban}"
                                            }
                                        }
                                        span { class: "text-sm text-t3", "{account.currency}" }
                                    }
                                }
                                Cell {
                                    kind: table::Kind::Meta,
                                    label: "Linked to",
                                    if let Some(ref assignment) = account.assignment {
                                        div { class: "flex flex-col gap-0.5",
                                            span { class: "font-medium text-t1 wrap-anywhere",
                                                "{assignment.internal_account_name}"
                                            }
                                            span { class: "text-sm text-t3 wrap-anywhere",
                                                "{assignment.ledger_name}"
                                            }
                                        }
                                    } else {
                                        Chip { "Unassigned" }
                                    }
                                }
                                Cell {
                                    kind: table::Kind::Meta,
                                    class: if account.is_manual { "max-tablet:hidden" } else { "" },
                                    label: "Last synced",
                                    if account.is_manual {
                                        "N/A"
                                    } else {
                                        {
                                            account
                                                .last_synced_at
                                                .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                                                .unwrap_or_else(|| "Never".into())
                                        }
                                    }
                                }
                                Cell { kind: table::Kind::Value,
                                    if account.is_manual {
                                        Chip { "Manual" }
                                    } else if account.is_expired() {
                                        Chip { tone: Tone::Warning, "Expired" }
                                    } else {
                                        Chip { tone: Tone::Success, "Active" }
                                    }
                                }
                                Cell { kind: table::Kind::Actions,
                                    div { class: "flex flex-wrap items-center gap-2 tablet:justify-end",
                                        ButtonLink {
                                            kind: button::Kind::Secondary,
                                            size: button::Size::Small,
                                            to: crate::Route::BankAccountDetail {
                                                id: account.id,
                                            },
                                            "View"
                                        }
                                        ButtonLink {
                                            kind: button::Kind::Secondary,
                                            size: button::Size::Small,
                                            to: crate::Route::BankAccountEdit {
                                                id: account.id,
                                            },
                                            "Edit"
                                        }
                                        if account.is_manual {
                                            ButtonLink {
                                                kind: button::Kind::Secondary,
                                                size: button::Size::Small,
                                                to: crate::Route::BankConnect {
                                                    source_id: Some(account.id),
                                                },
                                                "Connect"
                                            }
                                        } else {
                                            Button {
                                                kind: button::Kind::Secondary,
                                                size: button::Size::Small,
                                                disabled: syncing() == Some(account.id),
                                                onclick: move |_| handle_sync(account.id),
                                                if syncing() == Some(account.id) {
                                                    "Syncing..."
                                                } else {
                                                    "Sync"
                                                }
                                            }
                                            if account.is_expired() {
                                                ButtonLink {
                                                    kind: button::Kind::Secondary,
                                                    size: button::Size::Small,
                                                    to: crate::Route::BankConnect {
                                                        source_id: None,
                                                    },
                                                    "Reconnect"
                                                }
                                            }
                                        }
                                        Button {
                                            kind: button::Kind::Danger,
                                            size: button::Size::Small,
                                            class: "max-tablet:ml-auto",
                                            onclick: move |_| handle_delete(account.id),
                                            "Remove"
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
