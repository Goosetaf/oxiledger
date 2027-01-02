use super::currency::Money;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, strum::EnumString)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema))]
pub enum AccountType {
    Asset,
    Liability,
    Equity,
    Revenue,
    Expense,
}

impl AccountType {
    pub fn default_normal_balance(self) -> NormalBalance {
        match self {
            AccountType::Asset | AccountType::Expense => NormalBalance::Debit,
            AccountType::Liability | AccountType::Equity | AccountType::Revenue => {
                NormalBalance::Credit
            }
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            AccountType::Asset => "Asset",
            AccountType::Liability => "Liability",
            AccountType::Equity => "Equity",
            AccountType::Revenue => "Revenue",
            AccountType::Expense => "Expense",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            AccountType::Asset => "Assets",
            AccountType::Liability => "Liabilities",
            AccountType::Equity => "Equity",
            AccountType::Revenue => "Revenue",
            AccountType::Expense => "Expenses",
        }
    }

    pub fn balance_label(self) -> &'static str {
        match self {
            AccountType::Asset | AccountType::Equity => "Balance",
            AccountType::Liability => "Owed",
            AccountType::Revenue => "Received",
            AccountType::Expense => "Spent",
        }
    }
}

impl std::fmt::Display for AccountType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, strum::EnumString)]
pub enum NormalBalance {
    Debit,
    Credit,
}

impl NormalBalance {
    pub fn as_str(self) -> &'static str {
        match self {
            NormalBalance::Debit => "Debit",
            NormalBalance::Credit => "Credit",
        }
    }

    pub fn natural_money(self, signed: &Money) -> Option<Money> {
        let amount = match self {
            NormalBalance::Debit => Some(signed.amount),
            NormalBalance::Credit => signed.amount.checked_neg(),
        }?;
        Some(Money::new(amount, &signed.currency))
    }
}

impl std::fmt::Display for NormalBalance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Account {
    pub id: Uuid,
    pub ledger_id: Uuid,
    pub name: String,
    pub code: Option<String>,
    pub account_type: AccountType,
    pub normal_balance: NormalBalance,
    pub description: Option<String>,
    pub is_active: bool,
}

impl Account {
    pub fn label(&self) -> String {
        match &self.code {
            Some(code) => format!("{code} - {}", self.name),
            None => self.name.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "server", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CreateAccountRequest {
    pub name: String,
    pub code: Option<String>,
    pub account_type: AccountType,
    pub description: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_balance_follows_normal_balance_and_guards_overflow() {
        assert_eq!(
            NormalBalance::Debit.natural_money(&Money::new(1_250, "SEK")),
            Some(Money::new(1_250, "SEK"))
        );
        assert_eq!(
            NormalBalance::Debit.natural_money(&Money::new(-500, "SEK")),
            Some(Money::new(-500, "SEK"))
        );
        assert_eq!(
            NormalBalance::Credit.natural_money(&Money::new(-2_500, "SEK")),
            Some(Money::new(2_500, "SEK"))
        );
        assert_eq!(
            NormalBalance::Credit.natural_money(&Money::new(300, "SEK")),
            Some(Money::new(-300, "SEK"))
        );
        assert_eq!(
            NormalBalance::Credit.natural_money(&Money::new(i64::MIN, "SEK")),
            None
        );
    }
}
