use crate::components::{
    button::{Button, ButtonKind, ButtonLink},
    card::AuthPanel,
    form::{CONTROL, FIELD, LABEL},
    layout::{Notice, Tone, HEADING},
};
use crate::views::error::Redirect;
use dioxus::prelude::*;

use crate::models::user::{AuthOptions, RegisterRequest};

#[cfg(feature = "server")]
use tower_cookies::Cookie;

/// Creates the first account on an instance with no users, and signs it in.
#[post("/api/auth/setup")]
async fn setup_action(req: RegisterRequest) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{server::auth, storage::users::NewUser};
        use std::sync::Arc;

        let (storage, cookies) = auth::extract_context().await?;

        // With password login disabled, the first account comes from SSO instead.
        {
            use dioxus::prelude::dioxus_fullstack::FullstackContext;
            if let Some(ctx) = FullstackContext::current() {
                if let Some(config) = ctx.extension::<Arc<crate::server::oidc::OidcConfig>>() {
                    if config.disable_password_login {
                        return Err(ServerFnError::new(
                            "Password login is disabled. Please use SSO.",
                        ));
                    }
                }
            }
        }

        if req.password.len() < 8 {
            return Err(ServerFnError::new("Password must be at least 8 characters"));
        }

        // Saves hashing a password that cannot be used. `create_first` checks again.
        if !auth::needs_setup(&storage).await? {
            return Err(ServerFnError::new("This instance is already set up"));
        }

        let hash =
            auth::hash_password(&req.password).map_err(|e| ServerFnError::new(e.to_string()))?;

        let user_id = storage
            .users
            .create_first(NewUser {
                username: req.username,
                email: req.email,
                password_hash: Some(hash),
                oidc: None,
            })
            .await?
            .ok_or_else(|| ServerFnError::new("This instance is already set up"))?;

        let token = auth::create_session(&storage, user_id)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;

        let mut cookie = Cookie::new(auth::SESSION_COOKIE, token);
        cookie.set_http_only(true);
        cookie.set_path("/");
        cookie.set_same_site(tower_cookies::cookie::SameSite::Strict);
        cookies.add(cookie);
    }

    Ok(())
}

#[component]
pub fn Setup() -> Element {
    let options_future = use_server_future(crate::views::login::get_auth_options)?;

    let AuthOptions {
        providers,
        password_login: password_enabled,
        needs_setup,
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

    // Once the first account exists, setup is over.
    if !needs_setup {
        return rsx! {
            Redirect { to: crate::Route::Login {} }
        };
    }

    let mut username = use_signal(String::new);
    let mut email = use_signal(String::new);
    let mut password = use_signal(String::new);
    let mut error_msg = use_signal(|| None::<String>);
    let mut submitting = use_signal(|| false);
    let nav = use_navigator();

    let handle_submit = move |e: Event<FormData>| {
        e.prevent_default();
        async move {
            submitting.set(true);
            error_msg.set(None);
            let req = RegisterRequest {
                username: username(),
                email: email(),
                password: password(),
            };

            match setup_action(req).await {
                Ok(()) => {
                    let _ = nav.push(crate::Route::Dashboard {});
                }
                Err(e) => {
                    error_msg.set(Some(e.to_string()));
                }
            }

            submitting.set(false);
        }
    };

    rsx! {
        AuthPanel { subtitle: "Set up this instance",
            div { class: "flex flex-col gap-2",
                span { class: "text-sm text-t2 font-medium", "Setup" }
                h2 { class: HEADING, "Create the first account" }
                p { class: "text-t2",
                    "This instance has no accounts yet. Create the first one to start using it."
                }
            }

            if let Some(err) = error_msg() {
                Notice { tone: Tone::Error, "{err}" }
            }

            // Signing in through a provider creates the first account from it
            if !providers.is_empty() {
                div { class: "flex flex-col gap-4",
                    for provider in &providers {
                        ButtonLink {
                            to: NavigationTarget::External(format!("/auth/oidc/{}/start", provider.id)),
                            kind: ButtonKind::Secondary,
                            class: "w-full",
                            "Continue with {provider.name}"
                        }
                    }
                }
            }

            // Divider only when both methods are visible
            if password_enabled && !providers.is_empty() {
                div { class: "text-center text-t3",
                    span { "or" }
                }
            }

            if password_enabled {
                form { class: "flex flex-col gap-4", onsubmit: handle_submit,
                    div { class: FIELD,
                        label {
                            class: LABEL,
                            r#for: "setup-username",
                            "Username"
                        }
                        input {
                            id: "setup-username",
                            class: CONTROL,
                            r#type: "text",
                            placeholder: "Choose a username",
                            value: username,
                            oninput: move |e| username.set(e.value()),
                            required: true,
                        }
                    }

                    div { class: FIELD,
                        label {
                            class: LABEL,
                            r#for: "setup-email",
                            "Email"
                        }
                        input {
                            id: "setup-email",
                            class: CONTROL,
                            r#type: "email",
                            placeholder: "name@company.com",
                            value: email,
                            oninput: move |e| email.set(e.value()),
                            required: true,
                        }
                    }

                    div { class: FIELD,
                        label {
                            class: LABEL,
                            r#for: "setup-password",
                            "Password"
                        }
                        input {
                            id: "setup-password",
                            class: CONTROL,
                            r#type: "password",
                            placeholder: "At least 8 characters",
                            value: password,
                            oninput: move |e| password.set(e.value()),
                            required: true,
                            minlength: 8,
                        }
                        span { class: "text-sm text-t3", "Use at least 8 characters." }
                    }

                    Button {
                        class: "w-full",
                        r#type: "submit",
                        disabled: submitting(),
                        if submitting() {
                            "Creating account..."
                        } else {
                            "Create account"
                        }
                    }
                }
            }

            if !password_enabled && providers.is_empty() {
                Notice {
                    "No way to create an account is configured. Enable password login or add an OIDC provider."
                }
            }
        }
    }
}
