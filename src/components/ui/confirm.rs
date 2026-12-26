use super::{button, Button};
use dioxus::prelude::*;
use std::rc::Rc;

#[component]
pub fn Confirm(
    question: String,
    action: String,
    trigger: ReadSignal<Option<Rc<MountedData>>>,
    #[props(default)] disabled: bool,
    onconfirm: EventHandler,
    onclose: EventHandler,
) -> Element {
    let close = move || async move {
        if let Some(trigger) = trigger() {
            let _ = trigger.set_focus(true).await;
        }
        onclose.call(());
    };

    rsx! {
        div {
            class: "flex w-full flex-wrap items-center gap-3 rounded-lg bg-s2 p-4",
            role: "group",
            aria_label: question.clone(),
            p { class: "basis-full font-medium wrap-anywhere", "{question}" }
            Button {
                kind: button::Kind::Neutral,
                size: button::Size::Small,
                onmounted: move |event: MountedEvent| async move {
                    let _ = event.set_focus(true).await;
                },
                onclick: move |_| close(),
                "Cancel"
            }
            Button {
                kind: button::Kind::Danger,
                size: button::Size::Small,
                disabled,
                onclick: move |_| async move {
                    close().await;
                    onconfirm.call(());
                },
                "{action}"
            }
        }
    }
}
