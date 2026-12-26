use async_trait::async_trait;
use uuid::Uuid;

use super::StorageResult;
use crate::models::ledger::{LedgerDetails, LedgerInvitation, LedgerKind, LedgerRole, LedgerSummary};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewLedger {
    pub name: String,
    pub kind: LedgerKind,
    pub base_currency: String,
}

#[async_trait]
pub trait LedgerRepository: Send + Sync {
    async fn list_for_user(
        &self,
        user_id: Uuid,
        include_archived: bool,
    ) -> StorageResult<Vec<LedgerSummary>>;

    async fn find_summary(
        &self,
        user_id: Uuid,
        ledger_id: Uuid,
    ) -> StorageResult<Option<LedgerSummary>>;

    async fn list_details_for_user(
        &self,
        user_id: Uuid,
        include_archived: bool,
    ) -> StorageResult<Vec<LedgerDetails>>;

    async fn create(&self, user_id: Uuid, draft: NewLedger) -> StorageResult<LedgerSummary>;

    async fn update(
        &self,
        ledger_id: Uuid,
        name: Option<&str>,
        base_currency: Option<&str>,
    ) -> StorageResult<()>;

    async fn set_archived(
        &self,
        user_id: Uuid,
        ledger_id: Uuid,
        archived: bool,
    ) -> StorageResult<()>;

    async fn invite(
        &self,
        ledger_id: Uuid,
        invited_by_user_id: Uuid,
        invited_user_id: Uuid,
        role: LedgerRole,
    ) -> StorageResult<Uuid>;

    async fn list_pending_invitations_for_user(
        &self,
        user_id: Uuid,
    ) -> StorageResult<Vec<LedgerInvitation>>;

    async fn respond_invitation(
        &self,
        user_id: Uuid,
        invitation_id: Uuid,
        accept: bool,
    ) -> StorageResult<Option<Uuid>>;

    async fn revoke_invitation(&self, ledger_id: Uuid, invitation_id: Uuid)
        -> StorageResult<bool>;

    async fn set_member_role(
        &self,
        ledger_id: Uuid,
        target_user_id: Uuid,
        role: LedgerRole,
    ) -> StorageResult<()>;

    async fn remove_member(
        &self,
        ledger_id: Uuid,
        target_user_id: Uuid,
        require_other_active: bool,
    ) -> StorageResult<()>;
}
