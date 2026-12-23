use crate::components::{
    button::{Action, Button},
    card::AuthPanel,
    form::{CONTROL, FIELD, LABEL},
    layout::{Notice, Tone, HEADING},
};
use dioxus::prelude::*;

use crate::models::user::{AuthOptions, RegisterRequest};

#[cfg(feature = "server")]
use tower_cookies::Cookie;

#[post("/api/auth/register")]
async fn register_action(req: RegisterRequest) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{server::auth, storage::users::NewUser};
        use std::sync::Arc;

        let (storage, cookies) = auth::extract_context().await?;

        // Block registration when it's closed or password login is disabled.
        {
            use dioxus::prelude::dioxus_fullstack::FullstackContext;
            let config = FullstackContext::current()
                .and_then(|ctx| ctx.extension::<Arc<crate::server::oidc::OidcConfig>>())
                .ok_or_else(|| ServerFnError::new("OIDC config not available"))?;

            if !config.allow_registration {
                return Err(ServerFnError::new("Registration is disabled"));
            }
            if config.disable_password_login {
                return Err(ServerFnError::new(
                    "Password login is disabled. Please use SSO.",
                ));
            }
        }

        let exists = storage.users.is_taken(&req.username, &req.email).await?;

        if exists {
            return Err(ServerFnError::new("Username or email is already taken"));
        }

        if req.password.len() < 8 {
            return Err(ServerFnError::new("Password must be at least 8 characters"));
        }

        let hash =
            auth::hash_password(&req.password).map_err(|e| ServerFnError::new(e.to_string()))?;

        let user_id = storage
            .users
            .create(NewUser {
                username: req.username,
                email: req.email,
                password_hash: Some(hash),
                oidc: None,
            })
            .await?;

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
pub fn Register() -> Element {
    // Check whether registration and password login are enabled before rendering the form.
    let options_future = use_server_future(crate::views::login::get_auth_options)?;

    let AuthOptions {
        password_login: password_enabled,
        registration,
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

    // If registration is closed or needs SSO, explain instead of showing the form.
    if !registration || !password_enabled {
        return rsx! {
            AuthPanel { subtitle: "Registration unavailable",
                div { class: "flex flex-col gap-2",
                    h2 { class: HEADING, "Registration is disabled" }
                    if !registration {
                        p { class: "text-t2",
                            "Password sign-ups are closed on this instance. Contact your administrator to get access."
                        }
                    } else {
                        p { class: "text-t2",
                            "This instance requires single sign-on. Contact your administrator to get access."
                        }
                    }
                }
                Link {
                    to: crate::Route::Login {},
                    class: Action::Primary.regular(),
                    "Back to sign in"
                }
            }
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
        let nav = nav.clone();
        async move {
            submitting.set(true);
            error_msg.set(None);
            let req = RegisterRequest {
                username: username(),
                email: email(),
                password: password(),
            };

            match register_action(req).await {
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
        AuthPanel { subtitle: "Create your workspace",
            div { class: "flex flex-col gap-2",
                span { class: "text-sm text-t2 font-medium", "Create Account" }
                h2 { class: HEADING, "Open your OxiLedger workspace" }
                p { class: "text-t2",
                    "Set up a local account to begin managing your books."
                }
            }

            if let Some(err) = error_msg() {
                Notice { tone: Tone::Error, "{err}" }
            }

            form { class: "flex flex-col gap-4", onsubmit: handle_submit,
                div { class: FIELD,
                    label {
                        class: LABEL,
                        r#for: "register-username",
                        "Username"
                    }
                    input {
                        id: "register-username",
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
                        r#for: "register-email",
                        "Email"
                    }
                    input {
                        id: "register-email",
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
                        r#for: "register-password",
                        "Password"
                    }
                    input {
                        id: "register-password",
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
                    class: format!("{} w-full", Action::Primary.regular()),
                    r#type: "submit",
                    disabled: submitting(),
                    if submitting() {
                        "Creating account..."
                    } else {
                        "Create account"
                    }
                }
            }

            p { class: "text-sm text-t3",
                "Already have an account? "
                Link {
                    to: crate::Route::Login {},
                    class: "font-bold text-sun",
                    "Sign in"
                }
            }
        }
    }
}
