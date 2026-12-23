use crate::components::{
    button::{Button, ButtonKind, ButtonLink, ButtonSize},
    card::{Metric, FIGURE, METRICS},
    layout::{Notice, Tone, CHIP, EMPTY, EMPTY_ICON, HEADER, HEADING, PAGE, TITLE},
    table::{ACTIONS, CELL, CHEVRON, COLUMN, EXPAND, META, NAME, ROW, TABLE, VALUE},
};
use dioxus::prelude::*;
use uuid::Uuid;

use crate::models::account::Account;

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

#[component]
pub fn Accounts() -> Element {
    let mut accounts_resource = use_loader(list_accounts)?;
    let mut action_error = use_signal(|| None::<String>);

    let handle_toggle = move |id: Uuid| async move {
        action_error.set(None);
        match toggle_account(id).await {
            Ok(_) => accounts_resource.restart(),
            Err(err) => action_error.set(Some(err.to_string())),
        }
    };

    let handle_delete = move |id: Uuid| async move {
        action_error.set(None);
        match delete_account(id).await {
            Ok(_) => accounts_resource.restart(),
            Err(err) => action_error.set(Some(err.to_string())),
        }
    };

    let accounts = accounts_resource.read().clone();

    let total_accounts = accounts.len();
    let active_accounts = accounts.iter().filter(|account| account.is_active).count();
    let inactive_accounts = total_accounts.saturating_sub(active_accounts);

    rsx! {
        div { class: PAGE,
            div { class: "flex flex-col gap-6",
                div { class: HEADER,
                    div {
                        h1 { class: TITLE, "Accounts" }
                        p { class: "mt-1.5 wrap-anywhere text-t2 max-tablet:hidden",
                            "Manage your ledger accounts and their statuses."
                        }
                    }
                    ButtonLink {
                        to: crate::Route::NewAccount {},
                        "New account"
                    }
                }

                div { class: "{METRICS} max-tablet:hidden",
                    Metric { label: "Total accounts",
                        p { class: FIGURE, "{total_accounts}" }
                    }
                    Metric { label: "Active accounts",
                        p { class: FIGURE, "{active_accounts}" }
                    }
                    Metric { label: "Inactive accounts",
                        p { class: FIGURE, "{inactive_accounts}" }
                    }
                }

                if let Some(err) = action_error() {
                    Notice { tone: Tone::Error, "{err}" }
                }

                if accounts.is_empty() {
                    div { class: EMPTY,
                        div { class: EMPTY_ICON, "+" }
                        h3 { class: HEADING, "No accounts created yet" }
                        p { class: "text-t2",
                            "Create your first ledger account to start recording activity."
                        }
                    }
                } else {
                    table { class: TABLE,
                        thead {
                            tr {
                                th { class: "{COLUMN} text-left", "Code" }
                                th { class: "{COLUMN} text-left", "Name" }
                                th { class: "{COLUMN} text-left", "Type" }
                                th { class: "{COLUMN} text-left", "Normal" }
                                th { class: "{COLUMN} text-left", "Status" }
                                th { class: "{COLUMN} text-right", "Action" }
                            }
                        }
                        tbody {
                            for account in accounts {
                                tr { class: "{ROW} group max-tablet:pr-10 max-tablet:has-checked:bg-s2",
                                    td { class: "{CELL} font-figures tabular-nums font-semibold text-t2 max-tablet:min-w-11 max-tablet:text-sm",
                                        {account.code.as_deref().unwrap_or("-")}
                                    }
                                    td { class: "{CELL} {NAME}",
                                        div { class: "flex flex-col gap-0.5 tablet:gap-2",
                                            label {
                                                class: "{EXPAND} font-medium wrap-anywhere",
                                                r#for: format!("account-{}-toggle", account.id),
                                                "{account.name}"
                                            }
                                            if let Some(description) = account.description.clone() {
                                                span { class: "text-sm text-t3", "{description}" }
                                            }
                                        }
                                    }
                                    td { class: "{CELL} {META} tablet:text-t2 max-tablet:ml-13.5", "{account.account_type}" }
                                    td { class: "{CELL} text-t2 max-tablet:hidden", "{account.normal_balance}" }
                                    td { class: "{CELL} {VALUE} {CHEVRON}",
                                        span { class: "{CHIP}",
                                            class: if account.is_active { "bg-positive-soft text-pos" } else { "bg-warning-soft text-warn" },
                                            if account.is_active {
                                                "Active"
                                            } else {
                                                "Inactive"
                                            }
                                        }
                                        input {
                                            id: format!("account-{}-toggle", account.id),

                                            r#type: "checkbox",
                                            r#autocomplete: "off",
                                            hidden: true,
                                        }
                                    }
                                    td { class: "{CELL} {ACTIONS} max-tablet:relative max-tablet:z-1 max-tablet:hidden max-tablet:group-has-checked:block",
                                        div { class: "flex flex-wrap items-center gap-2 tablet:justify-end",
                                            ButtonLink {
                                                kind: ButtonKind::Secondary,
                                                size: ButtonSize::Small,
                                                to: crate::Route::EditAccount {
                                                    id: account.id,
                                                },
                                                "Edit"
                                            }
                                            Button {
                                                kind: ButtonKind::Secondary,
                                                size: ButtonSize::Small,
                                                onclick: move |_| handle_toggle(account.id),
                                                if account.is_active {
                                                    "Deactivate"
                                                } else {
                                                    "Activate"
                                                }
                                            }
                                            Button {
                                                kind: ButtonKind::Danger,
                                                size: ButtonSize::Small,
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
