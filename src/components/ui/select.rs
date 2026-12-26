use super::{icon, Icon, CONTROL};
use dioxus::prelude::*;

#[component]
pub fn Select(
    #[props(default)] class: String,
    onchange: EventHandler<String>,
    #[props(extends = GlobalAttributes, extends = select)] attributes: Vec<Attribute>,
    children: Element,
) -> Element {
    rsx! {
        div { class: "relative min-w-0",
            select {
                class: "{CONTROL} peer cursor-pointer appearance-none truncate pr-10 disabled:cursor-default {class}",
                onchange: move |event| onchange.call(event.value()),
                ..attributes,
                {children}
            }
            Icon {
                kind: icon::Kind::Chevron,
                class: "pointer-events-none absolute inset-y-0 right-3 my-auto size-4.5 text-t2 peer-disabled:text-t3",
            }
        }
    }
}
