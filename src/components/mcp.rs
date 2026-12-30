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
    Choose(Option<Scopes>),
    Edit(Signal<AccessChange>),
    Granted(Scopes),
}

#[component]
pub fn AreaPermissions(permissions: Permissions) -> Element {
    let editor = match permissions {
        Permissions::Edit(draft) => Some(draft),
        _ => None,
    };
    let granted = matches!(permissions, Permissions::Granted(_));
    let available = |area: Scope| match &permissions {
        Permissions::Granted(scopes) => scopes
            .level(area)
            .map_or(&[][..], Scope::including_lower_levels),
        _ => area.levels(),
    };
    let areas = Scope::READ.into_iter().filter_map(|area| {
        let (label, kind) = match area {
            Scope::Ledgers => ("Ledger list", icon::Kind::Ledger),
            Scope::Accounts => ("Accounts", icon::Kind::Accounts),
            Scope::Transactions => ("Transactions", icon::Kind::Transactions),
            Scope::BankImports => ("Bank imports", icon::Kind::Bank),
            _ => return None,
        };
        Some((area, label, kind))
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
                        button {
                            class: "{preset} \
                                    group-not-has-[.mcp-none:checked,.mcp-writable_.mcp-read:checked,.mcp-full:checked]:bg-sun/15 \
                                    group-not-has-[.mcp-none:checked,.mcp-writable_.mcp-read:checked,.mcp-full:checked]:text-sun \
                                    group-not-has-[.mcp-none:checked,.mcp-writable_.mcp-read:checked,.mcp-full:checked]:inset-ring-[1.5px]",
                            name: "decision", value: "all_write", formaction: "/oauth/authorize#permissions",
                            r#type: if editor.is_some() { "button" } else { "submit" },
                            onclick: move |_| if let Some(mut draft) = editor {
                                draft.write().scopes = Scopes::all_write();
                            },
                            Icon { kind: icon::Kind::Check, class: "hidden size-4 group-not-has-[.mcp-none:checked,.mcp-writable_.mcp-read:checked,.mcp-full:checked]:block" }
                            "All write"
                        }
                    }
                }
            }
            div { class: "divide-y divide-line",
                for (area, label, kind) in areas.clone() {
                    div { key: "{area.scope()}", class: "flex min-h-11 items-center justify-between gap-2 py-2",
                        class: if !granted { "@max-[19.5rem]:flex-col @max-[19.5rem]:items-start" },
                        span { class: "flex items-center gap-2.5 text-[13px] font-medium @min-[26rem]:text-sm",
                            Icon { kind, class: "hidden size-5 text-t3 @min-[26rem]:block" }
                            "{label}"
                        }
                        {access(area, label, &permissions)}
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
                            span { class: "group-not-has-[.delete-transactions:checked]:hidden", " It can permanently delete transactions." }
                            span { class: "group-not-has-[.manage-imports:checked]:hidden group-not-has-[.post-transactions:checked]:hidden", " It can unlink and dismiss bank imports." }
                            span { class: "text-sun group-not-has-[.link-imports:checked]:hidden group-has-[.post-transactions:checked]:hidden", "To link imports, set Transactions to Write." }
                        }
                    }
                    span { class: "shrink-0 text-lilac underline underline-offset-2",
                        span { class: "group-open/tools:hidden", "View tools" }
                        span { class: "hidden group-open/tools:inline", "Hide tools" }
                    }
                }
                div { class: "grid gap-3 py-2 wrap-anywhere",
                    for (area, label, _) in areas {
                        if !available(area).is_empty() {
                            div { key: "{area.scope()}",
                                h4 { class: "font-medium", "{label}" }
                                ul { class: "mt-1 grid gap-2 text-t2",
                                    for (name, description) in available(area).iter().flat_map(|scope| scope.tools()) {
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

struct LevelStyle {
    name: &'static str,
    granted: &'static str,
    chosen: &'static str,
}

fn level_style(scope: Scope) -> LevelStyle {
    match scope {
        Scope::WriteAccounts | Scope::WriteTransactions | Scope::LinkImports => LevelStyle {
            name: "Write",
            granted: "font-semibold text-sun",
            chosen: "has-checked:bg-sun has-checked:text-dk",
        },
        Scope::DeleteTransactions | Scope::ManageImports => LevelStyle {
            name: "Full",
            granted: "font-semibold text-danger",
            chosen: "has-checked:bg-danger has-checked:text-dk",
        },
        _ => LevelStyle {
            name: "Read",
            granted: "font-semibold text-pos",
            chosen: "has-checked:bg-pos has-checked:text-dk",
        },
    }
}

fn level_markers(scope: Scope) -> &'static str {
    match scope {
        Scope::WriteAccounts => "mcp-write",
        Scope::WriteTransactions => "mcp-write post-transactions",
        Scope::LinkImports => "mcp-write link-imports",
        Scope::DeleteTransactions => "mcp-write mcp-full post-transactions delete-transactions",
        Scope::ManageImports => "mcp-write mcp-full link-imports manage-imports",
        _ => "mcp-read",
    }
}

fn access(area: Scope, label: &str, permissions: &Permissions) -> Element {
    let (selected, editor) = match permissions {
        Permissions::Granted(scopes) => {
            let (name, style) = match scopes.level(area).map(level_style) {
                Some(level) => (level.name, level.granted),
                None => ("None", "text-t3"),
            };
            return rsx! { span { class: style, "{name}" } };
        }
        #[cfg(feature = "server")]
        Permissions::Choose(selected) => (selected.as_ref().and_then(|set| set.level(area)), None),
        Permissions::Edit(draft) => (draft.read().scopes.level(area), Some(*draft)),
    };
    let choose = move |level| {
        if let Some(mut draft) = editor {
            draft.write().scopes.set_access(area, level);
        }
    };
    let segment = "flex min-h-9 cursor-pointer items-center justify-center rounded-[10px] text-t2 \
                not-has-checked:hover:bg-s3 not-has-checked:hover:text-t1 has-checked:font-semibold \
                has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-t1";
    let alignment = match area.levels().len() {
        1 => "mr-[calc(2*(var(--segment)+2px))]",
        2 => "mcp-writable mr-[calc(var(--segment)+2px)]",
        _ => "mcp-writable",
    };
    rsx! {
        div {
            class: "grid grid-flow-col auto-cols-(--segment) gap-0.5 rounded-md bg-page p-1 text-[13px] font-medium \
                    [--segment:clamp(3.1rem,15cqw,4.6rem)] @max-[19.5rem]:[--segment:calc((100cqw-14px)/4)]",
            class: "{alignment}",
            role: "radiogroup", aria_label: "{label} access",
            label { class: "{segment} has-checked:bg-s3 has-checked:text-t1",
                input { r#type: "radio", name: area.scope(), value: "", checked: selected.is_none(), onchange: move |_| choose(None), class: "sr-only mcp-none" }
                "None"
            }
            for level in area.levels().iter().copied() {
                label { key: "{level.scope()}", class: "{segment} {level_style(level).chosen}",
                    input {
                        r#type: "radio", name: area.scope(), value: level.choice(), checked: selected == Some(level), onchange: move |_| choose(Some(level)),
                        class: "sr-only {level_markers(level)}",
                    }
                    "{level_style(level).name}"
                }
            }
        }
    }
}

pub fn ledger_label(ledger: &LedgerSummary) -> Element {
    rsx! {
        span { class: "flex min-w-0 flex-1 items-baseline justify-between gap-3",
            bdi { class: "min-w-0 font-medium wrap-anywhere", "{ledger.name}" }
            span { class: "shrink-0 text-xs text-t3", "{ledger.base_currency}" }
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
        div { class: "flex flex-col gap-2",
            for ledger in ledgers {
                label { key: "{ledger.id}", class: "flex cursor-pointer items-center gap-3 rounded-md border-2 border-line bg-page p-3 hover:border-line-hover has-checked:border-sun has-checked:bg-selected",
                    input {
                        class: "size-5 shrink-0", r#type: "checkbox", name: "ledger", value: "{ledger.id}",
                        checked: selected.contains(&ledger.id),
                        onchange: move |_| if let Some(handler) = ontoggle { handler.call(ledger.id); },
                    }
                    {ledger_label(&ledger)}
                }
            }
        }
    }
}
