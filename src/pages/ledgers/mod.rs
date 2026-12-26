mod api;
mod detail;
mod members;

use api::{create_ledger, get_ledgers_overview, respond_ledger_invitation};
use detail::LedgerDetailCard;

use crate::{
    components::{
        currency::input::CurrencyInput,
        ui::{
            button, icon, page_title, Button, Card, Chip, DetailCard, EmptyState, Field, Icon,
            Input, ListDetail, ListPanel, ListRow, Notice, PageHeader, Select, Tone,
        },
    },
    layouts::signed_in::use_active_ledger,
    models::{
        currency::DEFAULT_CURRENCY,
        ledger::{LedgerDetails, LedgerInvitation, LedgerKind, LedgerSummary},
    },
    Route,
};
use dioxus::prelude::*;
use dioxus_free_icons::{
    icons::ld_icons::{LdBookOpen, LdUsers},
    Icon as FreeIcon,
};
use std::future::Future;
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Selection {
    Ledger(Uuid),
    Create,
}

pub(super) fn run_action<F>(
    mut busy: Signal<bool>,
    on_done: EventHandler<(Tone, String)>,
    fut: F,
) where
    F: Future<Output = (Tone, String)> + 'static,
{
    busy.set(true);
    spawn(async move {
        let outcome = fut.await;
        busy.set(false);
        on_done.call(outcome);
    });
}

pub(super) fn ledger_icon(kind: LedgerKind) -> Element {
    if kind == LedgerKind::Shared {
        rsx! { FreeIcon { class: "size-5 text-lilac", icon: LdUsers } }
    } else {
        rsx! { FreeIcon { class: "size-5", icon: LdBookOpen } }
    }
}

#[component]
pub fn Ledgers(create: Option<bool>) -> Element {
    let nav = use_navigator();
    let active_ledger = use_active_ledger();
    let mut overview_loader = use_loader(get_ledgers_overview)?;
    let initial_create = create.unwrap_or(false);
    let mut selection = use_signal(move || initial_create.then_some(Selection::Create));
    let mut sheet_open = use_signal(move || initial_create);
    let mut page_status = use_signal(|| None::<(Tone, String)>);

    use_effect(use_reactive!(|create| {
        if create == Some(true) {
            selection.set(Some(Selection::Create));
            sheet_open.set(true);
            page_status.set(None);
        }
    }));

    let clear_create_query = move || {
        if create.is_some() {
            nav.replace(Route::Ledgers { create: None });
        }
    };

    let on_changed = move |()| {
        overview_loader.restart();
        active_ledger.refresh();
    };

    let on_page_event = use_callback(move |(tone, message, close): (Tone, String, bool)| {
        if close {
            sheet_open.set(false);
            selection.set(None);
        }
        page_status.set(Some((tone, message)));
        overview_loader.restart();
        active_ledger.refresh();
    });

    let on_created = move |created: LedgerSummary| {
        clear_create_query();
        selection.set(Some(Selection::Ledger(created.id)));
        page_status.set(Some((
            Tone::Success,
            format!("Created ledger \"{}\".", created.name),
        )));
        overview_loader.restart();
        active_ledger.refresh();
    };

    let on_close = move |()| {
        sheet_open.set(false);
        if selection() == Some(Selection::Create) {
            selection.set(None);
        }
        clear_create_query();
    };

    let overview = overview_loader.read().clone();
    let active_id = active_ledger.active_id();
    let resolved = match selection() {
        Some(Selection::Create) => Selection::Create,
        Some(Selection::Ledger(id)) if overview.ledgers.iter().any(|d| d.ledger.id == id) => {
            Selection::Ledger(id)
        }
        _ => overview
            .ledgers
            .iter()
            .find(|d| d.ledger.id == active_id)
            .or_else(|| overview.ledgers.first())
            .map(|d| Selection::Ledger(d.ledger.id))
            .unwrap_or(Selection::Create),
    };

    let selected_details = match resolved {
        Selection::Ledger(id) => overview.ledgers.iter().find(|d| d.ledger.id == id).cloned(),
        Selection::Create => None,
    };

    let (archived_ledgers, active_ledgers): (Vec<_>, Vec<_>) =
        overview.ledgers.into_iter().partition(|d| d.ledger.archived);
    let active_count = active_ledgers.len();
    let archived_count = archived_ledgers.len();

    let card = match (resolved, selected_details) {
        (Selection::Create, _) => rsx! {
            CreateLedgerCard {
                on_created,
                on_cancel: on_close,
            }
        },
        (Selection::Ledger(id), Some(details)) => rsx! {
            LedgerDetailCard {
                key: "{id}",
                details,
                active_count,
                on_changed,
                on_lifecycle: move |(tone, msg)| on_page_event.call((tone, msg, true)),
            }
        },
        _ => rsx! {
            DetailCard { name: "Ledgers",
                EmptyState {
                    title: "No ledgers yet",
                    description: "Create a ledger to start tracking accounts and transactions.",
                }
            }
        },
    };

    rsx! {
        ListDetail {
            open: sheet_open,
            onclose: on_close,
            card,

            PageHeader {
                title: "Ledgers",
                size: page_title::Size::Small,
                subtitle: "Personal and shared ledgers, base currencies, and member access.",
                hide_subtitle_on_mobile: true,
                Button {
                    size: button::Size::Small,
                    onclick: move |_| {
                        selection.set(Some(Selection::Create));
                        sheet_open.set(true);
                        page_status.set(None);
                    },
                    Icon { kind: icon::Kind::Add, class: "size-4.5" }
                    "New ledger"
                }
            }

            if let Some((tone, message)) = page_status() {
                Notice { tone, "{message}" }
            }

            if !overview.pending_invitations.is_empty() {
                PendingInvitationsCard {
                    invitations: overview.pending_invitations,
                    on_responded: move |(tone, msg)| on_page_event.call((tone, msg, false)),
                }
            }

            if active_ledgers.is_empty() {
                EmptyState {
                    title: "No active ledgers",
                    description: "Create a ledger or restore an archived one to get started.",
                }
            } else {
                ListPanel {
                    for details in active_ledgers {
                        LedgerRow {
                            key: "{details.ledger.id}",
                            is_active: details.ledger.id == active_id,
                            selected: resolved == Selection::Ledger(details.ledger.id),
                            details,
                            on_select: move |id| {
                                clear_create_query();
                                selection.set(Some(Selection::Ledger(id)));
                                sheet_open.set(true);
                                page_status.set(None);
                            },
                        }
                    }
                }
            }

            if archived_count > 0 {
                ListPanel {
                    title: "Archived",
                    total: "{archived_count}",
                    for details in archived_ledgers {
                        LedgerRow {
                            key: "{details.ledger.id}",
                            is_active: false,
                            selected: resolved == Selection::Ledger(details.ledger.id),
                            details,
                            on_select: move |id| {
                                clear_create_query();
                                selection.set(Some(Selection::Ledger(id)));
                                sheet_open.set(true);
                                page_status.set(None);
                            },
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn LedgerRow(
    details: LedgerDetails,
    is_active: bool,
    selected: bool,
    on_select: EventHandler<Uuid>,
) -> Element {
    let ledger = &details.ledger;
    let id = ledger.id;
    let note = format!("{} · {}", ledger.kind.label(), ledger.role.label());

    rsx! {
        ListRow {
            name: ledger.name.clone(),
            code: ledger.base_currency.clone(),
            note,
            icon: ledger_icon(ledger.kind),
            selected,
            muted: ledger.archived,
            onclick: move |_| on_select.call(id),
            if is_active {
                Chip { tone: Tone::Success, "Active" }
            } else if ledger.kind == LedgerKind::Shared {
                span { class: "text-xs text-t3", "{details.members.len()}" }
            }
        }
    }
}

#[component]
fn PendingInvitationsCard(
    invitations: Vec<LedgerInvitation>,
    on_responded: EventHandler<(Tone, String)>,
) -> Element {
    let busy = use_signal(|| false);

    rsx! {
        Card { title: "Pending invitations",
            ul { class: "divide-y divide-line rounded-md border border-line bg-s2",
                for invite in invitations {
                    {
                        let invite_id = invite.id;
                        let ledger_name = invite.ledger_name.clone();
                        let date = invite.created_at.format("%Y-%m-%d").to_string();
                        let respond = move |accept: bool| {
                            let name = ledger_name.clone();
                            run_action(busy, on_responded, async move {
                                match respond_ledger_invitation(invite_id, accept).await {
                                    Ok(Some(_)) if accept => {
                                        (Tone::Success, format!("Joined ledger \"{name}\"."))
                                    }
                                    Ok(Some(_)) => {
                                        (Tone::Info, format!("Declined invitation to \"{name}\"."))
                                    }
                                    Ok(None) => (
                                        Tone::Warning,
                                        "That invitation is no longer pending.".into(),
                                    ),
                                    Err(err) => (Tone::Error, err.to_string()),
                                }
                            });
                        };
                        let accept_handler = respond.clone();
                        let decline_handler = respond;
                        rsx! {
                            li {
                                key: "{invite.id}",
                                class: "flex flex-wrap items-center justify-between gap-3 px-4 py-3",
                                div { class: "min-w-0",
                                    div { class: "flex flex-wrap items-center gap-2",
                                        span { class: "font-semibold text-t1", "{invite.ledger_name}" }
                                        Chip { tone: Tone::Neutral, "{invite.ledger_currency}" }
                                        Chip { tone: Tone::Info, "{invite.role.label()}" }
                                    }
                                    p { class: "mt-0.5 text-xs text-t3",
                                        if let Some(by) = invite.invited_by_username {
                                            "Invited by {by} on {date}"
                                        } else {
                                            "Invited on {date}"
                                        }
                                    }
                                }
                                div { class: "flex shrink-0 items-center gap-2",
                                    Button {
                                        size: button::Size::Small,
                                        disabled: busy(),
                                        onclick: move |_| accept_handler(true),
                                        "Accept"
                                    }
                                    Button {
                                        kind: button::Kind::Neutral,
                                        size: button::Size::Small,
                                        disabled: busy(),
                                        onclick: move |_| decline_handler(false),
                                        "Decline"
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

#[component]
fn CreateLedgerCard(
    on_created: EventHandler<LedgerSummary>,
    on_cancel: EventHandler<()>,
) -> Element {
    let mut name = use_signal(String::new);
    let mut kind = use_signal(|| LedgerKind::Personal);
    let currency = use_signal(|| DEFAULT_CURRENCY.to_string());
    let mut submitting = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);

    let on_submit = move |event: Event<FormData>| {
        event.prevent_default();
        if submitting() {
            return;
        }
        let next_name = name().trim().to_string();
        if next_name.is_empty() {
            error.set(Some("Enter a ledger name.".to_string()));
            return;
        }
        let next_kind = kind();
        let next_currency = currency();
        error.set(None);
        submitting.set(true);
        spawn(async move {
            match create_ledger(next_name, next_kind, next_currency).await {
                Ok(created) => on_created.call(created),
                Err(err) => error.set(Some(err.to_string())),
            }
            submitting.set(false);
        });
    };

    rsx! {
        DetailCard {
            name: "New ledger",
            label: "Create ledger",
            if let Some(err) = error() {
                Notice { tone: Tone::Error, "{err}" }
            }
            form { class: "flex flex-col gap-4", onsubmit: on_submit,
                Field { label: "Name", r#for: "new-ledger-name",
                    Input {
                        id: "new-ledger-name",
                        placeholder: "e.g. Household",
                        required: true,
                        disabled: submitting(),
                        value: name(),
                        oninput: move |v| name.set(v),
                    }
                }
                Field { label: "Type", r#for: "new-ledger-kind",
                    Select {
                        id: "new-ledger-kind",
                        disabled: submitting(),
                        onchange: move |v: String| {
                            if let Ok(parsed) = v.parse::<LedgerKind>() {
                                kind.set(parsed);
                            }
                        },
                        for option_kind in [LedgerKind::Personal, LedgerKind::Shared] {
                            option {
                                value: option_kind.as_str(),
                                selected: kind() == option_kind,
                                "{option_kind.label()}"
                            }
                        }
                    }
                    span { class: "text-xs text-t3",
                        if kind() == LedgerKind::Shared {
                            "Invite other users with Viewer, Editor, or Owner access."
                        } else {
                            "Private to your account."
                        }
                    }
                }
                Field { label: "Base currency", r#for: "new-ledger-currency",
                    CurrencyInput {
                        id: "new-ledger-currency",
                        value: currency,
                        disabled: submitting(),
                    }
                }
                div { class: "flex flex-wrap items-center gap-2 pt-1",
                    Button {
                        r#type: "submit",
                        disabled: submitting() || name().trim().is_empty(),
                        if submitting() { "Creating..." } else { "Create ledger" }
                    }
                    Button {
                        kind: button::Kind::Neutral,
                        disabled: submitting(),
                        onclick: move |_| on_cancel.call(()),
                        "Cancel"
                    }
                }
            }
        }
    }
}
