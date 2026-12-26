use crate::{
    components::{
        currency::input::CurrencyInput,
        ui::{
            button, Button, ButtonLink, Card, Chip, EmptyState, Field, Heading, Input, Notice,
            Page, PageHeader, Select, Tone,
        },
    },
    layouts::signed_in::use_active_ledger,
    models::{
        currency::DEFAULT_CURRENCY,
        ledger::{
            LedgerDetails, LedgerInvitation, LedgerKind, LedgerMember, LedgerRole, LedgerSummary,
        },
    },
    Route,
};
use dioxus::prelude::*;
use dioxus_free_icons::{
    icons::ld_icons::{LdArrowLeft, LdBookOpen, LdChevronDown, LdPlus, LdUsers},
    Icon,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LedgersOverview {
    pub ledgers: Vec<LedgerSummary>,
    pub pending_invitations: Vec<LedgerInvitation>,
}

#[get("/api/ledgers")]
pub async fn get_ledgers_overview() -> Result<LedgersOverview, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;
        let ledgers = storage.ledgers.list_for_user(user_id, true).await?;
        let pending_invitations = storage
            .ledgers
            .list_pending_invitations_for_user(user_id)
            .await?;
        return Ok(LedgersOverview {
            ledgers,
            pending_invitations,
        });
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[get("/api/ledgers/:ledger_id/details")]
pub async fn get_ledger_details(ledger_id: Uuid) -> Result<LedgerDetails, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) =
            crate::server::auth::require_ledger_role(ledger_id, LedgerRole::Viewer).await?;
        return storage
            .ledgers
            .find_details(access.user_id(), access.ledger_id())
            .await?
            .ok_or_else(|| ServerFnError::new("Ledger not found"));
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers")]
pub async fn create_ledger(
    name: String,
    kind: LedgerKind,
    base_currency: String,
) -> Result<LedgerSummary, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::storage::ledgers::NewLedger;

        let (storage, user_id) = crate::server::auth::auth_context().await?;
        return storage
            .ledgers
            .create(
                user_id,
                NewLedger {
                    name,
                    kind,
                    base_currency,
                },
            )
            .await
            .map_err(|err| ServerFnError::new(err.to_string()));
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/rename")]
pub async fn rename_ledger(ledger_id: Uuid, name: String) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) =
            crate::server::auth::require_writable_ledger(ledger_id, LedgerRole::Owner).await?;
        let updated = storage
            .ledgers
            .rename(access.ledger_id(), &name)
            .await
            .map_err(|err| ServerFnError::new(err.to_string()))?;
        if !updated {
            return Err(ServerFnError::new("Ledger not found"));
        }
        return Ok(());
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/currency")]
pub async fn update_ledger_currency(
    ledger_id: Uuid,
    currency: String,
) -> Result<String, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::currency::normalize_currency_code;

        let (storage, access) =
            crate::server::auth::require_writable_ledger(ledger_id, LedgerRole::Owner).await?;
        let normalized = normalize_currency_code(&currency)
            .ok_or_else(|| ServerFnError::new("Currency must be a 3-letter ISO code"))?;
        storage
            .ledgers
            .set_base_currency(access.ledger_id(), &normalized)
            .await
            .map_err(|err| ServerFnError::new(err.to_string()))?;
        return Ok(normalized);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/archived")]
pub async fn set_ledger_archived(ledger_id: Uuid, archived: bool) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) =
            crate::server::auth::require_ledger_role(ledger_id, LedgerRole::Owner).await?;
        storage
            .ledgers
            .set_archived(access.user_id(), access.ledger_id(), archived)
            .await
            .map_err(|err| ServerFnError::new(err.to_string()))?;
        return Ok(());
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledger-invitations/:invitation_id/respond")]
pub async fn respond_ledger_invitation(
    invitation_id: Uuid,
    accept: bool,
) -> Result<Option<Uuid>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = crate::server::auth::auth_context().await?;
        return storage
            .ledgers
            .respond_invitation(user_id, invitation_id, accept)
            .await
            .map_err(|err| ServerFnError::new(err.to_string()));
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/invitations")]
pub async fn invite_ledger_member(
    ledger_id: Uuid,
    identifier: String,
    role: LedgerRole,
) -> Result<Uuid, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) =
            crate::server::auth::require_writable_ledger(ledger_id, LedgerRole::Owner).await?;
        let trimmed = identifier.trim();
        if trimmed.is_empty() {
            return Err(ServerFnError::new("Enter a username or email address"));
        }
        let target = storage
            .users
            .find_by_identifier(trimmed)
            .await?
            .ok_or_else(|| {
                ServerFnError::new("No user found with that username or email address")
            })?;
        if target.id == access.user_id() {
            return Err(ServerFnError::new("You are already a member of this ledger"));
        }
        return storage
            .ledgers
            .invite(access.ledger_id(), access.user_id(), target.id, role)
            .await
            .map_err(|err| ServerFnError::new(err.to_string()));
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/invitations/:invitation_id/revoke")]
pub async fn revoke_ledger_invitation(
    ledger_id: Uuid,
    invitation_id: Uuid,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) =
            crate::server::auth::require_writable_ledger(ledger_id, LedgerRole::Owner).await?;
        let revoked = storage
            .ledgers
            .revoke_invitation(access.ledger_id(), invitation_id)
            .await?;
        if !revoked {
            return Err(ServerFnError::new("Invitation not found"));
        }
        return Ok(());
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/members/:target_user_id/role")]
pub async fn update_ledger_member_role(
    ledger_id: Uuid,
    target_user_id: Uuid,
    role: LedgerRole,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) =
            crate::server::auth::require_writable_ledger(ledger_id, LedgerRole::Owner).await?;
        storage
            .ledgers
            .set_member_role(access.ledger_id(), target_user_id, role)
            .await
            .map_err(|err| ServerFnError::new(err.to_string()))?;
        return Ok(());
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/members/:target_user_id/remove")]
pub async fn remove_ledger_member(
    ledger_id: Uuid,
    target_user_id: Uuid,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) =
            crate::server::auth::require_ledger_role(ledger_id, LedgerRole::Viewer).await?;
        let self_leave = target_user_id == access.user_id();
        if !self_leave {
            if !access.role().is_owner() {
                return Err(ServerFnError::from(HttpError::new(
                    StatusCode::FORBIDDEN,
                    "Only ledger owners can remove other members",
                )));
            }
            if access.is_archived() {
                return Err(ServerFnError::from(HttpError::new(
                    StatusCode::FORBIDDEN,
                    "This ledger is archived and read-only",
                )));
            }
        } else if !access.is_archived() {
            let active_ledgers = storage
                .ledgers
                .list_for_user(access.user_id(), false)
                .await?;
            if active_ledgers.len() <= 1 {
                return Err(ServerFnError::new(
                    "You must keep at least one active ledger",
                ));
            }
        }
        storage
            .ledgers
            .remove_member(access.ledger_id(), target_user_id)
            .await
            .map_err(|err| ServerFnError::new(err.to_string()))?;
        return Ok(());
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[component]
pub fn LedgersSettings() -> Element {
    let active_ledger = use_active_ledger();
    let mut overview_resource = use_server_future(get_ledgers_overview)?;
    let mut show_create = use_signal(|| false);
    let mut show_archived = use_signal(|| false);
    let mut expanded_id = use_signal(|| None::<Uuid>);
    let mut page_status = use_signal(|| None::<(Tone, String)>);

    let on_changed = move |()| {
        overview_resource.restart();
        active_ledger.refresh();
    };

    let on_page_event = use_callback(move |(tone, message, collapse): (Tone, String, bool)| {
        if collapse {
            expanded_id.set(None);
        }
        page_status.set(Some((tone, message)));
        overview_resource.restart();
        active_ledger.refresh();
    });

    let on_created = move |created: LedgerSummary| {
        show_create.set(false);
        expanded_id.set(Some(created.id));
        page_status.set(Some((
            Tone::Success,
            format!("Created ledger \"{}\".", created.name),
        )));
        overview_resource.restart();
        active_ledger.refresh();
    };

    let on_toggle = move |id: Uuid| {
        if expanded_id() == Some(id) {
            expanded_id.set(None);
        } else {
            expanded_id.set(Some(id));
        }
    };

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

            match overview_resource() {
                None => rsx! {
                    Notice { "Loading ledgers..." }
                },
                Some(Err(err)) => rsx! {
                    Notice { tone: Tone::Error, "Failed to load ledgers: {err}" }
                },
                Some(Ok(overview)) => {
                    let (archived_ledgers, active_ledgers): (Vec<_>, Vec<_>) =
                        overview.ledgers.into_iter().partition(|l| l.archived);
                    let active_count = active_ledgers.len();
                    let archived_count = archived_ledgers.len();

                    rsx! {
                        if !overview.pending_invitations.is_empty() {
                            PendingInvitationsCard {
                                invitations: overview.pending_invitations,
                                on_responded: move |(tone, msg): (Tone, String)| {
                                    on_page_event.call((tone, msg, false));
                                },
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
                            div { class: "flex flex-col gap-3",
                                for ledger in active_ledgers {
                                    {
                                        let ledger_id = ledger.id;
                                        rsx! {
                                            LedgerCard {
                                                key: "{ledger_id}",
                                                ledger,
                                                is_active: ledger_id == active_ledger.active_id(),
                                                expanded: expanded_id() == Some(ledger_id),
                                                active_count,
                                                on_toggle,
                                                on_changed,
                                                on_lifecycle: move |(tone, msg)| {
                                                    on_page_event.call((tone, msg, true));
                                                },
                                            }
                                        }
                                    }
                                }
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
                                        if show_archived() {
                                            "Hide archived"
                                        } else {
                                            "Show archived"
                                        }
                                    }
                                }
                                if show_archived() {
                                    for ledger in archived_ledgers {
                                        {
                                            let ledger_id = ledger.id;
                                            rsx! {
                                                LedgerCard {
                                                    key: "{ledger_id}",
                                                    ledger,
                                                    is_active: false,
                                                    expanded: expanded_id() == Some(ledger_id),
                                                    active_count,
                                                    on_toggle,
                                                    on_changed,
                                                    on_lifecycle: move |(tone, msg)| {
                                                        on_page_event.call((tone, msg, true));
                                                    },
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
        Card { title: "Create ledger",
            if let Some(err) = error() {
                Notice { tone: Tone::Error, "{err}" }
            }

            form { class: "flex flex-col gap-4", onsubmit: on_submit,
                div { class: "grid gap-4 tablet:grid-cols-3",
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
                                {
                                    let val: &'static str = option_kind.into();
                                    rsx! {
                                        option {
                                            value: val,
                                            selected: kind() == option_kind,
                                            "{option_kind.label()}"
                                        }
                                    }
                                }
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
                }

                p { class: "text-sm text-t3",
                    if kind() == LedgerKind::Shared {
                        "Shared ledgers let you invite other users with Viewer, Editor, or Owner access."
                    } else {
                        "Personal ledgers are private to your account."
                    }
                }

                div { class: "flex flex-wrap items-center gap-2",
                    Button {
                        r#type: "submit",
                        disabled: submitting() || name().trim().is_empty(),
                        if submitting() { "Creating..." } else { "Create ledger" }
                    }
                    Button {
                        kind: button::Kind::Secondary,
                        disabled: submitting(),
                        onclick: move |_| on_cancel.call(()),
                        "Cancel"
                    }
                }
            }
        }
    }
}

#[component]
fn PendingInvitationsCard(
    invitations: Vec<LedgerInvitation>,
    on_responded: EventHandler<(Tone, String)>,
) -> Element {
    let mut busy_id = use_signal(|| None::<Uuid>);

    let respond = use_callback(move |(invite_id, ledger_name, accept): (Uuid, String, bool)| {
        busy_id.set(Some(invite_id));
        spawn(async move {
            let result = respond_ledger_invitation(invite_id, accept).await;
            busy_id.set(None);
            match result {
                Ok(Some(_)) if accept => on_responded.call((
                    Tone::Success,
                    format!("Joined ledger \"{ledger_name}\"."),
                )),
                Ok(Some(_)) => on_responded.call((
                    Tone::Info,
                    format!("Declined invitation to \"{ledger_name}\"."),
                )),
                Ok(None) => on_responded.call((
                    Tone::Warning,
                    "That invitation is no longer pending.".to_string(),
                )),
                Err(err) => on_responded.call((Tone::Error, err.to_string())),
            }
        });
    });

    rsx! {
        Card { title: "Pending invitations",
            ul { class: "divide-y divide-line rounded-md border border-line bg-s2",
                for invite in invitations {
                    {
                        let invite_id = invite.id;
                        let ledger_name = invite.ledger_name.clone();
                        let is_busy = busy_id() == Some(invite_id);
                        let date = invite.created_at.format("%Y-%m-%d").to_string();
                        let accept_name = ledger_name.clone();
                        let decline_name = ledger_name.clone();

                        rsx! {
                            li {
                                key: "{invite_id}",
                                class: "flex flex-wrap items-center justify-between gap-3 px-4 py-3",
                                div { class: "min-w-0",
                                    div { class: "flex flex-wrap items-center gap-2",
                                        span { class: "font-semibold text-t1", "{ledger_name}" }
                                        Chip { tone: Tone::Neutral, "{invite.ledger_currency}" }
                                        Chip { tone: Tone::Info, "{invite.role.label()}" }
                                    }
                                    p { class: "mt-1 text-sm text-t3",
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
                                        disabled: busy_id().is_some(),
                                        onclick: move |_| respond.call((invite_id, accept_name.clone(), true)),
                                        if is_busy { "Working..." } else { "Accept" }
                                    }
                                    Button {
                                        kind: button::Kind::Secondary,
                                        size: button::Size::Small,
                                        disabled: busy_id().is_some(),
                                        onclick: move |_| respond.call((invite_id, decline_name.clone(), false)),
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
fn LedgerCard(
    ledger: LedgerSummary,
    is_active: bool,
    expanded: bool,
    active_count: usize,
    on_toggle: EventHandler<Uuid>,
    on_changed: EventHandler<()>,
    on_lifecycle: EventHandler<(Tone, String)>,
) -> Element {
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
                    div { class: "min-w-0 flex-1",
                        div { class: "flex flex-wrap items-center gap-2",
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
                    ledger_id,
                    active_count,
                    on_changed,
                    on_lifecycle,
                }
            }
        }
    }
}

#[component]
fn LedgerDetailPanel(
    ledger_id: Uuid,
    active_count: usize,
    on_changed: EventHandler<()>,
    on_lifecycle: EventHandler<(Tone, String)>,
) -> Element {
    let active_ledger = use_active_ledger();
    let current_user_id = active_ledger.user_id();
    let mut details_resource = use_server_future(use_reactive!(|ledger_id| {
        get_ledger_details(ledger_id)
    }))?;

    let mut name_input = use_signal(String::new);
    let mut currency_input = use_signal(String::new);
    let mut synced_pair = use_signal(|| None::<(String, String)>);
    let mut invite_identifier = use_signal(String::new);
    let mut invite_role = use_signal(|| LedgerRole::Editor);
    let mut busy = use_signal(|| false);
    let mut status = use_signal(|| None::<(Tone, String)>);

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

    let pair = (
        details.ledger.name.clone(),
        details.ledger.base_currency.clone(),
    );
    if synced_pair.peek().as_ref() != Some(&pair) {
        name_input.set(pair.0.clone());
        currency_input.set(pair.1.clone());
        synced_pair.set(Some(pair));
    }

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

    let on_invite = move |event: Event<FormData>| {
        event.prevent_default();
        if !writable_owner || !is_shared || busy() {
            return;
        }
        let identifier = invite_identifier().trim().to_string();
        if identifier.is_empty() {
            status.set(Some((
                Tone::Error,
                "Enter a username or email address.".into(),
            )));
            return;
        }
        let role = invite_role();
        status.set(None);
        busy.set(true);
        spawn(async move {
            match invite_ledger_member(ledger_id, identifier, role).await {
                Ok(_) => {
                    invite_identifier.set(String::new());
                    status.set(Some((Tone::Success, "Invitation sent.".into())));
                    details_resource.restart();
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
                div { class: "flex flex-col gap-3 border-t border-line pt-4",
                    h3 { class: "text-sm font-semibold text-t2", "Members ({members.len()})" }
                    ul { class: "divide-y divide-line rounded-md border border-line bg-s2",
                        for member in members {
                            MemberRow {
                                key: "{member.user_id}",
                                ledger_id,
                                member,
                                current_user_id,
                                writable_owner,
                                sole_owner: is_sole_owner,
                                busy,
                                on_updated: move |(tone, msg)| {
                                    status.set(Some((tone, msg)));
                                    details_resource.restart();
                                    on_changed.call(());
                                },
                            }
                        }
                    }

                    if is_owner && !pending_invitations.is_empty() {
                        h4 { class: "pt-1 text-sm font-semibold text-t2",
                            "Pending invitations ({pending_invitations.len()})"
                        }
                        ul { class: "divide-y divide-line rounded-md border border-line bg-s2",
                            for invite in pending_invitations {
                                {
                                    let invite_id = invite.id;
                                    let date = invite.created_at.format("%Y-%m-%d").to_string();
                                    rsx! {
                                        li {
                                            key: "{invite_id}",
                                            class: "flex flex-wrap items-center justify-between gap-3 px-3.5 py-2.5",
                                            div { class: "min-w-0",
                                                div { class: "flex flex-wrap items-center gap-2",
                                                    span { class: "font-medium text-t1", "{invite.invited_username}" }
                                                    Chip { tone: Tone::Info, "{invite.role.label()}" }
                                                }
                                                span { class: "text-xs text-t3", "Sent {date}" }
                                            }
                                            if writable_owner {
                                                Button {
                                                    kind: button::Kind::Secondary,
                                                    size: button::Size::Small,
                                                    disabled: busy(),
                                                    onclick: move |_| {
                                                        status.set(None);
                                                        busy.set(true);
                                                        spawn(async move {
                                                            match revoke_ledger_invitation(ledger_id, invite_id).await {
                                                                Ok(()) => {
                                                                    status.set(Some((Tone::Info, "Invitation revoked.".into())));
                                                                    details_resource.restart();
                                                                }
                                                                Err(err) => status.set(Some((Tone::Error, err.to_string()))),
                                                            }
                                                            busy.set(false);
                                                        });
                                                    },
                                                    "Revoke"
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if writable_owner {
                        form {
                            class: "flex flex-col gap-3 rounded-md border border-line bg-s2 p-3.5",
                            onsubmit: on_invite,
                            h4 { class: "text-sm font-semibold text-t2", "Invite member" }
                            div { class: "grid gap-3 tablet:grid-cols-[1fr_11rem_auto] tablet:items-end",
                                Field { label: "Username or email", r#for: format!("invite-id-{ledger_id}"),
                                    Input {
                                        id: format!("invite-id-{ledger_id}"),
                                        placeholder: "alice or alice@example.com",
                                        disabled: busy(),
                                        value: invite_identifier(),
                                        oninput: move |v| invite_identifier.set(v),
                                    }
                                }
                                Field { label: "Role", r#for: format!("invite-role-{ledger_id}"),
                                    Select {
                                        id: format!("invite-role-{ledger_id}"),
                                        disabled: busy(),
                                        onchange: move |v: String| {
                                            if let Ok(role) = v.parse::<LedgerRole>() {
                                                invite_role.set(role);
                                            }
                                        },
                                        RoleOptions { selected: invite_role() }
                                    }
                                }
                                Button {
                                    r#type: "submit",
                                    disabled: busy() || invite_identifier().trim().is_empty(),
                                    "Send invite"
                                }
                            }
                        }
                    }
                }
            }

            if is_owner || is_shared {
                div { class: "flex flex-wrap items-center justify-between gap-3 border-t border-line pt-4",
                    div { class: "flex flex-wrap items-center gap-2",
                        if is_owner {
                            Button {
                                kind: if ledger.archived {
                                    button::Kind::Secondary
                                } else {
                                    button::Kind::Warning
                                },
                                size: button::Size::Small,
                                disabled: busy() || !can_archive,
                                onclick: move |_| {
                                    let name = archive_name.clone();
                                    status.set(None);
                                    busy.set(true);
                                    spawn(async move {
                                        match set_ledger_archived(ledger_id, next_archived).await {
                                            Ok(()) => {
                                                let msg = if next_archived {
                                                    format!("Archived ledger \"{name}\".")
                                                } else {
                                                    format!("Restored ledger \"{name}\".")
                                                };
                                                on_lifecycle.call((Tone::Success, msg));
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

#[component]
fn RoleOptions(selected: LedgerRole) -> Element {
    rsx! {
        for role in [LedgerRole::Viewer, LedgerRole::Editor, LedgerRole::Owner] {
            {
                let value: &'static str = role.into();
                rsx! {
                    option { value, selected: selected == role, "{role.label()}" }
                }
            }
        }
    }
}

#[component]
fn MemberRow(
    ledger_id: Uuid,
    member: LedgerMember,
    current_user_id: Uuid,
    writable_owner: bool,
    sole_owner: bool,
    mut busy: Signal<bool>,
    on_updated: EventHandler<(Tone, String)>,
) -> Element {
    let target_user_id = member.user_id;
    let is_self = target_user_id == current_user_id;
    let joined = member.joined_at.format("%Y-%m-%d").to_string();
    let can_change_role = writable_owner && !(is_self && sole_owner);

    rsx! {
        li { class: "flex flex-wrap items-center justify-between gap-3 px-3.5 py-2.5",
            div { class: "min-w-0",
                div { class: "flex flex-wrap items-center gap-2",
                    span { class: "font-medium text-t1", "{member.username}" }
                    if is_self {
                        Chip { tone: Tone::Success, "You" }
                    }
                }
                p { class: "truncate text-xs text-t3", "{member.email} · Joined {joined}" }
            }

            div { class: "flex shrink-0 items-center gap-2",
                if can_change_role {
                    Select {
                        class: "min-h-10 w-30 py-1 text-sm",
                        aria_label: "Role for {member.username}",
                        disabled: busy(),
                        onchange: move |v: String| {
                            let Ok(next_role) = v.parse::<LedgerRole>() else {
                                return;
                            };
                            if next_role == member.role {
                                return;
                            }
                            busy.set(true);
                            spawn(async move {
                                match update_ledger_member_role(ledger_id, target_user_id, next_role).await {
                                    Ok(()) => on_updated.call((
                                        Tone::Success,
                                        "Member role updated.".into(),
                                    )),
                                    Err(err) => on_updated.call((Tone::Error, err.to_string())),
                                }
                                busy.set(false);
                            });
                        },
                        RoleOptions { selected: member.role }
                    }
                } else {
                    Chip { tone: Tone::Neutral, "{member.role.label()}" }
                }

                if writable_owner && !is_self {
                    Button {
                        kind: button::Kind::Danger,
                        size: button::Size::Small,
                        disabled: busy(),
                        onclick: move |_| {
                            busy.set(true);
                            spawn(async move {
                                match remove_ledger_member(ledger_id, target_user_id).await {
                                    Ok(()) => on_updated.call((
                                        Tone::Success,
                                        "Member removed.".into(),
                                    )),
                                    Err(err) => on_updated.call((Tone::Error, err.to_string())),
                                }
                                busy.set(false);
                            });
                        },
                        "Remove"
                    }
                }
            }
        }
    }
}
