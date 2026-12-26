use crate::components::ui::{
    button, Button, ButtonLink, Card, Chip, Field, Notice, Page, PageHeader, Select, Tone,
};
use crate::models::bank_sync::ProviderBankAccountInfo;
use dioxus::prelude::*;
use uuid::Uuid;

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

#[post("/api/bank-sync/connection/:connection_id/map")]
pub async fn map_bank_account(
    connection_id: Uuid,
    provider_account_uid: String,
    provider_account_name: Option<String>,
    provider_account_iban: Option<String>,
    provider_account_currency: String,
    ledger_id: Option<Uuid>,
    internal_account_id: Option<Uuid>,
) -> Result<Uuid, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{
            models::ledger::LedgerRole,
            server::auth::{auth_context, require_writable_ledger},
            storage::bank_accounts::{BankAccountAssignmentTarget, ProviderAccount},
        };

        let (storage, user_id, assignment) = match (ledger_id, internal_account_id) {
            (Some(ledger_id), Some(internal_account_id)) => {
                let (storage, access) =
                    require_writable_ledger(ledger_id, LedgerRole::Editor).await?;
                (
                    storage,
                    access.user_id(),
                    Some(BankAccountAssignmentTarget {
                        ledger_id: access.ledger_id(),
                        internal_account_id,
                    }),
                )
            }
            (None, None) => {
                let (storage, user_id) = auth_context().await?;
                (storage, user_id, None)
            }
            _ => {
                return Err(ServerFnError::new(
                    "Both ledger and ledger account are required to assign a bank account",
                ));
            }
        };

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
                assignment,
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
            server::auth::auth_context,
            storage::bank_accounts::ProviderAccount,
        };

        let (storage, user_id) = auth_context().await?;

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
    let nav = use_navigator();
    let ledger_id = crate::layouts::signed_in::use_active_ledger().active_id();
    let internal_accounts_resource = use_loader(use_reactive!(|ledger_id| {
        crate::pages::transactions::list_accounts_for_txn(ledger_id)
    }))?;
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
                Page {
                    Notice { tone: Tone::Error, "Failed to load provider accounts: {err}" }
                }
            };
        }
        None => vec![],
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
                internal_id.map(|_| ledger_id),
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
        Page {
            PageHeader {
                title: "Map bank accounts",
                subtitle: if source_bank_account_id.is_some() {
                    "Choose which provider account should be linked to your manual bank account."
                } else {
                    "Assign each bank account to a ledger account."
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
                Notice {
                    "No accounts were returned by the bank. Please try reconnecting."
                }
            } else {
                Card {
                    for (i , account) in provider_accounts.iter().enumerate() {
                        div { class: "min-w-0 rounded-card bg-s1",
                            div {
                                class: "grid gap-4 p-4",
                                class: if source_bank_account_id.is_none() { "tablet:grid-cols-2" },
                                div { class: "min-w-0",
                                    div { class: "flex items-center gap-2",
                                        div { class: "flex flex-col gap-2",
                                            span { class: "font-medium text-t1 wrap-anywhere",
                                                if source_bank_account_id.is_some() {
                                                    input {
                                                        r#type: "radio",
                                                        name: "provider-account",
                                                        value: "{account.uid}",
                                                        checked: selected_uid() == Some(account.uid.clone()),
                                                        oninput: move |event| selected_uid.set(Some(event.value())),
                                                    }
                                                }
                                                {account.name.as_deref().unwrap_or("Unnamed")}
                                                if account.already_linked {
                                                    Chip { tone: Tone::Warning,
                                                        "Already linked"
                                                    }
                                                }
                                            }
                                            if let Some(iban) = account.iban.as_deref() {
                                                span { class: "text-sm text-t3 font-figures font-semibold tabular-nums wrap-anywhere",
                                                    "{iban}"
                                                }
                                            }
                                            span { class: "text-sm text-t3",
                                                "{account.currency}"
                                            }
                                        }
                                    }
                                }
                                if source_bank_account_id.is_none() {
                                    Field { label: "Ledger account", r#for: "ledger-account-{i}",
                                        Select {
                                            id: "ledger-account-{i}",
                                            onchange: move |value| {
                                                selections.write()[i].4 = value;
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

                    div { class: "flex flex-wrap items-center justify-end gap-3",
                        ButtonLink {
                            kind: button::Kind::Secondary,
                            to: crate::Route::BankAccounts {},
                            "Cancel"
                        }
                        Button {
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
