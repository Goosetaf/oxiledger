use crate::{components::auth::redirect::commit_redirect, Route};
use dioxus::prelude::*;

#[component]
pub fn LoginRedirect(title: String, message: String) -> Element {
    let nav = use_navigator();

    use_effect(move || {
        nav.replace(crate::Route::Login {});
    });

    commit_redirect(&Route::Login {});

    rsx! {
        div { class: "status-shell",
            div { class: "status-panel",
                span { class: "eyebrow", "Authentication Required" }
                div { class: "status-code", "302" }
                h1 { class: "section-title", "{title}" }
                p { class: "supporting-text", "{message}" }
                div { class: "status-actions",
                    Link { to: crate::Route::Login {}, class: "btn btn-primary", "Go to login" }
                }
            }
        }
    }
}
