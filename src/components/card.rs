use super::layout::Heading;
use dioxus::prelude::*;

#[component]
pub fn Card(title: Option<String>, #[props(default)] class: String, children: Element) -> Element {
    rsx! {
        section { class: "flex min-w-0 flex-col gap-4 rounded-card bg-s1 px-4 py-5 tablet:p-6 {class}",
            if let Some(title) = title {
                Heading { class: "mb-4", "{title}" }
            }
            {children}
        }
    }
}

#[component]
pub fn Metrics(#[props(default)] class: String, children: Element) -> Element {
    rsx! {
        div { class: "grid overflow-hidden rounded-card bg-s1 divide-y divide-line tablet:divide-none tablet:gap-4 tablet:bg-transparent wide:grid-cols-3 {class}",
            {children}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Tone {
    #[default]
    Neutral,
    Positive,
    Negative,
    Muted,
}

#[component]
pub fn Metric(
    label: String,
    #[props(default)] tone: Tone,
    caption: Option<String>,
    children: Element,
) -> Element {
    let color = match tone {
        Tone::Neutral => "",
        Tone::Positive => "text-pos",
        Tone::Negative => "text-neg",
        Tone::Muted => "text-t2",
    };
    rsx! {
        article { class: "min-w-0 flex flex-wrap items-baseline justify-between gap-x-3 px-4 py-3 tablet:block tablet:rounded-card tablet:bg-s1 tablet:p-5",
            p { class: "text-sm font-medium text-t2 tablet:mb-1.5", "{label}" }
            p { class: "font-figures tabular-nums text-lg tablet:text-2xl xl:text-3xl font-extrabold tracking-tight leading-tight wrap-anywhere max-tablet:text-right {color}",
                {children}
            }
            if let Some(caption) = caption {
                p { class: "mt-1 basis-full text-sm text-t3", "{caption}" }
            }
        }
    }
}

#[component]
pub fn AuthPanel(subtitle: String, children: Element) -> Element {
    rsx! {
        div { class: "grid min-h-screen place-items-center px-4 py-6",
            div { class: "w-full min-w-0 max-w-xl rounded-card bg-prism p-px shadow-raised",
                section { class: "flex flex-col gap-4 rounded-card bg-s1 px-4 py-5 sm:p-7",
                    header { class: "flex items-center gap-4 border-b border-line pb-4",
                        div { class: "grid size-12 shrink-0 place-items-center rounded-md bg-sun",
                            img { class: "size-7", src: asset!("/assets/header.svg"), alt: "" }
                        }
                        div {
                            p { class: "text-xl font-bold", "OxiLedger" }
                            p { class: "text-sm font-medium text-t3", "{subtitle}" }
                        }
                    }
                    {children}
                }
            }
        }
    }
}
