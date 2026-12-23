use crate::models::bank_sync::ProviderBankAccountInfo;
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/bank-sync/connection/:connection_id/source-account")]
async fn get_connection_source_bank_account_id(
    connection_id: Uuid,
) -> Result<Option<Uuid>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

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
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        return Ok(storage
            .bank_accounts
            .list_for_connection(user_id, connection_id)
            .await?);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[post("/api/bank-sync/connection/:connection_id/map")]
pub async fn map_bank_account(
    connection_id: Uuid,
    provider_account_uid: String,
    provider_account_name: Option<String>,
    provider_account_iban: Option<String>,
    provider_account_currency: String,
    internal_account_id: Option<Uuid>,
) -> Result<Uuid, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{
            server::auth::{extract_context, require_auth},
            storage::bank_accounts::ProviderAccount,
        };

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        storage
            .bank_accounts
            .find_connection(user_id, connection_id)
            .await?
            .ok_or_else(|| ServerFnError::new("Connection not found"))?;

        return Ok(storage
            .bank_accounts
            .map_provider_account(
                user_id,
                connection_id,
                ProviderAccount {
                    uid: provider_account_uid,
                    name: provider_account_name,
                    iban: provider_account_iban,
                    currency: provider_account_currency,
                },
                internal_account_id,
            )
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
    provider_account_name: Option<String>,
    provider_account_iban: Option<String>,
    provider_account_currency: String,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{
            server::auth::{extract_context, require_auth},
            storage::bank_accounts::ProviderAccount,
        };

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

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

        let source_bank_account_id = storage
            .bank_accounts
            .find_connection(user_id, connection_id)
            .await?
            .and_then(|connection| connection.source_bank_account_id);

        if source_bank_account_id != Some(bank_account_id) {
            return Err(ServerFnError::new(
                "This connection was not started for that bank account",
            ));
        }

        storage
            .bank_accounts
            .connect_to_provider(
                user_id,
                bank_account_id,
                connection_id,
                ProviderAccount {
                    uid: provider_account_uid,
                    name: provider_account_name,
                    iban: provider_account_iban,
                    currency: provider_account_currency,
                },
            )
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
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        let accounts = storage
            .bank_accounts
            .find_connection(user_id, connection_id)
            .await?
            .ok_or_else(|| ServerFnError::new("Connection not found"))?
            .provider_accounts;

        // Determine which provider UIDs are already linked on other connections.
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
    let nav = use_navigator();
    let internal_accounts_resource = use_loader(crate::pages::transactions::list_accounts_for_txn)?;
    let provider_accounts_resource =
        use_server_future(move || get_provider_accounts_for_connection(connection_id))?;
    let source_account_resource =
        use_server_future(move || get_connection_source_bank_account_id(connection_id))?;
    let mut mapping_error = use_signal(|| None::<String>);
    let mut mapping_done = use_signal(|| false);

    let provider_accounts = match provider_accounts_resource() {
        Some(Ok(list)) => list,
        Some(Err(err)) => {
            return rsx! {
                div { class: "app-container",
                    div { class: "message message-error", "Failed to load provider accounts: {err}" }
                }
            };
        }
        None => vec![],
    };

    let source_bank_account_id = match source_account_resource() {
        Some(Ok(value)) => value,
        Some(Err(err)) => {
            return rsx! {
                div { class: "app-container",
                    div { class: "message message-error", "Failed to load connection context: {err}" }
                }
            };
        }
        None => None,
    };

    let internal_accounts = internal_accounts_resource.read().clone();
    let mut selections: Signal<
        Vec<(String, Option<String>, Option<String>, String, String, bool)>,
    > = use_signal(|| {
        provider_accounts
            .iter()
            .map(|a| {
                (
                    a.uid.clone(),
                    a.name.clone(),
                    a.iban.clone(),
                    a.currency.clone(),
                    String::new(),
                    a.already_linked,
                )
            })
            .collect()
    });
    let mut selected_uid: Signal<Option<String>> = use_signal(|| {
        if source_bank_account_id.is_some() {
            provider_accounts.first().map(|a| a.uid.clone())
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
        mapping_error.set(None);
        let sels = selections();

        if let Some(source_bank_account_id) = source_bank_account_id {
            let uid = match selected_uid() {
                Some(uid) => uid,
                None => {
                    mapping_error.set(Some("Please select a bank account to link.".to_string()));
                    return;
                }
            };

            let entry = sels.into_iter().find(|s| s.0 == uid);
            let (_, name, iban, currency, _, _) = match entry {
                Some(e) => e,
                None => {
                    mapping_error.set(Some("Selected bank account not found.".to_string()));
                    return;
                }
            };

            match link_existing_bank_account(
                connection_id,
                source_bank_account_id,
                uid,
                name,
                iban,
                currency,
            )
            .await
            {
                Ok(_) => {
                    mapping_done.set(true);
                    let _ = nav.push(crate::Route::BankAccounts {});
                }
                Err(e) => mapping_error.set(Some(e.to_string())),
            }
            return;
        }

        for (uid, name, iban, currency, internal_id_str, already_linked) in &sels {
            if *already_linked {
                continue;
            }

            let internal_id = if internal_id_str.is_empty() {
                None
            } else {
                match Uuid::parse_str(internal_id_str) {
                    Ok(id) => Some(id),
                    Err(_) => {
                        mapping_error.set(Some(format!(
                            "Invalid ledger account for: {}",
                            name.as_deref().or(iban.as_deref()).unwrap_or(uid)
                        )));
                        return;
                    }
                }
            };

            match map_bank_account(
                connection_id,
                uid.clone(),
                name.clone(),
                iban.clone(),
                currency.clone(),
                internal_id,
            )
            .await
            {
                Ok(_) => {}
                Err(e) => {
                    mapping_error.set(Some(e.to_string()));
                    return;
                }
            }
        }

        mapping_done.set(true);
        let _ = nav.push(crate::Route::BankAccounts {});
    };

    rsx! {
        div { class: "app-container",
            div { class: "page-stack",
                div { class: "section-header",
                    div {
                        h1 { class: "section-title", "Map bank accounts" }
                        p { class: "section-subtitle",
                            if source_bank_account_id.is_some() {
                                "Choose which provider account should be linked to your manual bank account."
                            } else {
                                "Assign each bank account to a ledger account."
                            }
                        }
                    }
                }

                if let Some(err) = mapping_error() {
                    div { class: "message message-error", "{err}" }
                }

                if has_linked {
                    div { class: "message message-warning",
                        "Some bank accounts are already linked to another account and will be skipped when saving."
                    }
                }

                if provider_accounts.is_empty() {
                    div { class: "message message-info",
                        "No accounts were returned by the bank. Please try reconnecting."
                    }
                } else {
                    section { class: "editor-shell",
                        div { class: "stack-lg",
                            for (i , account) in provider_accounts.iter().enumerate() {
                                div { class: "glass-card",
                                    div {
                                        class: if source_bank_account_id.is_some() { "form-grid" } else { "form-grid two-up" },
                                        style: "padding: 1rem",
                                        div { class: "field-block",
                                            div { class: "flex-row gap-sm align-center",
                                                div { class: "stack-sm",
                                                    span { class: "label-strong",
                                                        if source_bank_account_id.is_some() {
                                                            input {
                                                                r#type: "radio",
                                                                name: "provider-account",
                                                                value: "{account.uid}",
                                                                checked: selected_uid() == Some(account.uid.clone()),
                                                                oninput: move |e| selected_uid.set(Some(e.value())),
                                                            }
                                                        }
                                                        {account.name.as_deref().unwrap_or("Unnamed")}
                                                        if account.already_linked {
                                                            span { class: "chip chip-warning",
                                                                "Already linked"
                                                            }
                                                        }
                                                    }
                                                    if let Some(iban) = account.iban.as_deref() {
                                                        span { class: "tiny-text mono muted",
                                                            "{iban}"
                                                        }
                                                    }
                                                    span { class: "tiny-text muted",
                                                        "{account.currency}"
                                                    }
                                                }
                                            }
                                        }
                                        if source_bank_account_id.is_none() {
                                            div { class: "field-block",
                                                label { class: "field-label", "Ledger account" }
                                                select {
                                                    class: "select",
                                                    onchange: move |e| {
                                                        selections.write()[i].4 = e.value();
                                                    },
                                                    option {
                                                        value: "",
                                                        disabled: true,
                                                        selected: selections()[i].4.is_empty(),
                                                        "Select a ledger account"
                                                    }
                                                    for acc in internal_accounts.iter() {
                                                        option {
                                                            value: "{acc.id}",
                                                            selected: selections()[i].4 == acc.id.to_string(),
                                                            {
                                                                match acc.code.as_deref() {
                                                                    Some(code) => format!("{} - {}", code, acc.name),
                                                                    None => acc.name.clone(),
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

                            div { class: "actions-row justify-end",
                                Link {
                                    class: "btn btn-secondary",
                                    to: crate::Route::BankAccounts {},
                                    "Cancel"
                                }
                                button {
                                    class: "btn btn-primary",
                                    r#type: "button",
                                    disabled: mapping_done(),
                                    onclick: handle_save,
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
    }
}
