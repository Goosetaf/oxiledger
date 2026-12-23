use super::layout::Heading;
use dioxus::prelude::*;

#[component]
pub fn Card(title: Option<String>, #[props(default)] class: String, children: Element) -> Element {
    rsx! {
        section { class: "flex min-w-0 flex-col gap-4 rounded-card bg-s1 px-4 py-5 tablet:p-6 {class}",
            if let Some(title) = title {
                Heading { class: "mb-4", "{title}" }
            }
            {children}
        }
    }
}

#[component]
pub fn AuthPanel(subtitle: String, children: Element) -> Element {
    rsx! {
        div { class: "grid min-h-screen place-items-center px-4 py-6",
            div { class: "w-full min-w-0 max-w-xl rounded-card bg-prism p-px shadow-raised",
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
}
