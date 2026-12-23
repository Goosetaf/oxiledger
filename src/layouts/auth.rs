use crate::Route;
use dioxus::prelude::*;

#[component]
pub fn AuthLayout() -> Element {
    rsx! {
        main { class: "grid min-h-screen place-items-center px-4 py-6",
            div { class: "min-w-0 w-full max-w-xl",
                Outlet::<Route> {}
            }
        }
    }
}
