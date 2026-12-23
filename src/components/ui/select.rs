use super::CONTROL;
use dioxus::prelude::*;

#[component]
pub fn Select(
    #[props(default)] class: String,
    onchange: EventHandler<String>,
    #[props(extends = GlobalAttributes, extends = select)] attributes: Vec<Attribute>,
    children: Element,
) -> Element {
    rsx! {
        select { class: "{CONTROL} {class}", onchange: move |event| onchange.call(event.value()), ..attributes, {children} }
    }
}
