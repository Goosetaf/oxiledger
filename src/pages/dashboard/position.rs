use crate::{
    components::{
        currency::figure::AmountFigure,
        ui::{Card, Chip, Tone},
    },
    models::currency::Money,
};
use chrono::{Datelike, Duration, NaiveDate};
use dioxus::prelude::*;
use std::fmt::Write;

#[component]
pub(super) fn Position(today: NaiveDate, daily: Vec<Money>) -> Element {
    let Some(total) = daily.last() else {
        return rsx! {};
    };
    let delta = total.checked_sub(&daily[0]);
    rsx! {
        Card {
            div { class: "flex flex-wrap items-end justify-between gap-x-4 gap-y-2",
                div { class: "min-w-0",
                    h2 { class: "mb-1 text-[15px] font-medium text-t2", "Net position" }
                    AmountFigure { amount: total.clone() }
                }
                if let Some(change) = delta {
                    Chip {
                        tone: match change.amount.cmp(&0) {
                            std::cmp::Ordering::Less => Tone::Error,
                            std::cmp::Ordering::Greater => Tone::Success,
                            std::cmp::Ordering::Equal => Tone::Neutral,
                        },
                        span { class: "font-figures text-[15px] font-semibold wrap-anywhere",
                            if change.amount > 0 { "↑ +" } else if change.amount < 0 { "↓ " }
                            {change.format_amount()}
                            {today.format(" in %B").to_string()}
                        }
                    }
                }
            }
            Chart { today, daily }
        }
    }
}

#[component]
fn Chart(today: NaiveDate, daily: Vec<Money>) -> Element {
    let mut selected = use_signal(|| None::<usize>);
    let mut width = use_signal(|| 0.0_f64);
    let end = today.day() as usize;
    let select = move |event: PointerEvent| {
        let width = *width.peek();
        if width > 0.0 {
            let ratio = (event.element_coordinates().x / width).clamp(0.0, 1.0);
            let day = (ratio * end as f64).round() as usize;
            if *selected.peek() != Some(day) {
                selected.set(Some(day));
            }
        }
    };
    let opening = today - Duration::days(end as i64);
    let date = |i: usize| opening + Duration::days(i as i64);
    let low = daily.iter().map(|m| m.amount).min().unwrap_or_default();
    let high = daily.iter().map(|m| m.amount).max().unwrap_or_default();
    let x = |i: usize| i as f64 * 100.0 / end as f64;
    let y = |v: i64| {
        if high == low {
            50.0
        } else {
            90.0 - 80.0 * (i128::from(v) - i128::from(low)) as f64
                / (i128::from(high) - i128::from(low)) as f64
        }
    };
    let mut line = format!("M0 {}", y(daily[0].amount));
    for (i, amount) in daily.iter().enumerate().skip(1) {
        let _ = write!(line, "H{}V{}", x(i), y(amount.amount));
    }
    let index = selected().unwrap_or(end).min(end);
    let value = &daily[index];
    let left = x(index);
    let top = y(value.amount);
    let ticks = if high == low {
        vec![low]
    } else {
        vec![high, low]
    };
    rsx! {
        div { class: "flex gap-2 font-figures text-[13px] font-medium text-t3",
            div { class: "@container/plot relative mb-6 ml-1 h-40 min-w-0 flex-1 phone:h-56",
                svg { view_box: "0 0 100 100", preserve_aspect_ratio: "none", class: "size-full", "aria-hidden": "true",
                    for level in [10, 50, 90] {
                        path { d: "M0 {level}H100", stroke: "var(--line)", vector_effect: "non-scaling-stroke" }
                    }
                    path { d: "{line}V100H0Z", fill: "#CDB2FF", fill_opacity: ".12" }
                    path { d: "{line}", stroke: "#E4D8FF", stroke_width: "2.5", fill: "none", vector_effect: "non-scaling-stroke", stroke_linejoin: "round" }
                }
                span { class: "absolute top-full mt-1 left-0", {opening.format("%-d %b").to_string()} }
                for day in (8..end.saturating_sub(4)).step_by(7) {
                    span { class: "absolute top-full mt-1 -translate-x-1/2", class: if day != 15 { "@max-[260px]/plot:hidden" }, left: "{x(day)}%", "{day}" }
                }
                span { class: "absolute top-full right-0 mt-1", "Today" }
                if selected().is_some() {
                    div { class: "absolute inset-y-0 w-px bg-t2", left: "{left}%" }
                    div {
                        class: "absolute z-10 w-36 -translate-x-1/2 rounded-sm bg-lilac px-3 py-2 text-dk shadow-raised pointer-events-none",
                        left: "clamp(4.5rem, {left}%, 100% - 4.5rem)",
                        class: if top > 50.0 { "top-0" } else { "bottom-0" },
                        {date(index).format("%-d %b").to_string()}
                        b { class: "block text-[15px] wrap-anywhere", "{value}" }
                    }
                }
                span { class: "absolute size-3.5 -translate-1/2 rounded-full border-[3px] border-s1 bg-lilac pointer-events-none", top: "{top}%", left: "{left}%" }
                div {
                    class: "absolute inset-0 cursor-crosshair touch-pan-y",
                    onresize: move |event| {
                        if let Ok(size) = event.get_content_box_size() {
                            width.set(size.width);
                        }
                    },
                    onpointerdown: select,
                    onpointermove: select,
                    role: "slider", tabindex: "0", aria_label: "Daily net position",
                    aria_valuemin: "0", aria_valuemax: "{end}", aria_valuenow: "{index}",
                    aria_valuetext: format!("{}: {value}", date(index).format("%-d %b")),
                    onfocus: move |_| { if selected.peek().is_none() { selected.set(Some(end)); } },
                    onblur: move |_| selected.set(None),
                    onpointerleave: move |event| {
                        if event.pointer_type() == "mouse" {
                            selected.set(None);
                        }
                    },
                    onkeydown: move |event| {
                        let next = match event.key() {
                            Key::ArrowLeft | Key::ArrowDown => index.saturating_sub(1),
                            Key::ArrowRight | Key::ArrowUp => (index + 1).min(end),
                            Key::Home => 0,
                            Key::End => end,
                            Key::Escape => { selected.set(None); return; },
                            _ => return,
                        };
                        event.prevent_default();
                        selected.set(Some(next));
                    },
                }
            }
            div { class: "relative mb-6 grid max-w-[34%]",
                for tick in ticks {
                    span { class: "relative col-start-1 row-start-1 h-fit -translate-y-1/2 wrap-anywhere", top: "{y(tick)}%",
                        {Money::new(tick, &value.currency).format_amount()}
                    }
                }
            }
        }
    }
}
