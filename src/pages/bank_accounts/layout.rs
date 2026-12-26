use super::{
    detail::{disconnect_bank_account, BankAccountDetail},
    list::{delete_bank_account, list_bank_accounts, sync_bank_account, BankAccounts},
};
use crate::{
    components::ui::{ListDetail, Page, Tone},
    models::bank_sync::BankAccountSummary,
    Route,
};
use dioxus::{fullstack::Loader, prelude::*};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Sync,
    Disconnect,
    Remove,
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
        notices.write().remove(&id);
        running.write().insert(id, action);
        spawn(async move {
            let result = match action {
                Action::Sync => sync_bank_account(id, Some(true)).await.map(|result| {
                    let tone = if result.rejected_count > 0 {
                        Tone::Warning
                    } else {
                        Tone::Success
                    };
                    Some((tone, result.summary_message()))
                }),
                Action::Disconnect => disconnect_bank_account(id).await.map(|_| {
                    let message = "Bank connection disconnected. The account is now manual.";
                    Some((Tone::Success, message.to_string()))
                }),
                Action::Remove => delete_bank_account(id).await.map(|_| {
                    if router().current::<Route>() == (Route::BankAccountDetail { id }) {
                        nav.replace(Route::BankAccounts {});
                    }
                    None
                }),
            };
            if result.is_ok() {
                accounts.restart();
            }
            let notice = result.unwrap_or_else(|err| Some((Tone::Error, err.to_string())));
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
