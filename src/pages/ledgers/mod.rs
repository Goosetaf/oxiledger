mod api;
mod create;
mod detail;
mod invitations;
mod members;

use api::get_ledgers_overview;
use create::CreateLedgerCard;
use detail::LedgerDetailPanel;
use invitations::PendingInvitationsCard;

use crate::{
    components::ui::{
        button, Button, ButtonLink, Card, Chip, EmptyState, Heading, Notice, Page, PageHeader,
        Tone,
    },
    layouts::signed_in::use_active_ledger,
    models::ledger::{LedgerDetails, LedgerKind, LedgerSummary},
    Route,
};
use dioxus::prelude::*;
use dioxus_free_icons::{
    icons::ld_icons::{LdArrowLeft, LdBookOpen, LdChevronDown, LdPlus, LdUsers},
    Icon,
};
use uuid::Uuid;

#[component]
pub fn LedgersSettings() -> Element {
    let active_ledger = use_active_ledger();
    let mut overview_loader = use_loader(get_ledgers_overview)?;
    let mut show_create = use_signal(|| false);
    let mut show_archived = use_signal(|| false);
    let mut expanded_id = use_signal(|| None::<Uuid>);
    let mut page_status = use_signal(|| None::<(Tone, String)>);

    let on_changed = move |()| {
        overview_loader.restart();
        active_ledger.refresh();
    };

    let on_page_event = use_callback(move |(tone, message, collapse): (Tone, String, bool)| {
        if collapse {
            expanded_id.set(None);
        }
        page_status.set(Some((tone, message)));
        overview_loader.restart();
        active_ledger.refresh();
    });

    let on_created = move |created: LedgerSummary| {
        show_create.set(false);
        expanded_id.set(Some(created.id));
        page_status.set(Some((
            Tone::Success,
            format!("Created ledger \"{}\".", created.name),
        )));
        overview_loader.restart();
        active_ledger.refresh();
    };

    let on_toggle = move |id: Uuid| {
        expanded_id.set((expanded_id() != Some(id)).then_some(id));
    };

    let overview = overview_loader.read().clone();
    let (archived_ledgers, active_ledgers): (Vec<_>, Vec<_>) =
        overview.ledgers.into_iter().partition(|d| d.ledger.archived);
    let active_count = active_ledgers.len();
    let archived_count = archived_ledgers.len();
    let active_id = active_ledger.active_id();

    rsx! {
        Page {
            Link {
                to: Route::Customize {},
                class: "inline-flex w-fit items-center gap-1.5 rounded-sm text-sm font-medium text-t2 transition hover:text-t1",
                Icon { class: "size-4", icon: LdArrowLeft }
                "Back to Customize"
            }

            PageHeader {
                title: "Ledgers",
                subtitle: "Manage personal and shared ledgers, base currencies, and member access.",
                Button {
                    kind: if show_create() { button::Kind::Secondary } else { button::Kind::Primary },
                    onclick: move |_| {
                        show_create.toggle();
                        page_status.set(None);
                    },
                    if show_create() {
                        "Close"
                    } else {
                        Icon { class: "size-4", icon: LdPlus }
                        "New ledger"
                    }
                }
            }

            if let Some((tone, message)) = page_status() {
                Notice { tone, "{message}" }
            }

            if show_create() {
                CreateLedgerCard {
                    on_created,
                    on_cancel: move |_| show_create.set(false),
                }
            }

            if !overview.pending_invitations.is_empty() {
                PendingInvitationsCard {
                    invitations: overview.pending_invitations,
                    on_responded: move |(tone, msg)| on_page_event.call((tone, msg, false)),
                }
            }

            if active_ledgers.is_empty() {
                Card {
                    EmptyState {
                        title: "No active ledgers",
                        description: "Create a ledger or restore an archived one to get started.",
                    }
                }
            } else {
                LedgerList {
                    ledgers: active_ledgers,
                    active_id: Some(active_id),
                    expanded_id: expanded_id(),
                    active_count,
                    on_toggle,
                    on_changed,
                    on_lifecycle: move |(tone, msg)| on_page_event.call((tone, msg, true)),
                }
            }

            if archived_count > 0 {
                div { class: "flex flex-col gap-3",
                    div { class: "flex items-center justify-between gap-3 pt-2",
                        Heading { "Archived ({archived_count})" }
                        Button {
                            kind: button::Kind::Secondary,
                            size: button::Size::Small,
                            onclick: move |_| show_archived.toggle(),
                            if show_archived() { "Hide archived" } else { "Show archived" }
                        }
                    }
                    if show_archived() {
                        LedgerList {
                            ledgers: archived_ledgers,
                            active_id: None,
                            expanded_id: expanded_id(),
                            active_count,
                            on_toggle,
                            on_changed,
                            on_lifecycle: move |(tone, msg)| on_page_event.call((tone, msg, true)),
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn LedgerList(
    ledgers: Vec<LedgerDetails>,
    active_id: Option<Uuid>,
    expanded_id: Option<Uuid>,
    active_count: usize,
    on_toggle: EventHandler<Uuid>,
    on_changed: EventHandler<()>,
    on_lifecycle: EventHandler<(Tone, String)>,
) -> Element {
    rsx! {
        div { class: "flex flex-col gap-3",
            for details in ledgers {
                LedgerCard {
                    key: "{details.ledger.id}",
                    is_active: active_id == Some(details.ledger.id),
                    expanded: expanded_id == Some(details.ledger.id),
                    details,
                    active_count,
                    on_toggle,
                    on_changed,
                    on_lifecycle,
                }
            }
        }
    }
}

#[component]
fn LedgerCard(
    details: LedgerDetails,
    is_active: bool,
    expanded: bool,
    active_count: usize,
    on_toggle: EventHandler<Uuid>,
    on_changed: EventHandler<()>,
    on_lifecycle: EventHandler<(Tone, String)>,
) -> Element {
    let ledger = &details.ledger;
    let ledger_id = ledger.id;
    let is_shared = ledger.kind == LedgerKind::Shared;

    rsx! {
        section { class: "overflow-hidden rounded-card bg-s1",
            div { class: "flex items-center justify-between gap-3 px-4 py-4 tablet:px-6",
                button {
                    r#type: "button",
                    class: "flex min-w-0 flex-1 cursor-pointer items-center gap-3 rounded-sm text-left focus-visible:outline-2 focus-visible:outline-sun",
                    aria_expanded: "{expanded}",
                    onclick: move |_| on_toggle.call(ledger_id),
                    span {
                        class: "grid size-10 shrink-0 place-items-center rounded-lg bg-s2",
                        class: if is_shared { "text-lilac" } else { "text-t2" },
                        if is_shared {
                            Icon { class: "size-5", icon: LdUsers }
                        } else {
                            Icon { class: "size-5", icon: LdBookOpen }
                        }
                    }
                    span { class: "flex min-w-0 flex-1 flex-wrap items-center gap-2",
                        span { class: "truncate font-semibold text-t1", "{ledger.name}" }
                        Chip { tone: Tone::Neutral, "{ledger.base_currency}" }
                        Chip {
                            tone: if is_shared { Tone::Info } else { Tone::Neutral },
                            "{ledger.kind.label()}"
                        }
                        Chip { tone: Tone::Neutral, "{ledger.role.label()}" }
                        if is_active {
                            Chip { tone: Tone::Success, "Active" }
                        }
                        if ledger.archived {
                            Chip { tone: Tone::Warning, "Archived" }
                        }
                    }
                    Icon {
                        class: if expanded {
                            "size-5 shrink-0 rotate-180 text-t2 transition-transform ease-spring"
                        } else {
                            "size-5 shrink-0 text-t3 transition-transform ease-spring"
                        },
                        icon: LdChevronDown
                    }
                }

                if !ledger.archived {
                    ButtonLink {
                        to: Route::Dashboard { ledger_id },
                        kind: button::Kind::Secondary,
                        size: button::Size::Small,
                        "Open"
                    }
                }
            }

            if expanded {
                LedgerDetailPanel {
                    details,
                    active_count,
                    on_changed,
                    on_lifecycle,
                }
            }
        }
    }
}
