use dioxus::prelude::*;

#[component]
pub fn Page(children: Element) -> Element {
    rsx! {
        div { class: "flex flex-col gap-6 ml-(--gutter-left) mr-(--gutter-right) tablet:mx-auto tablet:w-[calc(100%-4rem)] tablet:max-w-page",
            {children}
        }
    }
}
