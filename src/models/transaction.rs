use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    account::AccountType,
    currency::{Money, DEFAULT_CURRENCY},
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, strum::EnumString)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema))]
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

impl JournalEntry {
    pub fn account_display_name(&self) -> &str {
        self.account_name.as_deref().unwrap_or("Unknown account")
    }

    pub fn original_label(&self) -> Option<String> {
        self.original
            .as_ref()
            .map(|original| self.amount.format_receipt("Original:", original))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Transaction {
    pub id: Uuid,
    pub ledger_id: Uuid,
    pub created_by_user_id: Option<Uuid>,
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

    pub fn is_from_bank(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.bank_transaction_id.is_some())
    }

    pub fn accounts_label(&self) -> String {
        let mut names = Vec::new();
        for name in self.entries.iter().map(JournalEntry::account_display_name) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names.join(", ")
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
    pub account_type: AccountType,
    pub balance: Money,
}

pub fn net_position(balances: &[AccountBalance]) -> Option<Money> {
    let currency = balances
        .first()
        .map_or(DEFAULT_CURRENCY, |account| &account.balance.currency);

    balances
        .iter()
        .filter(|account| {
            matches!(
                account.account_type,
                AccountType::Asset | AccountType::Liability
            )
        })
        .try_fold(Money::zero(currency), |total, account| {
            total.checked_add(&account.balance)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::strategies::{balanced_lines, Line, ACCOUNTS};
    use proptest::{prelude::*, sample::Index};

    fn request(lines: &[Line]) -> CreateTransactionRequest {
        CreateTransactionRequest {
            date: chrono::NaiveDate::MIN,
            description: String::new(),
            reference: None,
            entries: lines
                .iter()
                .map(|line| line.entry(&[Uuid::nil(); ACCOUNTS], "SEK"))
                .collect(),
        }
    }

    proptest! {
        #[test]
        fn changing_one_line_unbalances_a_balanced_transaction(
            lines in balanced_lines(),
            changed in any::<Index>(),
            difference in 1..=i64::from(i32::MAX),
        ) {
            let balanced = request(&lines);
            prop_assert!(balanced.is_balanced());
            let changed = changed.index(lines.len());

            let mut wrong_amount = balanced.clone();
            wrong_amount.entries[changed].amount.amount += difference;
            prop_assert!(!wrong_amount.is_balanced());

            let mut wrong_side = balanced.clone();
            let entry = &mut wrong_side.entries[changed];
            entry.entry_type = match entry.entry_type {
                EntryType::Debit => EntryType::Credit,
                EntryType::Credit => EntryType::Debit,
            };
            prop_assert!(!wrong_side.is_balanced());

            let mut wrong_currency = balanced.clone();
            wrong_currency.entries[changed].amount.currency = "EUR".to_string();
            prop_assert!(!wrong_currency.is_balanced());

            let mut missing = balanced;
            missing.entries.remove(changed);
            prop_assert!(!missing.is_balanced());
        }
    }

    fn balance(account_type: AccountType, amount: i64) -> AccountBalance {
        AccountBalance {
            account_id: Uuid::nil(),
            account_name: account_type.to_string(),
            account_code: None,
            account_type,
            balance: Money::new(amount, "SEK"),
        }
    }

    #[test]
    fn net_position_is_assets_minus_liabilities() {
        let balances = [
            balance(AccountType::Asset, 10_000),
            balance(AccountType::Liability, -6_000),
            balance(AccountType::Equity, -3_500),
            balance(AccountType::Revenue, -1_000),
            balance(AccountType::Expense, 500),
        ];

        assert_eq!(net_position(&balances), Some(Money::new(4_000, "SEK")));
    }

    #[test]
    fn net_position_is_none_on_overflow() {
        let balances = [
            balance(AccountType::Asset, i64::MAX),
            balance(AccountType::Asset, 1),
        ];

        assert_eq!(net_position(&balances), None);
    }
}
