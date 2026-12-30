use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Scope {
    Ledgers,
    Accounts,
    Transactions,
    BankImports,
    WriteAccounts,
    WriteTransactions,
    LinkImports,
}

impl Scope {
    pub const READ: [Self; 4] = [
        Self::Ledgers,
        Self::Accounts,
        Self::Transactions,
        Self::BankImports,
    ];

    #[cfg(feature = "server")]
    pub const ALL: [Self; 7] = [
        Self::Ledgers,
        Self::Accounts,
        Self::Transactions,
        Self::BankImports,
        Self::WriteAccounts,
        Self::WriteTransactions,
        Self::LinkImports,
    ];

    pub fn write(self) -> Option<Self> {
        match self {
            Self::Accounts => Some(Self::WriteAccounts),
            Self::Transactions => Some(Self::WriteTransactions),
            Self::BankImports => Some(Self::LinkImports),
            _ => None,
        }
    }

    #[cfg(feature = "server")]
    fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|area| area.scope() == name)
    }

    pub fn scope(self) -> &'static str {
        match self {
            Self::Ledgers => "ledgers:read",
            Self::Accounts => "accounts:read",
            Self::Transactions => "transactions:read",
            Self::BankImports => "bank_imports:read",
            Self::WriteAccounts => "accounts:write",
            Self::WriteTransactions => "transactions:write",
            Self::LinkImports => "bank_imports:write",
        }
    }

    pub fn tools(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::WriteAccounts => &[("manage_accounts", "Create, edit and archive accounts")],
            Self::WriteTransactions => &[
                ("create_transactions", "Post journal entries"),
                (
                    "update_transactions",
                    "Edit posted transactions and entries",
                ),
            ],
            Self::LinkImports => &[(
                "create_transactions / update_transactions",
                "Link your imports to journal entries",
            )],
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
pub struct Scopes(BTreeSet<Scope>);

impl Scopes {
    pub fn contains(&self, area: Scope) -> bool {
        self.0.contains(&area)
    }

    pub fn can_write(&self) -> bool {
        self.contains(Scope::WriteAccounts) || self.contains(Scope::WriteTransactions)
    }
}

#[cfg(feature = "server")]
impl Scopes {
    pub fn read_only() -> Self {
        Self(Scope::READ.into())
    }

    pub fn requested_reads(&self) -> Self {
        Self(
            Scope::READ
                .into_iter()
                .filter(|area| self.contains(*area))
                .collect(),
        )
    }

    pub fn parse(scope: &str) -> Option<Self> {
        Self::from_names(scope.split(' '))
    }

    pub fn parse_known(scope: &str) -> Option<Self> {
        Self::from_names(scope.split(' ').filter(|name| Scope::named(name).is_some()))
    }

    pub fn from_names<'a>(names: impl Iterator<Item = &'a str>) -> Option<Self> {
        let areas = names.map(Scope::named).collect::<Option<BTreeSet<_>>>()?;
        let scopes = Self(areas);
        let valid = !scopes.0.is_empty()
            && Scope::READ.into_iter().all(|read| {
                !read.write().is_some_and(|w| scopes.contains(w)) || scopes.contains(read)
            })
            && (!scopes.contains(Scope::LinkImports) || scopes.contains(Scope::WriteTransactions));
        valid.then_some(scopes)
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
