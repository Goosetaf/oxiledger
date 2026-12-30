use crate::{
    components::{
        currency::figure::AmountFigure,
        ui::{
            button, icon, page_title, ButtonLink, DetailCard, EmptyState, Fact, Facts, Icon,
            IconButton, IconLink, ListDetail, ListPanel, ListRow, Notice, Page, PageHeader, Tone,
        },
    },
    layouts::signed_in::use_active_ledger,
    models::{account::Account, currency::Money},
    Route,
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct AccountEntry {
    account: Account,
    balance: Money,
}

impl AccountEntry {
    fn natural_balance(&self) -> Option<Money> {
        self.account.normal_balance.natural_money(&self.balance)
    }
}

fn format_money_or_overflow(amount: Option<Money>) -> String {
    amount.map_or_else(|| "Overflow".to_string(), |money| money.format_amount())
}

fn group_total(rows: &[AccountEntry]) -> String {
    let Some(currency) = rows.first().map(|row| row.balance.currency.as_str()) else {
        return String::new();
    };
    format_money_or_overflow(
        rows.iter()
            .try_fold(Money::zero(currency), |total, row| {
                total.checked_add(&row.natural_balance()?)
            }),
    )
}

#[get("/api/ledgers/:ledger_id/accounts")]
async fn list_accounts(ledger_id: Uuid) -> Result<Vec<AccountEntry>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_ledger_role;

        let (storage, access) = require_ledger_role(ledger_id, LedgerRole::Viewer).await?;
        let currency = access.base_currency();
        let accounts = storage.accounts.all_balances(access.ledger_id()).await?;

        return Ok(accounts
            .into_iter()
            .map(|row| AccountEntry {
                account: row.account,
                balance: Money::new(row.amount, currency),
            })
            .collect());
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

#[post("/api/ledgers/:ledger_id/accounts/toggle")]
async fn toggle_account(ledger_id: Uuid, account_id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::models::ledger::LedgerRole;
        use crate::server::auth::require_writable_ledger;

        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Editor).await?;

        storage
            .accounts
            .toggle_active(access.ledger_id(), account_id)
            .await?;
    }

    Ok(())
}

#[post("/api/ledgers/:ledger_id/accounts/:id/delete")]
async fn delete_account(ledger_id: Uuid, id: Uuid) -> Result<(), ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{
            models::ledger::LedgerRole, server::auth::require_writable_ledger,
            storage::StorageError,
        };

        let (storage, access) = require_writable_ledger(ledger_id, LedgerRole::Editor).await?;

        let deleted = storage
            .accounts
            .delete(access.ledger_id(), id)
            .await
            .map_err(|e| match e {
                StorageError::ForeignKeyViolation(_) => ServerFnError::new(
                    "This account is already used in journal entries and cannot be deleted.",
                ),
                other => other.into(),
            })?;

        if !deleted {
            return Err(ServerFnError::new("Account not found"));
        }
    }

    Ok(())
}

#[derive(Clone, Copy)]
enum Selection {
    Closed(Option<Uuid>),
    Open(Uuid),
}

impl Selection {
    fn id(self) -> Option<Uuid> {
        match self {
            Self::Closed(id) => id,
            Self::Open(id) => Some(id),
        }
    }

    fn is_open(self) -> bool {
        matches!(self, Self::Open(_))
    }
}

fn neighbour(accounts: &[AccountEntry], id: Uuid) -> Option<Uuid> {
    let next = accounts
        .iter()
        .skip_while(|entry| entry.account.id != id)
        .nth(1);
    next.or(accounts.iter().rev().nth(1))
        .map(|entry| entry.account.id)
}

#[component]
pub fn Accounts(ledger_id: Uuid) -> Element {
    let can_write = use_active_ledger().can_write(ledger_id);
    let mut accounts_resource = use_loader(use_reactive!(|ledger_id| list_accounts(ledger_id)))?;
    let mut selection = use_signal(|| Selection::Closed(None));
    let mut action_error = use_signal(|| None::<(Uuid, String)>);

    let handle_toggle = move |id: Uuid| async move {
        action_error.set(None);
        match toggle_account(ledger_id, id).await {
            Ok(_) => accounts_resource.restart(),
            Err(err) => action_error.set(Some((id, err.to_string()))),
        }
    };

    let handle_delete = move |id: Uuid| async move {
        action_error.set(None);
        match delete_account(ledger_id, id).await {
            Ok(_) => {
                if selection().id().is_none_or(|chosen| chosen == id) {
                    selection.set(Selection::Closed(neighbour(&accounts_resource.peek(), id)));
                }
                accounts_resource.restart();
            }
            Err(err) => action_error.set(Some((id, err.to_string()))),
        }
    };

    let accounts = accounts_resource.read();
    let total = accounts.len();
    let active = accounts.iter().filter(|entry| entry.account.is_active).count();

    let header = rsx! {
        PageHeader {
            title: "Accounts",
            size: page_title::Size::Small,
            subtitle: if total > 0 {
                format!("{total} {}, {active} active", if total == 1 { "account" } else { "accounts" })
            },
            if can_write {
                ButtonLink { to: Route::NewAccount { ledger_id }, size: button::Size::Small,
                    Icon { kind: icon::Kind::Add, class: "size-4.5" }
                    "New account"
                }
            }
        }
    };

    let Some(entry) = accounts
        .iter()
        .find(|entry| Some(entry.account.id) == selection().id())
        .or(accounts.first())
        .cloned()
    else {
        return rsx! {
            Page {
                {header}
                EmptyState {
                    title: "No accounts created yet",
                    description: "Create your first ledger account to start recording activity.",
                }
            }
        };
    };
    let selected_balance = entry.natural_balance();
    let account = entry.account;
    let id = account.id;
    let (toggle_label, toggle_icon) = if account.is_active {
        ("Deactivate", icon::Kind::Archive)
    } else {
        ("Activate", icon::Kind::Restore)
    };

    rsx! {
        ListDetail {
            open: selection().is_open(),
            onclose: move |_| {
                action_error.set(None);
                selection.set(Selection::Closed(selection().id()));
            },
            card: rsx! {
                DetailCard {
                    name: account.name,
                    code: account.code,
                    label: account.account_type.as_str(),
                    actions: rsx! {
                        if can_write {
                            IconLink { to: Route::EditAccount { ledger_id, id }, label: "Edit",
                                Icon { kind: icon::Kind::Edit }
                            }
                            IconButton { label: toggle_label, onclick: move |_| handle_toggle(id),
                                Icon { kind: toggle_icon }
                            }
                            IconButton { label: "Delete", onclick: move |_| handle_delete(id),
                                Icon { kind: icon::Kind::Delete }
                            }
                        }
                    },
                    if let Some((_, err)) = action_error().filter(|(account, _)| *account == id) {
                        Notice { tone: Tone::Error, "{err}" }
                    }
                    section { class: "min-w-0",
                        p { class: "mb-1 text-sm font-medium text-t2", "{account.account_type.balance_label()}" }
                        if let Some(balance) = selected_balance {
                            AmountFigure { amount: balance, muted: !account.is_active }
                        } else {
                            p { class: "text-3xl font-bold text-neg", "Overflow" }
                        }
                    }
                    if let Some(description) = account.description {
                        p { class: "max-w-prose whitespace-pre-line wrap-anywhere text-t2", "{description}" }
                    }
                    Facts {
                        Fact { label: "Normal balance", "{account.normal_balance}" }
                        Fact { label: "Status", if account.is_active { "Active" } else { "Inactive" } }
                    }
                }
            },
            {header}
            for group in accounts.chunk_by(|a, b| a.account.account_type == b.account.account_type) {
                ListPanel {
                    key: "{group[0].account.account_type}",
                    title: group[0].account.account_type.plural(),
                    total: group_total(group),
                    for row in group {
                        ListRow {
                            key: "{row.account.id}",
                            name: row.account.name.clone(),
                            code: row.account.code.clone(),
                            note: if !row.account.is_active { "Inactive" },
                            muted: !row.account.is_active,
                            selected: row.account.id == id,
                            onclick: {
                                let row_id = row.account.id;
                                move |_| {
                                    if row_id != id {
                                        action_error.set(None);
                                    }
                                    selection.set(Selection::Open(row_id));
                                }
                            },
                            span { class: "whitespace-nowrap", "{format_money_or_overflow(row.natural_balance())}" }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::account::AccountType;

    fn entry(id: u128, account_type: AccountType, amount: i64) -> AccountEntry {
        AccountEntry {
            account: Account {
                id: Uuid::from_u128(id),
                ledger_id: Uuid::nil(),
                name: id.to_string(),
                code: None,
                account_type,
                normal_balance: account_type.default_normal_balance(),
                description: None,
                is_active: true,
            },
            balance: Money::new(amount, "SEK"),
        }
    }

    #[test]
    fn deleting_an_account_picks_the_next_one_or_the_previous_at_the_end() {
        let accounts = [1, 2, 3].map(|n| entry(n, AccountType::Asset, 0));
        let [first, second, third] = [1, 2, 3].map(Uuid::from_u128);

        assert_eq!(neighbour(&accounts, first), Some(second));
        assert_eq!(neighbour(&accounts, second), Some(third));
        assert_eq!(neighbour(&accounts, third), Some(second));
        assert_eq!(neighbour(&accounts[..1], first), None);
    }

    #[test]
    fn group_total_sums_natural_balances_and_reports_overflow() {
        let liabilities = [
            entry(1, AccountType::Liability, -218_450_000),
            entry(2, AccountType::Liability, -681_290),
        ];
        assert_eq!(group_total(&liabilities), "2\u{a0}191\u{a0}312,90");

        let overflow = [entry(1, AccountType::Liability, i64::MIN)];
        assert_eq!(group_total(&overflow), "Overflow");
    }
}
