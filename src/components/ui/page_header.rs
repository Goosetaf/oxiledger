use super::{page_title::Size, PageTitle};
use dioxus::prelude::*;

#[component]
pub fn PageHeader(
    title: String,
    #[props(default)] size: Size,
    subtitle: Option<String>,
    #[props(default)] hide_subtitle_on_mobile: bool,
    detail: Option<Element>,
    children: Element,
) -> Element {
    rsx! {
        div { class: "flex flex-wrap items-center justify-between gap-x-4 gap-y-3",
            div { class: "flex min-w-0 grow basis-64 flex-wrap items-baseline gap-x-4 gap-y-1.5",
                PageTitle { size, "{title}" }
                if let Some(subtitle) = subtitle {
                    p {
                        class: "wrap-anywhere text-t2",
                        class: if size == Size::Small { "text-sm" },
                        class: if hide_subtitle_on_mobile { "max-tablet:hidden" },
                        "{subtitle}"
                    }
                }
                if let Some(detail) = detail {
                    div { class: "basis-full", {detail} }
                }
            }
            {children}
        }
    }
}
