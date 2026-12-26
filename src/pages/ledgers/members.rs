use super::api::{
    invite_ledger_member, remove_ledger_member, revoke_ledger_invitation,
    update_ledger_member_role,
};
use crate::{
    components::ui::{button, Button, Chip, Field, Input, Select, Tone},
    models::ledger::{LedgerInvitation, LedgerMember, LedgerRole},
};
use dioxus::prelude::*;
use uuid::Uuid;

#[component]
pub(super) fn MembersSection(
    ledger_id: Uuid,
    current_user_id: Uuid,
    is_owner: bool,
    writable_owner: bool,
    sole_owner: bool,
    members: Vec<LedgerMember>,
    pending_invitations: Vec<LedgerInvitation>,
    mut busy: Signal<bool>,
    on_event: EventHandler<(Tone, String, bool)>,
) -> Element {
    let mut invite_identifier = use_signal(String::new);
    let mut invite_role = use_signal(|| LedgerRole::Editor);

    let on_invite = move |event: Event<FormData>| {
        event.prevent_default();
        if !writable_owner || busy() {
            return;
        }
        let identifier = invite_identifier().trim().to_string();
        if identifier.is_empty() {
            on_event.call((
                Tone::Error,
                "Enter a username or email address.".into(),
                false,
            ));
            return;
        }
        let role = invite_role();
        busy.set(true);
        spawn(async move {
            let outcome = match invite_ledger_member(ledger_id, identifier, role).await {
                Ok(_) => {
                    invite_identifier.set(String::new());
                    (Tone::Success, "Invitation sent.".into(), false)
                }
                Err(err) => (Tone::Error, err.to_string(), false),
            };
            busy.set(false);
            on_event.call(outcome);
        });
    };

    rsx! {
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
                        sole_owner,
                        busy,
                        on_updated: move |(tone, msg)| on_event.call((tone, msg, true)),
                    }
                }
            }

            if is_owner && !pending_invitations.is_empty() {
                h4 { class: "pt-1 text-sm font-semibold text-t2",
                    "Pending invitations ({pending_invitations.len()})"
                }
                ul { class: "divide-y divide-line rounded-md border border-line bg-s2",
                    for invite in pending_invitations {
                        OutgoingInviteRow {
                            key: "{invite.id}",
                            ledger_id,
                            invite,
                            writable_owner,
                            busy,
                            on_revoked: move |(tone, msg)| on_event.call((tone, msg, false)),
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
}

#[component]
fn OutgoingInviteRow(
    ledger_id: Uuid,
    invite: LedgerInvitation,
    writable_owner: bool,
    mut busy: Signal<bool>,
    on_revoked: EventHandler<(Tone, String)>,
) -> Element {
    let date = invite.created_at.format("%Y-%m-%d").to_string();

    rsx! {
        li { class: "flex flex-wrap items-center justify-between gap-3 px-3.5 py-2.5",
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
                        busy.set(true);
                        spawn(async move {
                            let outcome = match revoke_ledger_invitation(ledger_id, invite.id).await {
                                Ok(()) => (Tone::Info, "Invitation revoked.".into()),
                                Err(err) => (Tone::Error, err.to_string()),
                            };
                            busy.set(false);
                            on_revoked.call(outcome);
                        });
                    },
                    "Revoke"
                }
            }
        }
    }
}

#[component]
fn RoleOptions(selected: LedgerRole) -> Element {
    rsx! {
        for role in [LedgerRole::Viewer, LedgerRole::Editor, LedgerRole::Owner] {
            option {
                value: Into::<&'static str>::into(role),
                selected: selected == role,
                "{role.label()}"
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
                                let outcome = match update_ledger_member_role(
                                    ledger_id,
                                    target_user_id,
                                    next_role,
                                )
                                .await
                                {
                                    Ok(()) => (Tone::Success, "Member role updated.".into()),
                                    Err(err) => (Tone::Error, err.to_string()),
                                };
                                busy.set(false);
                                on_updated.call(outcome);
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
                                let outcome =
                                    match remove_ledger_member(ledger_id, target_user_id).await {
                                        Ok(()) => (Tone::Success, "Member removed.".into()),
                                        Err(err) => (Tone::Error, err.to_string()),
                                    };
                                busy.set(false);
                                on_updated.call(outcome);
                            });
                        },
                        "Remove"
                    }
                }
            }
        }
    }
}
