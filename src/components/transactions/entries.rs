use crate::models::transaction::{EntryType, JournalEntry};
use dioxus::prelude::*;

pub fn entry_table(entries: &[JournalEntry]) -> Element {
    let sides = [EntryType::Debit, EntryType::Credit];
    rsx! {
        table { class: "w-full text-sm phone:text-base",
            thead { class: "text-xs text-t3 *:*:pb-1.5 *:*:font-medium",
                tr {
                    th { class: "text-left", "Account" }
                    for side in sides {
                        th { class: "pl-2.5 text-right", "{side}" }
                    }
                }
            }
            tbody { class: "align-baseline",
                for entry in entries {
                    tr { class: "border-t border-line",
                        td { class: "py-2",
                            div { class: "gap-x-2 wrap-anywhere phone:flex phone:items-baseline",
                                if let Some(code) = &entry.account_code {
                                    span { class: "shrink-0 font-figures text-xs font-semibold tabular-nums text-t3 max-phone:block", "{code}" }
                                }
                                {entry.account_display_name()}
                            }
                            if let Some(memo) = &entry.memo {
                                p { class: "text-sm wrap-anywhere text-t2", "{memo}" }
                            }
                            if let Some(original) = entry.original_label() {
                                p { class: "font-figures text-sm wrap-anywhere tabular-nums text-t3", "{original}" }
                            }
                        }
                        for side in sides {
                            td { class: "py-2 pl-2.5 text-right font-figures font-semibold tabular-nums wrap-anywhere phone:w-30 max-narrow:text-xs",
                                if entry.entry_type == side {
                                    {entry.amount.format_amount()}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
