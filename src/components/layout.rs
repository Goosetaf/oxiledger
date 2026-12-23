use dioxus::prelude::*;

pub const PAGE: &str = "ml-(--gutter-left) mr-(--gutter-right) tablet:mx-auto tablet:w-[calc(100%-4rem)] tablet:max-w-page";
pub const HEADER: &str =
    "flex flex-wrap items-center justify-between gap-3 tablet:max-wide:flex-col \
    tablet:max-wide:items-stretch";
pub const TITLE: &str =
    "text-3xl tablet:text-4xl font-extrabold leading-tight tracking-tight wrap-anywhere";
pub const HEADING: &str = "text-xl font-bold leading-tight wrap-anywhere";
pub const EMPTY: &str =
    "flex min-w-0 flex-col items-center gap-3 rounded-card bg-s1 px-4 py-6 text-center";
pub const EMPTY_ICON: &str = "grid size-14 place-items-center rounded-lg bg-s2 text-xl text-sun";
pub const CHIP: &str =
    "inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-sm font-medium";

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Tone {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

#[component]
pub fn Notice(
    #[props(default)] tone: Tone,
    #[props(default)] class: String,
    children: Element,
) -> Element {
    let colors = match tone {
        Tone::Info => "bg-s2 text-lilac",
        Tone::Success => "bg-positive-soft text-pos",
        Tone::Warning => "bg-warning-soft text-warn",
        Tone::Error => "bg-negative-soft text-neg",
    };
    rsx! {
        div { class: "flex flex-wrap items-start gap-2 rounded-lg px-4 py-3 wrap-anywhere {colors} {class}",
            {children}
        }
    }
}
