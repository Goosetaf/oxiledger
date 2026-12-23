use dioxus::prelude::*;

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
