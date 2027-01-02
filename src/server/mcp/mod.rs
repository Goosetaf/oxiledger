mod activity;
mod oauth;
mod tools;
mod views;

use std::sync::Arc;

use axum::{
    body::{to_bytes, Body},
    extract::{DefaultBodyLimit, Request, State},
    http::{header, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{any, get, post},
    Extension, Router,
};
use rmcp::transport::streamable_http_server::{
    session::never::NeverSessionManager, StreamableHttpServerConfig, StreamableHttpService,
};

use crate::storage::Storage;
use oauth::Issuer;

pub fn init_logging() {
    use tracing_subscriber::{filter::filter_fn, layer::SubscriberExt, EnvFilter};
    let level = if cfg!(debug_assertions) {
        "debug"
    } else {
        "info"
    };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level));
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .finish()
        .with(filter_fn(|metadata| !metadata.target().starts_with("rmcp")));
    let _ = dioxus::logger::tracing::subscriber::set_global_default(subscriber);
}

pub(crate) type Endpoint = Arc<Issuer>;

pub(crate) fn mount(app: Router, origin: &str) -> Router {
    let Some(issuer) = Issuer::new(origin) else {
        eprintln!("MCP disabled. Set MCP_ORIGIN to an HTTPS origin or a loopback origin.");
        return app;
    };
    let endpoint = Arc::new(issuer);
    let routes = Router::new()
        .route(
            "/.well-known/oauth-protected-resource/mcp",
            get(oauth::resource),
        )
        .route(
            "/.well-known/oauth-protected-resource",
            get(oauth::resource),
        )
        .route(
            "/.well-known/oauth-authorization-server",
            get(oauth::metadata),
        )
        .route("/oauth/register", post(oauth::register))
        .route(
            "/oauth/authorize",
            get(oauth::authorize).post(oauth::consent),
        )
        .route("/oauth/token", post(oauth::token))
        .route("/customize/mcp/revoke", post(oauth::revoke))
        .route("/mcp", any(mcp))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(middleware::from_fn(protect))
        .with_state(endpoint.clone());
    app.layer(middleware::map_response(
        |mut response: Response| async move {
            response.headers_mut().append(
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static("frame-ancestors 'none'"),
            );
            response
        },
    ))
    .merge(routes)
    .layer(Extension(endpoint))
}

async fn protect(request: Request, next: Next) -> Response {
    let mut res = next.run(request).await;
    let headers = res.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin"),
    );
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'; base-uri 'none'; style-src 'self'; img-src 'self'; font-src 'self'"));
    res
}

async fn mcp(
    State(issuer): State<Arc<Issuer>>,
    Extension(storage): Extension<Storage>,
    request: Request,
) -> Response {
    if request.headers().contains_key(header::ORIGIN)
        && issuer.same_origin(request.headers()).is_err()
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    const BODY_LIMIT: usize = 1024 * 1024;
    let unauthorized = || {
        (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, issuer.challenge())],
        )
            .into_response()
    };
    let Some(hash) = Issuer::bearer(request.headers()) else {
        return unauthorized();
    };
    let (mut parts, body) = request.into_parts();
    let Ok(bytes) = to_bytes(body, BODY_LIMIT).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let grant = match storage
        .mcp
        .authenticate(issuer.resource(), hash.clone())
        .await
    {
        Ok(Some(grant)) => grant,
        Ok(None) => return unauthorized(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    parts.headers.remove(header::AUTHORIZATION);
    parts.headers.remove(header::COOKIE);
    let request = Request::from_parts(parts, Body::from(bytes));
    let config = StreamableHttpServerConfig::default()
        .with_allowed_hosts([issuer.authority.clone()])
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_max_request_body_bytes(BODY_LIMIT);
    let service = StreamableHttpService::new(
        move || {
            Ok(tools::Tools::new(
                storage.clone(),
                grant.clone(),
                hash.clone(),
                issuer.resource(),
            ))
        },
        Arc::new(NeverSessionManager::default()),
        config,
    );
    service.handle(request).await.into_response()
}
