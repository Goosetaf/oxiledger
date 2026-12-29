use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::StorageResult;
use crate::models::mcp::ReadScopes;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientMetadata {
    pub callbacks: Vec<String>,
    pub scopes: ReadScopes,
}

#[derive(Clone)]
pub struct Grant {
    pub id: Uuid,
    pub user: Uuid,
    pub client: Uuid,
    pub ledgers: HashSet<Uuid>,
    pub scopes: ReadScopes,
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
        resource: String,
        grant: Grant,
        metadata: ClientMetadata,
        tokens: TokenHashes,
    ) -> StorageResult<()>;
    async fn rotate(
        &self,
        client: Uuid,
        resource: String,
        previous: String,
        requested: Option<ReadScopes>,
        tokens: TokenHashes,
    ) -> StorageResult<Option<ReadScopes>>;
    async fn authenticate(&self, resource: String, access: String) -> StorageResult<Option<Grant>>;
    async fn connections(&self, user: Uuid) -> StorageResult<Vec<Grant>>;
    async fn revoke(&self, user: Uuid, grant: Uuid) -> StorageResult<()>;
}
