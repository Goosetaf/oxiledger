use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Size {
    #[default]
    Regular,
    Small,
}

#[component]
pub fn PageTitle(#[props(default)] size: Size, children: Element) -> Element {
    let style = match size {
        Size::Regular => "font-extrabold phone:text-4xl",
        Size::Small => "font-bold",
    };
    rsx! {
        h1 { class: "text-3xl leading-tight tracking-tight wrap-anywhere {style}", {children} }
    }
}
