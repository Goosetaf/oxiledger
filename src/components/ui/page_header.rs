use super::PageTitle;
use dioxus::prelude::*;

#[component]
pub fn PageHeader(
    title: String,
    subtitle: Option<String>,
    #[props(default)] hide_subtitle_on_mobile: bool,
    detail: Option<Element>,
    children: Element,
) -> Element {
    rsx! {
        div { class: "flex flex-wrap items-center justify-between gap-3 tablet:max-wide:flex-col tablet:max-wide:items-stretch",
            div {
                PageTitle { "{title}" }
                if let Some(subtitle) = subtitle {
                    p {
                        class: "mt-1.5 wrap-anywhere text-t2",
                        class: if hide_subtitle_on_mobile { "max-tablet:hidden" },
                        "{subtitle}"
                    }
                }
                {detail}
            }
            {children}
        }
    }
}
