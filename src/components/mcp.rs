use super::ui::{icon, Field, Icon, Input};
use crate::models::{
    ledger::LedgerSummary,
    mcp::{AccessChange, Scope, Scopes, AGENT_NAME_LIMIT},
};
use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
pub fn distinguish_names<'a>(names: impl Iterator<Item = &'a mut String>) {
    let mut groups = std::collections::BTreeMap::new();
    for name in names {
        groups
            .entry(name.clone())
            .or_insert_with(Vec::new)
            .push(name);
    }
    let names: std::collections::BTreeSet<_> = groups.keys().cloned().collect();
    for (name, group) in groups {
        if group.len() > 1 {
            let labels = (1..)
                .map(|i| format!("{name} ({i})"))
                .filter(|s| !names.contains(s));
            for (label, unique) in group.into_iter().zip(labels) {
                *label = unique;
            }
        }
    }
}

#[component]
pub fn AgentName(value: String, oninput: Option<EventHandler<String>>) -> Element {
    rsx! {
        Field { label: "Agent name (optional)", r#for: "agent-name",
            Input {
                id: "agent-name", name: "name", autocomplete: "off", maxlength: "{AGENT_NAME_LIMIT}",
                placeholder: "e.g. Claude on my laptop", value,
                oninput: move |name| if let Some(handler) = oninput { handler.call(name); },
            }
        }
    }
}

#[derive(Clone, PartialEq)]
pub enum Permissions {
    #[cfg(feature = "server")]
    Choose {
        requested: Scopes,
        selected: Option<Scopes>,
    },
    Edit(Signal<AccessChange>),
    Granted(Scopes),
}

#[component]
pub fn AreaPermissions(permissions: Permissions) -> Element {
    let editor = match permissions {
        Permissions::Edit(draft) => Some(draft),
        _ => None,
    };
    let (scopes, granted) = match &permissions {
        Permissions::Edit(_) => (&Scopes::all(), false),
        #[cfg(feature = "server")]
        Permissions::Choose { requested, .. } => (requested, false),
        Permissions::Granted(scopes) => (scopes, true),
    };
    let areas = Scope::READ.into_iter().filter_map(|area| {
        let (label, kind) = match area {
            Scope::Ledgers => ("Ledger list", icon::Kind::Ledger),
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
                if granted || editor.is_some() {
                    h4 { class: "text-base font-semibold", "Permissions" }
                } else {
                    h3 { class: "text-base font-semibold", "Permissions" }
                }
                if !granted {
                    div { class: "flex gap-2",
                        button {
                            class: "{preset} \
                                    group-not-has-[.mcp-none:checked,.mcp-write:checked]:bg-pos/15 \
                                    group-not-has-[.mcp-none:checked,.mcp-write:checked]:text-pos \
                                    group-not-has-[.mcp-none:checked,.mcp-write:checked]:inset-ring-[1.5px]",
                            name: "decision", value: "all_read", formaction: "/oauth/authorize#permissions",
                            r#type: if editor.is_some() { "button" } else { "submit" },
                            onclick: move |_| if let Some(mut draft) = editor {
                                draft.write().scopes = Scopes::read_only();
                            },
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
                                r#type: if editor.is_some() { "button" } else { "submit" },
                                onclick: move |_| if let Some(mut draft) = editor {
                                    draft.write().scopes = Scopes::all();
                                },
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
                            {access(area, label, write, &permissions, scopes.can_write())}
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

fn access(
    area: Scope,
    label: &str,
    write: Option<Scope>,
    permissions: &Permissions,
    writable: bool,
) -> Element {
    let (reading, writing, editor) = match permissions {
        Permissions::Granted(_) if write.is_some() => {
            return rsx! {
                span { class: "font-semibold text-sun", "Write" }
            }
        }
        Permissions::Granted(scopes) if scopes.contains(area) => {
            return rsx! {
                span { class: "font-semibold text-pos", "Read" }
            }
        }
        Permissions::Granted(_) => return rsx! { span { class: "text-t3", "None" } },
        #[cfg(feature = "server")]
        Permissions::Choose { selected, .. } => {
            let chosen = |scope| selected.as_ref().is_some_and(|set| set.contains(scope));
            (chosen(area), write.is_some_and(chosen), None)
        }
        Permissions::Edit(draft) => {
            let chosen = |scope| draft.read().scopes.contains(scope);
            (chosen(area), write.is_some_and(chosen), Some(*draft))
        }
    };
    let choose = move |level| {
        if let Some(mut draft) = editor {
            draft.write().scopes.set_access(area, level);
        }
    };
    let segment = "flex min-h-9 cursor-pointer items-center justify-center rounded-[10px] text-t2 \
                not-has-checked:hover:bg-s3 not-has-checked:hover:text-t1 has-checked:font-semibold \
                has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-t1";
    rsx! {
        div {
            class: "grid grid-flow-col auto-cols-(--segment) gap-0.5 rounded-md bg-page p-1 text-[13px] font-medium \
                    [--segment:clamp(3.4rem,17cqw,4.6rem)] @max-[18.5rem]:[--segment:calc((100cqw-12px)/3)]",
            class: if write.is_some() { "mcp-writable" } else if writable { "mr-[calc(var(--segment)+2px)]" },
            role: "radiogroup", aria_label: "{label} access",
            label { class: "{segment} has-checked:bg-s3 has-checked:text-t1",
                input { r#type: "radio", name: area.scope(), value: "", checked: !reading, onchange: move |_| choose(None), class: "sr-only mcp-none" }
                "None"
            }
            label { class: "{segment} has-checked:bg-pos has-checked:text-dk",
                input { r#type: "radio", name: area.scope(), value: area.scope(), checked: reading && !writing, onchange: move |_| choose(Some(area)), class: "sr-only mcp-read" }
                "Read"
            }
            if let Some(scope) = write {
                label { class: "{segment} has-checked:bg-sun has-checked:text-dk",
                    input {
                        r#type: "radio", name: area.scope(), value: "{area.scope()} {scope.scope()}", checked: writing, onchange: move |_| choose(Some(scope)),
                        class: "sr-only mcp-write",
                        class: if scope == Scope::LinkImports { "link-imports" } else if scope == Scope::WriteTransactions { "post-transactions" },
                    }
                    "Write"
                }
            }
        }
    }
}

pub fn ledger_label(ledger: &LedgerSummary) -> Element {
    rsx! {
        span { class: "flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-0.5",
            bdi { class: "min-w-0 font-medium wrap-anywhere @max-[18rem]:basis-full", "{ledger.name}" }
            span { class: "text-xs text-t3", "{ledger.base_currency}" }
            if ledger.archived {
                span { class: "text-xs text-t3", "Archived" }
            }
        }
    }
}

#[component]
pub fn LedgerChoices(
    ledgers: Vec<LedgerSummary>,
    selected: std::collections::BTreeSet<Uuid>,
    ontoggle: Option<EventHandler<Uuid>>,
) -> Element {
    rsx! {
        div { class: "@container flex flex-col gap-2",
            for ledger in ledgers {
                label { key: "{ledger.id}", class: "flex cursor-pointer items-center gap-3 rounded-md border-2 border-line bg-page p-3 hover:border-line-hover has-checked:border-sun has-checked:bg-selected",
                    input {
                        class: "size-5 shrink-0", r#type: "checkbox", name: "ledger", value: "{ledger.id}",
                        checked: selected.contains(&ledger.id),
                        onchange: move |_| if let Some(handler) = ontoggle { handler.call(ledger.id); },
                    }
                    {ledger_label(&ledger)}
                    if !ledger.can_write() {
                        span { class: "ml-auto shrink-0 text-sm text-t3", "Read only" }
                    }
                }
            }
        }
    }
}
