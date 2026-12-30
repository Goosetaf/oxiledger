use std::collections::{BTreeSet, HashMap};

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

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PostingBatch {
    pub ledger_id: Uuid,
    #[schemars(description = "Preview with true. Set false explicitly to commit.")]
    pub dry_run: bool,
    #[schemars(
        description = "Required on commit. Reuse only for the identical batch on this connection and ledger."
    )]
    pub idempotency_key: Option<String>,
    #[serde(default)]
    #[schemars(
        length(max = 100),
        description = "New accounts to create with the batch (accounts:write). The receipt returns their IDs."
    )]
    pub accounts: Vec<NewAccount>,
    #[schemars(length(min = 1, max = 1000))]
    pub items: Vec<Posting>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewAccount {
    #[schemars(
        length(min = 1, max = 64),
        description = "Short name of your choice, valid in this batch only. Use it as account_id in entries."
    )]
    pub key: String,
    pub account: CreateAccountRequest,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(inline, description = "Account ID, or a key from accounts.")]
pub enum AccountRef {
    Existing(Uuid),
    New(String),
}

impl AccountRef {
    fn resolve(self, new: &HashMap<String, Uuid>) -> StorageResult<Uuid> {
        match self {
            Self::Existing(id) => Ok(id),
            Self::New(key) => new.get(&key).copied().ok_or_else(|| {
                StorageError::Conflict(format!(
                    "Unknown account {key:?}. Use an ID from list_accounts or a key from accounts"
                ))
            }),
        }
    }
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
    pub entries: Vec<Line<AccountRef>>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EditAction {
    #[default]
    Edit,
    Delete,
}

impl EditAction {
    fn is_edit(&self) -> bool {
        *self == Self::Edit
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    #[serde(default, skip_serializing_if = "EditAction::is_edit")]
    #[schemars(
        description = "delete is permanent, needs transactions:delete and takes only transaction_id and version."
    )]
    pub action: EditAction,
    pub transaction_id: Uuid,
    #[schemars(description = "Copy version from search_transactions. Re-read on conflict.")]
    pub version: String,
    pub date: Option<NaiveDate>,
    pub description: Option<String>,
    #[schemars(description = "Omit to preserve, empty string to clear.")]
    pub reference: Option<String>,
    #[schemars(
        description = "Omit to preserve. Otherwise replace ALL entries, retaining every bank link not listed in unlink_bank_transaction_ids."
    )]
    pub entries: Option<Vec<Line>>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    #[schemars(
        description = "Linked imports to detach and return to pending (bank_imports:manage)."
    )]
    pub unlink_bank_transaction_ids: BTreeSet<Uuid>,
}

impl Edit {
    pub fn changes_fields(&self) -> bool {
        self.date.is_some()
            || self.description.is_some()
            || self.reference.is_some()
            || self.entries.is_some()
            || !self.unlink_bank_transaction_ids.is_empty()
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Line<A = Uuid> {
    pub account_id: A,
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

impl<A> Line<A> {
    pub fn parse(
        self,
        currency: &str,
        account: impl FnOnce(A) -> StorageResult<Uuid>,
    ) -> StorageResult<JournalEntryInput> {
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
            account_id: account(self.account_id)?,
            entry_type: self.entry_type,
            amount: Money::parse(&self.amount, currency).map_err(StorageError::Conflict)?,
            original,
            memo: self.memo,
            bank_transaction_id: self.bank_transaction_id,
        })
    }
}

impl Posting {
    pub fn request(
        self,
        accounts: &HashMap<String, Uuid>,
    ) -> StorageResult<CreateTransactionRequest> {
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
                .map(|line| line.parse(&self.currency, |account| account.resolve(accounts)))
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

#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportAction {
    Dismiss,
    Restore,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportChange {
    pub action: ImportAction,
    pub bank_transaction_id: Uuid,
}

#[derive(Serialize)]
pub enum Changes {
    Create(Vec<Posting>),
    CreateWithAccounts(Vec<NewAccount>, Vec<Posting>),
    Update(Vec<Edit>),
    Accounts(Vec<AccountChange>),
    Imports(Vec<ImportChange>),
}

impl Changes {
    pub fn scopes(&self) -> BTreeSet<Scope> {
        match self {
            Self::Create(_) => [Scope::WriteTransactions].into(),
            Self::CreateWithAccounts(..) => [Scope::WriteTransactions, Scope::WriteAccounts].into(),
            Self::Accounts(_) => [Scope::WriteAccounts].into(),
            Self::Imports(_) => [Scope::ManageImports].into(),
            Self::Update(edits) => {
                let mut scopes = BTreeSet::from([Scope::WriteTransactions]);
                if edits.iter().any(|edit| edit.action == EditAction::Delete) {
                    scopes.insert(Scope::DeleteTransactions);
                }
                if edits
                    .iter()
                    .any(|edit| !edit.unlink_bank_transaction_ids.is_empty())
                {
                    scopes.insert(Scope::ManageImports);
                }
                scopes
            }
        }
    }
}

pub struct Write {
    pub ledger_id: Uuid,
    pub key: Option<String>,
    pub changes: Changes,
}

impl Write {
    fn new(
        ledger_id: Uuid,
        dry_run: bool,
        idempotency_key: Option<String>,
        changes: Changes,
    ) -> Result<Self, String> {
        let key = if dry_run {
            None
        } else {
            Some(
                idempotency_key
                    .filter(|s| !s.trim().is_empty() && s.len() <= 128 && !s.contains('\0'))
                    .ok_or("Supply a nonempty idempotency_key of at most 128 bytes to commit.")?,
            )
        };
        Ok(Self {
            ledger_id,
            key,
            changes,
        })
    }
}

impl<T> Batch<T> {
    pub fn write(self, changes: impl FnOnce(Vec<T>) -> Changes) -> Result<Write, String> {
        if !(1..=25).contains(&self.items.len()) {
            return Err("Supply 1–25 items per batch.".into());
        }
        let changes = changes(self.items);
        Write::new(self.ledger_id, self.dry_run, self.idempotency_key, changes)
    }
}

impl PostingBatch {
    pub fn write(self) -> Result<Write, String> {
        if !(1..=1000).contains(&self.items.len()) || self.accounts.len() > 100 {
            return Err("Supply 1–1000 items and at most 100 accounts per batch.".into());
        }
        let changes = if self.accounts.is_empty() {
            Changes::Create(self.items)
        } else {
            Changes::CreateWithAccounts(self.accounts, self.items)
        };
        Write::new(self.ledger_id, self.dry_run, self.idempotency_key, changes)
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct Receipt {
    pub ledger_id: Uuid,
    pub dry_run: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<CreatedAccount>,
    pub results: Vec<ChangeResult>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct CreatedAccount {
    pub key: String,
    pub account_id: Option<Uuid>,
    pub name: String,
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
        #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
        pending_bank_transaction_ids: BTreeSet<Uuid>,
    },
    Delete {
        transaction_id: Uuid,
        pending_bank_transaction_ids: BTreeSet<Uuid>,
    },
    Dismiss {
        bank_transaction_id: Uuid,
    },
    Restore {
        bank_transaction_id: Uuid,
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
