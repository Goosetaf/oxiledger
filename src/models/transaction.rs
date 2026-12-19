use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, strum::EnumString)]
pub enum EntryType {
    Debit,
    Credit,
}

impl EntryType {
    pub fn as_str(self) -> &'static str {
        match self {
            EntryType::Debit => "Debit",
            EntryType::Credit => "Credit",
        }
    }
}

impl std::fmt::Display for EntryType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JournalEntry {
    pub id: Uuid,
    pub transaction_id: Uuid,
    pub account_id: Uuid,
    pub account_name: Option<String>,
    pub account_code: Option<String>,
    pub entry_type: EntryType,
    pub amount: i64,
    pub original_amount: Option<i64>,
    pub original_currency: Option<String>,
    pub memo: Option<String>,
    pub bank_transaction_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Transaction {
    pub id: Uuid,
    pub user_id: Uuid,
    pub date: chrono::NaiveDate,
    pub description: String,
    pub reference: Option<String>,
    pub currency: String,
    pub entries: Vec<JournalEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JournalEntryInput {
    pub account_id: Uuid,
    pub entry_type: EntryType,
    pub amount: i64,
    pub original_amount: Option<i64>,
    pub original_currency: Option<String>,
    pub memo: Option<String>,
    pub bank_transaction_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CreateTransactionRequest {
    pub date: chrono::NaiveDate,
    pub description: String,
    pub reference: Option<String>,
    pub entries: Vec<JournalEntryInput>,
}

impl CreateTransactionRequest {
    pub fn is_balanced(&self) -> bool {
        let mut debits: i128 = 0;
        let mut credits: i128 = 0;
        for entry in &self.entries {
            if entry.amount <= 0 {
                return false;
            }
            match entry.entry_type {
                EntryType::Debit => debits += i128::from(entry.amount),
                EntryType::Credit => credits += i128::from(entry.amount),
            }
        }
        debits > 0 && debits == credits
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccountBalance {
    pub account_id: Uuid,
    pub account_name: String,
    pub account_code: Option<String>,
    pub balance: i64,
    pub currency: String,
}
