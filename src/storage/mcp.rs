pub mod writes;

use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::StorageResult;
use crate::models::mcp::{AccessChange, Scopes};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientMetadata {
    pub callbacks: Vec<String>,
    pub scopes: Scopes,
}

#[derive(Clone)]
pub struct Grant {
    pub resource: String,
    pub name: String,
    pub version: i32,
    pub id: Uuid,
    pub user: Uuid,
    pub client: Uuid,
    pub ledgers: HashSet<Uuid>,
    pub scopes: Scopes,
    pub redirect: String,
}

pub struct TokenHashes {
    pub access: String,
    pub access_expires_at: DateTime<Utc>,
    pub refresh: String,
    pub refresh_expires_at: DateTime<Utc>,
}

#[async_trait]
pub trait McpRepository: Send + Sync {
    async fn write(
        &self,
        access_hash: String,
        resource: String,
        write: writes::Write,
    ) -> StorageResult<writes::Receipt>;
    async fn register(
        &self,
        client: Uuid,
        resource: String,
        metadata: ClientMetadata,
    ) -> StorageResult<()>;
    async fn client(&self, client: Uuid, resource: String)
        -> StorageResult<Option<ClientMetadata>>;
    async fn issue(
        &self,
        grant: Grant,
        metadata: ClientMetadata,
        requested: Scopes,
        tokens: TokenHashes,
    ) -> StorageResult<()>;
    async fn rotate(
        &self,
        client: Uuid,
        resource: String,
        previous: String,
        requested: Option<Scopes>,
        tokens: TokenHashes,
    ) -> StorageResult<Option<Scopes>>;
    async fn authenticate(&self, resource: String, access: String) -> StorageResult<Option<Grant>>;
    async fn connections(&self, user: Uuid) -> StorageResult<Vec<Grant>>;
    async fn update_access(
        &self,
        user: Uuid,
        resource: String,
        change: AccessChange,
    ) -> StorageResult<()>;
    async fn revoke(&self, user: Uuid, grant: Uuid) -> StorageResult<()>;
}
