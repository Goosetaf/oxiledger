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
                ("update_transactions", "Edit or delete posted transactions"),
            ],
            Self::LinkImports => &[
                (
                    "create_transactions / update_transactions",
                    "Link your imports to journal entries or unlink them",
                ),
                (
                    "manage_bank_transactions",
                    "Dismiss imports and restore dismissed ones",
                ),
            ],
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
                "Your stored imports, transfer suggestions and bank balances",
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

    pub fn all() -> Self {
        Self(Scope::ALL.into())
    }

    pub fn set_access(&mut self, area: Scope, level: Option<Scope>) {
        self.0.remove(&area);
        if let Some(write) = area.write() {
            self.0.remove(&write);
        }
        if let Some(scope) = level {
            self.0.extend([area, scope]);
        }
    }

    pub fn validation_error(&self) -> Option<&'static str> {
        if self.0.is_empty() {
            return Some("Select at least one area.");
        }
        if Scope::READ
            .into_iter()
            .any(|area| area.write().is_some_and(|w| self.contains(w)) && !self.contains(area))
        {
            return Some("Write access requires read access to the same area.");
        }
        if self.contains(Scope::LinkImports) && !self.contains(Scope::WriteTransactions) {
            return Some("To link imports, set Transactions to Write.");
        }
        None
    }

    pub fn read_only() -> Self {
        Self(Scope::READ.into())
    }
}

#[cfg(feature = "server")]
impl Scopes {
    pub fn from_choices<'a>(choice: impl Fn(&str) -> Option<&'a str>) -> Option<Self> {
        let mut scopes = Self(BTreeSet::new());
        for area in Scope::READ {
            let level = match choice(area.scope()) {
                None | Some("") => continue,
                Some(value) if value == area.scope() => area,
                Some(value) => {
                    let write = area.write()?;
                    if value != format!("{} {}", area.scope(), write.scope()) {
                        return None;
                    }
                    write
                }
            };
            scopes.set_access(area, Some(level));
        }
        scopes.validation_error().is_none().then_some(scopes)
    }

    pub fn parse(scope: &str) -> Option<Self> {
        Self::from_names(scope.split(' '))
    }

    pub fn parse_known(scope: &str) -> Option<Self> {
        Self::from_names(scope.split(' ').filter(|name| Scope::named(name).is_some()))
    }

    fn from_names<'a>(names: impl Iterator<Item = &'a str>) -> Option<Self> {
        let areas = names.map(Scope::named).collect::<Option<BTreeSet<_>>>()?;
        let scopes = Self(areas);
        scopes.validation_error().is_none().then_some(scopes)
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessChange {
    pub name: String,
    pub id: uuid::Uuid,
    pub version: i32,
    pub ledgers: BTreeSet<uuid::Uuid>,
    pub scopes: Scopes,
}

pub const AGENT_NAME_LIMIT: usize = 64;

pub fn agent_name_error(name: &str) -> Option<&'static str> {
    (name.chars().any(char::is_control) || name.encode_utf16().count() > AGENT_NAME_LIMIT)
        .then_some("Use a single line of up to 64 characters for the agent name.")
}

impl AccessChange {
    pub fn validation_error(&self) -> Option<&'static str> {
        if !(1..=64).contains(&self.ledgers.len()) {
            return Some("Select between 1 and 64 ledgers.");
        }
        agent_name_error(&self.name).or_else(|| self.scopes.validation_error())
    }
}
