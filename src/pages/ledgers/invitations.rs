use super::api::respond_ledger_invitation;
use crate::{
    components::ui::{button, Button, Card, Chip, Tone},
    models::ledger::LedgerInvitation,
};
use dioxus::prelude::*;
use uuid::Uuid;

#[component]
pub(super) fn PendingInvitationsCard(
    invitations: Vec<LedgerInvitation>,
    on_responded: EventHandler<(Tone, String)>,
) -> Element {
    let mut busy_id = use_signal(|| None::<Uuid>);

    let respond = use_callback(move |(invite_id, ledger_name, accept): (Uuid, String, bool)| {
        busy_id.set(Some(invite_id));
        spawn(async move {
            let result = respond_ledger_invitation(invite_id, accept).await;
            busy_id.set(None);
            let outcome = match result {
                Ok(Some(_)) if accept => (Tone::Success, format!("Joined ledger \"{ledger_name}\".")),
                Ok(Some(_)) => (Tone::Info, format!("Declined invitation to \"{ledger_name}\".")),
                Ok(None) => (Tone::Warning, "That invitation is no longer pending.".into()),
                Err(err) => (Tone::Error, err.to_string()),
            };
            on_responded.call(outcome);
        });
    });

    rsx! {
        Card { title: "Pending invitations",
            ul { class: "divide-y divide-line rounded-md border border-line bg-s2",
                for invite in invitations {
                    PendingInvitationRow {
                        key: "{invite.id}",
                        invite,
                        busy_id: busy_id(),
                        on_respond: respond,
                    }
                }
            }
        }
    }
}

#[component]
fn PendingInvitationRow(
    invite: LedgerInvitation,
    busy_id: Option<Uuid>,
    on_respond: EventHandler<(Uuid, String, bool)>,
) -> Element {
    let date = invite.created_at.format("%Y-%m-%d").to_string();
    let is_busy = busy_id == Some(invite.id);
    let accept_name = invite.ledger_name.clone();
    let decline_name = invite.ledger_name.clone();

    rsx! {
        li { class: "flex flex-wrap items-center justify-between gap-3 px-4 py-3",
            div { class: "min-w-0",
                div { class: "flex flex-wrap items-center gap-2",
                    span { class: "font-semibold text-t1", "{invite.ledger_name}" }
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
                    disabled: busy_id.is_some(),
                    onclick: move |_| on_respond.call((invite.id, accept_name.clone(), true)),
                    if is_busy { "Working..." } else { "Accept" }
                }
                Button {
                    kind: button::Kind::Secondary,
                    size: button::Size::Small,
                    disabled: busy_id.is_some(),
                    onclick: move |_| on_respond.call((invite.id, decline_name.clone(), false)),
                    "Decline"
                }
            }
        }
    }
}
