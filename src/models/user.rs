use crate::models::ledger::LedgerSummary;
use crate::preferences::Preferences;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct User {
    pub id: Uuid,
    pub username: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RegisterRequest {
    pub username: String,
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CurrentUser {
    pub id: Uuid,
    pub username: String,
    pub preferences: Preferences,
    pub ledgers: Vec<LedgerSummary>,
    pub pending_invitations: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuthOptions {
    pub providers: Vec<crate::models::oidc::OidcProviderInfo>,
    pub password_login: bool,
    pub registration: bool,
    pub needs_setup: bool,
}
