use super::ui::{icon, Icon};
use crate::models::mcp::{ReadArea, ReadScopes};
use dioxus::prelude::*;

#[derive(Clone, PartialEq)]
pub enum Permissions {
    #[cfg(feature = "server")]
    Choose {
        requested: ReadScopes,
        selected: Option<ReadScopes>,
    },
    Granted(ReadScopes),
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
                    for area in ReadArea::ALL {
                        {area_row(area, &permissions)}
                    }
                }
            }
        }
    }
}

fn area_row(area: ReadArea, permissions: &Permissions) -> Element {
    let label = match area {
        ReadArea::Ledgers => "Ledgers",
        ReadArea::Accounts => "Accounts",
        ReadArea::Transactions => "Transactions",
        ReadArea::BankImports => "Bank imports",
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
            rsx! {
                label { class: "flex min-h-11 cursor-pointer items-center justify-center gap-2",
                    input {
                        class: "peer size-5 cursor-pointer", r#type: "checkbox", name: "scope",
                        aria_label: "Allow read access to {label}", value: area.scope(),
                        checked: selected.as_ref().is_some_and(|set| set.contains(area)),
                    }
                    span { class: "w-10 text-left text-t3 peer-checked:hidden", "None" }
                    span { class: "hidden w-10 text-left font-semibold text-pos peer-checked:inline", "Read" }
                }
            }
        }
        Permissions::Granted(scopes) if scopes.contains(area) => rsx! {
            span { class: "font-semibold text-pos", "Read" }
        },
        Permissions::Granted(_) => rsx! { span { class: "text-t3", "None" } },
    };
    rsx! {
        tr { key: "{area.scope()}", class: "border-t border-line align-top",
            th { scope: "row", class: "text-left font-medium wrap-anywhere",
                details { class: "group",
                    summary { class: "flex min-h-11 cursor-pointer list-none items-center gap-2 rounded-sm px-3 hover:bg-s3 [&::-webkit-details-marker]:hidden",
                        Icon { kind: icon::Kind::Chevron, class: "size-4 -rotate-90 text-t3 group-open:rotate-0" }
                        "{label}"
                    }
                    ul { class: "flex flex-col gap-2 pb-3 pl-9 pr-1 font-normal text-t2",
                        for (name, description) in area.tools() {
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
