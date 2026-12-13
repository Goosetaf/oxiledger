use openidconnect::{
    core::{
        CoreAuthDisplay, CoreAuthPrompt, CoreClaimName, CoreClaimType, CoreClientAuthMethod,
        CoreErrorResponseType, CoreGenderClaim, CoreGrantType, CoreJsonWebKey,
        CoreJweContentEncryptionAlgorithm, CoreJweKeyManagementAlgorithm, CoreJwsSigningAlgorithm,
        CoreResponseMode, CoreResponseType, CoreRevocableToken, CoreRevocationErrorResponse,
        CoreSubjectIdentifierType, CoreTokenIntrospectionResponse, CoreTokenType,
    },
    AdditionalClaims, AdditionalProviderMetadata, AuthenticationFlow, AuthorizationCode, Client,
    ClientId, ClientSecret, CsrfToken, EmptyExtraTokenFields, EndpointMaybeSet, EndpointNotSet,
    EndpointSet, IdTokenClaims, IdTokenFields, IssuerUrl, Nonce, OAuth2TokenResponse,
    PkceCodeChallenge, PkceCodeVerifier, ProviderMetadata, RedirectUrl, Scope,
    StandardErrorResponse, StandardTokenResponse, TokenResponse,
};
use std::sync::{Arc, RwLock};
use uuid::Uuid;

use crate::storage::{
    sessions::OidcState,
    users::{NewUser, OidcIdentity},
    Storage, StorageResult,
};

// ── Config types ─────────────────────────────────────────────────────────────

fn build_http_client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::ClientBuilder::new()
        .redirect(reqwest::redirect::Policy::none())
        .build()
}

#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
pub struct GroupsClaim {
    #[serde(default)]
    pub groups: Vec<String>,
}

impl AdditionalClaims for GroupsClaim {}

/// Provider metadata fields that openidconnect's core set does not model.
#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
struct ProviderMetadataAdditional {
    #[serde(default)]
    authorization_response_iss_parameter_supported: bool,
}

impl AdditionalProviderMetadata for ProviderMetadataAdditional {}

/// Provider metadata plus the RFC 9207 `iss` support flag.
type OidcProviderMetadata = ProviderMetadata<
    ProviderMetadataAdditional,
    CoreAuthDisplay,
    CoreClientAuthMethod,
    CoreClaimName,
    CoreClaimType,
    CoreGrantType,
    CoreJweContentEncryptionAlgorithm,
    CoreJweKeyManagementAlgorithm,
    CoreJsonWebKey,
    CoreResponseMode,
    CoreResponseType,
    CoreSubjectIdentifierType,
>;

/// Whether an authorization response's `iss` names the expected provider.
/// RFC 9207 §2.4 requires simple string comparison.
fn issuer_matches(expected: &str, actual: &str) -> bool {
    expected == actual
}

type OidcTokenResponse = StandardTokenResponse<
    IdTokenFields<
        GroupsClaim,
        EmptyExtraTokenFields,
        CoreGenderClaim,
        CoreJweContentEncryptionAlgorithm,
        CoreJwsSigningAlgorithm,
    >,
    CoreTokenType,
>;

/// Like `CoreClient`, but ID tokens carry the `groups` claim.
type StoredOidcClient = Client<
    GroupsClaim,
    CoreAuthDisplay,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJsonWebKey,
    CoreAuthPrompt,
    StandardErrorResponse<CoreErrorResponseType>,
    OidcTokenResponse,
    CoreTokenIntrospectionResponse,
    CoreRevocableToken,
    CoreRevocationErrorResponse,
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

/// `OIDC_N_ALLOWED_GROUPS`, where `*` means anyone.
#[derive(Clone)]
pub enum AllowedGroups {
    Anyone,
    Only(Vec<String>),
}

/// A single fully-configured OIDC provider (secrets included — server only).
#[derive(Clone)]
pub struct OidcProvider {
    /// Stable string ID derived from the env-var index, e.g. `"1"`, `"2"`.
    pub id: String,
    /// Display name shown on the login button.
    pub name: String,
    issuer: IssuerUrl,
    client_id: ClientId,
    client_secret: ClientSecret,
    redirect_uri: RedirectUrl,
    /// Discovered state, cached across sign-ins. The client's signing keys go
    /// stale when the provider rotates them, so a failed verification
    /// re-discovers and replaces it.
    state: Arc<RwLock<ProviderState>>,
    /// When `true`, anyone this provider signs in gets an account on their first sign-in.
    pub allow_registration: bool,
    /// Who may sign in through this provider, checked on every sign-in.
    pub allowed_groups: AllowedGroups,
}

#[derive(Clone)]
struct ProviderState {
    client: StoredOidcClient,
    /// Whether the provider advertised `authorization_response_iss_parameter_supported`.
    requires_iss: bool,
}

impl OidcProvider {
    /// The cached state, cloned so no lock is held across await points.
    fn state(&self) -> ProviderState {
        self.state.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Re-discovers the provider, caches the resulting state, and returns it.
    async fn refresh(&self, http_client: &reqwest::Client) -> Result<ProviderState, String> {
        let metadata = OidcProviderMetadata::discover_async(self.issuer.clone(), http_client)
            .await
            .map_err(|e| e.to_string())?;
        let state = build_state(
            metadata,
            self.client_id.clone(),
            self.client_secret.clone(),
            self.redirect_uri.clone(),
        );
        *self.state.write().unwrap_or_else(|e| e.into_inner()) = state.clone();
        Ok(state)
    }
}

fn build_state(
    metadata: OidcProviderMetadata,
    client_id: ClientId,
    client_secret: ClientSecret,
    redirect_uri: RedirectUrl,
) -> ProviderState {
    let requires_iss = metadata
        .additional_metadata()
        .authorization_response_iss_parameter_supported;
    ProviderState {
        client: Client::from_provider_metadata(metadata, client_id, Some(client_secret))
            .set_redirect_uri(redirect_uri),
        requires_iss,
    }
}

/// App-level OIDC configuration shared across requests via `Arc`.
#[derive(Clone, Default)]
pub struct OidcConfig {
    pub providers: Vec<OidcProvider>,
    /// When `true`, the `/api/auth/login` endpoint and the login form are disabled.
    pub disable_password_login: bool,
    /// When `true`, anyone can create a password account. OIDC has its own per-provider setting.
    pub allow_registration: bool,
}

impl OidcConfig {
    /// Returns a minimal [`OidcProviderInfo`] list safe to send to the client.
    pub fn provider_infos(&self) -> Vec<crate::models::oidc::OidcProviderInfo> {
        self.providers
            .iter()
            .map(|p| crate::models::oidc::OidcProviderInfo {
                id: p.id.clone(),
                name: p.name.clone(),
            })
            .collect()
    }

    /// Find a provider by its ID string.
    pub fn find(&self, id: &str) -> Option<&OidcProvider> {
        self.providers.iter().find(|p| p.id == id)
    }
}

// ── Config loading ────────────────────────────────────────────────────────────

fn env_var_is_true(name: &str) -> bool {
    std::env::var(name)
        .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
        .unwrap_or(false)
}

/// Load all OIDC providers from environment variables and perform OIDC discovery
/// for each.  Providers without a complete set of required vars are skipped with
/// a warning; a gap in numbering stops the scan.
pub async fn load_config() -> OidcConfig {
    let disable_password_login = env_var_is_true("DISABLE_PASSWORD_LOGIN");
    let allow_registration = env_var_is_true("ALLOW_REGISTRATION");

    let base_url = std::env::var("BASE_URL").unwrap_or_default();
    let http_client = match build_http_client() {
        Ok(client) => client,
        Err(e) => {
            eprintln!("[oidc] Failed to build HTTP client: {e}");
            return OidcConfig {
                providers: Vec::new(),
                disable_password_login,
                allow_registration,
            };
        }
    };

    let mut providers = Vec::new();

    for n in 1u32.. {
        let prefix = format!("OIDC_{}_", n);

        let issuer = match std::env::var(format!("{prefix}ISSUER")) {
            Ok(v) => v,
            Err(_) => break, // gap → stop scanning
        };

        let client_id = match std::env::var(format!("{prefix}CLIENT_ID")) {
            Ok(v) => v,
            Err(_) => {
                eprintln!("[oidc] OIDC_{n}_CLIENT_ID missing — skipping provider {n}");
                continue;
            }
        };

        let client_secret = match std::env::var(format!("{prefix}CLIENT_SECRET")) {
            Ok(v) => v,
            Err(_) => {
                eprintln!("[oidc] OIDC_{n}_CLIENT_SECRET missing — skipping provider {n}");
                continue;
            }
        };

        let name = std::env::var(format!("{prefix}NAME")).unwrap_or_else(|_| issuer.clone());

        let redirect_uri = match std::env::var(format!("{prefix}REDIRECT_URI")) {
            Ok(v) => v,
            Err(_) => {
                if base_url.is_empty() {
                    eprintln!(
                        "[oidc] OIDC_{n}_REDIRECT_URI missing and BASE_URL not set — skipping provider {n}"
                    );
                    continue;
                } else {
                    format!("{base_url}/auth/oidc/callback")
                }
            }
        };

        let groups: Vec<String> = std::env::var(format!("{prefix}ALLOWED_GROUPS"))
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|g| !g.is_empty())
            .map(String::from)
            .collect();
        let allowed_groups = if groups.iter().any(|g| g == "*") {
            AllowedGroups::Anyone
        } else if groups.is_empty() {
            eprintln!(
                "[oidc] OIDC_{n}_ALLOWED_GROUPS missing (use * to allow anyone) — skipping provider {n}"
            );
            continue;
        } else {
            AllowedGroups::Only(groups)
        };

        // Perform OIDC discovery (fetches /.well-known/openid-configuration).
        let issuer_url = match IssuerUrl::new(issuer.clone()) {
            Ok(u) => u,
            Err(e) => {
                eprintln!("[oidc] Invalid issuer URL for provider {n}: {e}");
                continue;
            }
        };

        let metadata =
            match OidcProviderMetadata::discover_async(issuer_url.clone(), &http_client).await {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("[oidc] Discovery failed for provider {n} ({issuer}): {e}");
                    continue;
                }
            };

        let redirect_url = match RedirectUrl::new(redirect_uri.clone()) {
            Ok(u) => u,
            Err(e) => {
                eprintln!("[oidc] Invalid redirect URI ({redirect_uri}) for provider {n}: {e}");
                continue;
            }
        };

        let client_id = ClientId::new(client_id);
        let client_secret = ClientSecret::new(client_secret);
        let state = build_state(
            metadata,
            client_id.clone(),
            client_secret.clone(),
            redirect_url.clone(),
        );

        println!("[oidc] Registered provider {n}: {name}");
        providers.push(OidcProvider {
            id: n.to_string(),
            name,
            issuer: issuer_url,
            client_id,
            client_secret,
            redirect_uri: redirect_url,
            state: Arc::new(RwLock::new(state)),
            allow_registration: env_var_is_true(&format!("{prefix}ALLOW_REGISTRATION")),
            allowed_groups,
        });
    }

    OidcConfig {
        providers,
        disable_password_login,
        allow_registration,
    }
}

// ── Axum handlers ─────────────────────────────────────────────────────────────

/// `GET /auth/oidc/:provider_id/start`
///
/// Generates a PKCE challenge + CSRF state, persists them in `oidc_states`,
/// then redirects the browser to the provider's authorization endpoint.
pub async fn handle_start(
    axum::extract::Path(provider_id): axum::extract::Path<String>,
    axum::extract::Extension(storage): axum::extract::Extension<Storage>,
    axum::extract::Extension(config): axum::extract::Extension<Arc<OidcConfig>>,
) -> axum::response::Response {
    use axum::response::IntoResponse;

    let provider = match config.find(&provider_id) {
        Some(p) => p,
        None => {
            return (
                axum::http::StatusCode::NOT_FOUND,
                format!("Unknown OIDC provider: {provider_id}"),
            )
                .into_response();
        }
    };

    let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();
    let nonce = Nonce::new_random();
    let nonce_for_url = nonce.clone();

    let client = provider.state().client;
    let mut auth_request = client
        .authorize_url(
            AuthenticationFlow::<CoreResponseType>::AuthorizationCode,
            CsrfToken::new_random,
            move || nonce_for_url,
        )
        .add_scope(Scope::new("openid".to_string()))
        .add_scope(Scope::new("email".to_string()))
        .add_scope(Scope::new("profile".to_string()));

    if matches!(provider.allowed_groups, AllowedGroups::Only(_)) {
        auth_request = auth_request.add_scope(Scope::new("groups".to_string()));
    }

    let (auth_url, csrf_token, _returned_nonce) =
        auth_request.set_pkce_challenge(pkce_challenge).url();

    let expires_at = chrono::Utc::now() + chrono::Duration::minutes(10);

    let result = storage
        .sessions
        .create_oidc_state(OidcState {
            provider_id: provider_id.clone(),
            csrf_token: csrf_token.secret().clone(),
            pkce_verifier: pkce_verifier.secret().clone(),
            nonce: nonce.secret().clone(),
            expires_at,
        })
        .await;

    if let Err(e) = result {
        eprintln!("[oidc] Failed to store state for provider {provider_id}: {e}");
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to initiate OIDC flow",
        )
            .into_response();
    }

    axum::response::Redirect::temporary(auth_url.as_str()).into_response()
}

/// `GET /auth/oidc/callback?code=...&state=...`
///
/// Validates the CSRF state, exchanges the authorization code for tokens, extracts
/// identity claims, checks the user's groups and that the identity may have an account,
/// upserts the user row, creates a session, and redirects to `/`.
pub async fn handle_callback(
    axum::extract::Query(params): axum::extract::Query<CallbackParams>,
    axum::extract::Extension(storage): axum::extract::Extension<Storage>,
    axum::extract::Extension(config): axum::extract::Extension<Arc<OidcConfig>>,
    axum::extract::Extension(cookies): axum::extract::Extension<tower_cookies::Cookies>,
) -> axum::response::Response {
    use axum::response::IntoResponse;

    let http_client = match build_http_client() {
        Ok(client) => client,
        Err(e) => {
            eprintln!("[oidc] Failed to build HTTP client: {e}");
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Authentication error",
            )
                .into_response();
        }
    };

    // 1. Look up + consume the state row (validates CSRF + retrieves PKCE verifier).
    let state_row = storage.sessions.consume_oidc_state(&params.state).await;

    let state_row = match state_row {
        Ok(Some(r)) => r,
        Ok(None) => {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                "Invalid or expired OIDC state. Please try signing in again.",
            )
                .into_response();
        }
        Err(e) => {
            eprintln!("[oidc] DB error fetching state: {e}");
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Authentication error",
            )
                .into_response();
        }
    };

    let provider = match config.find(&state_row.provider_id) {
        Some(p) => p,
        None => {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                "Provider no longer configured",
            )
                .into_response();
        }
    };

    let mut state = provider.state();

    // RFC 9207 §2.4: providers that advertise support must send `iss` on all
    // authorization responses (including errors), and it must match the expected issuer.
    match params.iss {
        Some(iss) => {
            if !issuer_matches(provider.issuer.as_str(), &iss) {
                eprintln!("[oidc] Authorization response issuer mismatch: {iss}");
                return (
                    axum::http::StatusCode::BAD_REQUEST,
                    "Invalid issuer in authorization response",
                )
                    .into_response();
            }
        }
        None if state.requires_iss => {
            eprintln!("[oidc] Provider advertises RFC 9207 support but omitted `iss`");
            return (
                axum::http::StatusCode::BAD_REQUEST,
                "Missing issuer in authorization response",
            )
                .into_response();
        }
        None => {}
    }

    // The provider answers with `error` instead of `code` when it rejects or the
    // user cancels (RFC 6749 §4.1.2.1).
    if let Some(error) = params.error {
        eprintln!(
            "[oidc] Provider returned error `{error}`: {}",
            params.error_description.unwrap_or_default()
        );
        if let Some(uri) = params.error_uri {
            eprintln!("[oidc] Error URI: {uri}");
        }
        return (
            axum::http::StatusCode::BAD_REQUEST,
            "Sign-in was cancelled or rejected by the identity provider.",
        )
            .into_response();
    }

    let code = match params.code {
        Some(code) => code,
        None => {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                "Missing authorization code",
            )
                .into_response();
        }
    };

    // 2. Exchange authorization code for tokens.
    let code = AuthorizationCode::new(code);
    let pkce_verifier = PkceCodeVerifier::new(state_row.pkce_verifier);
    let nonce = Nonce::new(state_row.nonce);

    let token_response = match state.client.exchange_code(code) {
        Ok(request) => {
            request
                .set_pkce_verifier(pkce_verifier)
                .request_async(&http_client)
                .await
        }
        Err(e) => {
            eprintln!("[oidc] Failed to create token exchange request: {e}");
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Authentication error",
            )
                .into_response();
        }
    };

    let token_response = match token_response {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[oidc] Token exchange failed: {e}");
            return (
                axum::http::StatusCode::BAD_GATEWAY,
                "Token exchange with identity provider failed",
            )
                .into_response();
        }
    };

    // 3. Verify and decode the ID token. The cached keys only go stale when the
    // provider rotates them, so a failed verification is the signal to re-discover.
    let id_token = match token_response.id_token() {
        Some(t) => t,
        None => {
            return (
                axum::http::StatusCode::BAD_GATEWAY,
                "Identity provider returned no ID token",
            )
                .into_response();
        }
    };

    let initial_claims = {
        let verifier = state.client.id_token_verifier();
        id_token.claims(&verifier, &nonce)
    };
    let claims = match initial_claims {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[oidc] ID token verification failed: {e} — refreshing provider keys");
            state = match provider.refresh(&http_client).await {
                Ok(state) => state,
                Err(e) => {
                    eprintln!("[oidc] Failed to refresh provider keys: {e}");
                    return (
                        axum::http::StatusCode::UNAUTHORIZED,
                        "ID token verification failed",
                    )
                        .into_response();
                }
            };

            let verifier = state.client.id_token_verifier();
            match id_token.claims(&verifier, &nonce) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("[oidc] ID token verification failed after refresh: {e}");
                    return (
                        axum::http::StatusCode::UNAUTHORIZED,
                        "ID token verification failed",
                    )
                        .into_response();
                }
            }
        }
    };

    // 4. Extract identity claims.
    let subject = claims.subject().to_string();
    let identity = OidcIdentity {
        provider: provider.id.clone(),
        subject: subject.clone(),
    };

    let email = claims
        .email()
        .map(|e| e.to_string())
        .unwrap_or_else(|| format!("{subject}@unknown"));

    // preferred_username → fallback to email prefix.
    let username: String = claims
        .preferred_username()
        .map(|u| u.to_string())
        .unwrap_or_else(|| email.split('@').next().unwrap_or(&subject).to_string());

    // 5. Providers limited to some groups only let their members in, on every sign-in.
    if let AllowedGroups::Only(allowed) = &provider.allowed_groups {
        let groups = user_groups(&state.client, &token_response, claims, &http_client).await;
        if !groups.iter().any(|g| allowed.contains(g)) {
            return (
                axum::http::StatusCode::FORBIDDEN,
                "Your account isn't in a group that may use this instance. Contact your administrator to get access.",
            )
                .into_response();
        }
    }

    // 6. Unless registration is open, require an existing account or an empty instance to set up.
    if !provider.allow_registration {
        match has_account_or_set_up(&storage, &username, &email, &identity).await {
            Ok(true) => {}
            Ok(false) => {
                return (
                    axum::http::StatusCode::FORBIDDEN,
                    "Registration is disabled. Contact your administrator to get access.",
                )
                    .into_response();
            }
            Err(e) => {
                eprintln!("[oidc] Account lookup failed: {e}");
                return (
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "Authentication error",
                )
                    .into_response();
            }
        }
    }

    // 7. Upsert the user row.
    let user_id: Uuid = match storage
        .users
        .upsert_oidc(&username, &email, &identity)
        .await
    {
        Ok(id) => id,
        Err(e) => {
            // The username might collide with an existing local user.
            // Re-try with a suffixed username derived from the subject.
            eprintln!("[oidc] User upsert failed (possibly duplicate username): {e}");
            let fallback_username = format!("{username}_{}", &subject[..8.min(subject.len())]);
            match storage
                .users
                .upsert_oidc(&fallback_username, &email, &identity)
                .await
            {
                Ok(id) => id,
                Err(e2) => {
                    eprintln!("[oidc] Fallback upsert also failed: {e2}");
                    return (
                        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                        "Failed to provision user account",
                    )
                        .into_response();
                }
            }
        }
    };

    // 8. Create a local session cookie (same mechanism as password login).
    let token = match crate::server::auth::create_session(&storage, user_id).await {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[oidc] Session creation failed: {e}");
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create session",
            )
                .into_response();
        }
    };

    let mut cookie = tower_cookies::Cookie::new(crate::server::auth::SESSION_COOKIE, token);
    cookie.set_http_only(true);
    cookie.set_path("/");
    cookie.set_same_site(tower_cookies::cookie::SameSite::Lax); // Lax required for cross-site redirect
    cookies.add(cookie);

    axum::response::Redirect::temporary("/").into_response()
}

/// The user's groups from the ID token, falling back to the user info endpoint.
async fn user_groups(
    client: &StoredOidcClient,
    token_response: &OidcTokenResponse,
    claims: &IdTokenClaims<GroupsClaim, CoreGenderClaim>,
    http_client: &reqwest::Client,
) -> Vec<String> {
    let groups = &claims.additional_claims().groups;
    if !groups.is_empty() {
        return groups.clone();
    }

    let request = match client.user_info(
        token_response.access_token().clone(),
        Some(claims.subject().clone()),
    ) {
        Ok(r) => r,
        // The provider has no user info endpoint.
        Err(_) => return Vec::new(),
    };

    match request
        .request_async::<GroupsClaim, _, CoreGenderClaim>(http_client)
        .await
    {
        Ok(info) => info.additional_claims().groups.clone(),
        Err(e) => {
            eprintln!("[oidc] User info request failed: {e}");
            Vec::new()
        }
    }
}

/// Whether the identity has an account, creating it as the first user on an empty instance.
async fn has_account_or_set_up(
    storage: &Storage,
    username: &str,
    email: &str,
    identity: &OidcIdentity,
) -> StorageResult<bool> {
    if storage.users.has_oidc_identity(identity).await? {
        return Ok(true);
    }

    let created = storage
        .users
        .create_first(NewUser {
            username: username.to_string(),
            email: email.to_string(),
            password_hash: None,
            oidc: Some(identity.clone()),
        })
        .await?;

    Ok(created.is_some())
}

/// Query parameters received on the OIDC callback URL.
#[derive(serde::Deserialize)]
pub struct CallbackParams {
    pub state: String,
    pub code: Option<String>,
    /// Present instead of `code` when the provider rejects the request or the user cancels.
    pub error: Option<String>,
    pub error_description: Option<String>,
    pub error_uri: Option<String>,
    /// The provider's issuer, when it implements RFC 9207.
    pub iss: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDb {
        storage: Storage,
        path: std::path::PathBuf,
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm"] {
                let mut file = self.path.clone().into_os_string();
                file.push(suffix);
                let _ = std::fs::remove_file(file);
            }
        }
    }

    impl TempDb {
        async fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("oxiledger-oidc-test-{}.db", Uuid::new_v4()));
            let storage = Storage::connect(&format!("sqlite://{}", path.display()))
                .await
                .unwrap();
            Self { storage, path }
        }
    }

    fn test_metadata() -> OidcProviderMetadata {
        serde_json::from_str(
            r#"{
                "issuer": "https://idp.example",
                "authorization_endpoint": "https://idp.example/authorize",
                "jwks_uri": "https://idp.example/jwks",
                "response_types_supported": ["code"],
                "subject_types_supported": ["public"],
                "id_token_signing_alg_values_supported": ["RS256"],
                "authorization_response_iss_parameter_supported": true
            }"#,
        )
        .unwrap()
    }

    fn test_config() -> Arc<OidcConfig> {
        let issuer = IssuerUrl::new("https://idp.example".to_string()).unwrap();
        let client_id = ClientId::new("client-id".to_string());
        let client_secret = ClientSecret::new("client-secret".to_string());
        let redirect_uri =
            RedirectUrl::new("https://app.example/auth/oidc/callback".to_string()).unwrap();
        let state = build_state(
            test_metadata(),
            client_id.clone(),
            client_secret.clone(),
            redirect_uri.clone(),
        );
        Arc::new(OidcConfig {
            providers: vec![OidcProvider {
                id: "1".to_string(),
                name: "Test".to_string(),
                issuer,
                client_id,
                client_secret,
                redirect_uri,
                state: Arc::new(RwLock::new(state)),
                allow_registration: false,
                allowed_groups: AllowedGroups::Anyone,
            }],
            disable_password_login: false,
            allow_registration: false,
        })
    }

    async fn call_callback(
        storage: &Storage,
        config: Arc<OidcConfig>,
        params: CallbackParams,
    ) -> (axum::http::StatusCode, String) {
        storage
            .sessions
            .create_oidc_state(OidcState {
                provider_id: "1".to_string(),
                csrf_token: params.state.clone(),
                pkce_verifier: "verifier".to_string(),
                nonce: "nonce".to_string(),
                expires_at: chrono::Utc::now() + chrono::Duration::minutes(5),
            })
            .await
            .unwrap();

        let response = handle_callback(
            axum::extract::Query(params),
            axum::extract::Extension(storage.clone()),
            axum::extract::Extension(config),
            axum::extract::Extension(tower_cookies::Cookies::default()),
        )
        .await;

        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[test]
    fn issuer_comparison_is_exact() {
        assert!(issuer_matches("https://idp.example", "https://idp.example"));
        assert!(!issuer_matches(
            "https://idp.example",
            "https://idp.example/"
        ));
        assert!(!issuer_matches(
            "https://idp.example",
            "HTTPS://IDP.EXAMPLE"
        ));
        assert!(!issuer_matches(
            "https://idp.example",
            "https://evil.example"
        ));
    }

    #[test]
    fn discovery_captures_iss_parameter_support() {
        assert!(
            test_metadata()
                .additional_metadata()
                .authorization_response_iss_parameter_supported
        );
    }

    #[tokio::test]
    async fn callback_validates_iss_before_provider_errors() {
        let db = TempDb::new().await;
        let config = test_config();

        let (status, body) = call_callback(
            &db.storage,
            config.clone(),
            CallbackParams {
                state: "state-foreign-iss".to_string(),
                code: None,
                error: Some("access_denied".to_string()),
                error_description: None,
                error_uri: None,
                iss: Some("https://evil.example".to_string()),
            },
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
        assert_eq!(body, "Invalid issuer in authorization response");

        let (status, body) = call_callback(
            &db.storage,
            config,
            CallbackParams {
                state: "state-matching-iss".to_string(),
                code: None,
                error: Some("access_denied".to_string()),
                error_description: None,
                error_uri: None,
                iss: Some("https://idp.example".to_string()),
            },
        )
        .await;
        assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
        assert_eq!(
            body,
            "Sign-in was cancelled or rejected by the identity provider."
        );
    }
}
