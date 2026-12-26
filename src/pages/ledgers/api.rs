use crate::models::ledger::{
    LedgerDetails, LedgerInvitation, LedgerKind, LedgerRole, LedgerSummary,
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[cfg(feature = "server")]
use crate::server::auth::{auth_context, require_ledger_role, require_writable_ledger};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LedgersOverview {
    pub ledgers: Vec<LedgerDetails>,
    pub pending_invitations: Vec<LedgerInvitation>,
}

#[cfg(feature = "server")]
fn server_err(err: impl std::fmt::Display) -> ServerFnError {
    ServerFnError::new(err.to_string())
}

#[get("/api/ledgers")]
pub async fn get_ledgers_overview() -> Result<LedgersOverview, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = auth_context().await?;
        let summaries = storage.ledgers.list_for_user(user_id, true).await?;
        let mut ledgers = Vec::with_capacity(summaries.len());
        for summary in summaries {
            let details = if summary.kind == LedgerKind::Shared {
                storage
                    .ledgers
                    .find_details(user_id, summary.id)
                    .await?
                    .unwrap_or(LedgerDetails {
                        ledger: summary,
                        members: Vec::new(),
                        pending_invitations: Vec::new(),
                    })
            } else {
                LedgerDetails {
                    ledger: summary,
                    members: Vec::new(),
                    pending_invitations: Vec::new(),
                }
            };
            ledgers.push(details);
        }
        let pending_invitations = storage
            .ledgers
            .list_pending_invitations_for_user(user_id)
            .await?;
        return Ok(LedgersOverview {
            ledgers,
            pending_invitations,
        });
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers")]
pub async fn create_ledger(
    name: String,
    kind: LedgerKind,
    base_currency: String,
) -> Result<LedgerSummary, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = auth_context().await?;
        return storage
            .ledgers
            .create(
                user_id,
                crate::storage::ledgers::NewLedger {
                    name,
                    kind,
                    base_currency,
                },
            )
            .await
            .map_err(server_err);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/rename")]
pub async fn rename_ledger(ledger_id: Uuid, name: String) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Owner).await?;
        if !storage
            .ledgers
            .rename(access.ledger_id(), &name)
            .await
            .map_err(server_err)?
        {
            return Err(ServerFnError::new("Ledger not found"));
        }
    }

    Ok(())
}

#[post("/api/ledgers/:ledger_id/currency")]
pub async fn update_ledger_currency(
    ledger_id: Uuid,
    currency: String,
) -> Result<String, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Owner).await?;
        let normalized = crate::models::currency::normalize_currency_code(&currency)
            .ok_or_else(|| ServerFnError::new("Currency must be a 3-letter ISO code"))?;
        storage
            .ledgers
            .set_base_currency(access.ledger_id(), &normalized)
            .await
            .map_err(server_err)?;
        return Ok(normalized);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/archived")]
pub async fn set_ledger_archived(ledger_id: Uuid, archived: bool) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Owner).await?;
        storage
            .ledgers
            .set_archived(access.user_id(), access.ledger_id(), archived)
            .await
            .map_err(server_err)?;
    }

    Ok(())
}

#[post("/api/ledger-invitations/:invitation_id/respond")]
pub async fn respond_ledger_invitation(
    invitation_id: Uuid,
    accept: bool,
) -> Result<Option<Uuid>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, user_id) = auth_context().await?;
        return storage
            .ledgers
            .respond_invitation(user_id, invitation_id, accept)
            .await
            .map_err(server_err);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/invitations")]
pub async fn invite_ledger_member(
    ledger_id: Uuid,
    identifier: String,
    role: LedgerRole,
) -> Result<Uuid, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Owner).await?;
        let trimmed = identifier.trim();
        if trimmed.is_empty() {
            return Err(ServerFnError::new("Enter a username or email address"));
        }
        let target = storage
            .users
            .find_by_identifier(trimmed)
            .await?
            .ok_or_else(|| {
                ServerFnError::new("No user found with that username or email address")
            })?;
        if target.id == access.user_id() {
            return Err(ServerFnError::new("You are already a member of this ledger"));
        }
        return storage
            .ledgers
            .invite(access.ledger_id(), access.user_id(), target.id, role)
            .await
            .map_err(server_err);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

#[post("/api/ledgers/:ledger_id/invitations/:invitation_id/revoke")]
pub async fn revoke_ledger_invitation(
    ledger_id: Uuid,
    invitation_id: Uuid,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Owner).await?;
        if !storage
            .ledgers
            .revoke_invitation(access.ledger_id(), invitation_id)
            .await?
        {
            return Err(ServerFnError::new("Invitation not found"));
        }
    }

    Ok(())
}

#[post("/api/ledgers/:ledger_id/members/:target_user_id/role")]
pub async fn update_ledger_member_role(
    ledger_id: Uuid,
    target_user_id: Uuid,
    role: LedgerRole,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Owner).await?;
        storage
            .ledgers
            .set_member_role(access.ledger_id(), target_user_id, role)
            .await
            .map_err(server_err)?;
    }

    Ok(())
}

#[post("/api/ledgers/:ledger_id/members/:target_user_id/remove")]
pub async fn remove_ledger_member(
    ledger_id: Uuid,
    target_user_id: Uuid,
) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;
        let self_leave = target_user_id == access.user_id();
        if !self_leave {
            if !access.role().is_owner() {
                return Err(ServerFnError::from(HttpError::new(
                    StatusCode::FORBIDDEN,
                    "Only ledger owners can remove other members",
                )));
            }
            if access.is_archived() {
                return Err(ServerFnError::from(HttpError::new(
                    StatusCode::FORBIDDEN,
                    "This ledger is archived and read-only",
                )));
            }
        } else if !access.is_archived()
            && storage
                .ledgers
                .list_for_user(access.user_id(), false)
                .await?
                .len()
                <= 1
        {
            return Err(ServerFnError::new(
                "You must keep at least one active ledger",
            ));
        }
        storage
            .ledgers
            .remove_member(access.ledger_id(), target_user_id)
            .await
            .map_err(server_err)?;
    }

    Ok(())
}
