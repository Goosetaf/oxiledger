use dioxus::prelude::*;

#[component]
pub fn AuthPanel(subtitle: String, children: Element) -> Element {
    rsx! {
        div { class: "rounded-card bg-prism p-px shadow-raised",
            section { class: "flex flex-col gap-4 rounded-card bg-s1 px-4 py-5 sm:p-7",
                header { class: "flex items-center gap-4 border-b border-line pb-4",
                    div { class: "grid size-12 shrink-0 place-items-center rounded-md bg-sun",
                        img { class: "size-7", src: asset!("/assets/header.svg"), alt: "" }
                    }
                    div {
                        p { class: "text-xl font-bold", "OxiLedger" }
                        p { class: "text-sm font-medium text-t3", "{subtitle}" }
                    }
                }
                {children}
            }
        }
    }
}
