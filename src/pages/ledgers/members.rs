use super::{
    api::{
        invite_ledger_member, remove_ledger_member, revoke_ledger_invitation,
        update_ledger_member_role,
    },
    run_action,
};
use crate::{
    components::ui::{
        icon, Button, Chip, DetailSection, Field, Icon, IconButton, Input, Select, Tone,
    },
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
    busy: Signal<bool>,
    on_event: EventHandler<(Tone, String)>,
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
            on_event.call((Tone::Error, "Enter a username or email address.".into()));
            return;
        }
        let role = invite_role();
        run_action(busy, on_event, async move {
            match invite_ledger_member(ledger_id, identifier, role).await {
                Ok(_) => {
                    invite_identifier.set(String::new());
                    (Tone::Success, "Invitation sent.".into())
                }
                Err(err) => (Tone::Error, err.to_string()),
            }
        });
    };

    rsx! {
        DetailSection { title: "Members", aside: "{members.len()}",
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
                        on_updated: on_event,
                    }
                }
            }
        }

        if is_owner && !pending_invitations.is_empty() {
            DetailSection { title: "Pending invitations", aside: "{pending_invitations.len()}",
                ul { class: "divide-y divide-line rounded-md border border-line bg-s2",
                    for invite in pending_invitations {
                        {
                            let invite_id = invite.id;
                            let date = invite.created_at.format("%Y-%m-%d").to_string();
                            rsx! {
                                li {
                                    key: "{invite.id}",
                                    class: "flex items-center justify-between gap-2 px-3.5 py-2.5",
                                    div { class: "min-w-0",
                                        div { class: "flex flex-wrap items-center gap-2",
                                            span { class: "font-medium text-t1", "{invite.invited_username}" }
                                            Chip { tone: Tone::Info, "{invite.role.label()}" }
                                        }
                                        span { class: "text-xs text-t3", "Sent {date}" }
                                    }
                                    if writable_owner {
                                        IconButton {
                                            label: "Revoke invitation",
                                            disabled: busy(),
                                            onclick: move |_| {
                                                run_action(busy, on_event, async move {
                                                    match revoke_ledger_invitation(ledger_id, invite_id).await {
                                                        Ok(()) => (Tone::Info, "Invitation revoked.".into()),
                                                        Err(err) => (Tone::Error, err.to_string()),
                                                    }
                                                });
                                            },
                                            Icon { kind: icon::Kind::Close, class: "size-4.5" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if writable_owner {
            DetailSection { title: "Invite member",
                form { class: "flex flex-col gap-3", onsubmit: on_invite,
                    div { class: "grid gap-3 @sm:grid-cols-[1fr_9.5rem]",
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
                    }
                    Button {
                        class: "self-start",
                        r#type: "submit",
                        disabled: busy() || invite_identifier().trim().is_empty(),
                        "Send invite"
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
    busy: Signal<bool>,
    on_updated: EventHandler<(Tone, String)>,
) -> Element {
    let target_user_id = member.user_id;
    let is_self = target_user_id == current_user_id;
    let joined = member.joined_at.format("%Y-%m-%d").to_string();
    let can_change_role = writable_owner && !(is_self && sole_owner);

    rsx! {
        li { class: "flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5",
            div { class: "min-w-0",
                div { class: "flex flex-wrap items-center gap-2",
                    span { class: "font-medium text-t1", "{member.username}" }
                    if is_self {
                        Chip { tone: Tone::Success, "You" }
                    }
                }
                p { class: "truncate text-xs text-t3",
                    if let Some(email) = member.email.as_deref() {
                        "{email} · Joined {joined}"
                    } else {
                        "Joined {joined}"
                    }
                }
            }

            div { class: "flex shrink-0 items-center gap-1.5",
                if can_change_role {
                    Select {
                        class: "min-h-10 w-28 py-1 text-sm",
                        aria_label: "Role for {member.username}",
                        disabled: busy(),
                        onchange: move |v: String| {
                            let Ok(next_role) = v.parse::<LedgerRole>() else {
                                return;
                            };
                            if next_role == member.role {
                                return;
                            }
                            run_action(busy, on_updated, async move {
                                match update_ledger_member_role(ledger_id, target_user_id, next_role).await {
                                    Ok(()) => (Tone::Success, "Member role updated.".into()),
                                    Err(err) => (Tone::Error, err.to_string()),
                                }
                            });
                        },
                        RoleOptions { selected: member.role }
                    }
                } else {
                    Chip { tone: Tone::Neutral, "{member.role.label()}" }
                }

                if writable_owner && !is_self {
                    IconButton {
                        label: "Remove member",
                        class: "hover:text-neg",
                        disabled: busy(),
                        onclick: move |_| {
                            run_action(busy, on_updated, async move {
                                match remove_ledger_member(ledger_id, target_user_id).await {
                                    Ok(()) => (Tone::Success, "Member removed.".into()),
                                    Err(err) => (Tone::Error, err.to_string()),
                                }
                            });
                        },
                        Icon { kind: icon::Kind::Delete, class: "size-4.5" }
                    }
                }
            }
        }
    }
}
