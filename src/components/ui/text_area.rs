use super::CONTROL;
use dioxus::prelude::*;

#[component]
pub fn TextArea(
    #[props(default)] class: String,
    oninput: EventHandler<String>,
    #[props(extends = GlobalAttributes, extends = textarea)] attributes: Vec<Attribute>,
) -> Element {
    rsx! {
        textarea { class: "{CONTROL} min-h-24 resize-y py-3 {class}", oninput: move |event| oninput.call(event.value()), ..attributes }
    }
}
