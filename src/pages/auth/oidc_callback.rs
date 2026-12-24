use dioxus::prelude::*;

/// Transitional page shown while the OIDC callback is being processed.
///
/// In practice the browser is redirected server-side directly to `/` after a
/// successful callback, so users should only see this page briefly or if
/// something went wrong before the axum handler ran.
#[component]
pub fn OidcCallback() -> Element {
    rsx! {
        div { class: "auth-shell",
            div { class: "auth-shell-inner",
                section { class: "auth-panel auth-panel-single",
                    div { class: "auth-panel-header",
                        div { class: "auth-brand",
                            div { class: "auth-brand-mark",
                                img {
                                    src: asset!("/assets/header.svg"),
                                    alt: "OxiLedger logo",
                                }
                            }
                            div { class: "brand-copy",
                                span { class: "brand-title", "OxiLedger" }
                                span { class: "brand-subtitle", "Completing sign-in" }
                            }
                        }
                    }

                    div { class: "auth-panel-body",
                        div { class: "auth-copy",
                            span { class: "eyebrow", "Redirecting" }
                            h2 { class: "section-title", "Completing sign-in..." }
                            p { class: "supporting-text",
                                "Please wait while we verify your identity and create your session."
                            }
                        }

                        div { class: "message message-info", "Finalising authentication..." }

                        Link {
                            to: crate::Route::Login {},
                            class: "btn btn-secondary",
                            "Back to sign in"
                        }
                    }
                }
            }
        }
    }
}
