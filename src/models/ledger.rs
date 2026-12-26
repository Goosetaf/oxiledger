use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, strum::EnumString)]
#[strum(serialize_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum LedgerKind {
    Personal,
    Shared,
}

impl LedgerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            LedgerKind::Personal => "personal",
            LedgerKind::Shared => "shared",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LedgerKind::Personal => "Personal",
            LedgerKind::Shared => "Shared",
        }
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    Serialize,
    Deserialize,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    strum::EnumString,
)]
#[strum(serialize_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum LedgerRole {
    Viewer,
    Editor,
    Owner,
}

impl LedgerRole {
    pub fn as_str(self) -> &'static str {
        match self {
            LedgerRole::Viewer => "viewer",
            LedgerRole::Editor => "editor",
            LedgerRole::Owner => "owner",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LedgerRole::Viewer => "Viewer",
            LedgerRole::Editor => "Editor",
            LedgerRole::Owner => "Owner",
        }
    }

    pub fn can_edit(self) -> bool {
        self >= LedgerRole::Editor
    }

    pub fn is_owner(self) -> bool {
        self == LedgerRole::Owner
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, strum::EnumString)]
#[strum(serialize_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum InvitationStatus {
    Pending,
    Accepted,
    Declined,
    Revoked,
}

impl InvitationStatus {
    #[cfg(feature = "server")]
    pub fn as_str(self) -> &'static str {
        match self {
            InvitationStatus::Pending => "pending",
            InvitationStatus::Accepted => "accepted",
            InvitationStatus::Declined => "declined",
            InvitationStatus::Revoked => "revoked",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LedgerSummary {
    pub id: Uuid,
    pub name: String,
    pub kind: LedgerKind,
    pub base_currency: String,
    pub role: LedgerRole,
    pub archived: bool,
    pub currency_locked: bool,
}

impl LedgerSummary {
    pub fn can_write(&self) -> bool {
        self.role.can_edit() && !self.archived
    }

    pub fn can_assign_currency(&self, currency: &str) -> bool {
        let normalized = currency.trim();
        self.can_write()
            && !normalized.is_empty()
            && self.base_currency.eq_ignore_ascii_case(normalized)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LedgerMember {
    pub user_id: Uuid,
    pub username: String,
    pub email: Option<String>,
    pub role: LedgerRole,
    pub joined_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LedgerInvitation {
    pub id: Uuid,
    pub ledger_id: Uuid,
    pub ledger_name: String,
    pub ledger_currency: String,
    pub invited_user_id: Uuid,
    pub invited_username: String,
    pub invited_by_username: Option<String>,
    pub role: LedgerRole,
    pub status: InvitationStatus,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LedgerDetails {
    pub ledger: LedgerSummary,
    pub members: Vec<LedgerMember>,
    pub pending_invitations: Vec<LedgerInvitation>,
}
