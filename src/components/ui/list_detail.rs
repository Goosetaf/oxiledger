use super::{icon, Icon, IconButton, Page};
use dioxus::{
    html::{geometry::PixelsVector2D, ScrollBehavior},
    prelude::*,
};
use std::rc::Rc;

#[derive(Clone, Copy)]
pub(super) struct Sheet {
    pub(super) row: Signal<Option<Rc<MountedData>>>,
    name: Signal<Option<Rc<MountedData>>>,
    onclose: EventHandler,
}

#[component]
pub fn ListDetail(
    open: ReadSignal<bool>,
    onclose: EventHandler,
    card: Element,
    children: Element,
) -> Element {
    let row = use_signal(|| None);
    let name = use_signal(|| None);
    let mut narrow = use_signal(|| false);
    let mut was_open = use_signal(|| false);
    let mut last_row = use_signal(|| None::<Rc<MountedData>>);
    use_context_provider(|| Sheet { row, name, onclose });

    use_effect(move || {
        let (is_open, row, name) = (open(), row(), name());
        let closing = was_open.replace(is_open) && !is_open;
        let moved = last_row
            .replace(row.clone())
            .zip(row.as_ref())
            .is_some_and(|(last, row)| !Rc::ptr_eq(&last, row));
        let target = if is_open {
            name.filter(|_| narrow())
        } else {
            row.filter(|_| closing || moved)
        };
        if let Some(target) = target {
            spawn(async move {
                let _ = target.set_focus(true).await;
            });
        }
    });

    rsx! {
        div {
            class: "outline-none xl:grid xl:grid-cols-[clamp(28.75rem,12.5rem+21vw,38.75rem)_minmax(0,1fr)] xl:gap-x-8",
            tabindex: "-1",
            onkeydown: move |event| {
                if event.key() == Key::Escape && open() && narrow() {
                    onclose.call(());
                }
            },
            div {
                class: "absolute size-px xl:hidden",
                onresize: move |event| {
                    narrow.set(event.get_border_box_size().is_ok_and(|size| size.width > 0.0));
                },
            }
            div {
                class: "min-w-0 max-xl:max-w-150",
                class: if open() { "max-phone:invisible max-phone:transition-[visibility] max-phone:duration-400" },
                Page { {children} }
            }
            section {
                class: "min-w-0 xl:-mt-4.5 xl:-mr-5.5 2xl:-mr-7.5 max-xl:fixed max-xl:inset-y-3.5 max-xl:right-3.5 max-xl:z-60
                    max-xl:w-130 max-xl:duration-400 max-xl:ease-out max-phone:inset-0 max-phone:w-auto",
                class: if open() { "max-xl:transition-[translate]" } else { "max-xl:invisible max-xl:translate-x-[calc(100%+2rem)] max-xl:transition-[translate,visibility]" },
                role: if open() && narrow() { "dialog" },
                aria_labelledby: "detail-name",
                "data-sheet": if open() { "open" },
                {card}
            }
        }
    }
}

#[component]
pub fn DetailCard(
    name: String,
    code: Option<String>,
    label: Option<String>,
    icon: Option<Element>,
    actions: Option<Element>,
    #[props(default)] full_length: bool,
    children: Element,
) -> Element {
    let Sheet {
        name: mut name_element,
        onclose,
        ..
    } = use_context();
    let mut body = use_signal(|| None::<Rc<MountedData>>);

    use_effect(use_reactive((&name, &code), move |_| {
        if let Some(body) = body.peek().clone() {
            spawn(async move {
                let _ = body
                    .scroll(PixelsVector2D::zero(), ScrollBehavior::Instant)
                    .await;
            });
        }
    }));

    rsx! {
        div {
            class: "flex flex-col rounded-card bg-prism p-px shadow-raised xl:sticky xl:top-3.5 max-xl:h-full max-phone:rounded-none max-phone:p-0",
            class: if !full_length { "xl:max-h-[calc(100dvh-1.75rem)]" },
            div { class: "flex min-h-0 flex-1 flex-col overflow-hidden rounded-card bg-s1 max-phone:rounded-none",
                div { class: "flex shrink-0 items-center gap-1.5 border-b border-line pt-safe-top pr-4 pl-1.5 phone:hidden",
                    button {
                        class: "my-2 flex min-h-11 cursor-pointer items-center gap-0.5 rounded-sm pr-3.5 pl-1 font-semibold",
                        r#type: "button",
                        onclick: move |_| onclose.call(()),
                        Icon { kind: icon::Kind::Chevron, class: "size-5.5 rotate-90" }
                        "Back"
                    }
                    span { class: "truncate text-sm text-t2", aria_hidden: "true", "{name}" }
                }
                div {
                    class: "flex flex-col gap-8 min-h-0 flex-1 overflow-y-auto px-8 pt-6 pb-8 max-xl:overscroll-contain
                        max-phone:gap-6 max-phone:px-4 max-phone:pt-5 max-phone:pb-safe-end",
                    onmounted: move |event| body.set(Some(event.data())),
                    header { class: "flex items-start gap-4",
                        div { class: "min-w-0 flex-1",
                            if let Some(label) = label {
                                p { class: "mb-1 text-xs font-medium text-t3 wrap-anywhere", "{label}" }
                            }
                            h2 {
                                id: "detail-name",
                                class: "flex flex-wrap items-baseline gap-x-2.5 gap-y-0.5 text-lg leading-tight font-semibold outline-none",
                                tabindex: "-1",
                                onmounted: move |event| name_element.set(Some(event.data())),
                                if let Some(icon) = icon {
                                    span { class: "self-center", {icon} }
                                }
                                span { class: "min-w-0 wrap-anywhere", "{name}" }
                                if let Some(code) = code {
                                    span { class: "font-figures text-sm tabular-nums text-t3 wrap-anywhere", "{code}" }
                                }
                            }
                        }
                        div { class: "-mt-2 -mr-2 flex shrink-0 items-center gap-0.5",
                            {actions}
                            IconButton {
                                class: "max-phone:hidden xl:hidden",
                                label: "Close",
                                onclick: move |_| onclose.call(()),
                                Icon { kind: icon::Kind::Close }
                            }
                        }
                    }
                    div { class: "@container flex min-w-0 flex-col gap-8", {children} }
                }
            }
        }
    }
}

#[component]
pub fn DetailSection(title: String, aside: Option<String>, children: Element) -> Element {
    rsx! {
        section { class: "min-w-0",
            div { class: "mb-3 flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1",
                h3 { class: "text-sm font-semibold text-t2", "{title}" }
                if let Some(aside) = aside {
                    span { class: "text-xs font-medium text-t3", "{aside}" }
                }
            }
            {children}
        }
    }
}
