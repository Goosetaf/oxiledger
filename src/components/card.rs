use dioxus::prelude::*;

pub const PANEL: &str = "min-w-0 rounded-card bg-s1 px-4 py-5 tablet:p-6";
pub const METRICS: &str =
    "grid overflow-hidden rounded-card bg-s1 divide-y divide-line tablet:divide-none tablet:gap-4 \
    tablet:bg-transparent wide:grid-cols-3";
pub const FIGURE: &str =
    "font-figures tabular-nums text-lg tablet:text-2xl xl:text-3xl font-extrabold tracking-tight \
    leading-tight wrap-anywhere max-tablet:text-right";

#[component]
pub fn Metric(label: String, children: Element) -> Element {
    rsx! {
        article { class: "min-w-0 flex flex-wrap items-baseline justify-between gap-x-3 px-4 py-3 tablet:block tablet:rounded-card tablet:bg-s1 tablet:p-5",
            p { class: "text-sm font-medium text-t2 tablet:mb-1.5", "{label}" }
            {children}
        }
    }
}

#[component]
pub fn Card(title: Option<String>, class: Option<String>, children: Element) -> Element {
    rsx! {
        div { class: "{PANEL} {class.as_deref().unwrap_or_default()}",
            if let Some(title) = title.as_deref() {
                h2 { class: "mb-4 text-xl font-bold leading-tight wrap-anywhere", "{title}" }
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
