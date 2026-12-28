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

#[derive(Clone, Copy)]
pub(super) struct BankAccountsContext {
    pub(super) accounts: Loader<Vec<BankAccountSummary>>,
    pub(super) notices: Signal<HashMap<Uuid, (Tone, String)>>,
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
            let (refresh, notice) = match action {
                Action::Sync(SyncTrigger::Manual) => match sync_bank_account(id, Some(true)).await {
                    Ok(result) => {
                        let tone = if result.rejected_count > 0 {
                            Tone::Warning
                        } else {
                            Tone::Success
                        };
                        (true, Some((tone, result.summary_message())))
                    }
                    Err(err) => (false, Some((Tone::Error, err.to_string()))),
                },
                Action::Sync(SyncTrigger::Lazy) => match lazy_sync_bank_account(id).await {
                    Ok(LazySyncOutcome::Synced(result)) => {
                        let notice = (result.rejected_count > 0)
                            .then(|| (Tone::Warning, result.summary_message()));
                        (true, notice)
                    }
                    Ok(LazySyncOutcome::RefreshedElsewhere) => (true, None),
                    Ok(LazySyncOutcome::Skipped) => (false, None),
                    Err(err) => (
                        false,
                        Some((
                            Tone::Warning,
                            format!("Could not reload latest data from bank: {err}"),
                        )),
                    ),
                },
                Action::Disconnect => match disconnect_bank_account(id).await {
                    Ok(_) => (
                        true,
                        Some((
                            Tone::Success,
                            "Bank connection disconnected. The account is now manual.".to_string(),
                        )),
                    ),
                    Err(err) => (false, Some((Tone::Error, err.to_string()))),
                },
                Action::Remove => match delete_bank_account(id).await {
                    Ok(_) => {
                        if router().current::<Route>() == (Route::BankAccountDetail { id }) {
                            nav.replace(Route::BankAccounts {});
                        }
                        (true, None)
                    }
                    Err(err) => (false, Some((Tone::Error, err.to_string()))),
                },
            };
            if refresh {
                accounts.restart();
            }
            if let Some(notice) = notice {
                notices.write().insert(id, notice);
            }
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
