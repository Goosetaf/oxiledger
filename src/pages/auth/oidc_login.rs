use super::login::get_auth_options;
use crate::components::{
    auth::panel::AuthPanel,
    ui::{button, ButtonLink, Heading, Notice},
};
use crate::models::user::AuthOptions;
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
        None => return rsx! { Notice { "Loading..." } },
    };

    rsx! {
        AuthPanel { subtitle: "Single sign-on",
            div { class: "flex flex-col gap-2",
                span { class: "text-sm text-t2 font-medium", "Single Sign-On" }
                Heading { "Sign in with your organisation" }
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
                            kind: button::Kind::Secondary,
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
