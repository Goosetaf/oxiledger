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
    DeleteTransactions,
    ManageImports,
}

impl Scope {
    pub const READ: [Self; 4] = [
        Self::Ledgers,
        Self::Accounts,
        Self::Transactions,
        Self::BankImports,
    ];

    pub const ADVERTISED: [Self; 7] = [
        Self::Ledgers,
        Self::Accounts,
        Self::Transactions,
        Self::BankImports,
        Self::WriteAccounts,
        Self::WriteTransactions,
        Self::LinkImports,
    ];

    pub fn levels(self) -> &'static [Self] {
        match self {
            Self::Ledgers => &[Self::Ledgers],
            Self::Accounts => &[Self::Accounts, Self::WriteAccounts],
            Self::Transactions => &[
                Self::Transactions,
                Self::WriteTransactions,
                Self::DeleteTransactions,
            ],
            Self::BankImports => &[Self::BankImports, Self::LinkImports, Self::ManageImports],
            _ => &[],
        }
    }

    pub fn including_lower_levels(self) -> &'static [Self] {
        Self::READ
            .into_iter()
            .map(Self::levels)
            .find_map(|levels| {
                let index = levels.iter().position(|level| *level == self)?;
                Some(&levels[..=index])
            })
            .unwrap_or(&[])
    }

    pub fn choice(self) -> String {
        joined(self.including_lower_levels())
    }

    #[cfg(feature = "server")]
    fn named(name: &str) -> Option<Self> {
        Self::READ
            .into_iter()
            .flat_map(Self::levels)
            .copied()
            .find(|scope| scope.scope() == name)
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
            Self::DeleteTransactions => "transactions:delete",
            Self::ManageImports => "bank_imports:manage",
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
            Self::DeleteTransactions => {
                &[("update_transactions", "Permanently delete transactions")]
            }
            Self::ManageImports => &[
                (
                    "manage_bank_transactions",
                    "Dismiss imports and restore dismissed ones",
                ),
                ("update_transactions", "Remove bank links"),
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

fn joined<'a>(scopes: impl IntoIterator<Item = &'a Scope>) -> String {
    let names: Vec<_> = scopes.into_iter().map(|scope| scope.scope()).collect();
    names.join(" ")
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

    pub fn all_write() -> Self {
        Self(Scope::ADVERTISED.into())
    }

    pub fn level(&self, area: Scope) -> Option<Scope> {
        let mut levels = area.levels().iter().copied();
        levels.rfind(|level| self.contains(*level))
    }

    pub fn set_access(&mut self, area: Scope, level: Option<Scope>) {
        self.0.retain(|scope| !area.levels().contains(scope));
        if let Some(level) = level {
            self.0.extend(level.including_lower_levels());
        }
    }

    pub fn validation_error(&self) -> Option<&'static str> {
        if self.0.is_empty() {
            return Some("Select at least one area.");
        }
        let includes_lower_levels = |scope: &Scope| {
            let mut required = scope.including_lower_levels().iter();
            required.all(|lower| self.contains(*lower))
        };
        if !self.0.iter().all(includes_lower_levels) {
            return Some("Each access level requires the lower levels in the same area.");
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
    pub fn beyond_read(&self) -> impl Iterator<Item = Scope> + '_ {
        let scopes = self.0.iter().copied();
        scopes.filter(|scope| !Scope::READ.contains(scope))
    }

    pub fn from_choices<'a>(choice: impl Fn(&str) -> Option<&'a str>) -> Option<Self> {
        let mut scopes = Self(BTreeSet::new());
        for area in Scope::READ {
            let level = match choice(area.scope()) {
                None | Some("") => continue,
                Some(value) => area.levels().iter().find(|level| level.choice() == value)?,
            };
            scopes.set_access(area, Some(*level));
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
        joined(&self.0)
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
