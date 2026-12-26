use super::crab::Crab;
use crate::components::ui::{icon, Heading, Icon, Notice, Tone};
use crate::models::currency::Money;
use dioxus::prelude::*;

const FIGURE: &str = "font-figures text-lg font-bold tabular-nums wrap-anywhere";

#[component]
pub fn BalancePanel(
    debit: Option<Money>,
    credit: Option<Money>,
    currency: String,
    problem: Option<String>,
) -> Element {
    let (held_debit, held_credit) = debit
        .as_ref()
        .zip(credit.as_ref())
        .map_or((0, 0), |(debit, credit)| (debit.amount, credit.amount));
    let format_total = |total: Option<Money>| {
        total.map_or_else(|| "Overflow".to_string(), |total| total.format_amount())
    };
    let balanced = problem.is_none();
    let (tone, icon, verdict) = match problem {
        Some(problem) => (Tone::Error, icon::Kind::Alert, problem),
        None => (Tone::Success, icon::Kind::Check, "Balanced".to_string()),
    };

    rsx! {
        section { class: "bg-s2 px-4 py-5 phone:p-6",
            div { class: "grid gap-4 gap-x-8 @xl:grid-cols-2 @xl:items-center @5xl:sticky @5xl:top-6 @5xl:grid-cols-1",
                div { class: "col-span-full flex items-baseline justify-between gap-4",
                    Heading { "Balance" }
                    span { class: "text-sm text-t3", "{currency}" }
                }
                Crab { debit: held_debit, credit: held_credit, balanced }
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
