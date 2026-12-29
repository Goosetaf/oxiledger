use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::models::{
    account::CreateAccountRequest,
    currency::{normalize_currency_code, Money},
    mcp::Scope,
    transaction::{CreateTransactionRequest, EntryType, JournalEntryInput},
};
use crate::storage::{StorageError, StorageResult};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Batch<T> {
    pub ledger_id: Uuid,
    #[schemars(description = "Preview with true. Set false explicitly to commit.")]
    pub dry_run: bool,
    #[schemars(
        description = "Required on commit. Reuse only for the identical batch on this connection and ledger."
    )]
    pub idempotency_key: Option<String>,
    #[schemars(length(min = 1, max = 25))]
    pub items: Vec<T>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Posting {
    pub date: NaiveDate,
    pub description: String,
    pub reference: Option<String>,
    #[schemars(description = "Ledger currency code, for example EUR.")]
    pub currency: String,
    #[schemars(length(min = 2, max = 100))]
    pub entries: Vec<Line>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub transaction_id: Uuid,
    #[schemars(description = "Copy version from search_transactions. Re-read on conflict.")]
    pub version: String,
    pub date: Option<NaiveDate>,
    pub description: Option<String>,
    #[schemars(description = "Omit to preserve, empty string to clear.")]
    pub reference: Option<String>,
    #[schemars(
        description = "Omit to preserve. Otherwise replace ALL entries, retaining every bank link."
    )]
    pub entries: Option<Vec<Line>>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub account_id: Uuid,
    pub entry_type: EntryType,
    #[schemars(description = "Positive decimal string in ledger currency, e.g. 12.50.")]
    pub amount: String,
    pub original: Option<Original>,
    pub memo: Option<String>,
    #[schemars(
        description = "Optional authorized import. Use its mapped_account_id, matching date and amount. Inflow Debit, outflow Credit."
    )]
    pub bank_transaction_id: Option<Uuid>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Original {
    pub amount: String,
    pub currency: String,
}

impl Line {
    pub fn parse(self, currency: &str) -> StorageResult<JournalEntryInput> {
        let original = self
            .original
            .map(|orig| {
                let code = normalize_currency_code(&orig.currency)
                    .ok_or("Invalid original currency".to_string())?;
                Money::parse(&orig.amount, code)
            })
            .transpose()
            .map_err(StorageError::Conflict)?;
        Ok(JournalEntryInput {
            account_id: self.account_id,
            entry_type: self.entry_type,
            amount: Money::parse(&self.amount, currency).map_err(StorageError::Conflict)?,
            original,
            memo: self.memo,
            bank_transaction_id: self.bank_transaction_id,
        })
    }
}

impl Posting {
    pub fn request(self) -> StorageResult<CreateTransactionRequest> {
        if self.entries.len() > 100 {
            return Err(StorageError::Conflict(
                "Use at most 100 entries per transaction".into(),
            ));
        }
        Ok(CreateTransactionRequest {
            date: self.date,
            description: self.description,
            reference: self.reference,
            entries: self
                .entries
                .into_iter()
                .map(|line| line.parse(&self.currency))
                .collect::<StorageResult<_>>()?,
        })
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum AccountChange {
    Create {
        account: CreateAccountRequest,
    },
    Update {
        account_id: Uuid,
        version: String,
        #[schemars(
            description = "Complete replacement. Omitted code and description are cleared."
        )]
        account: CreateAccountRequest,
    },
    Archive {
        account_id: Uuid,
        version: String,
    },
}

#[derive(Serialize)]
pub enum Changes {
    Create(Vec<Posting>),
    Update(Vec<Edit>),
    Accounts(Vec<AccountChange>),
}

impl Changes {
    pub fn scope(&self) -> Scope {
        match self {
            Self::Create(_) | Self::Update(_) => Scope::WriteTransactions,
            Self::Accounts(_) => Scope::WriteAccounts,
        }
    }
}

pub struct Write {
    pub ledger_id: Uuid,
    pub key: Option<String>,
    pub changes: Changes,
}

impl<T> Batch<T> {
    pub fn write(self, changes: impl FnOnce(Vec<T>) -> Changes) -> Result<Write, String> {
        if !(1..=25).contains(&self.items.len()) {
            return Err("Supply 1–25 items per batch.".into());
        }
        let key = if self.dry_run {
            None
        } else {
            Some(
                self.idempotency_key
                    .filter(|s| !s.trim().is_empty() && s.len() <= 128 && !s.contains('\0'))
                    .ok_or("Supply a nonempty idempotency_key of at most 128 bytes to commit.")?,
            )
        };
        Ok(Write {
            ledger_id: self.ledger_id,
            key,
            changes: changes(self.items),
        })
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct Receipt {
    pub ledger_id: Uuid,
    pub dry_run: bool,
    pub results: Vec<ChangeResult>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ChangeResult {
    Post {
        transaction_id: Option<Uuid>,
        total: String,
        currency: String,
        linked_imports: usize,
    },
    Edit {
        transaction_id: Uuid,
        total: String,
        currency: String,
        linked_imports: usize,
    },
    Create {
        account_id: Option<Uuid>,
        name: String,
    },
    Update {
        account_id: Uuid,
        name: String,
    },
    Archive {
        account_id: Uuid,
    },
}

pub fn fingerprint(value: &impl Serialize) -> StorageResult<String> {
    let bytes =
        serde_json::to_vec(value).map_err(|_| StorageError::Other("Invalid data".into()))?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}
