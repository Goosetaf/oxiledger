use std::{collections::HashSet, sync::Arc, time::Duration};

use axum::{
    extract::{rejection::FormRejection, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    Extension, Form, Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use maud::{html, Markup, DOCTYPE};
use moka::sync::Cache;
use reqwest::Url;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower_cookies::Cookies;
use uuid::Uuid;

use crate::{
    server::auth,
    storage::{
        mcp::{Grant, TokenHashes},
        Storage, StorageError,
    },
};

const SCOPE: &str = "ledger:read";
const ACCESS_SECONDS: i64 = 3600;
const REFRESH_DAYS: i64 = 90;
const GRANT_TYPES: [&str; 2] = ["authorization_code", "refresh_token"];
type Error = (StatusCode, Json<Value>);
type Server = State<Arc<Issuer>>;

fn invalid(error: &str) -> Error {
    (StatusCode::BAD_REQUEST, Json(json!({"error":error})))
}

fn digest(secret: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(secret.as_bytes()))
}

fn secret() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn server_error(_: StorageError) -> Error {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"error":"server_error"})),
    )
}

#[derive(Clone)]
struct Code {
    callbacks: Vec<String>,
    grant: Grant,
    challenge: String,
}

pub(super) struct Issuer {
    pub origin: String,
    pub authority: String,
    pending: Cache<Uuid, (Uuid, Approval)>,
    codes: Cache<String, Code>,
}

fn cache<K: std::hash::Hash + Eq + Send + Sync + 'static, V: Clone + Send + Sync + 'static>(
    seconds: u64,
) -> Cache<K, V> {
    Cache::builder()
        .max_capacity(4096)
        .eviction_policy(moka::policy::EvictionPolicy::lru())
        .time_to_live(Duration::from_secs(seconds))
        .build()
}

fn consume<K: std::hash::Hash + Eq + Send + Sync + 'static, V: Clone + Send + Sync + 'static>(
    cache: &Cache<K, V>,
    key: &K,
) -> Option<V> {
    if !cache.contains_key(key) {
        return None;
    }
    cache.remove(key)
}

fn callback_matches(registered: &str, requested: &str) -> bool {
    if registered == requested {
        return true;
    }
    let (Some(mut original), Some(target)) = (web_url(registered), web_url(requested)) else {
        return false;
    };
    original.scheme() == "http"
        && matches!(original.host_str(), Some("127.0.0.1" | "[::1]"))
        && original.set_port(target.port()).is_ok()
        && original.as_str() == requested
}

fn web_url(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    let local = matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
    (url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && (url.scheme() == "https" || (local && url.scheme() == "http"))
        && !raw.contains(['\\', '*'])
        && !raw.chars().any(|c| c.is_control() || c.is_whitespace()))
    .then_some(url)
}

impl Issuer {
    pub fn new(origin: &str) -> Option<Self> {
        let url = web_url(origin)?;
        let origin = origin.strip_suffix('/').unwrap_or(origin);
        if url.origin().ascii_serialization() != origin {
            return None;
        }
        Some(Self {
            origin: origin.into(),
            authority: origin.split_once("://")?.1.into(),
            pending: cache(600),
            codes: cache(60),
        })
    }

    pub fn resource(&self) -> String {
        format!("{}/mcp", self.origin)
    }

    pub fn challenge(&self) -> String {
        format!(
            r#"Bearer resource_metadata="{}/.well-known/oauth-protected-resource/mcp", scope="{SCOPE}""#,
            self.origin
        )
    }

    pub fn bearer(headers: &HeaderMap) -> Option<String> {
        let mut values = headers.get_all(header::AUTHORIZATION).iter();
        let (scheme, token) = values.next()?.to_str().ok()?.split_once(' ')?;
        if values.next().is_some() || !scheme.eq_ignore_ascii_case("Bearer") {
            return None;
        }
        Some(digest(token))
    }

    pub(super) fn same_origin(&self, headers: &HeaderMap) -> Result<(), StatusCode> {
        if headers.get_all(header::ORIGIN).iter().count() == 1
            && headers
                .get(header::ORIGIN)
                .is_some_and(|h| h == self.origin.as_str())
        {
            Ok(())
        } else {
            Err(StatusCode::FORBIDDEN)
        }
    }
}

pub(super) async fn resource(State(s): Server) -> Json<Value> {
    Json(
        json!({"resource":s.resource(),"authorization_servers":[s.origin],"scopes_supported":[SCOPE],"bearer_methods_supported":["header"]}),
    )
}

pub(super) async fn metadata(State(s): Server) -> Json<Value> {
    Json(json!({
        "issuer":s.origin,
        "authorization_endpoint":format!("{}/oauth/authorize",s.origin),
        "token_endpoint":format!("{}/oauth/token",s.origin),
        "registration_endpoint":format!("{}/oauth/register",s.origin),
        "authorization_response_iss_parameter_supported":true,
        "response_types_supported":["code"],"grant_types_supported":GRANT_TYPES,
        "token_endpoint_auth_methods_supported":["none"],"code_challenge_methods_supported":["S256"],
        "scopes_supported":[SCOPE]
    }))
}

#[derive(Deserialize)]
pub(super) struct Registration {
    redirect_uris: Vec<String>,
    token_endpoint_auth_method: Option<String>,
    grant_types: Option<Vec<String>>,
    response_types: Option<Vec<String>>,
}

pub(super) async fn register(
    State(s): Server,
    Extension(db): Extension<Storage>,
    Json(r): Json<Registration>,
) -> Result<impl IntoResponse, Error> {
    if r.token_endpoint_auth_method.is_some_and(|m| m != "none")
        || r.grant_types
            .is_some_and(|g| !g.iter().any(|v| v == "authorization_code"))
        || r.response_types
            .is_some_and(|g| !g.iter().any(|v| v == "code"))
    {
        return Err(invalid("invalid_client_metadata"));
    }
    if !(1..=8).contains(&r.redirect_uris.len())
        || r.redirect_uris.iter().any(|u| {
            web_url(u).is_none_or(|url| {
                url.query_pairs()
                    .any(|(key, _)| matches!(key.as_ref(), "code" | "iss" | "state" | "error"))
            })
        })
    {
        return Err(invalid("invalid_redirect_uri"));
    }
    let id = Uuid::new_v4();
    db.mcp
        .register(id, s.resource(), r.redirect_uris.clone())
        .await
        .map_err(server_error)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "client_id":id, "redirect_uris":r.redirect_uris,"token_endpoint_auth_method":"none",
            "grant_types":GRANT_TYPES,"response_types":["code"],"scope":SCOPE
        })),
    ))
}

#[derive(Deserialize)]
pub(super) struct Authorization {
    client_id: Uuid,
    redirect_uri: Option<String>,
    state: Option<String>,
    scope: Option<String>,
    resource: String,
    response_type: String,
    code_challenge_method: String,
    code_challenge: String,
}

#[derive(Clone)]
struct Approval {
    callbacks: Vec<String>,
    client_id: Uuid,
    redirect_uri: String,
    state: Option<String>,
    code_challenge: String,
}

impl Approval {
    fn callback(&self, issuer: &Issuer, field: &str, value: &str) -> Result<Url, StatusCode> {
        let mut url = web_url(&self.redirect_uri).ok_or(StatusCode::BAD_REQUEST)?;
        url.query_pairs_mut()
            .append_pair(field, value)
            .append_pair("iss", &issuer.origin);
        if let Some(state) = &self.state {
            url.query_pairs_mut().append_pair("state", state);
        }
        Ok(url)
    }
}

fn page(body: Markup) -> Response {
    Html(html!{
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { "Oxiledger · MCP access" }
                style { "body{font:1rem/1.6 system-ui;max-width:34rem;margin:8vh auto;padding:1rem;color:#291c36}small{display:block;overflow-wrap:anywhere}label,code{display:block;overflow-wrap:anywhere;padding:.6rem;background:#f6f3fa;margin:.5rem 0}button{font:inherit;border:0;border-radius:.5rem;padding:.5rem 1rem;margin:.75rem .4rem 0 0;cursor:pointer}button[value=allow]{background:#452967;color:white}" }
            }
            body { strong { "Oxiledger" } (body) }
        }
    }.into_string()).into_response()
}

fn login() -> Response {
    page(html! {
        h1 {"Connect to Oxiledger"}
        p {"If you’re already signed in, continue. Otherwise, " a href="/login" target="_blank" rel="noopener" {"sign in using a new tab"} " and return here."}
        a href="" {"Continue"}
    })
}

pub(super) async fn authorize(
    State(s): Server,
    Extension(db): Extension<Storage>,
    Extension(cookies): Extension<Cookies>,
    Query(q): Query<Authorization>,
) -> Result<Response, Error> {
    let callbacks = db
        .mcp
        .callbacks(q.client_id, s.resource())
        .await
        .map_err(server_error)?
        .ok_or_else(|| invalid("invalid_client"))?;
    let callback = match (q.redirect_uri, callbacks.as_slice()) {
        (Some(uri), _) if callbacks.iter().any(|r| callback_matches(r, &uri)) => uri,
        (None, [only]) => only.clone(),
        _ => return Err(invalid("invalid_request")),
    };
    let error = if q.resource != s.resource() {
        Some("invalid_target")
    } else if q.response_type != "code" {
        Some("unsupported_response_type")
    } else if q.scope.as_deref().is_some_and(|v| v != SCOPE) {
        Some("invalid_scope")
    } else if q.code_challenge_method != "S256"
        || !URL_SAFE_NO_PAD
            .decode(&q.code_challenge)
            .is_ok_and(|v| v.len() == 32)
    {
        Some("invalid_request")
    } else {
        None
    };
    let approval = Approval {
        callbacks,
        client_id: q.client_id,
        redirect_uri: callback,
        state: q.state,
        code_challenge: q.code_challenge,
    };
    if let Some(error) = error {
        let url = approval
            .callback(&s, "error", error)
            .map_err(|_| invalid("invalid_request"))?;
        return Ok((
            StatusCode::BAD_REQUEST,
            page(html! {
                h1 {"Connection could not be approved"}
                p {"The client sent an invalid request (" (error) "). No access was granted."}
                a href=(url.as_str()) {"Return to " (url.origin().ascii_serialization())}
            }),
        )
            .into_response());
    }
    let Ok(user) = auth::require_auth(&db, &cookies).await else {
        return Ok(login());
    };
    let current = db
        .users
        .find_current(user)
        .await
        .ok()
        .flatten()
        .ok_or_else(|| invalid("server_error"))?;
    let nonce = Uuid::new_v4();
    let redirect = web_url(&approval.redirect_uri).ok_or_else(|| invalid("invalid_request"))?;
    s.pending.insert(nonce, (user, approval));
    Ok(page(html! {
        h1 {"Allow read access?"}
        p {"Signed in as " strong {(current.username)} ". Only approve a client you trust. Check its callback address."}
        code {(redirect.as_str())}
        p {"This client can read accounts, balances, posted entries and your bank imports from the ledgers you select. It cannot change them."}
        p {"Access renews automatically until you revoke it or the client goes " (REFRESH_DAYS) " days without renewing."}
        form method="post" action="/oauth/authorize" {
            input type="hidden" name="request" value=(nonce);
            @for ledger in current.ledgers {
                label { input type="checkbox" name="ledger" value=(ledger.id); " " (ledger.name) " · " (ledger.base_currency) small {(ledger.id)} }
            }
            button name="decision" value="deny" {"Deny"}
            button name="decision" value="allow" {"Allow read access"}
        }
        p {a href="/oauth/connections" {"Review or revoke connections"}}
    }))
}

pub(super) async fn consent(
    State(s): Server,
    Extension(db): Extension<Storage>,
    Extension(cookies): Extension<Cookies>,
    headers: HeaderMap,
    Form(fields): Form<Vec<(String, String)>>,
) -> Result<Response, StatusCode> {
    s.same_origin(&headers)?;
    let user = auth::require_auth(&db, &cookies)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let value = |key| {
        fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    let nonce: Uuid = value("request")
        .and_then(|v| v.parse().ok())
        .ok_or(StatusCode::BAD_REQUEST)?;
    let allow = value("decision") == Some("allow");
    let ledgers = fields
        .iter()
        .filter(|(k, _)| k == "ledger")
        .map(|(_, v)| v.parse())
        .collect::<Result<HashSet<Uuid>, _>>()
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    if allow && !(1..=64).contains(&ledgers.len()) {
        return Ok((
            StatusCode::BAD_REQUEST,
            "Go back and select between 1 and 64 ledgers.",
        )
            .into_response());
    }
    let (owner, q) = consume(&s.pending, &nonce).ok_or(StatusCode::BAD_REQUEST)?;
    if owner != user {
        return Err(StatusCode::FORBIDDEN);
    }
    if !allow {
        let url = q.callback(&s, "error", "access_denied")?;
        return Ok(page(html! {
            h1 {"Access denied"}
            p {"No data was shared. You can close this tab."}
            a href=(url.as_str()) {"Return to " (url.origin().ascii_serialization())}
        }));
    }
    let allowed = db
        .ledgers
        .list_for_user(user, false)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if !ledgers.iter().all(|id| allowed.iter().any(|l| l.id == *id)) {
        return Err(StatusCode::FORBIDDEN);
    }
    let code = secret();
    let redirect = q.callback(&s, "code", &code)?;
    s.codes.insert(
        digest(&code),
        Code {
            grant: Grant {
                user,
                ledgers,
                id: Uuid::new_v4(),
                client: q.client_id,
                redirect: q.redirect_uri,
            },
            callbacks: q.callbacks,
            challenge: q.code_challenge,
        },
    );
    Ok(Redirect::to(redirect.as_str()).into_response())
}

#[derive(Deserialize)]
pub(super) struct Exchange {
    client_id: Uuid,
    resource: String,
    scope: Option<String>,
    #[serde(flatten)]
    flow: Flow,
}

#[derive(Deserialize)]
#[serde(tag = "grant_type", rename_all = "snake_case")]
enum Flow {
    AuthorizationCode {
        code: String,
        redirect_uri: Option<String>,
        code_verifier: String,
    },
    RefreshToken {
        refresh_token: String,
    },
    #[serde(other)]
    Unsupported,
}

pub(super) async fn token(
    State(s): Server,
    Extension(db): Extension<Storage>,
    form: Result<Form<Exchange>, FormRejection>,
) -> Result<Json<Value>, Error> {
    let Form(q) = form.map_err(|_| invalid("invalid_request"))?;
    if q.resource != s.resource() {
        return Err(invalid("invalid_target"));
    }
    if q.scope.is_some_and(|v| v != SCOPE) {
        return Err(invalid("invalid_scope"));
    }
    let access = secret();
    let refresh = secret();
    let now = chrono::Utc::now();
    let tokens = TokenHashes {
        access: digest(&access),
        access_expires_at: now + chrono::Duration::seconds(ACCESS_SECONDS),
        refresh: digest(&refresh),
        refresh_expires_at: now + chrono::Duration::days(REFRESH_DAYS),
    };
    match q.flow {
        Flow::AuthorizationCode {
            code,
            redirect_uri,
            code_verifier,
        } => {
            let code = consume(&s.codes, &digest(&code)).ok_or_else(|| invalid("invalid_grant"))?;
            if code.grant.client != q.client_id
                || redirect_uri.is_some_and(|u| u != code.grant.redirect)
                || !(43..=128).contains(&code_verifier.len())
                || !code_verifier
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-._~".contains(&c))
                || digest(&code_verifier) != code.challenge
            {
                return Err(invalid("invalid_grant"));
            }
            db.mcp
                .issue(q.resource, code.grant, code.callbacks, tokens)
                .await
                .map_err(server_error)?;
        }
        Flow::RefreshToken { refresh_token } => {
            if !db
                .mcp
                .rotate(q.client_id, q.resource, digest(&refresh_token), tokens)
                .await
                .map_err(server_error)?
            {
                return Err(invalid("invalid_grant"));
            }
        }
        Flow::Unsupported => return Err(invalid("unsupported_grant_type")),
    }
    Ok(Json(
        json!({"access_token":access,"refresh_token":refresh,"token_type":"Bearer","expires_in":ACCESS_SECONDS,"scope":SCOPE}),
    ))
}

pub(super) async fn connections(
    Extension(db): Extension<Storage>,
    Extension(cookies): Extension<Cookies>,
) -> Response {
    let Ok(user) = auth::require_auth(&db, &cookies).await else {
        return login();
    };
    let ledgers = db
        .ledgers
        .list_for_user(user, true)
        .await
        .unwrap_or_default();
    let Ok(grants) = db.mcp.connections(user).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    page(html! {
        h1 {"MCP connections"}
        @if grants.is_empty() { p {"No active connections."} }
        @for g in grants {
            form method="post" action="/oauth/connections" {
                code {(g.redirect)}
                small {"Client " span {(g.client)}}
                @for id in &g.ledgers {
                    div {
                        @if let Some(ledger) = ledgers.iter().find(|l| l.id == *id) { (ledger.name) " · " (ledger.base_currency) }
                        small { (id) }
                    }
                }
                button name="revoke" value=(g.id) {"Revoke"}
            }
        }
        p {a href="/" {"Back to Oxiledger"}}
    })
}

#[derive(Deserialize)]
pub(super) struct Revocation {
    revoke: Uuid,
}

pub(super) async fn revoke(
    State(s): Server,
    Extension(db): Extension<Storage>,
    Extension(cookies): Extension<Cookies>,
    headers: HeaderMap,
    Form(form): Form<Revocation>,
) -> Result<Redirect, StatusCode> {
    s.same_origin(&headers)?;
    let user = auth::require_auth(&db, &cookies)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    db.mcp
        .revoke(user, form.revoke)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Redirect::to("/oauth/connections"))
}

#[tokio::test]
async fn default_https_origin_does_not_authorize_other_ports() {
    let issuer = Issuer::new("https://ledger.example.org").unwrap();
    let request = axum::extract::Request::builder()
        .uri("/mcp")
        .header("Host", &issuer.authority)
        .header("Origin", "https://ledger.example.org:8443")
        .body(axum::body::Body::empty())
        .unwrap();
    let db = Storage::connect(":memory:").await.unwrap();
    let response = super::mcp(State(Arc::new(issuer)), Extension(db), request).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn expired_code_is_rejected_without_cache_maintenance() {
    let mut issuer = Issuer::new("https://ledger.example.org").unwrap();
    issuer.codes = Cache::builder()
        .time_to_live(Duration::from_millis(10))
        .build();
    let client = Uuid::new_v4();
    let verifier = secret();
    let code = secret();
    let resource = issuer.resource();
    issuer.codes.insert(
        digest(&code),
        Code {
            grant: Grant {
                user: Uuid::new_v4(),
                client,
                ledgers: HashSet::new(),
                id: Uuid::new_v4(),
                redirect: "https://client.example.org".into(),
            },
            callbacks: vec!["https://client.example.org".into()],
            challenge: digest(&verifier),
        },
    );
    tokio::time::sleep(Duration::from_millis(30)).await;
    let exchange = Exchange {
        flow: Flow::AuthorizationCode {
            code,
            redirect_uri: None,
            code_verifier: verifier,
        },
        client_id: client,
        resource,
        scope: None,
    };
    let db = Storage::connect(":memory:").await.unwrap();
    let (_, Json(error)) = token(State(Arc::new(issuer)), Extension(db), Ok(Form(exchange)))
        .await
        .unwrap_err();
    assert_eq!(error["error"], "invalid_grant");
}
