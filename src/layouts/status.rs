use dioxus::prelude::*;

#[component]
pub fn StatusLayout(children: Element) -> Element {
    rsx! {
        main { class: "grid min-h-screen place-items-center px-4 py-8",
            div { class: "flex w-full max-w-3xl flex-col items-center gap-4 rounded-card bg-s1 p-8 text-center",
                {children}
            }
        }
    }
}
