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
    rsx! {
        div { class: "min-w-0 rounded-md border border-line bg-page",
            table { class: "w-full text-sm", aria_label: "Permissions for each shared ledger",
                thead {
                    tr { class: "text-t2",
                        th { scope: "col", class: "px-3 py-2 text-left font-medium", "Area" }
                        th { scope: "col", class: "w-28 py-2 font-medium", "Access" }
                    }
                }
                tbody {
                    for area in Scope::READ {
                        {area_row(area, &permissions)}
                    }
                }
            }
        }
    }
}

fn area_row(area: Scope, permissions: &Permissions) -> Element {
    let writes = area.write().filter(|write| match permissions {
        #[cfg(feature = "server")]
        Permissions::Choose { requested, .. } => requested.contains(*write),
        Permissions::Granted(scopes) => scopes.contains(*write),
    });
    let label = match area {
        Scope::Ledgers => "Ledgers",
        Scope::Accounts => "Accounts",
        Scope::Transactions => "Transactions",
        Scope::BankImports => "Bank imports",
        _ => return rsx! {},
    };
    let access = match permissions {
        #[cfg(feature = "server")]
        Permissions::Choose {
            requested,
            selected,
        } => {
            if !requested.contains(area) {
                return rsx! {};
            }
            let chosen = |scope| selected.as_ref().is_some_and(|set| set.contains(scope));
            let writing = writes.is_some_and(chosen);
            rsx! {
                select {
                    class: "mx-2 my-1 min-h-11 cursor-pointer rounded-sm border border-line bg-s2 px-2 font-medium hover:border-line-hover has-[option.read:checked]:text-pos has-[option.write:checked]:text-sun",
                    name: "scope", aria_label: "{label} access",
                    option { value: "", "None" }
                    option { class: "read", value: area.scope(), selected: chosen(area) && !writing, "Read" }
                    if let Some(write) = writes {
                        option { class: "write", value: "{area.scope()} {write.scope()}", selected: writing, "Write" }
                    }
                }
            }
        }
        Permissions::Granted(_) if writes.is_some() => rsx! {
            span { class: "font-semibold text-sun", "Write" }
        },
        Permissions::Granted(scopes) if scopes.contains(area) => rsx! {
            span { class: "font-semibold text-pos", "Read" }
        },
        Permissions::Granted(_) => rsx! { span { class: "text-t3", "None" } },
    };
    permission_row(area, label, writes, access)
}

fn permission_row(area: Scope, label: &str, writes: Option<Scope>, access: Element) -> Element {
    rsx! {
        tr { key: "{area.scope()}", class: "border-t border-line align-top",
            th { scope: "row", class: "text-left font-medium wrap-anywhere",
                details { class: "group",
                    summary { class: "flex min-h-11 cursor-pointer list-none items-center gap-2 rounded-sm px-3 hover:bg-s3 [&::-webkit-details-marker]:hidden",
                        Icon { kind: icon::Kind::Chevron, class: "size-4 -rotate-90 text-t3 group-open:rotate-0" }
                        "{label}"
                    }
                    ul { class: "flex flex-col gap-2 pb-3 pl-9 pr-1 font-normal text-t2",
                        for (name, description) in area.tools().iter().chain(writes.into_iter().flat_map(Scope::tools)) {
                            li {
                                "{description}"
                                code { class: "block text-xs text-t3", "{name}" }
                            }
                        }
                    }
                }
            }
            td { class: "text-center",
                div { class: "grid min-h-11 items-center", {access} }
            }
        }
    }
}
