use super::Category;
use crate::{
    components::ui::{Card, Heading},
    models::currency::Money,
};
use dioxus::prelude::*;
use uuid::Uuid;

pub(super) const COLORS: [&str; 10] = [
    "#6BB3F1", "#F47C9C", "#E1B051", "#6CCA96", "#A691FA", "#BAD56C", "#61CABF", "#F79769",
    "#D989E5", "#B6ABC6",
];

#[component]
pub(super) fn Spending(spent: Money, categories: Vec<Category>) -> Element {
    let selection = use_signal(|| Selection::Hover);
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
                div { class: "relative -mx-0.5 h-56 phone:h-66", role: "group", aria_label: "Spending by category",
                    {tiles(&categories[..positive], 0, total, Rect::FULL, selection)}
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
                        li { key: "{category.id}", class: "relative min-w-0",
                            if i < positive {
                                CategoryButton { category: category.clone(), index: i, total, selection }
                            } else {
                                div { class: ROW,
                                    {legend(category, COLORS[i % COLORS.len()])}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

const ROW: &str =
    "flex min-h-11 w-full items-center gap-2.5 text-left text-sm text-t2 phone:min-h-7.5";

fn legend(category: &Category, color: &str) -> Element {
    rsx! {
        span { class: "size-3 shrink-0 rounded-[4px]", background_color: "{color}" }
        span { class: "min-w-0 flex-1 truncate", "{category.name}" }
        span { class: "max-w-3/5 text-right font-figures font-semibold wrap-anywhere text-t1 tabular-nums",
            {category.amount.format_amount()}
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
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

fn tiles(
    items: &[Category],
    offset: usize,
    total: f64,
    area: Rect,
    selection: Signal<Selection>,
) -> Element {
    if items.is_empty() {
        return rsx! {};
    }
    if let [item] = items {
        return rsx! {
            CategoryButton { category: item.clone(), index: offset, total, area, selection }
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
        {tiles(&items[..split], offset, total, a, selection)}
        {tiles(&items[split..], offset + split, total, b, selection)}
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Tile(Uuid),
    Legend(Uuid),
}

#[derive(Clone, Copy, PartialEq)]
enum Selection {
    Hover,
    Dismissed,
    Preview(Target),
    Pinned(Target),
}

#[component]
fn CategoryButton(
    category: Category,
    index: usize,
    total: f64,
    area: Option<Rect>,
    mut selection: Signal<Selection>,
) -> Element {
    let mut button = use_signal(|| None);
    let mut mouse_click = use_signal(|| false);
    let color = COLORS[index % COLORS.len()];
    let share = format!("{:.1} %", category.amount.amount as f64 * 100.0 / total).replace('.', ",");
    let target = if area.is_some() {
        Target::Tile(category.id)
    } else {
        Target::Legend(category.id)
    };
    let preview = Selection::Preview(target);
    let pinned = Selection::Pinned(target);
    let hover = selection() == Selection::Hover;
    let active = selection() == pinned || selection() == preview;
    let position = area.map(|rect| {
        let Rect {
            x,
            y,
            width,
            height,
        } = rect;
        format!("left:{x}%;top:{y}%;width:{width}%;height:{height}%")
    });
    let placement = match area {
        Some(rect) if rect.y + rect.height / 2.0 > 50.0 => "top-2",
        Some(_) => "bottom-2",
        None => "bottom-full mb-1",
    };

    rsx! {
        button {
            r#type: "button",
            class: "cursor-pointer touch-manipulation rounded-sm focus-visible:z-10",
            class: if hover { "group/category hover:[&+div]:block" },
            class: if area.is_some() { "absolute p-0.5 text-left" } else { "{ROW}" },
            class: if hover && area.is_none() { "hover:bg-s3" },
            class: if active && area.is_none() { "bg-s3" },
            style: position,
            aria_label: "{category.name}, {category.amount}, {share}",
            aria_pressed: selection() == pinned,
            onmounted: move |event| button.set(Some(event.data())),
            onpointerdown: move |event| mouse_click.set(event.pointer_type() == "mouse"),
            onpointerenter: move |event| {
                if event.pointer_type() == "mouse" && !hover {
                    selection.set(Selection::Hover);
                }
            },
            onfocus: move |_| {
                if !*mouse_click.peek() && *selection.peek() != pinned {
                    selection.set(preview);
                }
            },
            onblur: move |_| {
                if active {
                    selection.set(Selection::Hover);
                }
            },
            onkeydown: move |event| {
                mouse_click.set(false);
                if event.key() == Key::Escape {
                    selection.set(Selection::Dismissed);
                }
            },
            onclick: move |_| {
                if mouse_click.replace(false) {
                    selection.set(Selection::Hover);
                } else if *selection.peek() == pinned {
                    selection.set(Selection::Dismissed);
                } else {
                    selection.set(pinned);
                    if let Some(node) = button.peek().clone() {
                        spawn(async move { let _ = node.set_focus(true).await; });
                    }
                }
            },
            if let Some(rect) = area {
                span {
                    class: "@container/tile block size-full overflow-hidden rounded-sm text-dk transition duration-200 ease-spring
                        group-hover/category:brightness-105 group-hover/category:inset-ring-2 group-hover/category:inset-ring-white",
                    class: if active { "brightness-105 inset-ring-2 inset-ring-white" },
                    background_color: color,
                    if rect.height >= 20.0 {
                        span { class: "hidden p-2.5 font-figures text-sm font-bold @min-[68px]/tile:block",
                            if rect.height >= 49.0 {
                                span { class: "mb-1 hidden @min-[106px]/tile:block",
                                    span { class: "line-clamp-2 font-body text-[15px] leading-tight wrap-anywhere font-semibold", "{category.name}" }
                                    span { class: "block truncate text-[15px]", {category.amount.format_amount()} }
                                }
                            }
                            span { class: "opacity-75", "{share}" }
                        }
                    }
                }
            } else {
                {legend(&category, color)}
            }
        }
        div {
            class: "pointer-events-none absolute z-20 w-56 max-w-full -translate-x-1/2 rounded-md p-3 text-dk shadow-raised ring-2 ring-page transition duration-150 ease-settle starting:scale-95 starting:opacity-0 {placement}",
            class: if !active { "hidden" },
            left: match area {
                Some(rect) => format!("clamp(min(50%, 7rem), {}%, 100% - 7rem)", rect.x + rect.width / 2.0),
                None => "50%".to_string(),
            },
            background_color: color,
            aria_hidden: "true",
            span { class: "block text-sm font-semibold wrap-anywhere", "{category.name}" }
            span { class: "mt-1 flex flex-wrap items-center justify-between gap-x-2 gap-y-1 font-figures font-bold tabular-nums",
                span { class: "text-xl wrap-anywhere", "{category.amount}" }
                span { class: "rounded-full bg-page/10 px-2 py-0.5 text-sm", "{share}" }
            }
        }
    }
}
