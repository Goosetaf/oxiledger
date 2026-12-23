use crate::{
    components::{
        auth::redirect::Redirect,
        ui::{ButtonLink, PageTitle},
    },
    layouts::status::StatusLayout,
    Route,
};
use dioxus::prelude::*;

#[component]
pub fn LoginRedirect(title: String, message: String) -> Element {
    rsx! {
        Redirect { to: Route::Login {} }
        StatusLayout {
            span { class: "text-sm text-t2 font-medium", "Authentication Required" }
            div { class: "font-figures text-6xl sm:text-8xl font-bold text-sun tracking-tighter", "302" }
            PageTitle { "{title}" }
            p { class: "text-t2", "{message}" }
            ButtonLink { to: Route::Login {}, "Go to login" }
        }
    }
}
