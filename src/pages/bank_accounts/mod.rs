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
pub mod list;
pub mod map;
pub mod new;

pub(super) fn parse_assignment_selection(
    ledger_id: &str,
    internal_account_id: &str,
) -> Result<(Option<Uuid>, Option<Uuid>), String> {
    let ledger = ledger_id.trim();
    let account = internal_account_id.trim();

    if ledger.is_empty() && account.is_empty() {
        return Ok((None, None));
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

    Ok((Some(ledger_uuid), Some(account_uuid)))
}

#[cfg(feature = "server")]
pub(super) async fn resolve_assignment_target(
    ledger_id: Option<Uuid>,
    internal_account_id: Option<Uuid>,
    existing: Option<&BankAccountAssignment>,
) -> Result<
    (
        crate::storage::Storage,
        Uuid,
        Option<crate::storage::bank_accounts::BankAccountAssignmentTarget>,
    ),
    ServerFnError,
> {
    use crate::{
        models::ledger::LedgerRole,
        server::auth::{auth_context, require_writable_ledger},
        storage::bank_accounts::BankAccountAssignmentTarget,
    };

    match (ledger_id, internal_account_id) {
        (Some(ledger_id), Some(internal_account_id)) => {
            let unchanged = existing.is_some_and(|a| {
                a.ledger_id == ledger_id && a.internal_account_id == internal_account_id
            });
            if unchanged {
                let (storage, user_id) = auth_context().await?;
                Ok((
                    storage,
                    user_id,
                    Some(BankAccountAssignmentTarget {
                        ledger_id,
                        internal_account_id,
                    }),
                ))
            } else {
                let (storage, access) =
                    require_writable_ledger(ledger_id, LedgerRole::Editor).await?;
                Ok((
                    storage,
                    access.user_id(),
                    Some(BankAccountAssignmentTarget {
                        ledger_id: access.ledger_id(),
                        internal_account_id,
                    }),
                ))
            }
        }
        (None, None) => {
            let (storage, user_id) = auth_context().await?;
            Ok((storage, user_id, None))
        }
        _ => Err(ServerFnError::new(
            "Both ledger and ledger account are required to assign a bank account",
        )),
    }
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
        .filter(|l| {
            !l.archived
                && l.role.can_edit()
                && !normalized_currency.is_empty()
                && l.base_currency.eq_ignore_ascii_case(&normalized_currency)
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_assignment_selection_requires_both_or_neither() {
        assert_eq!(parse_assignment_selection("", ""), Ok((None, None)));

        let ledger = Uuid::new_v4();
        let account = Uuid::new_v4();
        assert_eq!(
            parse_assignment_selection(&ledger.to_string(), &account.to_string()),
            Ok((Some(ledger), Some(account)))
        );

        assert!(parse_assignment_selection(&ledger.to_string(), "").is_err());
        assert!(parse_assignment_selection("", &account.to_string()).is_err());
        assert!(parse_assignment_selection("not-a-uuid", &account.to_string()).is_err());
    }
}
