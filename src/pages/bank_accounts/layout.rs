use super::{
    detail::{disconnect_bank_account, BankAccountDetail},
    list::{
        delete_bank_account, lazy_sync_bank_account, list_bank_accounts, sync_all_bank_accounts,
        sync_bank_account, BankAccounts,
    },
};
use crate::{
    components::ui::{ListDetail, Page, Tone},
    models::bank_sync::{AccountSyncResult, BankAccountSummary, LazySyncOutcome, SyncResult},
    Route,
};
use dioxus::{fullstack::Loader, prelude::*};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SyncTrigger {
    Manual,
    Lazy,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Sync(SyncTrigger),
    Disconnect,
    Remove,
}

impl Action {
    pub(super) fn is_sync(self) -> bool {
        matches!(self, Self::Sync(_))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NoticeSource {
    LazySyncFailure,
    SyncAll,
    Other,
}

#[derive(Clone, PartialEq)]
pub(super) struct AccountNotice {
    pub(super) source: NoticeSource,
    pub(super) tone: Tone,
    pub(super) message: String,
}

impl AccountNotice {
    fn sync(result: Result<SyncResult, String>) -> Self {
        match result {
            Ok(result) => {
                let tone = if result.rejected_count > 0 {
                    Tone::Warning
                } else {
                    Tone::Success
                };
                Self::other(tone, result.summary_message())
            }
            Err(message) => Self::other(Tone::Error, message),
        }
    }

    fn sync_all(accounts: &[BankAccountSummary], results: &[AccountSyncResult]) -> Self {
        if results.is_empty() {
            return Self::other(Tone::Info, "No connected accounts to sync.");
        }
        let mut failed = Vec::new();
        let mut rejected = 0u64;
        let mut imported = 0u64;
        for outcome in results {
            match &outcome.result {
                Ok(result) => {
                    imported += u64::from(result.new_count);
                    rejected += u64::from(result.rejected_count);
                }
                Err(_) => failed.push(
                    accounts
                        .iter()
                        .find(|account| account.id == outcome.id)
                        .map_or("Unknown account", BankAccountSummary::display_name),
                ),
            }
        }
        let total = results.len();
        let synced = total - failed.len();
        let mut message =
            format!("Accounts synced: {synced} of {total}. New transactions: {imported}.");
        if rejected > 0 {
            message.push_str(&format!(" Rejected transactions: {rejected}."));
        }
        if !failed.is_empty() {
            message.push_str(&format!(" Failed to sync: {}.", failed.join(", ")));
        }
        let tone = if synced == 0 {
            Tone::Error
        } else if rejected > 0 || !failed.is_empty() {
            Tone::Warning
        } else {
            Tone::Success
        };
        Self::other(tone, message)
    }

    pub(super) fn other(tone: Tone, message: impl Into<String>) -> Self {
        Self {
            source: NoticeSource::Other,
            tone,
            message: message.into(),
        }
    }

    fn lazy_sync_failure(message: String) -> Self {
        Self {
            source: NoticeSource::LazySyncFailure,
            tone: Tone::Warning,
            message,
        }
    }
}

pub(super) enum SyncAllState {
    Idle,
    Running,
    Finished(AccountNotice),
}

#[derive(Clone, Copy)]
pub(super) struct BankAccountsContext {
    pub(super) accounts: Loader<Vec<BankAccountSummary>>,
    pub(super) notices: Signal<HashMap<Uuid, AccountNotice>>,
    pub(super) run: Callback<(Uuid, Action)>,
    pub(super) sync_all: Callback<()>,
    pub(super) sync_all_state: Signal<SyncAllState>,
    running: Signal<HashMap<Uuid, Action>>,
}

impl BankAccountsContext {
    pub(super) fn busy(&self) -> bool {
        !self.running.read().is_empty()
    }

    pub(super) fn action(&self, id: Uuid) -> Option<Action> {
        self.running.read().get(&id).copied()
    }

    pub(super) fn is_syncing(&self, id: Uuid) -> bool {
        self.action(id).is_some_and(Action::is_sync)
    }
}

fn apply_notice(
    notices: &mut Signal<HashMap<Uuid, AccountNotice>>,
    id: Uuid,
    update: NoticeUpdate,
) {
    let mut map = notices.write();
    match update {
        NoticeUpdate::ClearFailure => {
            if map.get(&id).is_some_and(|notice| {
                notice.source == NoticeSource::LazySyncFailure
                    || (notice.source == NoticeSource::SyncAll && notice.tone == Tone::Error)
            }) {
                map.remove(&id);
            }
        }
        NoticeUpdate::Set(notice) => {
            map.insert(id, notice);
        }
        NoticeUpdate::Keep => {}
    }
}

enum NoticeUpdate {
    ClearFailure,
    Set(AccountNotice),
    Keep,
}

#[component]
pub fn BankAccountsLayout() -> Element {
    let nav = use_navigator();
    let mut accounts = use_loader(list_bank_accounts)?;
    let mut running = use_signal(HashMap::new);
    let mut notices = use_signal(HashMap::new);
    let mut sync_all_state = use_signal(|| SyncAllState::Idle);
    let sync_all = use_callback(move |()| {
        if !running.peek().is_empty() {
            return;
        }
        let ids: Vec<_> = accounts
            .read()
            .iter()
            .filter(|account| account.can_sync())
            .map(|account| account.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        sync_all_state.set(SyncAllState::Running);
        {
            let mut notices = notices.write();
            let mut running = running.write();
            for &id in &ids {
                notices.remove(&id);
                running.insert(id, Action::Sync(SyncTrigger::Manual));
            }
        }
        spawn(async move {
            let summary = match sync_all_bank_accounts().await {
                Ok(results) => {
                    let summary = AccountNotice::sync_all(&accounts.read(), &results);
                    let mut notices = notices.write();
                    for outcome in results {
                        let notice = AccountNotice {
                            source: NoticeSource::SyncAll,
                            ..AccountNotice::sync(outcome.result)
                        };
                        notices.insert(outcome.id, notice);
                    }
                    accounts.restart();
                    summary
                }
                Err(err) => AccountNotice::other(Tone::Error, err.to_string()),
            };
            running.with_mut(|running| {
                for id in ids {
                    running.remove(&id);
                }
            });
            sync_all_state.set(SyncAllState::Finished(summary));
        });
    });
    let run = use_callback(move |(id, action): (Uuid, Action)| {
        if running.peek().contains_key(&id) {
            return;
        }
        if action != Action::Sync(SyncTrigger::Lazy) {
            if matches!(*sync_all_state.peek(), SyncAllState::Finished(_)) {
                sync_all_state.set(SyncAllState::Idle);
            }
            notices.write().remove(&id);
        }
        running.write().insert(id, action);
        spawn(async move {
            let (refresh, notice_update) = match action {
                Action::Sync(SyncTrigger::Manual) => {
                    let result = sync_bank_account(id, Some(true))
                        .await
                        .map_err(|err| err.to_string());
                    (
                        result.is_ok(),
                        NoticeUpdate::Set(AccountNotice::sync(result)),
                    )
                }
                Action::Sync(SyncTrigger::Lazy) => match lazy_sync_bank_account(id).await {
                    Ok(LazySyncOutcome::Synced(result)) => {
                        let update = if result.rejected_count > 0 {
                            NoticeUpdate::Set(AccountNotice::other(
                                Tone::Warning,
                                result.summary_message(),
                            ))
                        } else {
                            NoticeUpdate::ClearFailure
                        };
                        (true, update)
                    }
                    Ok(LazySyncOutcome::RefreshedElsewhere { rejected_count }) => {
                        let update = if rejected_count > 0 {
                            NoticeUpdate::Set(AccountNotice::other(
                                Tone::Warning,
                                format!(
                                    "Sync finished with warnings: {rejected_count} transaction(s) rejected. Last sync time was not advanced."
                                ),
                            ))
                        } else {
                            NoticeUpdate::ClearFailure
                        };
                        (true, update)
                    }
                    Ok(LazySyncOutcome::FailedElsewhere(err)) => (
                        false,
                        NoticeUpdate::Set(AccountNotice::lazy_sync_failure(format!(
                            "Could not reload latest data from bank: {err}"
                        ))),
                    ),
                    Ok(LazySyncOutcome::Skipped) => (true, NoticeUpdate::Keep),
                    Err(err) => (
                        false,
                        NoticeUpdate::Set(AccountNotice::lazy_sync_failure(format!(
                            "Could not reload latest data from bank: {err}"
                        ))),
                    ),
                },
                Action::Disconnect => match disconnect_bank_account(id).await {
                    Ok(_) => (
                        true,
                        NoticeUpdate::Set(AccountNotice::other(
                            Tone::Success,
                            "Bank connection disconnected. The account is now manual.",
                        )),
                    ),
                    Err(err) => (
                        false,
                        NoticeUpdate::Set(AccountNotice::other(Tone::Error, err.to_string())),
                    ),
                },
                Action::Remove => match delete_bank_account(id).await {
                    Ok(_) => {
                        if router().current::<Route>() == (Route::BankAccountDetail { id }) {
                            nav.replace(Route::BankAccounts {});
                        }
                        (true, NoticeUpdate::Keep)
                    }
                    Err(err) => (
                        false,
                        NoticeUpdate::Set(AccountNotice::other(Tone::Error, err.to_string())),
                    ),
                },
            };
            if refresh {
                accounts.restart();
            }
            apply_notice(&mut notices, id, notice_update);
            running.write().remove(&id);
        });
    });
    use_context_provider(|| BankAccountsContext {
        accounts,
        notices,
        run,
        sync_all,
        sync_all_state,
        running,
    });

    let opened = match use_route::<Route>() {
        Route::BankAccountDetail { id } => Some(id),
        _ => None,
    };
    let mut last_shown = use_hook(|| CopyValue::new(None::<(Uuid, usize)>));
    let selected = {
        let accounts = accounts.read();
        let (last_id, last_index) = last_shown().unzip();
        let index = accounts
            .iter()
            .position(|a| Some(a.id) == opened.or(last_id))
            .or(last_index)
            .unwrap_or_default()
            .min(accounts.len().saturating_sub(1));
        let shown = accounts.get(index).map(|a| a.id);
        last_shown.set(shown.map(|id| (id, index)));
        opened.or(shown)
    };

    if selected.is_none() {
        return rsx! {
            Page { BankAccounts {} }
        };
    }

    rsx! {
        ListDetail {
            open: opened.is_some(),
            onclose: move |_| {
                nav.push(Route::BankAccounts {});
            },
            card: rsx! {
                for id in selected {
                    BankAccountDetail { key: "{id}", id }
                }
            },
            BankAccounts { selected }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_refresh_clears_the_sync_all_error_for_one_account() {
        let dom = VirtualDom::new(|| rsx! {});
        dom.in_scope(ScopeId::ROOT, || {
            let id = Uuid::new_v4();
            let other = Uuid::new_v4();
            let failure = AccountNotice {
                source: NoticeSource::SyncAll,
                ..AccountNotice::sync(Err("Bank unavailable".into()))
            };
            let mut notices = Signal::new(HashMap::from([(id, failure.clone()), (other, failure)]));

            apply_notice(&mut notices, id, NoticeUpdate::Keep);
            assert!(notices.peek().contains_key(&id));
            apply_notice(&mut notices, id, NoticeUpdate::ClearFailure);
            assert!(!notices.peek().contains_key(&id));
            assert!(notices.peek().contains_key(&other));
        });
    }

    #[test]
    fn sync_all_reports_imports_rejections_and_partial_failures() {
        let mut results = vec![AccountSyncResult {
            id: Uuid::new_v4(),
            result: Ok(SyncResult {
                new_count: 2,
                ..Default::default()
            }),
        }];
        assert!(AccountNotice::sync_all(&[], &results).tone == Tone::Success);

        results.push(AccountSyncResult {
            id: Uuid::new_v4(),
            result: Ok(SyncResult {
                new_count: 3,
                rejected_count: 1,
                ..Default::default()
            }),
        });
        let warning = AccountNotice::sync_all(&[], &results);
        assert!(warning.tone == Tone::Warning);
        assert!(warning.message.contains("Rejected transactions: 1"));

        results.push(AccountSyncResult {
            id: Uuid::new_v4(),
            result: Err("Bank unavailable".into()),
        });
        let partial = AccountNotice::sync_all(&[], &results);
        assert!(partial.tone == Tone::Warning);
        assert!(partial.message.contains("2 of 3"));
        assert!(partial.message.contains("New transactions: 5"));
        assert!(AccountNotice::sync_all(&[], &results[2..]).tone == Tone::Error);
    }
}
