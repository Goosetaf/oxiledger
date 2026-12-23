use super::button::{button_classes, Kind, Size};
use dioxus::prelude::*;

#[component]
pub fn ButtonLink(
    #[props(into)] to: NavigationTarget<crate::Route>,
    #[props(default)] kind: Kind,
    #[props(default)] size: Size,
    #[props(default)] class: String,
    aria_label: Option<String>,
    onclick: Option<EventHandler<MouseEvent>>,
    children: Element,
) -> Element {
    rsx! {
        Link {
            to,
            class: button_classes(kind, size, &class),
            aria_label,
            onclick: move |event| {
                if let Some(callback) = onclick {
                    callback.call(event);
                }
            },
            {children}
        }
    }
}
