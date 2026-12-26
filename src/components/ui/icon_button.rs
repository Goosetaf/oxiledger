use dioxus::prelude::*;

pub(super) const ICON_BUTTON: &str =
    "group/icon relative grid size-10 max-phone:size-11 shrink-0 cursor-pointer \
    place-items-center rounded-sm text-t2 transition-colors hover:bg-s3 hover:text-t1 \
    disabled:pointer-events-none disabled:opacity-55";

#[component]
pub(super) fn Tooltip(label: String) -> Element {
    rsx! {
        span {
            class: "pointer-events-none absolute top-full right-0 z-10 mt-1.5 rounded-sm bg-s3 px-2.5 py-1.5
                text-xs font-medium whitespace-nowrap text-t1 shadow-lg opacity-0 transition-opacity
                group-hover/icon:opacity-100 group-focus-visible/icon:opacity-100",
            aria_hidden: "true",
            "{label}"
        }
    }
}

#[component]
pub fn IconButton(
    label: String,
    #[props(default)] class: String,
    #[props(default)] disabled: bool,
    onclick: EventHandler<MouseEvent>,
    onmounted: Option<EventHandler<MountedEvent>>,
    children: Element,
) -> Element {
    rsx! {
        button {
            class: "{ICON_BUTTON} {class}",
            r#type: "button",
            aria_label: label,
            disabled,
            onclick: move |event| onclick.call(event),
            onmounted: move |event| {
                if let Some(callback) = onmounted {
                    callback.call(event);
                }
            },
            {children}
            Tooltip { label: label.clone() }
        }
    }
}
