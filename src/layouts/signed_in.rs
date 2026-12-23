use crate::{
    components::{
        auth::login_redirect_notice::LoginRedirectNotice,
        navigation::shell::Shell,
        ui::{Notice, Page},
    },
    models::user::CurrentUser,
    Route,
};
use dioxus::prelude::*;

#[get("/api/auth/me")]
async fn get_current_user() -> Result<Option<CurrentUser>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        match require_auth(&storage, &cookies).await {
            Ok(user_id) => return Ok(storage.users.find_current(user_id).await?),
            Err(ServerFnError::ServerError { code, .. })
                if code == StatusCode::UNAUTHORIZED.as_u16() =>
            {
                return Ok(None);
            }
            Err(err) => return Err(err),
        }
    }

    #[cfg(not(feature = "server"))]
    Ok(None)
}

#[component]
pub fn SignedInLayout() -> Element {
    let user_future = use_server_future(get_current_user)?;

    match user_future() {
        Some(Ok(Some(user))) => rsx! {
            Shell { user, Outlet::<Route> {} }
        },
        Some(Ok(None)) => rsx! {
            LoginRedirectNotice {
                title: "Please sign in".to_string(),
                message: "You need an active session to view this page.".to_string(),
            }
        },
        Some(Err(err)) => Err(err.into()),
        None => rsx! {
            Page {
                Notice { "Checking your session..." }
            }
        },
    }
}
