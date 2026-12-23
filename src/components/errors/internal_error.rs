use crate::components::ui::{Notice, Page, Tone};
use crate::Route;
use dioxus::prelude::*;

#[component]
pub fn InternalError(error: ErrorContext) -> Element {
    let _ = error;

    rsx! {
        Page {
            Notice { tone: Tone::Error,
                div {
                    div { class: "mb-1 text-3xl font-extrabold",
                        "500"
                    }
                    div { class: "mb-2 font-semibold", "Something went wrong" }
                    div { class: "mb-4 text-sm opacity-70",
                        "An unexpected error occurred. Please try again or return to the dashboard."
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
