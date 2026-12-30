use std::collections::BTreeSet;

use crate::components::mcp::{
    ledger_label, AgentName, AreaPermissions, LedgerChoices, Permissions,
};
use crate::components::ui::{button, icon, Button, Card, Heading, Icon, Notice, Tone};
use crate::models::{
    ledger::LedgerSummary,
    mcp::{AccessChange, Scopes},
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Settings {
    endpoint: String,
    connections: Vec<Connection>,
    ledgers: Vec<LedgerSummary>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Connection {
    id: Uuid,
    name: String,
    title: String,
    current_origin: bool,
    version: i32,
    scopes: Scopes,
    ledgers: BTreeSet<Uuid>,
}

#[cfg(feature = "server")]
fn default_title(redirect: &str) -> String {
    let url = reqwest::Url::parse(redirect).ok();
    match url.as_ref().and_then(reqwest::Url::host_str) {
        Some("127.0.0.1" | "[::1]" | "localhost") => "Local agent".into(),
        Some(host) => host.to_owned(),
        None => "Unnamed agent".into(),
    }
}

#[get("/api/mcp/settings")]
async fn settings() -> Result<Option<Settings>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::components::mcp::distinguish_names;
        use crate::server::{auth, mcp::Endpoint};
        use dioxus::prelude::dioxus_fullstack::FullstackContext;
        let Some(endpoint) =
            FullstackContext::current().and_then(|ctx| ctx.extension::<Endpoint>())
        else {
            return Ok(None);
        };
        let (db, user) = auth::auth_context().await?;
        let grants = db.mcp.connections(user).await?;
        let resource = endpoint.resource();
        let mut ledgers = db.ledgers.list_for_user(user, true).await?;
        distinguish_names(
            ledgers
                .iter_mut()
                .filter(|l| !l.archived)
                .map(|l| &mut l.name),
        );
        let mut connections: Vec<_> = grants
            .into_iter()
            .map(|grant| Connection {
                id: grant.id,
                current_origin: grant.resource == resource,
                title: if grant.name.is_empty() {
                    default_title(&grant.redirect)
                } else {
                    grant.name.clone()
                },
                name: grant.name,
                version: grant.version,
                scopes: grant.scopes,
                ledgers: grant.ledgers.into_iter().collect(),
            })
            .collect();
        distinguish_names(connections.iter_mut().map(|c| &mut c.title));
        ledgers.retain(|l| !l.archived || connections.iter().any(|c| c.ledgers.contains(&l.id)));
        Ok(Some(Settings {
            endpoint: resource,
            connections,
            ledgers,
        }))
    }
    #[cfg(not(feature = "server"))]
    Ok(None)
}

#[post("/api/mcp/access")]
async fn update_access(change: AccessChange) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::{auth, mcp::Endpoint};
        use crate::storage::StorageError;
        use dioxus::prelude::dioxus_fullstack::FullstackContext;
        let ctx =
            FullstackContext::current().ok_or_else(|| ServerFnError::new("Missing request"))?;
        let endpoint = ctx
            .extension::<Endpoint>()
            .ok_or_else(|| HttpError::new(StatusCode::NOT_FOUND, "MCP is disabled"))?;
        endpoint
            .same_origin(&ctx.parts_mut().headers)
            .map_err(|status| HttpError::new(status, "Invalid origin"))?;
        let (db, user) = auth::auth_context().await?;
        return db
            .mcp
            .update_access(user, endpoint.resource(), change)
            .await
            .map_err(|error| match error {
                StorageError::Conflict(message) => {
                    HttpError::new(StatusCode::CONFLICT, message).into()
                }
                _ => ServerFnError::new("Could not save access. Try again."),
            });
    }
    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[component]
pub(super) fn Agents() -> Element {
    let mut resource = match use_loader(settings) {
        Ok(loader) => loader,
        Err(dioxus_fullstack::Loading::Failed(_)) => {
            return rsx! { Notice { tone: Tone::Error, "Could not load connected agents." } }
        }
        Err(pending) => return Err(pending.into()),
    };
    let mut editing = use_signal(|| None::<Uuid>);
    let mut saved = use_signal(|| None::<Uuid>);
    let Some(settings) = resource() else {
        return rsx! {};
    };
    rsx! {
        Card {
            div { id: "agents", class: "flex scroll-mt-8 flex-col gap-2",
                Heading { "Agents" }
                p { class: "text-t2", "Add this address to your agent’s MCP settings, then choose which ledgers and areas to share. Write access lets an agent make changes without further approval." }
                code { class: "self-start select-all rounded-sm bg-page px-3 py-2 text-sm text-lilac wrap-anywhere max-w-full", "{settings.endpoint}" }
            }
            if settings.connections.is_empty() {
                p { class: "text-sm text-t3", "No agents connected." }
            }
            for connection in settings.connections {
                div { key: "{connection.id}",
                    class: "flex min-w-0 flex-col gap-3 rounded-md border border-line bg-s2 p-4",
                    div { class: "flex flex-wrap items-center justify-between gap-3",
                        h3 { class: "flex min-w-0 flex-1 basis-64 items-start gap-2.5 text-lg font-semibold wrap-anywhere",
                            Icon { kind: icon::Kind::Link, class: "size-5 mt-1 text-lilac" }
                            bdi { class: "min-w-0", "{connection.title}" }
                        }
                        if editing() != Some(connection.id) {
                            div { class: "flex flex-wrap gap-2",
                                if connection.current_origin {
                                    Button { kind: button::Kind::Neutral, size: button::Size::Small,
                                        aria_label: "Edit access for {connection.title}",
                                        disabled: editing().is_some(),
                                        onclick: move |_| {
                                            saved.set(None);
                                            editing.set(Some(connection.id));
                                        },
                                        Icon { kind: icon::Kind::Edit, class: "size-4" }
                                        "Edit access"
                                    }
                                }
                                form { method: "post", action: "/customize/mcp/revoke",
                                    input { r#type: "hidden", name: "revoke", value: "{connection.id}" }
                                    Button { kind: button::Kind::Danger, size: button::Size::Small, r#type: "submit",
                                        aria_label: "Revoke access for {connection.title}", "Revoke access"
                                    }
                                }
                            }
                        }
                    }
                    if editing() == Some(connection.id) {
                        AccessEditor {
                            initial: AccessChange {
                                id: connection.id,
                                name: connection.name,
                                version: connection.version,
                                ledgers: connection.ledgers,
                                scopes: connection.scopes,
                            },
                            ledgers: settings.ledgers.clone(),
                            oncancel: move |_| editing.set(None),
                            onsaved: move |_| {
                                saved.set(Some(connection.id));
                                editing.set(None);
                                resource.restart();
                            },
                        }
                    } else {
                        if !connection.current_origin {
                            p { class: "text-sm text-t3", "This connection uses a previous MCP address and can only be revoked." }
                        }
                        if saved() == Some(connection.id) {
                            p { role: "status", class: "text-sm text-pos", "Connection updated." }
                        }
                        {shared_ledgers(&connection, &settings.ledgers)}
                        AreaPermissions { permissions: Permissions::Granted(connection.scopes) }
                    }
                }
            }
        }
    }
}

fn shared_ledgers(connection: &Connection, ledgers: &[LedgerSummary]) -> Element {
    let shared: Vec<_> = ledgers
        .iter()
        .filter(|l| connection.ledgers.contains(&l.id))
        .collect();
    let unavailable = connection.ledgers.len() - shared.len();
    rsx! {
        div { class: "flex flex-col gap-2",
            h4 { class: "font-semibold", "Shared ledgers" }
            ul { class: "@container divide-y divide-line rounded-sm bg-s1 px-3", aria_label: "Shared ledgers",
                for ledger in shared {
                    li { key: "{ledger.id}", class: "flex min-h-12 items-center justify-between gap-3 py-2",
                        {ledger_label(ledger)}
                        if !connection.current_origin {
                            span { class: "shrink-0 text-sm text-t3", "Inactive" }
                        } else if connection.scopes.can_write() && ledger.can_write() {
                            span { class: "shrink-0 text-sm font-medium text-sun", "Writes enabled" }
                        } else {
                            span { class: "shrink-0 text-sm font-medium text-pos", "Read only" }
                        }
                    }
                }
                if unavailable > 0 {
                    li { class: "py-3 text-sm text-t3",
                        if unavailable == 1 { "1 unavailable ledger" } else { "{unavailable} unavailable ledgers" }
                    }
                }
            }
        }
    }
}

#[component]
fn AccessEditor(
    initial: AccessChange,
    ledgers: Vec<LedgerSummary>,
    oncancel: EventHandler<()>,
    onsaved: EventHandler<()>,
) -> Element {
    let mut ledgers: Vec<_> = ledgers
        .into_iter()
        .filter(|l| !l.archived || initial.ledgers.contains(&l.id))
        .collect();
    ledgers.sort_by_key(|l| !initial.ledgers.contains(&l.id));
    let mut draft = use_signal(|| {
        let mut draft = initial.clone();
        draft
            .ledgers
            .retain(|id| ledgers.iter().any(|l| l.id == *id));
        draft
    });
    let mut saving = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);
    let selection = draft.read();
    let unavailable = initial
        .ledgers
        .iter()
        .any(|id| !ledgers.iter().any(|l| l.id == *id));
    let invalid = selection.validation_error().or_else(|| {
        (selection.scopes.can_write()
            && ledgers
                .iter()
                .any(|l| selection.ledgers.contains(&l.id) && !l.role.can_edit()))
        .then_some("To grant Write access, deselect read-only ledgers.")
    });
    let disabled = saving() || invalid.is_some() || *selection == initial;
    rsx! {
        form {
            class: "flex flex-col gap-4",
            onsubmit: move |event| {
                event.prevent_default();
                if disabled || saving() { return; }
                saving.set(true);
                error.set(None);
                spawn(async move {
                    match update_access(draft()).await {
                        Ok(()) => onsaved.call(()),
                        Err(ServerFnError::ServerError { message, code: 409, .. }) => error.set(Some(message)),
                        Err(_) => error.set(Some("Could not save access. Reload Customize and try again.".into())),
                    }
                    saving.set(false);
                });
            },
            fieldset { disabled: saving(), class: "flex min-w-0 flex-col gap-4",
                AgentName {
                    value: selection.name.clone(),
                    oninput: move |name| draft.write().name = name,
                }
                fieldset { class: "min-w-0",
                    legend { class: "mb-2 w-full",
                        span { class: "flex items-baseline justify-between gap-2",
                            span { class: "font-semibold", "Ledgers to share" }
                            span { class: "text-sm text-t3", "{selection.ledgers.len()} selected" }
                        }
                    }
                    if unavailable {
                        Notice { tone: Tone::Warning, "Unavailable ledgers will be removed when you save." }
                    }
                    LedgerChoices {
                        ledgers,
                        selected: selection.ledgers.clone(),
                        ontoggle: move |id| {
                            let mut change = draft.write();
                            if !change.ledgers.remove(&id) { change.ledgers.insert(id); }
                        },
                    }
                }
                AreaPermissions { permissions: Permissions::Edit(draft) }
                if !selection.scopes.contains(crate::models::mcp::Scope::Ledgers) {
                    p { class: "text-sm text-t3", "Enable Ledger list so the agent can find shared ledgers by name." }
                }
                if let Some(message) = invalid {
                    p { role: "status", class: "text-sm text-sun", "{message}" }
                }
                if let Some(message) = error() {
                    Notice { tone: Tone::Error, "{message}" }
                }
                div { class: "flex flex-wrap justify-end gap-3",
                    Button { kind: button::Kind::Neutral, onclick: move |_| oncancel.call(()), "Cancel" }
                    Button { r#type: "submit", disabled, if saving() { "Saving…" } else { "Save changes" } }
                }
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
#[test]
fn editor_preselects_the_grant_and_offers_every_area() {
    use crate::models::ledger::{LedgerKind, LedgerRole};

    let ledger = LedgerSummary {
        id: Uuid::new_v4(),
        name: "Household".into(),
        kind: LedgerKind::Shared,
        base_currency: "SEK".into(),
        role: LedgerRole::Owner,
        archived: false,
        currency_locked: false,
    };
    let other = LedgerSummary {
        id: Uuid::new_v4(),
        ..ledger.clone()
    };
    let selected = ledger.id;
    let available = other.id;
    let initial = AccessChange {
        name: "Budget assistant".into(),
        id: Uuid::new_v4(),
        version: 3,
        ledgers: [selected].into(),
        scopes: Scopes::parse("accounts:read transactions:read transactions:write").unwrap(),
    };
    let mut dom = VirtualDom::new_with_props(
        |(initial, ledgers): (AccessChange, Vec<LedgerSummary>)| {
            rsx! {
                AccessEditor {
                    initial,
                    ledgers,
                    oncancel: move |_| {},
                    onsaved: move |_| {},
                }
            }
        },
        (initial, vec![other, ledger]),
    );
    dom.rebuild_in_place();
    let html = dioxus::ssr::render(&dom);
    let checked = |value: &str| {
        html.split("<input").skip(1).any(|s| {
            let input = s.split('>').next().unwrap();
            input.contains(&format!("value=\"{value}\"")) && input.contains("checked=")
        })
    };
    assert!(html.contains("value=\"Budget assistant\""));
    assert!(!html.contains(&format!(">{selected}<")));
    assert!(html.find("Ledgers to share").unwrap() < html.find("Permissions").unwrap());
    assert!(html.contains("1 selected"));
    assert!(html.find(&selected.to_string()).unwrap() < html.find(&available.to_string()).unwrap());
    assert!(checked(&selected.to_string()));
    assert!(!checked(&available.to_string()));
    assert!(checked("accounts:read"));
    assert!(checked("transactions:read transactions:write"));
    assert!(!checked("bank_imports:read"));
    assert_eq!(html.matches("role=\"radiogroup\"").count(), 4);
    assert_eq!(html.matches(">Write<").count(), 3);
    assert!(html.contains(">Save changes<") && html.contains(">Cancel<"));
}
