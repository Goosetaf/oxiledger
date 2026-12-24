use super::not_found::NotFound;
use crate::pages::auth::login_redirect::LoginRedirect;
use crate::{
    components::ui::{button, ButtonLink, Notice, Page, PageTitle, Tone},
    layouts::status::StatusLayout,
    Route,
};
use dioxus::prelude::*;
use dioxus::CapturedError;
use dioxus_router::ParseRouteError;

fn commit_status(status: StatusCode, message: String) {
    #[cfg(feature = "server")]
    {
        dioxus::prelude::dioxus_fullstack::FullstackContext::commit_http_status(
            status,
            Some(message),
        );
    }
}

fn describe_error(error: &CapturedError) -> (StatusCode, String, String, Option<String>) {
    if error.downcast_ref::<ParseRouteError>().is_some() {
        return (
            StatusCode::NOT_FOUND,
            "Page not found".to_string(),
            "The page you requested does not exist or may have moved.".to_string(),
            None,
        );
    }

    let err_text = error.to_string();
    if err_text.contains("Failed to parse route") || err_text.contains("Route did not match") {
        return (
            StatusCode::NOT_FOUND,
            "Page not found".to_string(),
            "The page you requested does not exist or may have moved.".to_string(),
            None,
        );
    }

    if let Some(error) = error.downcast_ref::<HttpError>() {
        return (
            error.status,
            match error.status {
                StatusCode::UNAUTHORIZED => "Please sign in".to_string(),
                StatusCode::NOT_FOUND => "Page not found".to_string(),
                _ => "Something went wrong".to_string(),
            },
            match error.status {
                StatusCode::UNAUTHORIZED => {
                    "Your session is missing or expired. Redirecting you to the sign-in page."
                        .to_string()
                }
                StatusCode::NOT_FOUND => {
                    "The page you requested does not exist or may have moved.".to_string()
                }
                _ => "The server could not complete this request.".to_string(),
            },
            error.message.clone(),
        );
    }

    if let Some(ServerFnError::ServerError { code, message, .. }) = error.downcast_ref() {
        let status = StatusCode::from_u16(*code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);

        return (
            status,
            match status {
                StatusCode::UNAUTHORIZED => "Please sign in".to_string(),
                StatusCode::NOT_FOUND => "Record not found".to_string(),
                _ => "Something went wrong".to_string(),
            },
            match status {
                StatusCode::UNAUTHORIZED => {
                    "Your session is missing or expired. Redirecting you to the sign-in page."
                        .to_string()
                }
                StatusCode::NOT_FOUND => "The data you asked for could not be found.".to_string(),
                _ => "The server hit an unexpected error while rendering this page.".to_string(),
            },
            Some(message.clone()),
        );
    }

    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Something went wrong".to_string(),
        "The server hit an unexpected error while rendering this page.".to_string(),
        Some(error.to_string()),
    )
}

#[component]
pub fn AppErrorPage(errors: ErrorContext) -> Element {
    let Some(error) = errors.error() else {
        return rsx! {
            div {}
        };
    };

    let (status, title, message, detail) = describe_error(&error);

    if status == StatusCode::UNAUTHORIZED {
        return rsx! {
            LoginRedirect { title, message }
        };
    }

    commit_status(status, message.clone());

    if status == StatusCode::NOT_FOUND {
        return rsx! {
            NotFound { segments: Vec::new() }
        };
    }

    if status == StatusCode::INTERNAL_SERVER_ERROR {
        return rsx! {
            Page {
                Notice { tone: Tone::Error,
                    div {
                        div { class: "mb-1 text-3xl font-extrabold", "500" }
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
        };
    }

    rsx! {
        StatusLayout {
            span { class: "text-sm text-t2 font-medium", "Request Error" }
            div { class: "font-figures text-6xl sm:text-8xl font-bold text-sun tracking-tighter", "{status.as_u16()}" }
            PageTitle { "{title}" }
            p { class: "text-t2", "{message}" }
            if let Some(detail) = detail.filter(|value| !value.trim().is_empty()) {
                pre { class: "rounded-md bg-s2 p-4 text-left font-mono text-sm text-t3 whitespace-pre-wrap wrap-anywhere", "{detail}" }
            }
            div { class: "flex flex-wrap justify-center gap-3",
                ButtonLink { to: Route::Dashboard {}, "Back to dashboard" }
                ButtonLink { to: Route::Login {}, kind: button::Kind::Secondary, "Sign in" }
            }
        }
    }
}
