use axum::response::{Html, IntoResponse, Response};
use dioxus::prelude::*;
use reqwest::Url;
use uuid::Uuid;

use super::oauth::REFRESH_DAYS;
use crate::{
    components::{
        auth::panel::AuthPanel,
        mcp::{distinguish_names, AgentName, AreaPermissions, LedgerChoices, Permissions},
        ui::{
            button::{button_classes, Kind, Size},
            icon, Heading, Icon, Notice, Tone,
        },
    },
    layouts::auth::AuthFrame,
    models::{
        mcp::{agent_name_error, Scope, Scopes},
        user::CurrentUser,
    },
    FAVICON, STYLING,
};

fn page(title: &str, content: Element) -> Response {
    let html = dioxus::ssr::render_element(rsx! {
        head {
            meta { charset: "utf-8" }
            meta { name: "viewport", content: "width=device-width, initial-scale=1" }
            title { "{title} · OxiLedger" }
            link { rel: "icon", href: FAVICON }
            link { rel: "stylesheet", href: "{STYLING}/main.css" }
        }
        body {
            AuthFrame {
                AuthPanel { subtitle: "Agent access",
                    {content}
                }
            }
        }
    });
    Html(format!(r#"<!doctype html><html lang="en">{html}</html>"#)).into_response()
}

pub(super) fn login() -> Response {
    let title = "Connect to OxiLedger";
    page(
        title,
        rsx! {
            Heading { "{title}" }
            p { class: "text-t2", "Open the sign-in page in a new tab, then return here to choose which ledgers to share." }
            a { class: button_classes(Kind::Primary, Size::Regular, ""), href: "/login", target: "_blank", rel: "noopener", "Sign in" }
            p { class: "text-sm text-t3",
                "Already signed in? "
                a { class: "font-bold text-sun", href: "", "Continue" }
            }
        },
    )
}

pub(super) fn outcome(url: &Url, error: Option<&str>) -> Response {
    let title = if error.is_some() {
        "Connection could not be approved"
    } else {
        "Access denied"
    };
    let origin = url.origin().ascii_serialization();
    page(
        title,
        rsx! {
            Heading { "{title}" }
            if let Some(error) = error {
                Notice { tone: Tone::Error, "The agent sent an invalid request ({error}). No access was granted." }
            } else {
                p { class: "text-t2", "No data was shared. You can close this tab or return to the agent." }
            }
            a { class: button_classes(Kind::Neutral, Size::Regular, "wrap-anywhere"), href: url.as_str(), "Return to {origin}" }
        },
    )
}

pub(super) struct Selection {
    pub name: String,
    pub ledgers: std::collections::HashSet<Uuid>,
    pub scopes: Option<Scopes>,
    pub invalid_ledgers: bool,
}

pub(super) fn consent(
    mut current: CurrentUser,
    redirect: &Url,
    nonce: Uuid,
    requested: Scopes,
    retry: Option<Selection>,
) -> Response {
    let title = "Allow access?";
    distinguish_names(current.ledgers.iter_mut().map(|l| &mut l.name));
    let name = retry.as_ref().map(|s| s.name.clone()).unwrap_or_default();
    let name_error = agent_name_error(&name);
    let invalid_areas = retry.as_ref().is_some_and(|s| s.scopes.is_none());
    let invalid_ledgers = retry.as_ref().is_some_and(|s| s.invalid_ledgers);
    let selected = retry.as_ref().and_then(|s| s.scopes.clone());
    page(
        title,
        rsx! {
            div { class: "flex flex-col gap-2",
                p { class: "text-sm text-t2 wrap-anywhere", "Signed in as " strong { class: "text-t1", "{current.username}" } }
                Heading { "{title}" }
                if requested.can_write() {
                    p { class: "text-t2", "Write lets the agent change every selected ledger without asking you again. Select only ledgers you can edit." }
                    if requested.contains(Scope::LinkImports) {
                        p { class: "text-sm text-t2", "To link bank imports, choose Write for both Bank imports and Transactions." }
                    }
                } else {
                    p { class: "text-t2", "Choose what the agent can read in each shared ledger. It cannot make changes." }
                }
            }
            div { class: "flex gap-3 rounded-md bg-s2 p-3",
                Icon { kind: icon::Kind::Link, class: "size-5 text-lilac" }
                div { class: "min-w-0",
                    p { class: "text-sm text-t2", "Check that this callback address belongs to your agent." }
                    p { class: "mt-1 text-sm font-medium wrap-anywhere", dir: "ltr", "{redirect}" }
                }
            }
            form { class: "flex flex-col gap-4", method: "post", action: "/oauth/authorize",
                input { r#type: "hidden", name: "request", value: "{nonce}" }
                AgentName { value: name }
                if let Some(error) = name_error {
                    Notice { tone: Tone::Error, "{error}" }
                }
                fieldset { class: "group/permissions min-w-0 scroll-mt-4", id: "permissions",
                    legend { class: "sr-only", "Permissions for each shared ledger" }
                    if invalid_areas {
                        Notice { tone: Tone::Error, class: "mb-2",
                            if requested.contains(Scope::LinkImports) {
                                "Select at least one area. Bank imports can only use Write when Transactions also has Write."
                            } else {
                                "Select at least one area."
                            }
                        }
                    }
                    AreaPermissions { permissions: Permissions::Choose { requested, selected } }
                    p { class: "mt-2 text-sm text-t3 group-has-[[value='ledgers:read']:checked]/permissions:hidden", "Enable Ledgers so the agent can find your shared ledgers by name." }
                }
                fieldset { class: "min-w-0",
                    legend { class: "mb-2 font-semibold", "Ledgers to share" }
                    if invalid_ledgers {
                        Notice { tone: Tone::Error, class: "mb-2", "Select between 1 and 64 ledgers." }
                    }
                    LedgerChoices {
                        ledgers: current.ledgers,
                        selected: retry.map(|s| s.ledgers.into_iter().collect()).unwrap_or_default(),
                    }
                }
                p { class: "text-sm text-t3", "Access ends when you revoke it or the agent goes {REFRESH_DAYS} days without renewing." }
                div { class: "flex gap-3",
                    button { class: button_classes(Kind::Neutral, Size::Regular, ""), name: "decision", value: "deny", "Deny" }
                    button { class: button_classes(Kind::Primary, Size::Regular, "flex-1"), name: "decision", value: "allow", "Allow access" }
                }
            }
            a { class: "self-center text-sm font-bold text-sun", href: "/customize#agents", target: "_blank", rel: "noopener", "Review or revoke access in Customize → Agents" }
        },
    )
}
