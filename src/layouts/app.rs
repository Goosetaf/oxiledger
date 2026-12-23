use crate::{
    components::ui::{Notice, Page},
    pages::errors::app::AppErrorPage,
    Route,
};
use dioxus::prelude::*;

#[component]
pub fn AppFrame() -> Element {
    rsx! {
        ErrorBoundary {
            handle_error: |errors: ErrorContext| rsx! {
                AppErrorPage { errors }
            },
            SuspenseBoundary {
                fallback: |_| rsx! {
                    Page {
                        Notice { "Loading page..." }
                    }
                },
                Outlet::<Route> {}
            }
        }
    }
}
