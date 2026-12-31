use super::{spending::COLORS, Import, Recent, RecentKind, Renewal};
use crate::{
    components::ui::{button, icon, ButtonLink, Card, Heading, Icon},
    Route,
};
use chrono::NaiveDate;
use dioxus::prelude::*;
use uuid::Uuid;

#[component]
pub(super) fn RecentTransactions(ledger_id: Uuid, today: NaiveDate, rows: Vec<Recent>) -> Element {
    rsx! {
        Card {
            div { class: "flex flex-wrap items-baseline justify-between gap-2",
                Heading { "Recent" }
                Link { class: "text-sm text-t2 hover:text-t1 hover:underline", to: Route::Transactions { ledger_id }, "All transactions" }
            }
            if rows.is_empty() {
                p { class: "text-t2", "No transactions yet." }
            } else {
                ul { class: "divide-y divide-line",
                    for txn in rows {
                        li { class: "flex items-center gap-3 py-2.5 first:pt-0 last:pb-0",
                            span {
                                class: "grid size-9 shrink-0 place-items-center rounded-sm text-dk max-narrow:hidden",
                                background_color: match txn.kind {
                                    RecentKind::Income => "var(--sun)",
                                    RecentKind::Expense(index) => COLORS[index % COLORS.len()],
                                    RecentKind::Other => "var(--t2)",
                                },
                                Icon { kind: icon::Kind::Transactions, class: "size-5" }
                            }
                            span { class: "min-w-0 flex-1",
                                span { class: "block truncate text-[15px]", title: "{txn.description}", "{txn.description}" }
                                span { class: "block truncate text-sm text-t2", title: "{txn.accounts}", "{txn.accounts}" }
                            }
                            span { class: "max-w-1/2 text-right",
                                span { class: "block font-figures font-bold wrap-anywhere tabular-nums",
                                    class: if matches!(txn.kind, RecentKind::Income) { "text-pos" },
                                    if matches!(txn.kind, RecentKind::Income) { "+" }
                                    {txn.amount.map_or_else(|| "Overflow".to_string(), |v| v.format_amount())}
                                }
                                time { class: "block text-sm text-t3", datetime: "{txn.date}",
                                    {match (today - txn.date).num_days() {
                                        0 => "Today".to_string(),
                                        1 => "Yesterday".to_string(),
                                        _ => txn.date.format("%-d %b").to_string(),
                                    }}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(super) fn ToPost(ledger_id: Uuid, imports: Vec<Import>) -> Element {
    let count = if imports.len() > 3 {
        "3+".to_string()
    } else {
        imports.len().to_string()
    };
    rsx! {
        Card {
            div { class: "flex flex-wrap items-center gap-2",
                Heading { "To post" }
                span { class: "rounded-full bg-sun px-2 py-0.5 font-figures font-bold text-dk", "{count}" }
                if imports.len() > 3 {
                    Link { class: "ml-auto text-sm text-t2 hover:underline", to: Route::BankAccounts {}, "Bank accounts" }
                }
            }
            ul { class: "divide-y divide-line",
                for row in imports.into_iter().take(3) {
                    li { class: "flex flex-wrap items-center gap-2 py-3 first:pt-0 last:pb-0",
                        div { class: "min-w-0 flex-1 basis-24",
                            p { class: "text-[15px] wrap-anywhere", "{row.description}" }
                            p { class: "text-sm text-t3 wrap-anywhere",
                                time { datetime: "{row.date}", {row.date.format("%-d %b").to_string()} }
                                if let Some(bank) = row.bank { " · {bank}" }
                            }
                        }
                        span { class: "font-figures font-bold wrap-anywhere tabular-nums",
                            class: if row.amount.amount > 0 { "text-pos" },
                            {row.amount.format_amount()}
                        }
                        ButtonLink {
                            size: button::Size::Small, kind: button::Kind::Secondary,
                            aria_label: "Post {row.description}",
                            to: Route::NewTransactionFromBank { ledger_id, bank_txn_id: row.id },
                            "Post"
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(super) fn Expiry(renewal: Renewal) -> Element {
    let days = renewal.days;
    let label = match days {
        ..0 => "has expired".to_string(),
        0 => "expires today".to_string(),
        1 => "expires tomorrow".to_string(),
        _ => format!("expires in {days} days"),
    };
    rsx! {
        div { class: "flex items-center gap-4 rounded-card bg-warn p-5 text-dk phone:p-6",
            span { class: "grid size-16 shrink-0 place-content-center rounded-full bg-dk text-center text-warn max-narrow:hidden",
                if days > 0 {
                    b { class: "font-figures text-2xl leading-none", "{days}" }
                    span { class: "text-xs", if days == 1 { "day" } else { "days" } }
                } else {
                    Icon { kind: icon::Kind::Alert }
                }
            }
            div { class: "min-w-0",
                p { class: "mb-3 font-semibold wrap-anywhere", "Access to {renewal.name} {label}." }
                ButtonLink {
                    kind: button::Kind::Secondary, size: button::Size::Small,
                    to: Route::BankConnect { source_id: Some(renewal.id) },
                    Icon { kind: icon::Kind::Sync, class: "size-4" }
                    "Renew access"
                }
            }
        }
    }
}
