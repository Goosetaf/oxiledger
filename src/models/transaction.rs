use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::currency::Money;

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
    pub amount: Money,
    pub original: Option<Money>,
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

impl Transaction {
    pub fn total(&self) -> Option<Money> {
        self.entries
            .iter()
            .filter(|entry| entry.entry_type == EntryType::Debit)
            .try_fold(Money::zero(&self.currency), |total, entry| {
                total.checked_add(&entry.amount)
            })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JournalEntryInput {
    pub account_id: Uuid,
    pub entry_type: EntryType,
    pub amount: Money,
    pub original: Option<Money>,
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
        let Some(currency) = self.entries.first().map(|e| e.amount.currency.as_str()) else {
            return false;
        };
        let mut debits: i64 = 0;
        let mut credits: i64 = 0;
        for entry in &self.entries {
            if entry.amount.amount <= 0 || entry.amount.currency != currency {
                return false;
            }
            let target = match entry.entry_type {
                EntryType::Debit => &mut debits,
                EntryType::Credit => &mut credits,
            };
            match target.checked_add(entry.amount.amount) {
                Some(sum) => *target = sum,
                None => return false,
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
    pub balance: Money,
}
