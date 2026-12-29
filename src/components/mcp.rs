use super::ui::{icon, Icon};
use crate::models::mcp::{Scope, Scopes};
use dioxus::prelude::*;

#[derive(Clone, PartialEq)]
pub enum Permissions {
    #[cfg(feature = "server")]
    Choose {
        requested: Scopes,
        selected: Option<Scopes>,
    },
    Granted(Scopes),
}

#[component]
pub fn AreaPermissions(permissions: Permissions) -> Element {
    let (scopes, granted) = match &permissions {
        #[cfg(feature = "server")]
        Permissions::Choose { requested, .. } => (requested, false),
        Permissions::Granted(scopes) => (scopes, true),
    };
    let areas = Scope::READ.into_iter().filter_map(|area| {
        let (label, kind) = match area {
            Scope::Ledgers => ("Ledgers", icon::Kind::Ledger),
            Scope::Accounts => ("Accounts", icon::Kind::Accounts),
            Scope::Transactions => ("Transactions", icon::Kind::Transactions),
            Scope::BankImports => ("Bank imports", icon::Kind::Bank),
            _ => return None,
        };
        Some((
            area,
            label,
            kind,
            area.write().filter(|w| scopes.contains(*w)),
        ))
    });
    rsx! {
        div { class: "mcp-permissions @container min-w-0 text-sm",
            div { class: "mb-2 flex flex-col gap-3 @min-[26rem]:flex-row @min-[26rem]:items-center @min-[26rem]:justify-between",
                h3 { class: "text-lg font-semibold", "Permissions" }
                if !granted {
                    div { class: "flex gap-2",
                        button { class: "mcp-preset mcp-all-read", name: "decision", value: "all_read", formaction: "/oauth/authorize#permissions",
                            Icon { kind: icon::Kind::Check, class: "size-4" }
                            "All read"
                        }
                        if scopes.can_write() {
                            button { class: "mcp-preset mcp-all-write", name: "decision", value: "all_write", formaction: "/oauth/authorize#permissions",
                                Icon { kind: icon::Kind::Check, class: "size-4" }
                                "All write"
                            }
                        }
                    }
                }
            }
            div { class: "divide-y divide-line",
                for (area, label, kind, write) in areas.clone() {
                    if granted || scopes.contains(area) {
                        div { key: "{area.scope()}", class: "flex min-h-11 items-center justify-between gap-2 py-2 @max-[18.5rem]:has-[.mcp-levels]:flex-col @max-[18.5rem]:has-[.mcp-levels]:items-start",
                            span { class: "flex items-center gap-2.5 text-[13px] font-medium @min-[26rem]:text-sm",
                                Icon { kind, class: "hidden size-5 text-t3 @min-[26rem]:block" }
                                "{label}"
                            }
                            {access(area, label, write, &permissions)}
                        }
                    }
                }
            }
            details { class: "group border-t border-line pt-2",
                summary { class: "flex min-h-10 cursor-pointer list-none items-center justify-between gap-3 text-xs text-t3 [&::-webkit-details-marker]:hidden",
                    if !granted {
                        span { class: "mcp-status", role: "status",
                            span { class: "mcp-empty", "No access selected." }
                            span { class: "mcp-viewing", "The agent can only view selected areas." }
                            span { class: "mcp-editing", "The agent can make changes without asking again." }
                            span { class: "mcp-link-warning text-sun", "To link imports, set Transactions to Write." }
                        }
                    }
                    span { class: "shrink-0 text-lilac underline underline-offset-2",
                        span { class: "group-open:hidden", "View tools" }
                        span { class: "hidden group-open:inline", "Hide tools" }
                    }
                }
                div { class: "grid gap-3 py-2 wrap-anywhere",
                    for (area, label, _, write) in areas {
                        if scopes.contains(area) {
                            div { key: "{area.scope()}",
                                h4 { class: "font-medium", "{label}" }
                                ul { class: "mt-1 grid gap-2 text-t2",
                                    for (name, description) in area.tools().iter().chain(write.into_iter().flat_map(Scope::tools)) {
                                        li {
                                            "{description}"
                                            code { class: "block text-xs text-t3", "{name}" }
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

fn access(area: Scope, _label: &str, write: Option<Scope>, permissions: &Permissions) -> Element {
    match permissions {
        #[cfg(feature = "server")]
        Permissions::Choose { selected, .. } => {
            let chosen = |scope| selected.as_ref().is_some_and(|set| set.contains(scope));
            let reading = chosen(area);
            let writing = write.is_some_and(chosen);
            let group = if write.is_some() { "mcp-writable" } else { "" };
            rsx! {
                div { class: "mcp-levels {group}", role: "radiogroup", aria_label: "{_label} access",
                    label {
                        input { r#type: "radio", name: area.scope(), value: "", checked: !reading, class: "sr-only mcp-none" }
                        span { "None" }
                    }
                    label {
                        input { r#type: "radio", name: area.scope(), value: area.scope(), checked: reading && !writing, class: "sr-only mcp-read" }
                        span { "Read" }
                    }
                    if let Some(scope) = write {
                        label {
                            input { r#type: "radio", name: area.scope(), value: "{area.scope()} {scope.scope()}", checked: writing, class: "sr-only mcp-write" }
                            span { "Write" }
                        }
                    }
                }
            }
        }
        Permissions::Granted(_) if write.is_some() => rsx! {
            span { class: "font-semibold text-sun", "Write" }
        },
        Permissions::Granted(scopes) if scopes.contains(area) => rsx! {
            span { class: "font-semibold text-pos", "Read" }
        },
        Permissions::Granted(_) => rsx! { span { class: "text-t3", "None" } },
    }
}
