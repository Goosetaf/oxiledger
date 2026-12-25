use super::crab::Crab;
use crate::components::ui::{icon, Heading, Icon, Notice, Tone};
use crate::models::currency::Money;
use dioxus::prelude::*;

const FIGURE: &str = "font-figures text-lg font-bold tabular-nums wrap-anywhere";

#[component]
pub fn BalancePanel(
    debit: Option<i64>,
    credit: Option<i64>,
    currency: String,
    problem: Option<String>,
) -> Element {
    let (held_debit, held_credit) = debit.zip(credit).unwrap_or_default();
    let format_total = |amount: Option<i64>| {
        amount.map_or_else(
            || "Overflow".to_string(),
            |total| Money::new(total, &currency).format_amount(),
        )
    };
    let (tone, icon, verdict) = match problem {
        Some(problem) => (Tone::Error, icon::Kind::Alert, problem),
        None => (Tone::Success, icon::Kind::Check, "Balanced".to_string()),
    };

    rsx! {
        section { class: "bg-s2 px-4 py-5 phone:p-6",
            div { class: "grid gap-4 gap-x-8 @xl:grid-cols-2 @xl:items-center @5xl:sticky @5xl:top-6 @5xl:grid-cols-1",
                Heading { class: "col-span-full", "Balance" }
                Crab { debit: held_debit, credit: held_credit }
                div { class: "flex min-w-0 flex-col gap-4",
                    dl { class: "flex flex-wrap justify-between gap-x-4 gap-y-2",
                        div {
                            dt { class: "text-sm text-t2", "Debit" }
                            dd { class: FIGURE, {format_total(debit)} }
                        }
                        div { class: "ml-auto text-right",
                            dt { class: "text-sm text-t2", "Credit" }
                            dd { class: FIGURE, {format_total(credit)} }
                        }
                    }
                    div { role: "status",
                        Notice { tone,
                            Icon { kind: icon }
                            span { class: "min-w-0 flex-1 font-medium", "{verdict}" }
                        }
                    }
                }
            }
        }
    }
}
