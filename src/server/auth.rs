use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use dioxus::prelude::{dioxus_fullstack::FullstackContext, HttpError, ServerFnError, StatusCode};
use tower_cookies::Cookies;
use uuid::Uuid;

use crate::models::ledger::LedgerRole;
use crate::storage::{Storage, StorageResult};

pub const SESSION_COOKIE: &str = "session_token";
const SESSION_DURATION_DAYS: i64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerAccess {
    user_id: Uuid,
    ledger_id: Uuid,
    role: LedgerRole,
    archived: bool,
}

impl LedgerAccess {
    pub fn user_id(self) -> Uuid {
        self.user_id
    }

    pub fn ledger_id(self) -> Uuid {
        self.ledger_id
    }

    pub fn role(self) -> LedgerRole {
        self.role
    }

    pub fn is_archived(self) -> bool {
        self.archived
    }

    #[cfg(test)]
    pub fn test_access(user_id: Uuid, ledger_id: Uuid, role: LedgerRole) -> Self {
        Self {
            user_id,
            ledger_id,
            role,
            archived: false,
        }
    }
}

pub fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    Ok(argon2
        .hash_password(password.as_bytes(), &salt)?
        .to_string())
}

pub fn verify_password(password: &str, hash: &str) -> Result<bool, argon2::password_hash::Error> {
    let parsed_hash = PasswordHash::new(hash)?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok())
}

pub async fn create_session(storage: &Storage, user_id: Uuid) -> StorageResult<String> {
    let token = Uuid::new_v4().to_string();
    let expires_at = chrono::Utc::now() + chrono::Duration::days(SESSION_DURATION_DAYS);

    storage.sessions.create(user_id, &token, expires_at).await?;

    Ok(token)
}

pub async fn delete_session(storage: &Storage, token: &str) -> StorageResult<()> {
    storage.sessions.delete(token).await
}

pub async fn needs_setup(storage: &Storage) -> StorageResult<bool> {
    Ok(!storage.users.any_exist().await?)
}

pub async fn require_auth(storage: &Storage, cookies: &Cookies) -> Result<Uuid, ServerFnError> {
    let token = cookies
        .get(SESSION_COOKIE)
        .map(|c| c.value().to_string())
        .ok_or_else(|| {
            ServerFnError::from(HttpError::new(
                StatusCode::UNAUTHORIZED,
                "Not authenticated",
            ))
        })?;

    storage
        .sessions
        .find_active_user(&token)
        .await?
        .ok_or_else(|| {
            ServerFnError::from(HttpError::new(
                StatusCode::UNAUTHORIZED,
                "Session expired or invalid",
            ))
        })
}

pub async fn extract_context() -> Result<(Storage, Cookies), ServerFnError> {
    let ctx = FullstackContext::current()
        .ok_or_else(|| ServerFnError::new("No FullstackContext available"))?;

    let storage = ctx
        .extension::<Storage>()
        .ok_or_else(|| ServerFnError::new("Missing storage extension"))?;

    let cookies = ctx.extension::<Cookies>().ok_or_else(|| {
        ServerFnError::new("Missing Cookies extension. Is CookieManagerLayer enabled?")
    })?;

    Ok((storage, cookies))
}

pub async fn auth_context() -> Result<(Storage, Uuid), ServerFnError> {
    let (storage, cookies) = extract_context().await?;
    let user_id = require_auth(&storage, &cookies).await?;
    Ok((storage, user_id))
}

fn access_for(
    user_id: Uuid,
    summary: crate::models::ledger::LedgerSummary,
    min_role: LedgerRole,
) -> Result<LedgerAccess, ServerFnError> {
    if summary.role < min_role {
        return Err(ServerFnError::from(HttpError::new(
            StatusCode::FORBIDDEN,
            "You do not have permission to perform this action in this ledger",
        )));
    }
    Ok(LedgerAccess {
        user_id,
        ledger_id: summary.id,
        role: summary.role,
        archived: summary.archived,
    })
}

pub async fn require_ledger_role(
    ledger_id: Uuid,
    min_role: LedgerRole,
) -> Result<(Storage, LedgerAccess), ServerFnError> {
    let (storage, user_id) = auth_context().await?;
    let summary = storage
        .ledgers
        .find_summary(user_id, ledger_id)
        .await?
        .ok_or_else(|| {
            ServerFnError::from(HttpError::new(StatusCode::NOT_FOUND, "Ledger not found"))
        })?;
    Ok((storage, access_for(user_id, summary, min_role)?))
}

pub async fn require_writable_ledger(
    ledger_id: Uuid,
    min_role: LedgerRole,
) -> Result<(Storage, LedgerAccess), ServerFnError> {
    let (storage, access) = require_ledger_role(ledger_id, min_role).await?;
    if access.is_archived() {
        return Err(ServerFnError::from(HttpError::new(
            StatusCode::FORBIDDEN,
            "This ledger is archived and read-only",
        )));
    }
    Ok((storage, access))
}

pub async fn default_ledger_access(
    min_role: LedgerRole,
) -> Result<(Storage, LedgerAccess), ServerFnError> {
    let (storage, user_id) = auth_context().await?;
    let summary = storage
        .ledgers
        .list_for_user(user_id, false)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| {
            ServerFnError::from(HttpError::new(StatusCode::NOT_FOUND, "No active ledger"))
        })?;
    Ok((storage, access_for(user_id, summary, min_role)?))
}
