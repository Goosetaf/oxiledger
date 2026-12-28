use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::StorageResult;

#[derive(Clone)]
pub struct Grant {
    pub id: Uuid,
    pub user: Uuid,
    pub client: Uuid,
    pub ledgers: HashSet<Uuid>,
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
        callbacks: Vec<String>,
    ) -> StorageResult<()>;
    async fn callbacks(&self, client: Uuid, resource: String)
        -> StorageResult<Option<Vec<String>>>;
    async fn issue(
        &self,
        resource: String,
        grant: Grant,
        callbacks: Vec<String>,
        tokens: TokenHashes,
    ) -> StorageResult<()>;
    async fn rotate(
        &self,
        client: Uuid,
        resource: String,
        previous: String,
        tokens: TokenHashes,
    ) -> StorageResult<bool>;
    async fn authenticate(&self, resource: String, access: String) -> StorageResult<Option<Grant>>;
    async fn connections(&self, user: Uuid) -> StorageResult<Vec<Grant>>;
    async fn revoke(&self, user: Uuid, grant: Uuid) -> StorageResult<()>;
}
