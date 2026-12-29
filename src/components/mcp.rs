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
    let preset = "flex min-h-10 flex-1 cursor-pointer items-center justify-center gap-1 rounded-[10px] bg-s3 px-3 text-[13px] font-medium whitespace-nowrap text-t2 hover:brightness-110";
    rsx! {
        div { class: "mcp-permissions group @container min-w-0 text-sm",
            div { class: "mb-2 flex flex-col gap-3 @min-[26rem]:flex-row @min-[26rem]:items-center @min-[26rem]:justify-between",
                h3 { class: "text-lg font-semibold", "Permissions" }
                if !granted {
                    div { class: "flex gap-2",
                        button {
                            class: "{preset} \
                                    group-not-has-[.mcp-none:checked,.mcp-write:checked]:bg-pos/15 \
                                    group-not-has-[.mcp-none:checked,.mcp-write:checked]:text-pos \
                                    group-not-has-[.mcp-none:checked,.mcp-write:checked]:inset-ring-[1.5px]",
                            name: "decision", value: "all_read", formaction: "/oauth/authorize#permissions",
                            Icon { kind: icon::Kind::Check, class: "hidden size-4 group-not-has-[.mcp-none:checked,.mcp-write:checked]:block" }
                            "All read"
                        }
                        if scopes.can_write() {
                            button {
                                class: "{preset} \
                                        group-not-has-[.mcp-none:checked,.mcp-writable_.mcp-read:checked]:bg-sun/15 \
                                        group-not-has-[.mcp-none:checked,.mcp-writable_.mcp-read:checked]:text-sun \
                                        group-not-has-[.mcp-none:checked,.mcp-writable_.mcp-read:checked]:inset-ring-[1.5px]",
                                name: "decision", value: "all_write", formaction: "/oauth/authorize#permissions",
                                Icon { kind: icon::Kind::Check, class: "hidden size-4 group-not-has-[.mcp-none:checked,.mcp-writable_.mcp-read:checked]:block" }
                                "All write"
                            }
                        }
                    }
                }
            }
            div { class: "divide-y divide-line",
                for (area, label, kind, write) in areas.clone() {
                    if granted || scopes.contains(area) {
                        div { key: "{area.scope()}", class: "flex min-h-11 items-center justify-between gap-2 py-2",
                            class: if !granted { "@max-[18.5rem]:flex-col @max-[18.5rem]:items-start" },
                            span { class: "flex items-center gap-2.5 text-[13px] font-medium @min-[26rem]:text-sm",
                                Icon { kind, class: "hidden size-5 text-t3 @min-[26rem]:block" }
                                "{label}"
                            }
                            {access(area, label, write, &permissions)}
                        }
                    }
                }
            }
            details { class: "group/tools border-t border-line pt-2",
                summary { class: "flex min-h-10 cursor-pointer list-none items-center justify-between gap-3 text-xs text-t3 [&::-webkit-details-marker]:hidden",
                    if !granted {
                        span { role: "status",
                            span { class: "group-has-[.mcp-read:checked,.mcp-write:checked]:hidden", "No access selected." }
                            span { class: "group-not-has-[.mcp-read:checked]:hidden group-has-[.mcp-write:checked]:hidden", "The agent can only view selected areas." }
                            span { class: "group-not-has-[.mcp-write:checked]:hidden group-has-[.link-imports:checked]:group-not-has-[.post-transactions:checked]:hidden", "The agent can make changes without asking again." }
                            span { class: "text-sun group-not-has-[.link-imports:checked]:hidden group-has-[.post-transactions:checked]:hidden", "To link imports, set Transactions to Write." }
                        }
                    }
                    span { class: "shrink-0 text-lilac underline underline-offset-2",
                        span { class: "group-open/tools:hidden", "View tools" }
                        span { class: "hidden group-open/tools:inline", "Hide tools" }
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
        Permissions::Choose {
            requested,
            selected,
        } => {
            let chosen = |scope| selected.as_ref().is_some_and(|set| set.contains(scope));
            let reading = chosen(area);
            let writing = write.is_some_and(chosen);
            let segment = "flex min-h-9 cursor-pointer items-center justify-center rounded-[10px] text-t2 \
                not-has-checked:hover:bg-s3 not-has-checked:hover:text-t1 has-checked:font-semibold \
                has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-t1";
            rsx! {
                div {
                    class: "grid grid-flow-col auto-cols-(--segment) gap-0.5 rounded-md bg-page p-1 text-[13px] font-medium \
                            [--segment:clamp(3.4rem,17cqw,4.6rem)] @max-[18.5rem]:[--segment:calc((100cqw-12px)/3)]",
                    class: if write.is_some() { "mcp-writable" } else if requested.can_write() { "mr-[calc(var(--segment)+2px)]" },
                    role: "radiogroup", aria_label: "{_label} access",
                    label { class: "{segment} has-checked:bg-s3 has-checked:text-t1",
                        input { r#type: "radio", name: area.scope(), value: "", checked: !reading, class: "sr-only mcp-none" }
                        "None"
                    }
                    label { class: "{segment} has-checked:bg-pos has-checked:text-dk",
                        input { r#type: "radio", name: area.scope(), value: area.scope(), checked: reading && !writing, class: "sr-only mcp-read" }
                        "Read"
                    }
                    if let Some(scope) = write {
                        label { class: "{segment} has-checked:bg-sun has-checked:text-dk",
                            input {
                                r#type: "radio", name: area.scope(), value: "{area.scope()} {scope.scope()}", checked: writing,
                                class: "sr-only mcp-write",
                                class: if scope == Scope::LinkImports { "link-imports" } else if scope == Scope::WriteTransactions { "post-transactions" },
                            }
                            "Write"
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
