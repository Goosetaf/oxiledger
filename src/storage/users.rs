use async_trait::async_trait;
use uuid::Uuid;

use super::StorageResult;
use crate::{
    models::user::{CurrentUser, User},
    preferences::Preferences,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OidcIdentity {
    pub provider: String,
    pub subject: String,
}

#[derive(Debug, Clone)]
pub struct NewUser {
    pub username: String,
    pub email: String,
    pub password_hash: Option<String>,
    pub oidc: Option<OidcIdentity>,
}

#[derive(Debug, Clone)]
pub struct UserCredentials {
    pub id: Uuid,
    pub password_hash: Option<String>,
}

#[async_trait]
pub trait UserRepository: Send + Sync {
    async fn any_exist(&self) -> StorageResult<bool>;

    async fn find_current(&self, id: Uuid) -> StorageResult<Option<CurrentUser>>;

    async fn find_by_identifier(&self, identifier: &str) -> StorageResult<Option<User>>;

    async fn find_credentials(&self, username: &str) -> StorageResult<Option<UserCredentials>>;

    async fn is_taken(&self, username: &str, email: &str) -> StorageResult<bool>;

    async fn create(&self, user: NewUser) -> StorageResult<Uuid>;

    async fn create_first(&self, user: NewUser) -> StorageResult<Option<Uuid>>;

    async fn has_oidc_identity(&self, identity: &OidcIdentity) -> StorageResult<bool>;

    async fn upsert_oidc(
        &self,
        username: &str,
        email: &str,
        identity: &OidcIdentity,
    ) -> StorageResult<Uuid>;

    async fn save_preferences(&self, id: Uuid, preferences: &Preferences) -> StorageResult<()>;
}
