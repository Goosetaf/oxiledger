use super::{
    api::{remove_ledger_member, set_ledger_archived, update_ledger},
    ledger_icon,
    members::MembersSection,
    run_action,
};
use crate::{
    components::{
        currency::input::CurrencyInput,
        ui::{
            button, icon, Button, DetailCard, DetailSection, Field, Icon, IconButton, IconLink,
            Input, Notice, Tone,
        },
    },
    layouts::signed_in::use_active_ledger,
    models::ledger::{LedgerDetails, LedgerKind},
    Route,
};
use dioxus::prelude::*;

#[component]
pub(super) fn LedgerDetailCard(
    details: LedgerDetails,
    active_count: usize,
    on_changed: EventHandler<()>,
    on_lifecycle: EventHandler<(Tone, String)>,
) -> Element {
    let current_user_id = use_active_ledger().user_id();
    let ledger = details.ledger;
    let ledger_id = ledger.id;
    let members = details.members;
    let pending_invitations = details.pending_invitations;

    let mut name_input = use_signal(|| ledger.name.clone());
    let currency_input = use_signal(|| ledger.base_currency.clone());
    let busy = use_signal(|| false);
    let mut status = use_signal(|| None::<(Tone, String)>);

    let is_owner = ledger.role.is_owner();
    let writable_owner = is_owner && !ledger.archived;
    let is_shared = ledger.kind == LedgerKind::Shared;
    let owner_count = members.iter().filter(|m| m.role.is_owner()).count();
    let is_sole_owner = is_owner && owner_count <= 1;
    let currency_editable = writable_owner && !ledger.currency_locked;
    let name_changed = name_input().trim() != ledger.name;
    let currency_changed = currency_editable
        && !currency_input()
            .trim()
            .eq_ignore_ascii_case(&ledger.base_currency);
    let dirty = name_changed || currency_changed;

    let on_event = use_callback(move |(tone, msg): (Tone, String)| {
        status.set(Some((tone, msg)));
        if tone != Tone::Error {
            on_changed.call(());
        }
    });

    let on_save = move |event: Event<FormData>| {
        event.prevent_default();
        if !writable_owner || busy() || !dirty {
            return;
        }
        let next_name = name_input().trim().to_string();
        if next_name.is_empty() {
            status.set(Some((Tone::Error, "Ledger name cannot be empty.".into())));
            return;
        }
        let next_currency = currency_changed.then_some(currency_input());
        status.set(None);
        run_action(busy, on_event, async move {
            match update_ledger(ledger_id, next_name.clone(), next_currency).await {
                Ok(()) => {
                    name_input.set(next_name);
                    (Tone::Success, "Ledger settings saved.".into())
                }
                Err(err) => (Tone::Error, err.to_string()),
            }
        });
    };

    let next_archived = !ledger.archived;
    let can_archive = ledger.archived || active_count > 1;
    let can_leave = is_shared && !is_sole_owner && (ledger.archived || active_count > 1);
    let archive_name = ledger.name.clone();
    let leave_name = ledger.name.clone();
    let label = format!(
        "{} · {}{}",
        ledger.kind.label(),
        ledger.role.label(),
        if ledger.archived { " · Archived" } else { "" }
    );

    let on_lifecycle_done = use_callback(move |(tone, msg): (Tone, String)| {
        if tone == Tone::Error {
            status.set(Some((tone, msg)));
        } else {
            on_lifecycle.call((tone, msg));
        }
    });

    let actions = rsx! {
        if !ledger.archived {
            IconLink {
                to: Route::Dashboard { ledger_id },
                label: "Open ledger",
                Icon { kind: icon::Kind::Dashboard }
            }
        }
        if is_owner {
            IconButton {
                label: if ledger.archived { "Restore ledger" } else { "Archive ledger" },
                disabled: busy() || !can_archive,
                onclick: move |_| {
                    let name = archive_name.clone();
                    status.set(None);
                    run_action(busy, on_lifecycle_done, async move {
                        match set_ledger_archived(ledger_id, next_archived).await {
                            Ok(()) => {
                                let verb = if next_archived { "Archived" } else { "Restored" };
                                (Tone::Success, format!("{verb} ledger \"{name}\"."))
                            }
                            Err(err) => (Tone::Error, err.to_string()),
                        }
                    });
                },
                Icon {
                    kind: if ledger.archived { icon::Kind::Restore } else { icon::Kind::Archive },
                }
            }
        }
    };

    rsx! {
        DetailCard {
            name: ledger.name.clone(),
            code: ledger.base_currency.clone(),
            label,
            icon: ledger_icon(ledger.kind),
            actions,

            if let Some((tone, msg)) = status() {
                Notice { tone, "{msg}" }
            }

            if ledger.archived {
                Notice { tone: Tone::Warning,
                    "This ledger is archived and read-only. Restore it to edit settings or post entries."
                }
            } else if !is_owner {
                Notice { tone: Tone::Info,
                    "Only ledger owners can rename this ledger, change its currency, or manage members."
                }
            }

            if writable_owner {
                DetailSection { title: "Settings",
                    form { class: "flex flex-col items-start gap-4", onsubmit: on_save,
                        Field { label: "Ledger name", r#for: format!("ledger-name-{ledger_id}"),
                            Input {
                                id: format!("ledger-name-{ledger_id}"),
                                required: true,
                                disabled: busy(),
                                value: name_input(),
                                oninput: move |v| name_input.set(v),
                            }
                        }
                        Field { label: "Base currency", r#for: format!("ledger-currency-{ledger_id}"),
                            CurrencyInput {
                                id: format!("ledger-currency-{ledger_id}"),
                                value: currency_input,
                                disabled: !currency_editable || busy(),
                            }
                            span { class: "text-xs text-t3",
                                if ledger.currency_locked {
                                    "Locked because this ledger has transactions or bank assignments."
                                } else {
                                    "Can be changed until transactions or bank assignments exist."
                                }
                            }
                        }
                        Button {
                            size: button::Size::Small,
                            r#type: "submit",
                            disabled: busy() || !dirty || name_input().trim().is_empty(),
                            "Save changes"
                        }
                    }
                }
            }

            if is_shared {
                MembersSection {
                    ledger_id,
                    current_user_id,
                    is_owner,
                    writable_owner,
                    sole_owner: is_sole_owner,
                    members,
                    pending_invitations,
                    busy,
                    on_event,
                }
            }

            if is_shared || (is_owner && !can_archive) {
                div { class: "flex flex-wrap items-center justify-between gap-3 border-t border-line pt-4",
                    if is_shared {
                        Button {
                            kind: button::Kind::Danger,
                            size: button::Size::Small,
                            disabled: busy() || !can_leave,
                            onclick: move |_| {
                                let name = leave_name.clone();
                                status.set(None);
                                run_action(busy, on_lifecycle_done, async move {
                                    match remove_ledger_member(ledger_id, current_user_id).await {
                                        Ok(()) => (Tone::Success, format!("Left ledger \"{name}\".")),
                                        Err(err) => (Tone::Error, err.to_string()),
                                    }
                                });
                            },
                            "Leave ledger"
                        }
                    }
                    if is_owner && !can_archive {
                        span { class: "text-xs text-t3", "Keep at least one active ledger." }
                    } else if is_shared && is_sole_owner {
                        span { class: "text-xs text-t3", "Assign another owner before leaving." }
                    } else if is_shared && !can_leave {
                        span { class: "text-xs text-t3", "Keep at least one active ledger before leaving." }
                    }
                }
            }
        }
    }
}
