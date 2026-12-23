use crate::components::layout::{Notice, Tone, PAGE};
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
        div { class: PAGE,
            div { class: "flex flex-col gap-6",
                Notice { tone: Tone::Error,
                    div {
                        div { class: "mb-1 text-3xl font-extrabold",
                            "404"
                        }
                        div { class: "mb-2 font-semibold", "Page not found" }
                        if let Some(path) = path {
                            div { class: "mb-4 text-sm opacity-70",
                                "The path \"{path}\" doesn't exist."
                            }
                        } else {
                            div { class: "mb-4 text-sm opacity-70",
                                "The page you requested doesn't exist."
                            }
                        }
                        Link {
                            to: Route::Dashboard {},
                            class: "text-sm underline",
                            "Go back to the dashboard"
                        }
                    }
                }
            }
        }
    }
}
