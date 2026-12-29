use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ReadArea {
    Ledgers,
    Accounts,
    Transactions,
    BankImports,
}

impl ReadArea {
    pub const ALL: [Self; 4] = [
        Self::Ledgers,
        Self::Accounts,
        Self::Transactions,
        Self::BankImports,
    ];

    pub fn scope(self) -> &'static str {
        match self {
            Self::Ledgers => "ledgers:read",
            Self::Accounts => "accounts:read",
            Self::Transactions => "transactions:read",
            Self::BankImports => "bank_imports:read",
        }
    }

    pub fn tools(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Ledgers => &[("list_ledgers", "Names, IDs and currencies")],
            Self::Accounts => &[
                ("list_accounts", "Accounts and balances"),
                ("get_account_activity", "Activity and transaction counts"),
            ],
            Self::Transactions => &[(
                "search_transactions",
                "Posted entries with account names and amounts",
            )],
            Self::BankImports => &[(
                "search_bank_transactions",
                "Your stored imports, including pending items",
            )],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadScopes(BTreeSet<ReadArea>);

impl ReadScopes {
    pub fn contains(&self, area: ReadArea) -> bool {
        self.0.contains(&area)
    }
}

#[cfg(feature = "server")]
impl ReadScopes {
    pub fn all() -> Self {
        Self(ReadArea::ALL.into())
    }

    pub fn parse(scope: &str) -> Option<Self> {
        Self::from_names(scope.split(' '))
    }

    pub fn from_names<'a>(names: impl Iterator<Item = &'a str>) -> Option<Self> {
        let areas = names
            .map(|name| ReadArea::ALL.into_iter().find(|area| area.scope() == name))
            .collect::<Option<BTreeSet<_>>>()?;
        (!areas.is_empty()).then_some(Self(areas))
    }

    pub fn is_subset(&self, other: &Self) -> bool {
        self.0.is_subset(&other.0)
    }

    pub fn permits(&self, tool: &str) -> bool {
        self.0
            .iter()
            .any(|area| area.tools().iter().any(|(name, _)| *name == tool))
    }

    pub fn scope(&self) -> String {
        self.0
            .iter()
            .map(|area| area.scope())
            .collect::<Vec<_>>()
            .join(" ")
    }
}
