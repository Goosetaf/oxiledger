use super::{
    api::{
        get_ledger_details, remove_ledger_member, rename_ledger, set_ledger_archived,
        update_ledger_currency,
    },
    members::MembersSection,
};
use crate::{
    components::{
        currency::input::CurrencyInput,
        ui::{button, Button, Field, Input, Notice, Tone},
    },
    layouts::signed_in::use_active_ledger,
    models::ledger::LedgerKind,
};
use dioxus::prelude::*;
use uuid::Uuid;

#[component]
pub(super) fn LedgerDetailPanel(
    ledger_id: Uuid,
    active_count: usize,
    on_changed: EventHandler<()>,
    on_lifecycle: EventHandler<(Tone, String)>,
) -> Element {
    let current_user_id = use_active_ledger().user_id();
    let mut details_resource =
        use_resource(use_reactive!(|ledger_id| get_ledger_details(ledger_id)));

    let mut name_input = use_signal(String::new);
    let mut currency_input = use_signal(String::new);
    let mut synced_pair = use_signal(|| None::<(String, String)>);
    let mut busy = use_signal(|| false);
    let mut status = use_signal(|| None::<(Tone, String)>);

    use_effect(move || {
        if let Some(Ok(details)) = details_resource.read().as_ref() {
            let pair = (
                details.ledger.name.clone(),
                details.ledger.base_currency.clone(),
            );
            if synced_pair.peek().as_ref() != Some(&pair) {
                name_input.set(pair.0.clone());
                currency_input.set(pair.1.clone());
                synced_pair.set(Some(pair));
            }
        }
    });

    let details = match details_resource() {
        None => {
            return rsx! {
                div { class: "border-t border-line px-4 py-4 tablet:px-6",
                    Notice { "Loading ledger details..." }
                }
            };
        }
        Some(Err(err)) => {
            return rsx! {
                div { class: "border-t border-line px-4 py-4 tablet:px-6",
                    Notice { tone: Tone::Error, "Failed to load ledger details: {err}" }
                }
            };
        }
        Some(Ok(details)) => details,
    };

    let ledger = details.ledger;
    let members = details.members;
    let pending_invitations = details.pending_invitations;
    let is_owner = ledger.role.is_owner();
    let writable_owner = is_owner && !ledger.archived;
    let is_shared = ledger.kind == LedgerKind::Shared;
    let owner_count = members.iter().filter(|m| m.role.is_owner()).count();
    let is_sole_owner = is_owner && owner_count <= 1;
    let currency_editable = writable_owner && !ledger.currency_locked;
    let name_unchanged = name_input().trim() == ledger.name;
    let currency_unchanged = currency_input()
        .trim()
        .eq_ignore_ascii_case(&ledger.base_currency);

    let on_rename = move |event: Event<FormData>| {
        event.prevent_default();
        if !writable_owner || busy() {
            return;
        }
        let next_name = name_input().trim().to_string();
        if next_name.is_empty() {
            status.set(Some((Tone::Error, "Ledger name cannot be empty.".into())));
            return;
        }
        status.set(None);
        busy.set(true);
        spawn(async move {
            match rename_ledger(ledger_id, next_name).await {
                Ok(()) => {
                    status.set(Some((Tone::Success, "Ledger renamed.".into())));
                    details_resource.restart();
                    on_changed.call(());
                }
                Err(err) => status.set(Some((Tone::Error, err.to_string()))),
            }
            busy.set(false);
        });
    };

    let on_currency = move |event: Event<FormData>| {
        event.prevent_default();
        if !currency_editable || busy() {
            return;
        }
        let next_currency = currency_input();
        status.set(None);
        busy.set(true);
        spawn(async move {
            match update_ledger_currency(ledger_id, next_currency).await {
                Ok(updated) => {
                    currency_input.set(updated.clone());
                    status.set(Some((
                        Tone::Success,
                        format!("Base currency updated to {updated}."),
                    )));
                    details_resource.restart();
                    on_changed.call(());
                }
                Err(err) => status.set(Some((Tone::Error, err.to_string()))),
            }
            busy.set(false);
        });
    };

    let next_archived = !ledger.archived;
    let can_archive = ledger.archived || active_count > 1;
    let can_leave = is_shared && !is_sole_owner && (ledger.archived || active_count > 1);
    let archive_name = ledger.name.clone();
    let leave_name = ledger.name.clone();

    rsx! {
        div { class: "flex flex-col gap-5 border-t border-line px-4 py-5 tablet:px-6",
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
                div { class: "grid gap-5 tablet:grid-cols-2",
                    form { class: "flex flex-col items-start gap-3", onsubmit: on_rename,
                        Field { label: "Ledger name", r#for: format!("ledger-name-{ledger_id}"),
                            Input {
                                id: format!("ledger-name-{ledger_id}"),
                                required: true,
                                disabled: busy(),
                                value: name_input(),
                                oninput: move |v| name_input.set(v),
                            }
                        }
                        Button {
                            size: button::Size::Small,
                            r#type: "submit",
                            disabled: busy() || name_unchanged || name_input().trim().is_empty(),
                            "Save name"
                        }
                    }

                    form { class: "flex flex-col items-start gap-3", onsubmit: on_currency,
                        Field { label: "Base currency", r#for: format!("ledger-currency-{ledger_id}"),
                            CurrencyInput {
                                id: format!("ledger-currency-{ledger_id}"),
                                value: currency_input,
                                disabled: !currency_editable || busy(),
                            }
                            span { class: "text-sm text-t3",
                                if ledger.currency_locked {
                                    "Locked because this ledger already has transactions or bank assignments."
                                } else {
                                    "Can be changed until transactions or bank assignments exist."
                                }
                            }
                        }
                        if currency_editable {
                            Button {
                                size: button::Size::Small,
                                r#type: "submit",
                                disabled: busy() || currency_unchanged,
                                "Save currency"
                            }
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
                    on_event: move |(tone, msg, refresh_overview)| {
                        status.set(Some((tone, msg)));
                        if tone != Tone::Error {
                            details_resource.restart();
                            if refresh_overview {
                                on_changed.call(());
                            }
                        }
                    },
                }
            }

            if is_owner || is_shared {
                div { class: "flex flex-wrap items-center justify-between gap-3 border-t border-line pt-4",
                    div { class: "flex flex-wrap items-center gap-2",
                        if is_owner {
                            Button {
                                kind: if ledger.archived { button::Kind::Secondary } else { button::Kind::Warning },
                                size: button::Size::Small,
                                disabled: busy() || !can_archive,
                                onclick: move |_| {
                                    let name = archive_name.clone();
                                    status.set(None);
                                    busy.set(true);
                                    spawn(async move {
                                        match set_ledger_archived(ledger_id, next_archived).await {
                                            Ok(()) => {
                                                let verb = if next_archived { "Archived" } else { "Restored" };
                                                on_lifecycle.call((Tone::Success, format!("{verb} ledger \"{name}\".")));
                                            }
                                            Err(err) => {
                                                status.set(Some((Tone::Error, err.to_string())));
                                                busy.set(false);
                                            }
                                        }
                                    });
                                },
                                if ledger.archived { "Restore ledger" } else { "Archive ledger" }
                            }
                        }

                        if is_shared {
                            Button {
                                kind: button::Kind::Danger,
                                size: button::Size::Small,
                                disabled: busy() || !can_leave,
                                onclick: move |_| {
                                    let name = leave_name.clone();
                                    status.set(None);
                                    busy.set(true);
                                    spawn(async move {
                                        match remove_ledger_member(ledger_id, current_user_id).await {
                                            Ok(()) => on_lifecycle.call((
                                                Tone::Success,
                                                format!("Left ledger \"{name}\"."),
                                            )),
                                            Err(err) => {
                                                status.set(Some((Tone::Error, err.to_string())));
                                                busy.set(false);
                                            }
                                        }
                                    });
                                },
                                "Leave ledger"
                            }
                        }
                    }

                    if is_owner && !can_archive {
                        span { class: "text-sm text-t3", "Keep at least one active ledger." }
                    } else if is_shared && is_sole_owner {
                        span { class: "text-sm text-t3", "Assign another owner before leaving." }
                    } else if is_shared && !can_leave {
                        span { class: "text-sm text-t3", "Keep at least one active ledger before leaving." }
                    }
                }
            }
        }
    }
}
