use super::{icon, list_detail::Sheet, Icon};
use crate::Route;
use dioxus::prelude::*;
use std::rc::Rc;

#[derive(Clone, Copy)]
struct Expanded(Signal<bool>);

#[component]
pub fn ListPanel(title: Option<String>, total: Option<String>, children: Element) -> Element {
    let mut expanded = use_signal(|| true);
    use_context_provider(|| Expanded(expanded));

    rsx! {
        section { class: "rounded-card bg-s1/50 px-2 phone:[section+&]:mt-2 max-phone:px-1",
            if let Some(title) = title {
                h2 {
                    button {
                        class: "group/panel flex min-h-16 w-full cursor-pointer items-center gap-3 rounded-lg py-2 pr-2 pl-4 text-left text-xl max-narrow:text-lg
                            -outline-offset-3 max-phone:gap-2 max-phone:pr-1 max-phone:pl-3",
                        r#type: "button",
                        aria_expanded: "{expanded}",
                        onclick: move |_| expanded.toggle(),
                        span { class: "min-w-0 flex-1 leading-tight font-semibold tracking-tight wrap-anywhere", "{title}" }
                        if let Some(total) = total {
                            span { class: "shrink-0 font-figures leading-none font-bold tracking-tight whitespace-nowrap tabular-nums", "{total}" }
                        }
                        span { class: "grid size-8 shrink-0 place-items-center rounded-sm text-t3 group-hover/panel:bg-s2 group-hover/panel:text-t1",
                            Icon {
                                kind: icon::Kind::Chevron,
                                class: if expanded() { "size-5 transition-transform duration-400 ease-spring" } else { "size-5 -rotate-90 transition-transform duration-400 ease-spring" },
                            }
                        }
                    }
                }
            } else {
                div { class: "h-2" }
            }
            div {
                class: "grid duration-400 ease-settle",
                class: if expanded() { "grid-rows-[1fr] transition-[grid-template-rows]" } else { "invisible grid-rows-[0fr] transition-[grid-template-rows,visibility]" },
                div { class: "min-h-0 overflow-hidden",
                    ul { class: "pb-2", role: "list", {children} }
                }
            }
        }
    }
}

#[component]
pub fn ListRow(
    name: String,
    code: Option<String>,
    note: Option<String>,
    icon: Option<Element>,
    #[props(default)] selected: bool,
    #[props(default)] muted: bool,
    to: Option<Route>,
    onclick: Option<EventHandler<MouseEvent>>,
    children: Element,
) -> Element {
    const ROW: &str = "flex min-h-14 w-full items-stretch gap-3 rounded-lg pl-4 text-left transition-colors \
        -outline-offset-3 card-shown:aria-[current]:bg-selected card-shown:aria-[current]:inset-shadow-pressed \
        card-shown:aria-[current]:inset-ring-2 card-shown:aria-[current]:inset-ring-lilac-e max-phone:gap-2.5 max-phone:pl-3";

    let sheet = use_hook(try_consume_context::<Sheet>);
    let panel = use_hook(try_consume_context::<Expanded>);
    let mut element = use_signal(|| None::<Rc<MountedData>>);

    use_effect(use_reactive(&selected, move |selected| {
        if let Some(mut sheet) = sheet.filter(|_| selected && element().is_some()) {
            if let Some(Expanded(mut expanded)) = panel {
                expanded.set(true);
            }
            sheet.row.set(element());
        }
    }));

    let onmounted = move |event: MountedEvent| element.set(Some(event.data()));
    let onselect = move |event| {
        if let Some(callback) = onclick {
            callback.call(event);
        }
    };
    let opens = to.is_some() || onclick.is_some();
    let content = rsx! {
        if let Some(icon) = icon {
            span { class: "flex shrink-0 items-center text-t3 card-shown:group-aria-[current]/row:text-lilac", {icon} }
        }
        span { class: "flex min-w-0 flex-1 items-center gap-3 border-t border-s2 py-2
                group-hover/row:border-transparent in-[li:first-child]:border-transparent in-[li:has(a:hover,button:hover)+li]:border-transparent
                card-shown:group-aria-[current]/row:border-transparent card-shown:in-[li:has([aria-current])+li]:border-transparent",
            class: if opens { "pr-13 max-phone:pr-11 max-narrow:pr-3" } else { "pr-4 max-phone:pr-3" },
            class: if muted { "text-t2" },
            span { class: "flex min-w-0 flex-1 flex-wrap items-baseline gap-x-2",
                class: if opens { "phone:flex-nowrap" },
                span { class: "min-w-0 wrap-anywhere", class: if opens { "phone:truncate" }, "{name}" }
                if let Some(code) = code {
                    span { class: "shrink-0 font-figures text-xs font-semibold tabular-nums text-t3 card-shown:group-aria-[current]/row:text-lilac/80", "{code}" }
                }
                if let Some(note) = note {
                    span { class: "shrink-0 text-xs text-t3 card-shown:group-aria-[current]/row:text-lilac/80", "{note}" }
                }
            }
            span { class: "shrink-0 text-right font-figures font-medium tabular-nums", {children} }
        }
    };

    rsx! {
        li {
            if let Some(to) = to {
                Link {
                    to,
                    class: "{ROW} group/row hover:bg-s1",
                    aria_current: if selected { "true" },
                    onmounted,
                    onclick: onselect,
                    {content}
                }
            } else if onclick.is_some() {
                button {
                    class: "{ROW} group/row cursor-pointer hover:bg-s1",
                    r#type: "button",
                    aria_current: if selected { "true" },
                    onmounted,
                    onclick: onselect,
                    {content}
                }
            } else {
                div { class: ROW, {content} }
            }
        }
    }
}
