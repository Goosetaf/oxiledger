use crate::Route;
use dioxus::prelude::*;

pub(super) fn commit_redirect(to: &Route) {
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

#[component]
pub fn Redirect(to: Route) -> Element {
    let nav = use_navigator();

    commit_redirect(&to);

    use_effect(move || {
        nav.replace(to.clone());
    });

    rsx! {}
}
