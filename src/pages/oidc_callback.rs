use crate::components::{
    auth::panel::AuthPanel,
    ui::{button, ButtonLink, Heading, Notice},
};
use dioxus::prelude::*;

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
                Heading { "Completing sign-in..." }
                p { class: "text-t2",
                    "Please wait while we verify your identity and create your session."
                }
            }

            Notice { "Finalising authentication..." }

            ButtonLink {
                to: crate::Route::Login {},
                kind: button::Kind::Secondary,
                "Back to sign in"
            }
        }
    }
}
