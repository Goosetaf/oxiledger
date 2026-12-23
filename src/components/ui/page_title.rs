use dioxus::prelude::*;

#[component]
pub fn PageTitle(children: Element) -> Element {
    rsx! {
        h1 { class: "text-3xl tablet:text-4xl font-extrabold leading-tight tracking-tight wrap-anywhere", {children} }
    }
}
