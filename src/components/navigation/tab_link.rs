use super::shell::TAB;
use crate::navigation::Destination;
use dioxus::prelude::*;

#[component]
pub(super) fn TabLink(destination: Destination, active: bool) -> Element {
    let info = destination.info();

    rsx! {
        Link { to: info.route, class: if active { "{TAB} text-orange-400 border-t-2 border-orange-500" } else { "{TAB} text-t3" },
            {(info.icon)()}
            span { class: "max-w-full truncate", "{info.short_label}" }
        }
    }
}
