use super::Tone;
use dioxus::prelude::*;

#[component]
pub fn Chip(#[props(default = Tone::Neutral)] tone: Tone, children: Element) -> Element {
    rsx! {
        span { class: "inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-sm font-medium {tone.colors()}", {children} }
    }
}
