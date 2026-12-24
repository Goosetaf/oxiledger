use dioxus::prelude::*;

#[component]
pub fn Page(children: Element) -> Element {
    rsx! {
        div { class: "flex flex-col gap-6 w-full min-w-0",
            {children}
        }
    }
}
