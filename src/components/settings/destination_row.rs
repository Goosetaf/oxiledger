use crate::{
    navigation::{Destination, NavPreferences},
    preferences::use_preferences,
};
use dioxus::prelude::*;
use dioxus_free_icons::{
    icons::ld_icons::{LdChevronDown, LdChevronUp, LdEye, LdEyeOff},
    Icon,
};

#[component]
pub fn DestinationRow(
    destination: Destination,
    #[props(default)] hidden: bool,
    #[props(default)] first: bool,
    #[props(default)] last: bool,
) -> Element {
    let store = use_preferences();
    const ROW_BUTTON: &str = "grid size-10 place-items-center first:rounded-l-md last:rounded-r-md text-t3 cursor-pointer \
        enabled:hover:bg-s3 enabled:hover:text-t1 focus-visible:bg-s3 disabled:opacity-55 \
        disabled:cursor-default tablet:size-9";
    let info = destination.info();

    let edit = move |change: fn(&mut NavPreferences, Destination)| {
        let mut next = store.get();
        change(&mut next.navigation, destination);
        store.set(next);
    };

    rsx! {
        li { class: "flex min-h-13 items-center gap-3 p-2 pl-3 max-narrow:flex-wrap",
            class: if hidden { "*:not-last:opacity-45" },
            {(info.icon)()}
            span { class: "min-w-0 flex-auto wrap-anywhere", "{info.label}" }
            div { class: "flex flex-none justify-end divide-x divide-line rounded-md border border-line bg-s2 max-narrow:basis-full",
                if hidden {
                    button {
                        class: ROW_BUTTON,
                        r#type: "button",
                        "aria-label": "Show {info.label}",
                        onclick: move |_| edit(NavPreferences::show),
                        Icon { class: "size-5 shrink-0", icon: LdEyeOff }
                    }
                } else {
                    button {
                        class: ROW_BUTTON,
                        r#type: "button",
                        "aria-label": "Move {info.label} up",
                        disabled: first,
                        onclick: move |_| edit(NavPreferences::move_earlier),
                        Icon { class: "size-5 shrink-0", icon: LdChevronUp }
                    }
                    button {
                        class: ROW_BUTTON,
                        r#type: "button",
                        "aria-label": "Move {info.label} down",
                        disabled: last,
                        onclick: move |_| edit(NavPreferences::move_later),
                        Icon { class: "size-5 shrink-0", icon: LdChevronDown }
                    }
                    button {
                        class: ROW_BUTTON,
                        r#type: "button",
                        "aria-label": "Hide {info.label}",
                        onclick: move |_| edit(NavPreferences::hide),
                        Icon { class: "size-5 shrink-0", icon: LdEye }
                    }
                }
            }
        }
    }
}
