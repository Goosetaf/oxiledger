use super::icon_button::{Tooltip, ICON_BUTTON};
use dioxus::prelude::*;

#[component]
pub fn IconLink(
    #[props(into)] to: NavigationTarget<crate::Route>,
    label: String,
    children: Element,
) -> Element {
    rsx! {
        Link { to, class: ICON_BUTTON, aria_label: label.clone(),
            {children}
            Tooltip { label }
        }
    }
}
