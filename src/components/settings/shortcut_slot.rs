use crate::{navigation::Destination, preferences::use_preferences};
use dioxus::prelude::*;
use dioxus_free_icons::{icons::ld_icons::LdPlus, Icon};

#[component]
pub fn ShortcutSlot(slot: usize) -> Element {
    let store = use_preferences();
    let navigation = store.get().navigation;
    let chosen = navigation.shortcuts().get(slot).copied();
    // Slots fill from the left
    let reachable = slot <= navigation.shortcuts().len();

    rsx! {
        label { class: "relative flex min-h-16 flex-col items-center justify-center gap-1 px-1 py-2 text-xs font-medium has-disabled:opacity-35 has-focus-visible:outline-2 has-focus-visible:outline-sun has-focus-visible:-outline-offset-2 after:absolute after:top-2 after:right-2 after:size-1.5 after:rotate-45 after:border-r-2 after:border-b-2 after:border-t3 has-disabled:after:hidden",
            class: if chosen.is_some() { "text-sun" } else { "text-t3" },
            if let Some(destination) = chosen {
                {(destination.info().icon)()}
                span { class: "max-w-full truncate text-t1", "{destination.info().short_label}" }
            } else if reachable {
                Icon { class: "size-5 shrink-0", icon: LdPlus }
            }
            select {
                class: "absolute inset-0 size-full text-base opacity-0 cursor-pointer disabled:cursor-default",
                "aria-label": "Tab bar slot {slot + 1}",
                disabled: !reachable,
                onchange: move |event| {
                    let choice = event
                        .value()
                        .parse::<usize>()
                        .ok()
                        .and_then(|index| Destination::ALL.get(index).copied());
                    let mut next = store.get();
                    next.navigation.set_shortcut(slot, choice);
                    store.set(next);
                },
                option { value: "", selected: chosen.is_none(), "Empty" }
                for (index , destination) in Destination::ALL.iter().copied().enumerate() {
                    // Free slots only offer what isn't in the bar yet
                    if navigation.shown().contains(&destination)
                        && (chosen.is_some() || !navigation.shortcuts().contains(&destination))
                    {
                        option {
                            value: "{index}",
                            selected: chosen == Some(destination),
                            "{destination.info().label}"
                        }
                    }
                }
            }
        }
    }
}
