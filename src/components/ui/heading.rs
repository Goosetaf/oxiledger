use dioxus::prelude::*;

#[component]
pub fn Heading(#[props(default)] class: String, children: Element) -> Element {
    rsx! {
        h2 { class: "text-xl font-bold leading-tight wrap-anywhere {class}", {children} }
    }
}
