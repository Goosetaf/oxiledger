use crate::components::{
    button::{ButtonKind, ButtonLink},
    card::AuthPanel,
    layout::{Notice, HEADING},
};
use crate::{models::user::AuthOptions, views::login::get_auth_options};
use dioxus::prelude::*;

/// The OIDC login selection page.
///
/// Renders one "Sign in with <name>" button per configured provider.
/// When `DISABLE_PASSWORD_LOGIN=true` the link back to classic login is hidden.
#[component]
pub fn OidcLogin() -> Element {
    let options_future = use_server_future(get_auth_options)?;

    let AuthOptions {
        providers,
        password_login: password_enabled,
        ..
    } = match options_future() {
        Some(Ok(v)) => v,
        Some(Err(e)) => return Err(e.into()),
        None => {
            return rsx! {
                div { class: "grid min-h-screen place-items-center px-4 py-6",
                    div { class: "min-w-0 w-full max-w-xl",
                        Notice { "Loading..." }
                    }
                }
            };
        }
    };

    rsx! {
        AuthPanel { subtitle: "Single sign-on",
            div { class: "flex flex-col gap-2",
                span { class: "text-sm text-t2 font-medium", "Single Sign-On" }
                h2 { class: HEADING, "Sign in with your organisation" }
                p { class: "text-t2",
                    "Choose your identity provider below to continue."
                }
            }

            if providers.is_empty() {
                Notice {
                    "No identity providers are configured. Contact your administrator."
                }
            } else {
                div { class: "flex flex-col gap-4",
                    for provider in &providers {
                        ButtonLink {
                            to: NavigationTarget::External(format!("/auth/oidc/{}/start", provider.id)),
                            kind: ButtonKind::Secondary,
                            class: "w-full",
                            "Sign in with {provider.name}"
                        }
                    }
                }
            }

            if password_enabled {
                p { class: "text-sm text-t3",
                    "Or "
                    Link {
                        to: crate::Route::Login {},
                        class: "font-bold text-sun",
                        "sign in with your local account"
                    }
                }
            }
        }
    }
}

/// Transitional page shown while the OIDC callback is being processed.
///
/// In practice the browser is redirected server-side directly to `/` after a
/// successful callback, so users should only see this page briefly or if
/// something went wrong before the axum handler ran.
#[component]
pub fn OidcCallback() -> Element {
    rsx! {
        AuthPanel { subtitle: "Completing sign-in",
            div { class: "flex flex-col gap-2",
                span { class: "text-sm text-t2 font-medium", "Redirecting" }
                h2 { class: HEADING, "Completing sign-in..." }
                p { class: "text-t2",
                    "Please wait while we verify your identity and create your session."
                }
            }

            Notice { "Finalising authentication..." }

            ButtonLink {
                to: crate::Route::Login {},
                kind: ButtonKind::Secondary,
                "Back to sign in"
            }
        }
    }
}
