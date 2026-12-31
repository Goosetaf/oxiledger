use super::Category;
use crate::{
    components::ui::{Card, Heading},
    models::currency::Money,
};
use dioxus::prelude::*;

pub(super) const COLORS: [&str; 10] = [
    "#6BB3F1", "#F47C9C", "#E1B051", "#6CCA96", "#A691FA", "#BAD56C", "#61CABF", "#F79769",
    "#D989E5", "#B6ABC6",
];

#[component]
pub(super) fn Spending(spent: Money, categories: Vec<Category>) -> Element {
    let positive = categories.partition_point(|c| c.amount.amount > 0);
    let total = categories[..positive]
        .iter()
        .map(|c| c.amount.amount as f64)
        .sum::<f64>();
    rsx! {
        Card { class: "@container",
            div { class: "flex flex-wrap items-baseline justify-between gap-2",
                Heading { "Spending" }
                span { class: "font-figures text-[17px] font-bold wrap-anywhere", "{spent}" }
            }
            if positive > 0 {
                div { class: "relative -mx-0.5 h-56 phone:h-66", aria_hidden: "true",
                    {tiles(&categories[..positive], 0, total, Rect::FULL)}
                }
            }
            if categories.is_empty() {
                p { class: "text-t2", "No spending this month." }
            } else {
                if positive < categories.len() {
                    p { class: "text-sm text-t2", "Net refunds are deducted from the total and listed below." }
                }
                ul { class: "grid gap-x-6 gap-y-0.5 @min-[441px]:grid-cols-2 @min-[760px]:grid-cols-3",
                    for (i, category) in categories.iter().enumerate() {
                        li { class: "flex min-h-7.5 min-w-0 items-center gap-2.5 text-sm text-t2",
                            span { class: "size-3 shrink-0 rounded-[4px]", background_color: COLORS[i % COLORS.len()] }
                            span { class: "min-w-0 flex-1 truncate", title: "{category.name}", "{category.name}" }
                            span { class: "max-w-3/5 text-right font-figures font-semibold wrap-anywhere text-t1 tabular-nums",
                                {category.amount.format_amount()}
                            }
                        }
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    const FULL: Self = Self {
        x: 0.,
        y: 0.,
        width: 100.,
        height: 100.,
    };

    fn split(self, fraction: f64) -> (Self, Self) {
        if self.width * 2.0 >= self.height {
            let width = self.width * fraction;
            (
                Self { width, ..self },
                Self {
                    x: self.x + width,
                    width: self.width - width,
                    ..self
                },
            )
        } else {
            let height = self.height * fraction;
            (
                Self { height, ..self },
                Self {
                    y: self.y + height,
                    height: self.height - height,
                    ..self
                },
            )
        }
    }
}

fn tiles(items: &[Category], offset: usize, total: f64, area: Rect) -> Element {
    if items.is_empty() {
        return rsx! {};
    }
    if let [item] = items {
        let share = format!("{:.1} %", item.amount.amount as f64 * 100.0 / total).replace('.', ",");
        let Rect {
            x,
            y,
            width,
            height,
        } = area;
        return rsx! {
            div { class: "absolute p-0.5", left: "{x}%", top: "{y}%", width: "{width}%", height: "{height}%",
                div {
                    class: "@container/tile size-full overflow-hidden rounded-sm text-dk transition duration-300 ease-spring hover:-translate-y-0.5 hover:brightness-105",
                    background_color: COLORS[offset % COLORS.len()],
                    title: "{item.name} · {item.amount} · {share}",
                    if height >= 20.0 {
                        div { class: "hidden p-2.5 font-figures text-sm font-bold @min-[68px]/tile:block",
                            if height >= 49.0 {
                                div { class: "mb-1 hidden @min-[106px]/tile:block",
                                    span { class: "line-clamp-2 font-body text-[15px] leading-tight wrap-anywhere font-semibold", "{item.name}" }
                                    span { class: "block truncate text-[15px]", {item.amount.format_amount()} }
                                }
                            }
                            span { class: "opacity-75", "{share}" }
                        }
                    }
                }
            }
        };
    }
    let sum = items.iter().map(|c| c.amount.amount as f64).sum::<f64>();
    let mut first = items[0].amount.amount as f64;
    let mut split = 1;
    while split < items.len() - 1 && first + items[split].amount.amount as f64 / 2.0 < sum / 2.0 {
        first += items[split].amount.amount as f64;
        split += 1;
    }
    let (a, b) = area.split(first / sum);
    rsx! {
        {tiles(&items[..split], offset, total, a)}
        {tiles(&items[split..], offset + split, total, b)}
    }
}
