use super::Tone;
use dioxus::prelude::*;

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
