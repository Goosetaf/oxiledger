use crate::Route;
use dioxus::prelude::*;

#[component]
pub fn AuthLayout() -> Element {
    rsx! { AuthFrame { Outlet::<Route> {} } }
}

#[component]
pub fn AuthFrame(children: Element) -> Element {
    rsx! {
        main { class: "grid min-h-screen place-items-center px-4 py-6",
            div { class: "min-w-0 w-full max-w-xl",
                {children}
            }
        }
    }
}
