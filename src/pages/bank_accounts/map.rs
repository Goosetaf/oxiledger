use std::collections::HashSet;

use crate::components::ui::{
    button, Button, ButtonLink, Card, Chip, Field, Notice, Page, PageHeader, Select, Tone,
};
use crate::models::bank_sync::{
    BankAccountSummary, ConnectionMappingData, LinkExistingResult, ProviderBankAccountInfo,
};
use dioxus::prelude::*;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
enum RowAction {
    Create {
        ledger_id: String,
        internal_account_id: String,
    },
    LinkExisting(Uuid),
    Skip,
}

impl RowAction {
    fn to_select_value(&self) -> String {
        match self {
            Self::Create { .. } => "create".to_string(),
            Self::LinkExisting(id) => format!("link:{id}"),
            Self::Skip => "skip".to_string(),
        }
    }

    fn from_select_value(value: &str) -> Self {
        if value == "create" {
            Self::Create {
                ledger_id: String::new(),
                internal_account_id: String::new(),
            }
        } else if let Some(id_str) = value.strip_prefix("link:") {
            Uuid::parse_str(id_str)
                .map(Self::LinkExisting)
                .unwrap_or(Self::Skip)
        } else {
            Self::Skip
        }
    }

    fn linked_id(&self) -> Option<Uuid> {
        match self {
            Self::LinkExisting(id) => Some(*id),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowMatch {
    None,
    Existing(Uuid),
    AlreadyOnConnection(Uuid),
}

impl RowMatch {
    fn existing_id(self) -> Option<Uuid> {
        match self {
            Self::None => None,
            Self::Existing(id) | Self::AlreadyOnConnection(id) => Some(id),
        }
    }
}

#[derive(Clone, PartialEq)]
struct RowPlan {
    action: RowAction,
    matched: RowMatch,
}

fn normalize_iban(iban: &str) -> Option<String> {
    let normalized: String = iban
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect();
    (!normalized.is_empty()).then_some(normalized)
}

fn unique_best_candidate(
    candidates: Vec<(&BankAccountSummary, u8)>,
) -> Option<Uuid> {
    let best_tier = candidates.iter().map(|(_, tier)| *tier).min()?;
    let mut best = candidates
        .into_iter()
        .filter(|(_, tier)| *tier == best_tier)
        .map(|(account, _)| account.id);
    let first = best.next()?;
    best.next().is_none().then_some(first)
}

fn default_row_plans(
    connection_id: Uuid,
    provider_accounts: &[ProviderBankAccountInfo],
    existing_accounts: &[BankAccountSummary],
    source_bank_account_id: Option<Uuid>,
) -> Vec<RowPlan> {
    let source_connection_id = source_bank_account_id
        .and_then(|source_id| existing_accounts.iter().find(|a| a.id == source_id))
        .and_then(|account| account.bank_connection_id);

    let priority = |account: &BankAccountSummary| {
        if Some(account.id) == source_bank_account_id {
            0
        } else if source_connection_id.is_some()
            && account.bank_connection_id == source_connection_id
        {
            1
        } else if account.is_expired() {
            2
        } else if account.is_manual {
            3
        } else {
            4
        }
    };

    let mut matched: Vec<RowMatch> = vec![RowMatch::None; provider_accounts.len()];
    let mut claimed = HashSet::new();

    for (i, pa) in provider_accounts.iter().enumerate() {
        if let Some(existing) = existing_accounts.iter().find(|a| {
            a.bank_connection_id == Some(connection_id)
                && a.provider_account_uid.as_deref() == Some(pa.uid.as_str())
        }) {
            matched[i] = RowMatch::AlreadyOnConnection(existing.id);
            claimed.insert(existing.id);
        }
    }

    for (i, pa) in provider_accounts.iter().enumerate() {
        if matched[i] != RowMatch::None {
            continue;
        }
        let candidates: Vec<_> = existing_accounts
            .iter()
            .filter(|a| !claimed.contains(&a.id))
            .filter(|a| a.bank_connection_id != Some(connection_id))
            .filter(|a| a.provider_account_uid.as_deref() == Some(pa.uid.as_str()))
            .map(|a| (a, priority(a)))
            .collect();
        if let Some(id) = unique_best_candidate(candidates) {
            matched[i] = RowMatch::Existing(id);
            claimed.insert(id);
        }
    }

    for (i, pa) in provider_accounts.iter().enumerate() {
        if matched[i] != RowMatch::None {
            continue;
        }
        let Some(target_iban) = pa.iban.as_deref().and_then(normalize_iban) else {
            continue;
        };
        let candidates: Vec<_> = existing_accounts
            .iter()
            .filter(|a| !claimed.contains(&a.id))
            .filter(|a| a.bank_connection_id != Some(connection_id))
            .filter(|a| a.currency.eq_ignore_ascii_case(&pa.currency))
            .filter(|a| {
                a.iban.as_deref().and_then(normalize_iban).as_deref()
                    == Some(target_iban.as_str())
            })
            .map(|a| (a, priority(a)))
            .collect();
        if let Some(id) = unique_best_candidate(candidates) {
            matched[i] = RowMatch::Existing(id);
            claimed.insert(id);
        }
    }

    if let Some(source_id) = source_bank_account_id {
        if provider_accounts.len() == 1
            && matched[0] == RowMatch::None
            && !claimed.contains(&source_id)
        {
            if let Some(source) = existing_accounts.iter().find(|a| a.id == source_id) {
                let source_iban = source.iban.as_deref().and_then(normalize_iban);
                let provider_iban = provider_accounts[0].iban.as_deref().and_then(normalize_iban);
                let conflicting_iban = matches!(
                    (source_iban.as_deref(), provider_iban.as_deref()),
                    (Some(a), Some(b)) if a != b
                );
                let compatible_currency = source.is_manual
                    || source
                        .currency
                        .eq_ignore_ascii_case(&provider_accounts[0].currency);
                if !conflicting_iban && compatible_currency {
                    matched[0] = RowMatch::Existing(source_id);
                }
            }
        }
    }

    matched
        .into_iter()
        .map(|row_match| {
            let action = match row_match {
                RowMatch::AlreadyOnConnection(_) => RowAction::Skip,
                RowMatch::Existing(existing_id) => {
                    let existing = existing_accounts.iter().find(|a| a.id == existing_id);
                    let should_link = source_bank_account_id.is_some()
                        || existing.is_some_and(|a| a.is_expired() || a.is_manual);
                    if should_link {
                        RowAction::LinkExisting(existing_id)
                    } else {
                        RowAction::Skip
                    }
                }
                RowMatch::None => {
                    if source_bank_account_id.is_some() {
                        RowAction::Skip
                    } else {
                        RowAction::Create {
                            ledger_id: String::new(),
                            internal_account_id: String::new(),
                        }
                    }
                }
            };
            RowPlan {
                action,
                matched: row_match,
            }
        })
        .collect()
}

fn existing_option_label(account: &BankAccountSummary) -> String {
    let mut meta = vec![account.currency.clone(), account.status().to_string()];
    if let Some(bank) = account.aspsp_name.as_deref() {
        meta.push(bank.to_string());
    }
    format!("Link to {} ({})", account.display_name(), meta.join(" · "))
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
) -> Result<crate::storage::bank_accounts::ProviderAccount, ServerFnError> {
    let connection = storage
        .bank_accounts
        .find_connection(user_id, connection_id)
        .await?
        .ok_or_else(|| ServerFnError::new("Connection not found"))?;
    connection
        .provider_accounts
        .into_iter()
        .find(|a| a.uid == provider_account_uid)
        .map(|a| crate::storage::bank_accounts::ProviderAccount {
            uid: a.uid,
            name: a.name,
            iban: a.iban,
            currency: a.currency,
        })
        .ok_or_else(|| ServerFnError::new("Provider account not found on this connection"))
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
        let account =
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
) -> Result<LinkExistingResult, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        let old_session = {
            let lock = crate::server::bank_sync_cache::account_sync_lock(bank_account_id);
            let _guard = lock.lock().await;

            let existing = storage
                .bank_accounts
                .find_syncable(bank_account_id, Some(user_id))
                .await?
                .ok_or_else(|| ServerFnError::new("Bank account not found"))?;

            let account =
                find_provider_account(&storage, user_id, connection_id, &provider_account_uid)
                    .await?;

            let updated = storage
                .bank_accounts
                .connect_to_provider(user_id, bank_account_id, connection_id, account)
                .await?;
            if !updated {
                return Err(ServerFnError::new("Bank account not found"));
            }

            crate::server::bank_sync_cache::clear_sync_attempt(bank_account_id);
            existing.session
        };

        let cleanup_warning = match old_session {
            Some(old_session) if old_session.connection_id != connection_id => {
                super::cleanup_unused_connection(&storage, user_id, old_session.connection_id)
                    .await
            }
            _ => None,
        };

        return Ok(LinkExistingResult { cleanup_warning });
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[get("/api/bank-sync/connection/:connection_id/mapping")]
async fn get_connection_mapping_data(
    connection_id: Uuid,
) -> Result<ConnectionMappingData, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;

        let connection = storage
            .bank_accounts
            .find_connection(user_id, connection_id)
            .await?
            .ok_or_else(|| ServerFnError::new("Connection not found"))?;

        let existing_accounts = storage.bank_accounts.list(user_id).await?;
        let uids: Vec<String> = connection
            .provider_accounts
            .iter()
            .map(|a| a.uid.clone())
            .collect();
        let linked_uids = if uids.is_empty() {
            Vec::new()
        } else {
            storage
                .bank_accounts
                .linked_provider_uids(user_id, uids, connection_id)
                .await?
        };

        let provider_accounts = connection
            .provider_accounts
            .into_iter()
            .map(|account| ProviderBankAccountInfo {
                already_linked: linked_uids.contains(&account.uid),
                uid: account.uid,
                name: account.name,
                iban: account.iban,
                currency: account.currency,
            })
            .collect();

        return Ok(ConnectionMappingData {
            connection_id,
            source_bank_account_id: connection.source_bank_account_id,
            provider_accounts,
            existing_accounts,
        });
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[component]
pub fn BankAccountMap(connection_id: Uuid) -> Element {
    let mapping_resource = use_server_future(move || get_connection_mapping_data(connection_id))?;

    let data = match mapping_resource() {
        Some(Ok(data)) => data,
        Some(Err(err)) => {
            return rsx! {
                Page {
                    Notice { tone: Tone::Error, "Failed to load connection mapping: {err}" }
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

    rsx! {
        BankAccountMapForm { key: "{connection_id}", data }
    }
}

#[component]
fn BankAccountMapForm(data: ConnectionMappingData) -> Element {
    let nav = use_navigator();
    let mut mapping_error = use_signal(|| None::<String>);
    let mut mapping_warning = use_signal(|| None::<String>);
    let mut saving = use_signal(|| false);

    let connection_id = data.connection_id;
    let source_bank_account_id = data.source_bank_account_id;
    let provider_accounts = data.provider_accounts;
    let existing_accounts = data.existing_accounts;

    let mut plans = use_signal(|| {
        default_row_plans(
            connection_id,
            &provider_accounts,
            &existing_accounts,
            source_bank_account_id,
        )
    });

    let source_account = source_bank_account_id
        .and_then(|source_id| existing_accounts.iter().find(|a| a.id == source_id));
    let is_reconnect = source_account.is_some_and(|a| !a.is_manual);

    let has_matches = plans()
        .iter()
        .any(|plan| matches!(plan.matched, RowMatch::Existing(_)));

    let handle_save = {
        let provider_accounts = provider_accounts.clone();
        move |_| {
            let provider_accounts = provider_accounts.clone();
            async move {
                if saving() {
                    return;
                }
                saving.set(true);
                mapping_error.set(None);
                mapping_warning.set(None);

                let current_plans = plans();
                let mut seen_links = HashSet::new();
                let mut link_ops = Vec::new();
                let mut create_ops = Vec::new();

                for (i, (account, plan)) in provider_accounts
                    .iter()
                    .zip(current_plans.iter())
                    .enumerate()
                {
                    let label = account
                        .name
                        .as_deref()
                        .or(account.iban.as_deref())
                        .unwrap_or(&account.uid);

                    match &plan.action {
                        RowAction::Skip => {}
                        RowAction::LinkExisting(bank_account_id) => {
                            if !seen_links.insert(*bank_account_id) {
                                mapping_error.set(Some(
                                    "Each existing bank account can only be linked to one provider account."
                                        .to_string(),
                                ));
                                saving.set(false);
                                return;
                            }
                            link_ops.push((i, account.uid.clone(), *bank_account_id));
                        }
                        RowAction::Create {
                            ledger_id,
                            internal_account_id,
                        } => match super::parse_assignment_selection(ledger_id, internal_account_id)
                        {
                            Ok(assignment) => create_ops.push((i, account.uid.clone(), assignment)),
                            Err(err) => {
                                mapping_error.set(Some(format!("{label}: {err}")));
                                saving.set(false);
                                return;
                            }
                        },
                    }
                }

                let mut cleanup_warnings = Vec::new();
                for (i, uid, bank_account_id) in link_ops {
                    match link_existing_bank_account(connection_id, bank_account_id, uid).await {
                        Ok(result) => {
                            plans.write()[i].action = RowAction::Skip;
                            if let Some(warning) = result.cleanup_warning {
                                cleanup_warnings.push(warning);
                            }
                        }
                        Err(e) => {
                            mapping_error.set(Some(e.to_string()));
                            saving.set(false);
                            return;
                        }
                    }
                }

                for (i, uid, assignment) in create_ops {
                    match map_bank_account(connection_id, uid, assignment).await {
                        Ok(_) => {
                            plans.write()[i].action = RowAction::Skip;
                        }
                        Err(e) => {
                            mapping_error.set(Some(e.to_string()));
                            saving.set(false);
                            return;
                        }
                    }
                }

                if let Some(first_warning) = cleanup_warnings.into_iter().next() {
                    mapping_warning.set(Some(first_warning));
                    saving.set(false);
                    return;
                }

                if let Some(target_id) = source_bank_account_id {
                    let _ = nav.push(crate::Route::BankAccountDetail { id: target_id });
                } else {
                    let _ = nav.push(crate::Route::BankAccounts {});
                }
            }
        }
    };

    let current_plans = plans();
    let any_active_action = current_plans
        .iter()
        .any(|plan| !matches!(plan.action, RowAction::Skip));
    let submit_label = if saving() {
        "Saving..."
    } else if is_reconnect {
        "Reconnect accounts"
    } else if source_bank_account_id.is_some() {
        "Link account"
    } else {
        "Save mapping"
    };

    let subtitle = if is_reconnect {
        "Confirm which provider accounts re-link to your existing bank accounts. Existing transactions and ledger assignments are kept."
    } else if source_bank_account_id.is_some() {
        "Choose which provider account to link to your existing bank account."
    } else {
        "Re-link matching bank accounts or create new ones, optionally assigning them to a ledger."
    };

    rsx! {
        Page {
            PageHeader {
                title: if is_reconnect { "Reconnect bank accounts" } else { "Map bank accounts" },
                subtitle,
            }

            if let Some(err) = mapping_error() {
                Notice { tone: Tone::Error, "{err}" }
            }

            if let Some(warning) = mapping_warning() {
                Notice { tone: Tone::Warning, "{warning}" }
            }

            if has_matches && !is_reconnect {
                Notice { tone: Tone::Warning,
                    "Some accounts match existing bank accounts. Choose to re-link them, skip them, or create new accounts."
                }
            }

            if provider_accounts.is_empty() {
                Notice { "No accounts were returned by the bank. Please try reconnecting." }
            } else {
                Card {
                    div { class: "divide-y divide-line",
                        for (i , account) in provider_accounts.iter().enumerate() {
                            {
                                let plan = current_plans[i].clone();
                                let matched_account = plan
                                    .matched
                                    .existing_id()
                                    .and_then(|id| existing_accounts.iter().find(|a| a.id == id));
                                let mapped_on_this_connection =
                                    matches!(plan.matched, RowMatch::AlreadyOnConnection(_));
                                let claimed_elsewhere: HashSet<Uuid> = current_plans
                                    .iter()
                                    .enumerate()
                                    .filter(|(idx, _)| *idx != i)
                                    .filter_map(|(_, other)| other.action.linked_id())
                                    .collect();

                                rsx! {
                                    div {
                                        key: "{account.uid}",
                                        class: "flex flex-col gap-4 py-4 first:pt-0",
                                        div { class: "grid items-start gap-4 tablet:grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)]",
                                            div { class: "min-w-0",
                                                div { class: "flex flex-wrap items-center gap-2",
                                                    span { class: "font-medium wrap-anywhere",
                                                        {account.name.as_deref().unwrap_or("Unnamed")}
                                                    }
                                                    if mapped_on_this_connection {
                                                        Chip { tone: Tone::Success, "Mapped" }
                                                    } else if let Some(existing) = matched_account {
                                                        if existing.is_expired() {
                                                            Chip { tone: Tone::Warning, "Expired match" }
                                                        } else if existing.is_manual {
                                                            Chip { "Manual match" }
                                                        } else {
                                                            Chip { tone: Tone::Warning, "Already linked" }
                                                        }
                                                    } else if account.already_linked {
                                                        Chip { tone: Tone::Warning, "Already linked" }
                                                    }
                                                }
                                                div { class: "mt-1 flex flex-wrap gap-x-3 font-figures text-sm font-medium tabular-nums text-t3",
                                                    if let Some(iban) = account.iban.as_deref() {
                                                        span { class: "wrap-anywhere", "{iban}" }
                                                    }
                                                    span { "{account.currency}" }
                                                }
                                                if let Some(existing) = matched_account {
                                                    p { class: "mt-1 text-sm text-t2",
                                                        if mapped_on_this_connection {
                                                            "Already linked to {existing.display_name()} on this connection"
                                                        } else {
                                                            "Matches {existing.display_name()} ({existing.status()})"
                                                        }
                                                    }
                                                }
                                            }

                                            Field { label: "Action", r#for: "map-action-{i}",
                                                Select {
                                                    id: "map-action-{i}",
                                                    value: plan.action.to_select_value(),
                                                    onchange: move |value: String| {
                                                        plans.write()[i].action = RowAction::from_select_value(&value);
                                                    },
                                                    option { value: "skip", "Skip" }
                                                    for existing in &existing_accounts {
                                                        option {
                                                            key: "{existing.id}",
                                                            value: "link:{existing.id}",
                                                            disabled: claimed_elsewhere.contains(&existing.id),
                                                            {existing_option_label(existing)}
                                                        }
                                                    }
                                                    option { value: "create", "Create new bank account" }
                                                }
                                            }
                                        }

                                        if let RowAction::Create { ledger_id, internal_account_id } = plan.action {
                                            div { class: "grid gap-4 tablet:grid-cols-2",
                                                super::AssignmentFields {
                                                    id_prefix: format!("map-account-{i}"),
                                                    currency: account.currency.clone(),
                                                    ledger_id,
                                                    internal_account_id,
                                                    on_ledger_change: move |value| {
                                                        if let RowAction::Create {
                                                            ledger_id,
                                                            internal_account_id,
                                                        } = &mut plans.write()[i].action
                                                        {
                                                            *ledger_id = value;
                                                            internal_account_id.clear();
                                                        }
                                                    },
                                                    on_account_change: move |value| {
                                                        if let RowAction::Create {
                                                            internal_account_id,
                                                            ..
                                                        } = &mut plans.write()[i].action
                                                        {
                                                            *internal_account_id = value;
                                                        }
                                                    },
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
                            kind: button::Kind::Neutral,
                            to: crate::Route::BankAccounts {},
                            "Cancel"
                        }
                        Button {
                            disabled: saving() || !any_active_action,
                            onclick: handle_save,
                            "{submit_label}"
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
    use chrono::{Duration, Utc};

    fn provider_account(uid: &str, name: &str, iban: Option<&str>, currency: &str) -> ProviderBankAccountInfo {
        ProviderBankAccountInfo {
            uid: uid.to_string(),
            name: Some(name.to_string()),
            iban: iban.map(str::to_string),
            currency: currency.to_string(),
            already_linked: false,
        }
    }

    enum TestConnection {
        Manual,
        Connected {
            connection_id: Uuid,
            uid: &'static str,
            expired: bool,
        },
    }

    fn existing_account(
        id: Uuid,
        name: &str,
        iban: Option<&str>,
        currency: &str,
        connection: TestConnection,
    ) -> BankAccountSummary {
        let (is_manual, bank_connection_id, provider_account_uid, access_valid_until) =
            match connection {
                TestConnection::Manual => (true, None, None, None),
                TestConnection::Connected {
                    connection_id,
                    uid,
                    expired,
                } => (
                    false,
                    Some(connection_id),
                    Some(uid.to_string()),
                    Some(if expired {
                        Utc::now() - Duration::days(1)
                    } else {
                        Utc::now() + Duration::days(30)
                    }),
                ),
            };
        BankAccountSummary {
            id,
            name: Some(name.to_string()),
            iban: iban.map(str::to_string),
            currency: currency.to_string(),
            assignment: None,
            bank_connection_id,
            provider_account_uid,
            aspsp_name: (!is_manual).then(|| "Nordea".to_string()),
            aspsp_country: (!is_manual).then(|| "SE".to_string()),
            provider_id: (!is_manual).then(|| "enable_banking".to_string()),
            access_valid_until,
            last_synced_at: None,
            is_manual,
        }
    }

    #[test]
    fn reconnecting_matches_sibling_accounts_on_the_same_connection_by_uid() {
        let old_conn = Uuid::new_v4();
        let new_conn = Uuid::new_v4();
        let checking = Uuid::new_v4();
        let savings = Uuid::new_v4();

        let existing = vec![
            existing_account(
                checking,
                "Checking",
                None,
                "SEK",
                TestConnection::Connected {
                    connection_id: old_conn,
                    uid: "uid-1",
                    expired: true,
                },
            ),
            existing_account(
                savings,
                "Savings",
                None,
                "SEK",
                TestConnection::Connected {
                    connection_id: old_conn,
                    uid: "uid-2",
                    expired: true,
                },
            ),
        ];
        let provider = vec![
            provider_account("uid-1", "Nordea Checking", None, "SEK"),
            provider_account("uid-2", "Nordea Savings", None, "SEK"),
            provider_account("uid-3", "New Card", None, "SEK"),
        ];

        let plans = default_row_plans(new_conn, &provider, &existing, Some(checking));
        assert_eq!(plans[0].action, RowAction::LinkExisting(checking));
        assert_eq!(plans[1].action, RowAction::LinkExisting(savings));
        assert_eq!(plans[2].action, RowAction::Skip);
    }

    #[test]
    fn reconnecting_matches_by_normalized_iban_when_provider_uid_changes() {
        let old_conn = Uuid::new_v4();
        let new_conn = Uuid::new_v4();
        let checking = Uuid::new_v4();
        let savings = Uuid::new_v4();

        let existing = vec![
            existing_account(
                checking,
                "Checking",
                Some("SE35 5000 0000 0549 1000 0003"),
                "SEK",
                TestConnection::Connected {
                    connection_id: old_conn,
                    uid: "old-1",
                    expired: true,
                },
            ),
            existing_account(
                savings,
                "Savings",
                Some("se99 5000 0000 0549 1000 0004"),
                "SEK",
                TestConnection::Connected {
                    connection_id: old_conn,
                    uid: "old-2",
                    expired: true,
                },
            ),
        ];
        let provider = vec![
            provider_account("new-1", "Checking", Some("SE3550000000054910000003"), "SEK"),
            provider_account("new-2", "Savings", Some("SE9950000000054910000004"), "SEK"),
        ];

        let plans = default_row_plans(new_conn, &provider, &existing, None);
        assert_eq!(plans[0].action, RowAction::LinkExisting(checking));
        assert_eq!(plans[1].action, RowAction::LinkExisting(savings));
    }

    #[test]
    fn general_connect_defaults_active_match_to_skip_and_new_account_to_create() {
        let active_conn = Uuid::new_v4();
        let new_conn = Uuid::new_v4();
        let checking = Uuid::new_v4();

        let existing = vec![existing_account(
            checking,
            "Checking",
            Some("SE3550000000054910000003"),
            "SEK",
            TestConnection::Connected {
                connection_id: active_conn,
                uid: "uid-1",
                expired: false,
            },
        )];
        let provider = vec![
            provider_account("uid-1", "Checking", Some("SE3550000000054910000003"), "SEK"),
            provider_account("uid-2", "New Savings", None, "SEK"),
        ];

        let plans = default_row_plans(new_conn, &provider, &existing, None);
        assert_eq!(plans[0].action, RowAction::Skip);
        assert_eq!(plans[0].matched, RowMatch::Existing(checking));
        assert!(matches!(plans[1].action, RowAction::Create { .. }));
    }

    #[test]
    fn manual_connect_falls_back_to_source_when_single_provider_account_has_no_match() {
        let new_conn = Uuid::new_v4();
        let wallet = Uuid::new_v4();

        let existing = vec![existing_account(
            wallet,
            "Wallet",
            None,
            "EUR",
            TestConnection::Manual,
        )];
        let provider = vec![provider_account("uid-1", "Main Account", None, "EUR")];

        let plans = default_row_plans(new_conn, &provider, &existing, Some(wallet));
        assert_eq!(plans[0].action, RowAction::LinkExisting(wallet));
    }

    #[test]
    fn ambiguous_iban_candidates_are_not_auto_selected() {
        let new_conn = Uuid::new_v4();
        let acc_a = Uuid::new_v4();
        let acc_b = Uuid::new_v4();

        let existing = vec![
            existing_account(
                acc_a,
                "A",
                Some("SE3550000000054910000003"),
                "SEK",
                TestConnection::Manual,
            ),
            existing_account(
                acc_b,
                "B",
                Some("SE3550000000054910000003"),
                "SEK",
                TestConnection::Manual,
            ),
        ];
        let provider = vec![provider_account(
            "uid-1",
            "Checking",
            Some("SE3550000000054910000003"),
            "SEK",
        )];

        let plans = default_row_plans(new_conn, &provider, &existing, None);
        assert_eq!(plans[0].matched, RowMatch::None);
        assert!(matches!(plans[0].action, RowAction::Create { .. }));
    }

    #[test]
    fn explicit_reconnect_still_preselects_active_account() {
        let old_conn = Uuid::new_v4();
        let new_conn = Uuid::new_v4();
        let checking = Uuid::new_v4();

        let existing = vec![existing_account(
            checking,
            "Checking",
            Some("SE3550000000054910000003"),
            "SEK",
            TestConnection::Connected {
                connection_id: old_conn,
                uid: "uid-1",
                expired: false,
            },
        )];
        let provider = vec![provider_account(
            "uid-1",
            "Checking",
            Some("SE3550000000054910000003"),
            "SEK",
        )];

        let plans = default_row_plans(new_conn, &provider, &existing, Some(checking));
        assert_eq!(plans[0].action, RowAction::LinkExisting(checking));
    }

    #[test]
    fn provider_uid_already_mapped_on_target_connection_defaults_to_skip() {
        let old_conn = Uuid::new_v4();
        let target_conn = Uuid::new_v4();
        let already_mapped = Uuid::new_v4();
        let expired_older = Uuid::new_v4();

        let existing = vec![
            existing_account(
                already_mapped,
                "Saved",
                None,
                "SEK",
                TestConnection::Connected {
                    connection_id: target_conn,
                    uid: "uid-1",
                    expired: false,
                },
            ),
            existing_account(
                expired_older,
                "Old Checking",
                None,
                "SEK",
                TestConnection::Connected {
                    connection_id: old_conn,
                    uid: "uid-1",
                    expired: true,
                },
            ),
        ];
        let provider = vec![provider_account("uid-1", "Checking", None, "SEK")];

        let plans = default_row_plans(target_conn, &provider, &existing, None);
        assert_eq!(plans[0].action, RowAction::Skip);
        assert_eq!(
            plans[0].matched,
            RowMatch::AlreadyOnConnection(already_mapped)
        );
    }

    #[test]
    fn reconnect_fallback_does_not_match_when_known_ibans_differ() {
        let old_conn = Uuid::new_v4();
        let new_conn = Uuid::new_v4();
        let checking = Uuid::new_v4();

        let existing = vec![existing_account(
            checking,
            "Checking",
            Some("SE35 5000 0000 0549 1000 0003"),
            "SEK",
            TestConnection::Connected {
                connection_id: old_conn,
                uid: "old-1",
                expired: true,
            },
        )];
        let provider = vec![provider_account(
            "new-1",
            "Other Account",
            Some("SE9950000000054910000004"),
            "SEK",
        )];

        let plans = default_row_plans(new_conn, &provider, &existing, Some(checking));
        assert_eq!(plans[0].matched, RowMatch::None);
        assert_eq!(plans[0].action, RowAction::Skip);
    }

    #[test]
    fn reconnect_fallback_does_not_match_when_connected_source_currency_differs() {
        let old_conn = Uuid::new_v4();
        let new_conn = Uuid::new_v4();
        let checking = Uuid::new_v4();

        let existing = vec![existing_account(
            checking,
            "Checking",
            None,
            "SEK",
            TestConnection::Connected {
                connection_id: old_conn,
                uid: "old-1",
                expired: true,
            },
        )];
        let provider = vec![provider_account("new-1", "EUR Account", None, "EUR")];

        let plans = default_row_plans(new_conn, &provider, &existing, Some(checking));
        assert_eq!(plans[0].matched, RowMatch::None);
        assert_eq!(plans[0].action, RowAction::Skip);
    }
}
