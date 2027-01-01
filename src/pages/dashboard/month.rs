use crate::{
    components::ui::{Card, Chip, Heading},
    models::currency::Money,
};
use chrono::{Datelike, NaiveDate};
use dioxus::prelude::*;

#[component]
pub(super) fn Month(today: NaiveDate, income: Money, spent: Money, kept: Money) -> Element {
    let days = today.num_days_in_month();
    let scale = income.amount.max(spent.amount).max(kept.amount);
    let stacks = [
        ("Income", &income, "#FFD976", "#E0A21A", "#B37B00"),
        ("Spent", &spent, "#FFB3C4", "#E86F8D", "#B84865"),
        ("Kept", &kept, "#A8F0C6", "#48C384", "#2A9460"),
    ];
    rsx! {
        Card { class: "@container",
            div { class: "grid gap-2 @min-[600px]:grid-cols-[13rem_minmax(0,1fr)] @min-[600px]:gap-7",
                div {
                    div { class: "flex flex-wrap items-center justify-between gap-2",
                        Heading { {today.format("%B").to_string()} }
                        Chip { "Day {today.day()} of {days}" }
                    }
                    if income.amount > 0 {
                        p { class: "mt-3 flex flex-wrap items-baseline gap-x-3 text-t2",
                            span { class: "font-figures text-[3.25rem] leading-none font-extrabold tracking-tight text-t1 wrap-anywhere phone:text-[4rem]",
                                {kept_percent(kept.amount, income.amount)}
                            }
                            "of income kept"
                        }
                    } else {
                        p { class: "mt-3 text-t2", "No positive income this month" }
                    }
                }
                div { class: "mx-auto w-full max-w-[32.5rem] min-w-0",
                    if scale > 0 {
                        svg { view_box: "0 0 460 252", class: "w-full", "aria-hidden": "true",
                            ellipse { cx: "230", cy: "234", rx: "214", ry: "12", fill: "var(--page)" }
                            for (i, (_, amount, face, edge, rim)) in stacks.iter().enumerate() {
                                if amount.amount > 0 {
                                    {coins(77 + 153 * i, amount.amount as f64 / scale as f64, face, edge, rim, i == 2)}
                                }
                            }
                        }
                    }
                    dl { class: "mt-1 grid grid-cols-3 gap-1 text-center",
                        for (i, (name, amount, ..)) in stacks.iter().enumerate() {
                            div {
                                dt { class: "text-sm text-t2", "{name}" }
                                dd { class: "font-figures text-[clamp(.875rem,5cqw,1.0625rem)] font-bold wrap-anywhere tabular-nums",
                                    class: if amount.amount < 0 { "text-neg" } else if i == 2 && amount.amount > 0 { "text-pos" },
                                    {amount.format_amount()}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn kept_percent(kept: i64, income: i64) -> String {
    let percent = (i128::from(kept).abs() * 100 + i128::from(income) / 2) / i128::from(income);
    match (kept.signum(), percent) {
        (-1, 0) => "0 %".into(),
        (-1, _) => format!("−{percent} %"),
        _ => format!("{percent} %"),
    }
}

fn coins(x: usize, fraction: f64, face: &str, edge: &str, rim: &str, crab: bool) -> Element {
    let height = (184.0 * fraction).max(3.0);
    let count = (height / 8.0).round().max(1.0) as usize;
    let top = 228.0 - height;
    rsx! {
        g { transform: "translate({x} 0)", class: "origin-bottom [transform-box:fill-box] animate-stack",
            if crab {
                g { transform: "translate(0 {top})",
                    rect { x: "-31", y: "-35", width: "62", height: "46", rx: "21", fill: "#86381A" }
                    rect { x: "-31", y: "-39", width: "62", height: "46", rx: "21", fill: "#C8622C" }
                    for cx in [-11, 11] {
                        circle { cx: "{cx}", cy: "-24", r: "3.6", fill: "var(--page)" }
                    }
                }
            }
            path { d: "M-54 {top}V228a54 14 0 0 0 108 0V{top}Z", fill: "{edge}" }
            for index in 0..count {
                path {
                    d: format!("M-54 {}a54 14 0 0 0 108 0", 228.0 - index as f64 * height / count as f64),
                    stroke: "{rim}", stroke_width: "1.4", fill: "none",
                }
            }
            ellipse { cy: "{top}", rx: "54", ry: "14", fill: "{face}" }
            ellipse { cy: "{top}", rx: "42", ry: "9.5", fill: "none", stroke: "{edge}", stroke_width: "2", opacity: ".55" }
            if crab {
                for side in [-1, 1] {
                    g { transform: "translate(0 {top}) scale({side} 1)",
                        path { d: "M34 -6L40 -9A8 8 0 1 1 33 -12Z", fill: "#86381A" }
                        path { d: "M34 -9L40 -12A8 8 0 1 1 33 -15Z", fill: "#C8622C" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::kept_percent;

    #[test]
    fn percentages_round_without_negative_zero() {
        assert_eq!(kept_percent(-20, 10_000), "0 %");
        assert_eq!(kept_percent(-500, 10_000), "−5 %");
        assert_eq!(kept_percent(32_741, 48_900), "67 %");
    }
}
