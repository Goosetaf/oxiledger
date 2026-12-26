use crate::components::ui::{ButtonLink, Card, Page, PageTitle};
use dioxus::prelude::*;

use crate::Route;

fn commit_not_found_status(path: &str) {
    #[cfg(feature = "server")]
    {
        dioxus::prelude::dioxus_fullstack::FullstackContext::commit_http_status(
            StatusCode::NOT_FOUND,
            Some(format!("No route matched {path}")),
        );
    }
}

#[component]
pub fn NotFound(segments: Vec<String>) -> Element {
    let path = if segments.is_empty() {
        None
    } else {
        Some(format!("/{}", segments.join("/")))
    };

    commit_not_found_status(path.as_deref().unwrap_or("unknown path"));

    rsx! {
        Page {
            Card { class: "items-center text-center",
                div { class: "font-figures text-6xl sm:text-8xl font-bold text-sun tracking-tighter", "404" }
                PageTitle { "Page not found" }
                p { class: "text-t2 wrap-anywhere",
                    if let Some(path) = path {
                        "The path \"{path}\" doesn't exist."
                    } else {
                        "The page you requested doesn't exist."
                    }
                }
                ButtonLink { to: Route::Dashboard {}, "Go back to the dashboard" }
            }
        }
    }
}
