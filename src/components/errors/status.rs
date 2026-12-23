use crate::components::ui::{button, ButtonLink, PageTitle};
use dioxus::prelude::*;

#[component]
pub fn StatusPage(
    status_code: u16,
    eyebrow: String,
    title: String,
    message: String,
    primary_route: crate::Route,
    primary_label: String,
    detail: Option<String>,
) -> Element {
    rsx! {
        div { class: "grid min-h-screen place-items-center px-4 py-8",
            div { class: "flex w-full max-w-3xl flex-col items-center gap-4 rounded-card bg-s1 p-8 text-center",
                span { class: "text-sm text-t2 font-medium", "{eyebrow}" }
                div { class: "font-figures text-6xl sm:text-8xl font-bold text-sun tracking-tighter", "{status_code}" }
                PageTitle { "{title}" }
                p { class: "text-t2", "{message}" }
                if let Some(detail) = detail.filter(|value| !value.trim().is_empty()) {
                    pre { class: "rounded-md bg-s2 p-4 text-left font-mono text-sm text-t3 whitespace-pre-wrap wrap-anywhere", "{detail}" }
                }
                div { class: "flex flex-wrap justify-center gap-3",
                    ButtonLink { to: primary_route, "{primary_label}" }
                    ButtonLink {
                        to: crate::Route::Login {},
                        kind: button::Kind::Secondary,
                        "Sign in"
                    }
                }
            }
        }
    }
}
