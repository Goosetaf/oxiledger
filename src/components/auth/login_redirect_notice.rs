use super::redirect::commit_redirect;
use crate::components::ui::{ButtonLink, PageTitle};
use crate::Route;
use dioxus::prelude::*;

#[component]
pub fn LoginRedirectNotice(title: String, message: String) -> Element {
    let nav = use_navigator();

    use_effect(move || {
        nav.replace(crate::Route::Login {});
    });

    commit_redirect(&Route::Login {});

    rsx! {
        div { class: "grid min-h-screen place-items-center px-4 py-8",
            div { class: "flex w-full max-w-3xl flex-col items-center gap-4 rounded-card bg-s1 p-8 text-center",
                span { class: "text-sm text-t2 font-medium", "Authentication Required" }
                div { class: "font-figures text-6xl sm:text-8xl font-bold text-sun tracking-tighter", "302" }
                PageTitle { "{title}" }
                p { class: "text-t2", "{message}" }
                div { class: "flex flex-wrap justify-center gap-3",
                    ButtonLink { to: crate::Route::Login {}, "Go to login" }
                }
            }
        }
    }
}
