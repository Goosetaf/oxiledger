use crate::components::ui::{
    button, Button, ButtonLink, Card, Chip, Notice, Page, PageHeader, Tone,
};
use crate::models::bank_sync::ProviderBankAccountInfo;
use dioxus::prelude::*;
use uuid::Uuid;

#[derive(Clone, PartialEq)]
struct MappingRow {
    uid: String,
    name: Option<String>,
    iban: Option<String>,
    currency: String,
    ledger_id: String,
    internal_account_id: String,
    already_linked: bool,
}

#[get("/api/bank-sync/connection/:connection_id/source-account")]
async fn get_connection_source_bank_account_id(
    connection_id: Uuid,
) -> Result<Option<Uuid>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        return Ok(storage
            .bank_accounts
            .find_connection(user_id, connection_id)
            .await?
            .and_then(|connection| connection.source_bank_account_id));
    }

    #[allow(unreachable_code)]
    Ok(None)
}

#[get("/api/bank-sync/connection/:connection_id/accounts")]
pub async fn list_connection_accounts(
    connection_id: Uuid,
) -> Result<Vec<crate::models::bank_sync::BankAccountRecord>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        return Ok(storage
            .bank_accounts
            .list_for_connection(user_id, connection_id)
            .await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[cfg(feature = "server")]
async fn find_provider_account(
    storage: &crate::storage::Storage,
    user_id: Uuid,
    connection_id: Uuid,
    provider_account_uid: &str,
) -> Result<(Option<Uuid>, crate::storage::bank_accounts::ProviderAccount), ServerFnError> {
    let connection = storage
        .bank_accounts
        .find_connection(user_id, connection_id)
        .await?
        .ok_or_else(|| ServerFnError::new("Connection not found"))?;
    let account = connection
        .provider_accounts
        .into_iter()
        .find(|a| a.uid == provider_account_uid)
        .map(|a| crate::storage::bank_accounts::ProviderAccount {
            uid: a.uid,
            name: a.name,
            iban: a.iban,
            currency: a.currency,
        })
        .ok_or_else(|| ServerFnError::new("Provider account not found on this connection"))?;
    Ok((connection.source_bank_account_id, account))
}

#[post("/api/bank-sync/connection/:connection_id/map")]
pub async fn map_bank_account(
    connection_id: Uuid,
    provider_account_uid: String,
    assignment: Option<crate::models::bank_sync::BankAccountAssignmentTarget>,
) -> Result<Uuid, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;
        let (_, account) =
            find_provider_account(&storage, user_id, connection_id, &provider_account_uid).await?;
        let assignment =
            super::resolve_assignment_target(&storage, user_id, assignment, None).await?;

        return Ok(storage
            .bank_accounts
            .map_provider_account(user_id, connection_id, account, assignment)
            .await?);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/bank-sync/connection/:connection_id/link-existing")]
pub async fn link_existing_bank_account(
    connection_id: Uuid,
    bank_account_id: Uuid,
    provider_account_uid: String,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        let existing = storage
            .bank_accounts
            .find(user_id, bank_account_id)
            .await?
            .ok_or_else(|| ServerFnError::new("Bank account not found"))?;

        if !existing.is_manual {
            return Err(ServerFnError::new(
                "Only manual bank accounts can be connected",
            ));
        }

        let (source_bank_account_id, account) =
            find_provider_account(&storage, user_id, connection_id, &provider_account_uid).await?;

        if source_bank_account_id != Some(bank_account_id) {
            return Err(ServerFnError::new(
                "This connection was not started for that bank account",
            ));
        }

        storage
            .bank_accounts
            .connect_to_provider(user_id, bank_account_id, connection_id, account)
            .await?;
        crate::server::bank_sync_cache::clear_sync_attempt(bank_account_id);

        return Ok(());
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[get("/api/bank-sync/connection/:connection_id/provider-accounts")]
async fn get_provider_accounts_for_connection(
    connection_id: Uuid,
) -> Result<Vec<ProviderBankAccountInfo>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        let accounts = storage
            .bank_accounts
            .find_connection(user_id, connection_id)
            .await?
            .ok_or_else(|| ServerFnError::new("Connection not found"))?
            .provider_accounts;

        let uids: Vec<String> = accounts.iter().map(|a| a.uid.clone()).collect();
        let linked_uids = if uids.is_empty() {
            Vec::new()
        } else {
            storage
                .bank_accounts
                .linked_provider_uids(user_id, uids, connection_id)
                .await?
        };

        return Ok(accounts
            .into_iter()
            .map(|account| ProviderBankAccountInfo {
                already_linked: linked_uids.contains(&account.uid),
                uid: account.uid,
                name: account.name,
                iban: account.iban,
                currency: account.currency,
            })
            .collect());
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[component]
pub fn BankAccountMap(connection_id: Uuid) -> Element {
    let provider_accounts_resource =
        use_server_future(move || get_provider_accounts_for_connection(connection_id))?;
    let source_account_resource =
        use_server_future(move || get_connection_source_bank_account_id(connection_id))?;

    let provider_accounts = match provider_accounts_resource() {
        Some(Ok(list)) => list,
        Some(Err(err)) => {
            return rsx! {
                Page {
                    Notice { tone: Tone::Error, "Failed to load provider accounts: {err}" }
                }
            };
        }
        None => {
            return rsx! {
                Page {
                    Notice { "Loading provider accounts..." }
                }
            };
        }
    };

    let source_bank_account_id = match source_account_resource() {
        Some(Ok(value)) => value,
        Some(Err(err)) => {
            return rsx! {
                Page {
                    Notice { tone: Tone::Error, "Failed to load connection context: {err}" }
                }
            };
        }
        None => {
            return rsx! {
                Page {
                    Notice { "Loading connection context..." }
                }
            };
        }
    };

    rsx! {
        BankAccountMapForm {
            key: "{connection_id}",
            connection_id,
            provider_accounts,
            source_bank_account_id,
        }
    }
}

#[component]
fn BankAccountMapForm(
    connection_id: Uuid,
    provider_accounts: Vec<ProviderBankAccountInfo>,
    source_bank_account_id: Option<Uuid>,
) -> Element {
    let nav = use_navigator();
    let mut mapping_error = use_signal(|| None::<String>);
    let mut saving = use_signal(|| false);

    let mut selections: Signal<Vec<MappingRow>> = use_signal(|| {
        provider_accounts
            .iter()
            .map(|a| MappingRow {
                uid: a.uid.clone(),
                name: a.name.clone(),
                iban: a.iban.clone(),
                currency: a.currency.clone(),
                ledger_id: String::new(),
                internal_account_id: String::new(),
                already_linked: a.already_linked,
            })
            .collect()
    });
    let mut selected_uid: Signal<Option<String>> = use_signal(|| {
        if source_bank_account_id.is_some() {
            provider_accounts
                .iter()
                .find(|a| !a.already_linked)
                .map(|a| a.uid.clone())
        } else {
            None
        }
    });

    let has_linked = if source_bank_account_id.is_some() {
        false
    } else {
        provider_accounts.iter().any(|a| a.already_linked)
    };

    let handle_save = move |_| async move {
        if saving() {
            return;
        }
        saving.set(true);
        mapping_error.set(None);
        let sels = selections();

        if let Some(source_bank_account_id) = source_bank_account_id {
            let uid = match selected_uid() {
                Some(uid) => uid,
                None => {
                    mapping_error.set(Some("Please select a bank account to link.".to_string()));
                    saving.set(false);
                    return;
                }
            };

            let Some(row) = sels.into_iter().find(|s| s.uid == uid) else {
                mapping_error.set(Some("Selected bank account not found.".to_string()));
                saving.set(false);
                return;
            };

            match link_existing_bank_account(connection_id, source_bank_account_id, row.uid).await {
                Ok(_) => {
                    let _ = nav.push(crate::Route::BankAccounts {});
                }
                Err(e) => {
                    mapping_error.set(Some(e.to_string()));
                    saving.set(false);
                }
            }
            return;
        }

        let mut parsed = Vec::new();
        for row in &sels {
            if row.already_linked {
                continue;
            }
            match super::parse_assignment_selection(&row.ledger_id, &row.internal_account_id) {
                Ok(assignment) => parsed.push((row, assignment)),
                Err(err) => {
                    let label = row
                        .name
                        .as_deref()
                        .or(row.iban.as_deref())
                        .unwrap_or(&row.uid);
                    mapping_error.set(Some(format!("{label}: {err}")));
                    saving.set(false);
                    return;
                }
            }
        }

        for (row, assignment) in parsed {
            match map_bank_account(connection_id, row.uid.clone(), assignment).await {
                Ok(_) => {}
                Err(e) => {
                    mapping_error.set(Some(e.to_string()));
                    saving.set(false);
                    return;
                }
            }
        }

        let _ = nav.push(crate::Route::BankAccounts {});
    };

    rsx! {
        Page {
            PageHeader {
                title: "Map bank accounts",
                subtitle: if source_bank_account_id.is_some() {
                    "Choose which provider account should be linked to your manual bank account."
                } else {
                    "Optionally assign each bank account to a matching ledger and account."
                },
            }

            if let Some(err) = mapping_error() {
                Notice { tone: Tone::Error, "{err}" }
            }

            if has_linked {
                Notice { tone: Tone::Warning,
                    "Some bank accounts are already linked to another account and will be skipped when saving."
                }
            }

            if provider_accounts.is_empty() {
                Notice { "No accounts were returned by the bank. Please try reconnecting." }
            } else {
                Card {
                    div { class: "divide-y divide-line",
                        for (i , account) in provider_accounts.iter().enumerate() {
                            div {
                                class: "grid items-center gap-4 py-4 first:pt-0",
                                class: if source_bank_account_id.is_none() && !account.already_linked {
                                    "tablet:grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)]"
                                },
                                label {
                                    class: "flex min-w-0 items-start gap-3",
                                    class: if source_bank_account_id.is_some() { "cursor-pointer" },
                                    if source_bank_account_id.is_some() {
                                        input {
                                            class: "mt-0.5 size-5 shrink-0",
                                            r#type: "radio",
                                            name: "provider-account",
                                            value: "{account.uid}",
                                            disabled: account.already_linked,
                                            checked: selected_uid() == Some(account.uid.clone()),
                                            oninput: move |event| selected_uid.set(Some(event.value())),
                                        }
                                    }
                                    div { class: "min-w-0",
                                        div { class: "flex flex-wrap items-center gap-2",
                                            span { class: "font-medium wrap-anywhere",
                                                {account.name.as_deref().unwrap_or("Unnamed")}
                                            }
                                            if account.already_linked {
                                                Chip { tone: Tone::Warning, "Already linked" }
                                            }
                                        }
                                        div { class: "mt-1 flex flex-wrap gap-x-3 font-figures text-sm font-medium tabular-nums text-t3",
                                            if let Some(iban) = account.iban.as_deref() {
                                                span { class: "wrap-anywhere", "{iban}" }
                                            }
                                            span { "{account.currency}" }
                                        }
                                    }
                                }
                                if source_bank_account_id.is_none() && !account.already_linked {
                                    div { class: "grid gap-4 tablet:grid-cols-2",
                                        super::AssignmentFields {
                                            id_prefix: format!("map-account-{i}"),
                                            currency: account.currency.clone(),
                                            ledger_id: selections()[i].ledger_id.clone(),
                                            internal_account_id: selections()[i].internal_account_id.clone(),
                                            on_ledger_change: move |value| {
                                                let mut rows = selections.write();
                                                rows[i].ledger_id = value;
                                                rows[i].internal_account_id.clear();
                                            },
                                            on_account_change: move |value| {
                                                selections.write()[i].internal_account_id = value;
                                            },
                                        }
                                    }
                                }
                            }
                        }
                    }

                    div { class: "flex flex-wrap items-center justify-end gap-3",
                        ButtonLink {
                            kind: button::Kind::Neutral,
                            to: crate::Route::BankAccounts {},
                            "Cancel"
                        }
                        Button { disabled: saving(), onclick: handle_save,
                            if source_bank_account_id.is_some() {
                                "Link account"
                            } else {
                                "Save mapping"
                            }
                        }
                    }
                }
            }
        }
    }
}
