use dioxus::prelude::*;

#[component]
pub fn Page(children: Element) -> Element {
    rsx! {
        div { class: "flex flex-col gap-6 ml-(--gutter-left) mr-(--gutter-right) tablet:mx-auto tablet:w-[calc(100%-4rem)] tablet:max-w-page",
            {children}
        }
    }
}

#[component]
pub fn PageTitle(children: Element) -> Element {
    rsx! {
        h1 { class: "text-3xl tablet:text-4xl font-extrabold leading-tight tracking-tight wrap-anywhere", {children} }
    }
}

#[component]
pub fn PageHeader(
    title: String,
    subtitle: Option<String>,
    #[props(default)] hide_subtitle_on_mobile: bool,
    detail: Option<Element>,
    children: Element,
) -> Element {
    rsx! {
        div { class: "flex flex-wrap items-center justify-between gap-3 tablet:max-wide:flex-col tablet:max-wide:items-stretch",
            div {
                PageTitle { "{title}" }
                if let Some(subtitle) = subtitle {
                    p {
                        class: "mt-1.5 wrap-anywhere text-t2",
                        class: if hide_subtitle_on_mobile { "max-tablet:hidden" },
                        "{subtitle}"
                    }
                }
                {detail}
            }
            {children}
        }
    }
}

#[component]
pub fn Heading(#[props(default)] class: String, children: Element) -> Element {
    rsx! {
        h2 { class: "text-xl font-bold leading-tight wrap-anywhere {class}", {children} }
    }
}

#[component]
pub fn EmptyState(title: Option<String>, description: String, children: Element) -> Element {
    rsx! {
        div { class: "flex min-w-0 flex-col items-center gap-3 rounded-card bg-s1 px-4 py-6 text-center",
            if let Some(title) = title {
                div { class: "grid size-14 place-items-center rounded-lg bg-s2 text-xl text-sun", aria_hidden: "true", "+" }
                h3 { class: "text-xl font-bold leading-tight wrap-anywhere", "{title}" }
            }
            p { class: "text-t2", "{description}" }
            {children}
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Neutral,
    Info,
    Success,
    Warning,
    Error,
}

impl Tone {
    fn colors(self) -> &'static str {
        match self {
            Self::Neutral => "bg-s3 text-t2",
            Self::Info => "bg-s2 text-lilac",
            Self::Success => "bg-positive-soft text-pos",
            Self::Warning => "bg-warning-soft text-warn",
            Self::Error => "bg-negative-soft text-neg",
        }
    }
}

#[component]
pub fn Chip(#[props(default = Tone::Neutral)] tone: Tone, children: Element) -> Element {
    rsx! {
        span { class: "inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-sm font-medium {tone.colors()}", {children} }
    }
}

#[component]
pub fn Notice(
    #[props(default = Tone::Info)] tone: Tone,
    #[props(default)] class: String,
    children: Element,
) -> Element {
    rsx! {
        div { class: "flex flex-wrap items-start gap-2 rounded-lg px-4 py-3 wrap-anywhere {tone.colors()} {class}",
            {children}
        }
    }
}
