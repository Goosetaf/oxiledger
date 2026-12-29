use super::ui::{icon, Chip, Icon, Tone};
use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Permission {
    Read,
    Write,
}

const COLUMNS: [(Permission, &str); 2] = [(Permission::Read, "Read"), (Permission::Write, "Write")];

struct ToolAccess<'a> {
    name: &'a str,
    label: &'a str,
    allowed: &'a [Permission],
}

#[component]
pub fn ToolPermissions() -> Element {
    let tools = [
        ("list_ledgers", "Ledgers and currencies"),
        ("list_accounts", "Accounts and balances"),
        ("get_account_activity", "Account activity"),
        ("search_transactions", "Posted transactions"),
        ("search_bank_transactions", "Your bank imports"),
    ]
    .map(|(name, label)| ToolAccess {
        name,
        label,
        allowed: &[Permission::Read],
    });
    permission_matrix(&tools)
}

fn permission_matrix(tools: &[ToolAccess<'_>]) -> Element {
    let can_write = tools
        .iter()
        .any(|tool| tool.allowed.contains(&Permission::Write));
    rsx! {
        details { class: "group min-w-0 rounded-md border border-line bg-page",
            summary {
                class: "flex min-h-12 cursor-pointer list-none items-center gap-2 rounded-md px-3 py-2 text-sm font-semibold hover:bg-s3 focus-visible:outline-2 focus-visible:outline-sun [&::-webkit-details-marker]:hidden",
                span { class: "flex-1", "Tool permissions" }
                if can_write {
                    Chip { tone: Tone::Warning, "Can write" }
                } else {
                    Chip { tone: Tone::Neutral, "Read only" }
                }
                Icon { kind: icon::Kind::Chevron, class: "size-4 text-t2 group-open:rotate-180" }
            }
            div { class: "overflow-x-auto border-t border-line",
                table { class: "w-full text-sm", aria_label: "Tool permissions for each shared ledger",
                    thead {
                        tr { class: "text-t3",
                            th { scope: "col", class: "px-3 py-2 text-left font-medium", "Tool" }
                            for (_, label) in COLUMNS {
                                th { scope: "col", class: "w-16 px-2 py-2 font-medium", "{label}" }
                            }
                        }
                    }
                    tbody {
                        for tool in tools {
                            tr { key: "{tool.name}", class: "border-t border-line",
                                th { scope: "row", class: "px-3 py-2 text-left font-medium wrap-anywhere",
                                    "{tool.label}"
                                    code { class: "block text-xs font-normal text-t3", "{tool.name}" }
                                }
                                for (permission, _) in COLUMNS {
                                    td { class: "px-2 py-2 text-center",
                                        if tool.allowed.contains(&permission) {
                                            span { class: "font-semibold text-pos", "Yes" }
                                        } else {
                                            span { class: "text-t3", "No" }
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

#[cfg(all(test, feature = "server"))]
#[test]
fn permission_matrix_keeps_each_tools_access_separate() {
    let html = dioxus::ssr::render_element(permission_matrix(&[
        ToolAccess {
            name: "first",
            label: "First tool",
            allowed: &[Permission::Read],
        },
        ToolAccess {
            name: "second",
            label: "Second tool",
            allowed: &[Permission::Write],
        },
    ]));
    assert!(html.contains("Can write") && !html.contains("Read only"));
    let mut rows = html.split_once("<tbody").unwrap().1.split("</tr>");
    let first = rows.next().unwrap();
    let second = rows.next().unwrap();
    assert!(first.contains("First tool") && first.split_once(">Yes<").unwrap().1.contains(">No<"));
    assert!(
        second.contains("Second tool") && second.split_once(">No<").unwrap().1.contains(">Yes<")
    );
}
