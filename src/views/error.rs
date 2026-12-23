use crate::components::{
    button::Action,
    layout::{Notice, Tone, PAGE, TITLE},
};
use dioxus::prelude::*;
use dioxus::CapturedError;
use dioxus_router::ParseRouteError;

use crate::Route;

fn commit_redirect(to: &Route) {
    #[cfg(feature = "server")]
    {
        use dioxus::prelude::dioxus_fullstack::{
            http::header::LOCATION, FullstackContext, HeaderValue,
        };

        let location = to.to_string();
        if let (Some(ctx), Ok(value)) = (
            FullstackContext::current(),
            HeaderValue::from_str(&location),
        ) {
            ctx.add_response_header(LOCATION, value);
        }

        FullstackContext::commit_http_status(
            StatusCode::FOUND,
            Some(format!("Redirecting to {location}")),
        );
    }
    #[cfg(not(feature = "server"))]
    let _ = to;
}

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
                h1 { class: TITLE, "{title}" }
                p { class: "text-t2", "{message}" }
                div { class: "flex flex-wrap justify-center gap-3",
                    Link { to: crate::Route::Login {}, class: Action::Primary.regular(), "Go to login" }
                }
            }
        }
    }
}

#[component]
pub fn Redirect(to: Route) -> Element {
    let nav = use_navigator();

    commit_redirect(&to);

    use_effect(move || {
        nav.replace(to.clone());
    });

    rsx! {}
}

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
                h1 { class: TITLE, "{title}" }
                p { class: "text-t2", "{message}" }
                if let Some(detail) = detail.filter(|value| !value.trim().is_empty()) {
                    pre { class: "rounded-md bg-s2 p-4 text-left font-mono text-sm text-t3 whitespace-pre-wrap wrap-anywhere", "{detail}" }
                }
                div { class: "flex flex-wrap justify-center gap-3",
                    Link { to: primary_route, class: Action::Primary.regular(), "{primary_label}" }
                    Link {
                        to: crate::Route::Login {},
                        class: Action::Secondary.regular(),
                        "Sign in"
                    }
                }
            }
        }
    }
}

#[component]
pub fn InternalError(error: ErrorContext) -> Element {
    let _ = error;

    rsx! {
        div { class: PAGE,
            div { class: "flex flex-col gap-6",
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
            LoginRedirectNotice { title: title.clone(), message: message.clone() }
        };
    }

    commit_status(status, message.clone());

    if status == StatusCode::NOT_FOUND {
        return rsx! {
            crate::views::not_found::NotFound { segments: Vec::new() }
        };
    }

    if status == StatusCode::INTERNAL_SERVER_ERROR {
        return rsx! {
            InternalError { error: errors }
        };
    }

    let eyebrow = "Request Error".to_string();

    rsx! {
        StatusPage {
            status_code: status.as_u16(),
            eyebrow,
            title,
            message,
            primary_route: crate::Route::Dashboard {},
            primary_label: "Back to dashboard".to_string(),
            detail,
        }
    }
}
