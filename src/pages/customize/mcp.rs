use crate::components::mcp::{AreaPermissions, Permissions};
use crate::components::ui::{button, icon, Button, Card, Heading, Icon, Notice, Tone};
use crate::models::mcp::Scopes;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Serialize, Deserialize)]
struct Settings {
    endpoint: String,
    connections: Vec<Connection>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Connection {
    id: Uuid,
    client: Uuid,
    scopes: Scopes,
    callback: String,
    ledgers: Vec<(Uuid, String)>,
}

#[get("/api/mcp/settings")]
async fn settings() -> Result<Option<Settings>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::{auth, mcp::Endpoint};
        use dioxus::prelude::dioxus_fullstack::FullstackContext;
        let Some(Endpoint(endpoint)) =
            FullstackContext::current().and_then(|ctx| ctx.extension::<Endpoint>())
        else {
            return Ok(None);
        };
        let (db, user) = auth::auth_context().await?;
        let grants = db.mcp.connections(user).await?;
        let ledgers = db.ledgers.list_for_user(user, true).await?;
        let connections = grants
            .into_iter()
            .map(|grant| {
                let mut shared: Vec<_> = grant
                    .ledgers
                    .into_iter()
                    .map(|id| {
                        let name = ledgers
                            .iter()
                            .find(|l| l.id == id)
                            .map(|l| {
                                let effective = if grant.scopes.can_write() && l.can_write() {
                                    "Writes enabled"
                                } else {
                                    "Read only"
                                };
                                format!("{} · {} · {effective}", l.name, l.base_currency)
                            })
                            .unwrap_or_else(|| "Ledger unavailable".into());
                        (id, name)
                    })
                    .collect();
                shared.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
                Connection {
                    id: grant.id,
                    client: grant.client,
                    scopes: grant.scopes,
                    callback: grant.redirect,
                    ledgers: shared,
                }
            })
            .collect();
        Ok(Some(Settings {
            endpoint,
            connections,
        }))
    }
    #[cfg(not(feature = "server"))]
    Ok(None)
}

#[component]
pub(super) fn Agents() -> Element {
    let resource = use_server_future(settings)?;
    let settings = match resource() {
        Some(Ok(Some(settings))) => settings,
        Some(Err(_)) => {
            return rsx! { Notice { tone: Tone::Error, "Could not load connected agents." } }
        }
        _ => return rsx! {},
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
                form { key: "{connection.id}", method: "post", action: "/customize/mcp/revoke",
                    class: "flex min-w-0 flex-col gap-3 rounded-md border border-line bg-s2 p-4",
                    input { r#type: "hidden", name: "revoke", value: "{connection.id}" }
                    div { class: "flex flex-wrap items-center justify-between gap-3",
                        div { class: "flex min-w-0 flex-1 basis-64 items-start gap-3 wrap-anywhere",
                            Icon { kind: icon::Kind::Link, class: "size-5 mt-0.5 text-lilac" }
                            div { class: "min-w-0",
                                p { class: "font-semibold", dir: "ltr", "{connection.callback}" }
                                p { class: "text-xs text-t3", "Client ID " span { class: "font-figures", "{connection.client}" } }
                            }
                        }
                        Button { kind: button::Kind::Danger, size: button::Size::Small, r#type: "submit",
                            aria_label: "Revoke access for {connection.callback}", "Revoke access"
                        }
                    }
                    div { class: "flex flex-col gap-2 wrap-anywhere",
                        h3 { class: "text-sm font-medium text-t2", "Shared ledgers" }
                        for (id, name) in connection.ledgers {
                            div { key: "{id}",
                                p { class: "text-sm", "{name}" }
                                small { class: "block text-xs font-figures text-t3", "{id}" }
                            }
                        }
                    }
                    AreaPermissions { permissions: Permissions::Granted(connection.scopes) }
                    p { class: "text-sm text-t2", "To change permissions, revoke access and reconnect the agent." }
                }
            }
        }
    }
}
