use crate::{
    components::ui::{Field, Select},
    layouts::signed_in::use_active_ledger,
    models::bank_sync::BankAccountAssignment,
    pages::transactions::list_accounts_for_txn,
};
use dioxus::prelude::*;
use uuid::Uuid;

pub mod connect;
pub mod detail;
pub mod edit;
pub mod layout;
pub mod list;
pub mod map;
pub mod new;

pub(super) fn parse_assignment_selection(
    ledger_id: &str,
    internal_account_id: &str,
) -> Result<Option<crate::models::bank_sync::BankAccountAssignmentTarget>, String> {
    let ledger = ledger_id.trim();
    let account = internal_account_id.trim();

    if ledger.is_empty() && account.is_empty() {
        return Ok(None);
    }
    if ledger.is_empty() {
        return Err("Select a ledger for the chosen ledger account.".to_string());
    }
    if account.is_empty() {
        return Err(
            "Select a ledger account for the chosen ledger, or set Ledger to Unassigned."
                .to_string(),
        );
    }

    let ledger_uuid =
        Uuid::parse_str(ledger).map_err(|_| "Invalid ledger selection.".to_string())?;
    let account_uuid =
        Uuid::parse_str(account).map_err(|_| "Invalid ledger account selection.".to_string())?;

    Ok(Some(
        crate::models::bank_sync::BankAccountAssignmentTarget {
            ledger_id: ledger_uuid,
            internal_account_id: account_uuid,
        },
    ))
}

#[cfg(feature = "server")]
pub(super) async fn resolve_assignment_target(
    storage: &crate::storage::Storage,
    user_id: Uuid,
    target: Option<crate::models::bank_sync::BankAccountAssignmentTarget>,
    existing: Option<&BankAccountAssignment>,
) -> Result<Option<crate::models::bank_sync::BankAccountAssignmentTarget>, ServerFnError> {
    use crate::models::ledger::LedgerRole;

    if let Some(target) = target {
        let unchanged = existing.is_some_and(|a| {
            a.ledger_id == target.ledger_id && a.internal_account_id == target.internal_account_id
        });
        if !unchanged {
            crate::server::auth::require_writable_ledger_for(
                storage,
                user_id,
                target.ledger_id,
                LedgerRole::Editor,
            )
            .await?;
        }
    }
    Ok(target)
}

#[cfg(feature = "server")]
pub(super) async fn cleanup_unused_connection(
    storage: &crate::storage::Storage,
    user_id: Uuid,
    connection_id: Uuid,
) -> Option<String> {
    let deleted_session = match storage
        .bank_accounts
        .delete_unused_connection(user_id, connection_id)
        .await
    {
        Ok(session) => session,
        Err(err) => {
            eprintln!("[bank-sync] Failed to clean up unused connection {connection_id}: {err}");
            crate::server::bank_sync_cache::queue_connection_cleanup(user_id, connection_id);
            return Some(
                "Account updated, but removing the old unused bank connection failed and will be retried."
                    .to_string(),
            );
        }
    };

    if let Some(session) = deleted_session {
        if let Ok(provider) = crate::bank_sync::get_provider(&session.provider_id).await {
            let _ = provider.revoke_session(&session.provider_session_id).await;
        }
    }

    None
}

#[component]
pub(super) fn AssignmentFields(
    id_prefix: String,
    currency: String,
    ledger_id: String,
    internal_account_id: String,
    on_ledger_change: EventHandler<String>,
    on_account_change: EventHandler<String>,
    #[props(default)] current_assignment: Option<BankAccountAssignment>,
    #[props(default)] disabled: bool,
) -> Element {
    let active_ledger = use_active_ledger();
    let normalized_currency = currency.trim().to_ascii_uppercase();
    let eligible_ledgers: Vec<_> = active_ledger
        .ledgers()
        .into_iter()
        .filter(|l| l.can_assign_currency(&normalized_currency))
        .collect();

    let preserved_assignment = current_assignment
        .as_ref()
        .filter(|a| !eligible_ledgers.iter().any(|l| l.id == a.ledger_id))
        .cloned();
    let keeping_preserved = preserved_assignment
        .as_ref()
        .is_some_and(|a| a.ledger_id.to_string() == ledger_id);

    let selected_ledger_uuid = Uuid::parse_str(ledger_id.trim()).ok();
    let accounts_resource = use_resource(use_reactive!(|selected_ledger_uuid| async move {
        match selected_ledger_uuid {
            Some(id) => list_accounts_for_txn(id).await,
            None => Ok(vec![]),
        }
    }));

    let accounts = accounts_resource()
        .and_then(Result::ok)
        .unwrap_or_default();
    let loading_accounts = selected_ledger_uuid.is_some() && accounts_resource().is_none();

    rsx! {
        Field { label: "Ledger (optional)", r#for: "{id_prefix}-ledger",
            Select {
                id: "{id_prefix}-ledger",
                value: "{ledger_id}",
                disabled: disabled || (eligible_ledgers.is_empty() && preserved_assignment.is_none()),
                onchange: move |value| on_ledger_change.call(value),
                option {
                    value: "",
                    selected: ledger_id.is_empty(),
                    "Unassigned"
                }
                if let Some(ref current) = preserved_assignment {
                    option {
                        value: "{current.ledger_id}",
                        selected: ledger_id == current.ledger_id.to_string(),
                        "{current.ledger_name} (read-only)"
                    }
                }
                for ledger in &eligible_ledgers {
                    option {
                        key: "{ledger.id}",
                        value: "{ledger.id}",
                        selected: ledger_id == ledger.id.to_string(),
                        "{ledger.name} ({ledger.base_currency})"
                    }
                }
            }
            if eligible_ledgers.is_empty() && !normalized_currency.is_empty() {
                span { class: "text-sm text-t3",
                    "No writable {normalized_currency} ledgers available. You can leave this unassigned."
                }
            }
        }

        Field { label: "Ledger account", r#for: "{id_prefix}-account",
            Select {
                id: "{id_prefix}-account",
                value: "{internal_account_id}",
                disabled: disabled || selected_ledger_uuid.is_none() || loading_accounts || keeping_preserved,
                onchange: move |value| on_account_change.call(value),
                if selected_ledger_uuid.is_none() {
                    option { value: "", selected: true, "Select a ledger first" }
                } else if keeping_preserved {
                    if let Some(ref current) = preserved_assignment {
                        option {
                            value: "{current.internal_account_id}",
                            selected: true,
                            "{current.internal_account_name}"
                        }
                    }
                } else if loading_accounts {
                    option { value: "", selected: true, "Loading accounts..." }
                } else {
                    option {
                        value: "",
                        selected: internal_account_id.is_empty(),
                        if accounts.is_empty() {
                            "No active accounts in this ledger"
                        } else {
                            "Select an account"
                        }
                    }
                    for acc in &accounts {
                        option {
                            key: "{acc.id}",
                            value: "{acc.id}",
                            selected: internal_account_id == acc.id.to_string(),
                            "{acc.label()}"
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

    #[test]
    fn parse_assignment_selection_requires_both_or_neither() {
        assert_eq!(parse_assignment_selection("", ""), Ok(None));

        let ledger = Uuid::new_v4();
        let account = Uuid::new_v4();
        assert_eq!(
            parse_assignment_selection(&ledger.to_string(), &account.to_string()),
            Ok(Some(
                crate::models::bank_sync::BankAccountAssignmentTarget {
                    ledger_id: ledger,
                    internal_account_id: account,
                }
            ))
        );

        assert!(parse_assignment_selection(&ledger.to_string(), "").is_err());
        assert!(parse_assignment_selection("", &account.to_string()).is_err());
        assert!(parse_assignment_selection("not-a-uuid", &account.to_string()).is_err());
    }
}
