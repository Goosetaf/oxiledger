use super::{
    detail::{disconnect_bank_account, BankAccountDetail},
    list::{
        delete_bank_account, lazy_sync_bank_account, list_bank_accounts, sync_bank_account,
        BankAccounts,
    },
};
use crate::{
    components::ui::{ListDetail, Page, Tone},
    models::bank_sync::{BankAccountSummary, LazySyncOutcome},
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
    Other,
}

#[derive(Clone, PartialEq)]
pub(super) struct AccountNotice {
    pub(super) source: NoticeSource,
    pub(super) tone: Tone,
    pub(super) message: String,
}

impl AccountNotice {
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

#[derive(Clone, Copy)]
pub(super) struct BankAccountsContext {
    pub(super) accounts: Loader<Vec<BankAccountSummary>>,
    pub(super) notices: Signal<HashMap<Uuid, AccountNotice>>,
    pub(super) run: Callback<(Uuid, Action)>,
    running: Signal<HashMap<Uuid, Action>>,
}

impl BankAccountsContext {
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
            if map
                .get(&id)
                .is_some_and(|n| n.source == NoticeSource::LazySyncFailure)
            {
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
    let run = use_callback(move |(id, action): (Uuid, Action)| {
        if running.peek().contains_key(&id) {
            return;
        }
        if action != Action::Sync(SyncTrigger::Lazy) {
            notices.write().remove(&id);
        }
        running.write().insert(id, action);
        spawn(async move {
            let (refresh, notice_update) = match action {
                Action::Sync(SyncTrigger::Manual) => match sync_bank_account(id, Some(true)).await {
                    Ok(result) => {
                        let tone = if result.rejected_count > 0 {
                            Tone::Warning
                        } else {
                            Tone::Success
                        };
                        (
                            true,
                            NoticeUpdate::Set(AccountNotice::other(tone, result.summary_message())),
                        )
                    }
                    Err(err) => (
                        false,
                        NoticeUpdate::Set(AccountNotice::other(Tone::Error, err.to_string())),
                    ),
                },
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
