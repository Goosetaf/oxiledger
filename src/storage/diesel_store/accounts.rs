use std::collections::HashMap;

use async_trait::async_trait;
use diesel::dsl::{not, sum};
use diesel::prelude::*;
use uuid::Uuid;

use super::coalesce;
use super::connection::DbConnection;
use super::ledgers::ledger_currency;
use super::schema::{accounts, journal_entries, ledgers, transactions};
use super::types::{Id, MinorSum, Timestamp};
use crate::models::account::{Account, AccountType, NormalBalance};
use crate::models::currency::Money;
use crate::models::transaction::AccountBalance;
use crate::storage::accounts::{AccountDraft, AccountRepository};
use crate::storage::StorageResult;

super::store!(AccountStore);

#[derive(Queryable, Selectable)]
#[diesel(table_name = accounts)]
struct AccountRow {
    id: Id,
    ledger_id: Id,
    name: String,
    code: Option<String>,
    account_type: AccountType,
    normal_balance: NormalBalance,
    description: Option<String>,
    is_active: bool,
}

impl From<AccountRow> for Account {
    fn from(row: AccountRow) -> Self {
        Account {
            id: row.id.0,
            ledger_id: row.ledger_id.0,
            name: row.name,
            code: row.code,
            account_type: row.account_type,
            normal_balance: row.normal_balance,
            description: row.description,
            is_active: row.is_active,
        }
    }
}

fn type_rank(account_type: AccountType) -> u8 {
    match account_type {
        AccountType::Asset => 0,
        AccountType::Liability => 1,
        AccountType::Equity => 2,
        AccountType::Revenue => 3,
        AccountType::Expense => 4,
    }
}

fn load_accounts(
    conn: &mut DbConnection,
    ledger_id: Uuid,
    active_only: bool,
) -> QueryResult<Vec<Account>> {
    let mut query = accounts::table
        .filter(accounts::ledger_id.eq(Id(ledger_id)))
        .select(AccountRow::as_select())
        .order((coalesce(accounts::code, ""), accounts::name))
        .into_boxed();

    if active_only {
        query = query.filter(accounts::is_active.eq(true));
    }

    let mut accounts: Vec<Account> = query.load(conn)?.into_iter().map(Account::from).collect();
    accounts.sort_by_key(|account| type_rank(account.account_type));
    Ok(accounts)
}

#[async_trait]
impl AccountRepository for AccountStore {
    async fn list(&self, ledger_id: Uuid) -> StorageResult<Vec<Account>> {
        self.db
            .run(move |conn| Ok(load_accounts(conn, ledger_id, false)?))
            .await
    }

    async fn list_active(&self, ledger_id: Uuid) -> StorageResult<Vec<Account>> {
        self.db
            .run(move |conn| Ok(load_accounts(conn, ledger_id, true)?))
            .await
    }

    async fn find(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<Option<Account>> {
        self.db
            .run(move |conn| {
                let row = accounts::table
                    .filter(accounts::id.eq(Id(id)))
                    .filter(accounts::ledger_id.eq(Id(ledger_id)))
                    .select(AccountRow::as_select())
                    .first(conn)
                    .optional()?;
                Ok(row.map(Account::from))
            })
            .await
    }

    async fn create(&self, ledger_id: Uuid, draft: AccountDraft) -> StorageResult<Account> {
        self.db
            .transaction(move |conn| {
                super::ledgers::ledger_currency_for_posting(conn, ledger_id)?;
                let now = Timestamp::now();
                let account = Account {
                    id: Uuid::new_v4(),
                    ledger_id,
                    name: draft.name,
                    code: draft.code,
                    account_type: draft.account_type,
                    normal_balance: draft.normal_balance,
                    description: draft.description,
                    is_active: true,
                };

                diesel::insert_into(accounts::table)
                    .values((
                        accounts::id.eq(Id(account.id)),
                        accounts::ledger_id.eq(Id(account.ledger_id)),
                        accounts::name.eq(&account.name),
                        accounts::code.eq(&account.code),
                        accounts::account_type.eq(account.account_type),
                        accounts::normal_balance.eq(account.normal_balance),
                        accounts::description.eq(&account.description),
                        accounts::is_active.eq(account.is_active),
                        accounts::created_at.eq(now),
                        accounts::updated_at.eq(now),
                    ))
                    .execute(conn)?;

                Ok(account)
            })
            .await
    }

    async fn update(&self, ledger_id: Uuid, id: Uuid, draft: AccountDraft) -> StorageResult<bool> {
        self.db
            .transaction(move |conn| {
                super::ledgers::ledger_currency_for_posting(conn, ledger_id)?;
                let updated = diesel::update(
                    accounts::table
                        .filter(accounts::id.eq(Id(id)))
                        .filter(accounts::ledger_id.eq(Id(ledger_id))),
                )
                .set((
                    accounts::name.eq(draft.name),
                    accounts::code.eq(draft.code),
                    accounts::account_type.eq(draft.account_type),
                    accounts::normal_balance.eq(draft.normal_balance),
                    accounts::description.eq(draft.description),
                    accounts::updated_at.eq(Timestamp::now()),
                ))
                .execute(conn)?;
                Ok(updated > 0)
            })
            .await
    }

    async fn toggle_active(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<bool> {
        self.db
            .transaction(move |conn| {
                super::ledgers::ledger_currency_for_posting(conn, ledger_id)?;
                let updated = diesel::update(
                    accounts::table
                        .filter(accounts::id.eq(Id(id)))
                        .filter(accounts::ledger_id.eq(Id(ledger_id))),
                )
                .set((
                    accounts::is_active.eq(not(accounts::is_active)),
                    accounts::updated_at.eq(Timestamp::now()),
                ))
                .execute(conn)?;
                Ok(updated > 0)
            })
            .await
    }

    async fn delete(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<bool> {
        self.db
            .transaction(move |conn| {
                super::ledgers::ledger_currency_for_posting(conn, ledger_id)?;
                let deleted = diesel::delete(
                    accounts::table
                        .filter(accounts::id.eq(Id(id)))
                        .filter(accounts::ledger_id.eq(Id(ledger_id))),
                )
                .execute(conn)?;
                Ok(deleted > 0)
            })
            .await
    }

    async fn balances(&self, ledger_id: Uuid) -> StorageResult<Vec<AccountBalance>> {
        self.db
            .run(move |conn| {
                let accounts = load_accounts(conn, ledger_id, true)?;

                let sums = journal_entries::table
                    .inner_join(accounts::table)
                    .inner_join(transactions::table.inner_join(ledgers::table))
                    .filter(accounts::ledger_id.eq(Id(ledger_id)))
                    .filter(transactions::ledger_id.eq(Id(ledger_id)))
                    .filter(accounts::is_active.eq(true))
                    .group_by((journal_entries::account_id, ledgers::base_currency))
                    .select((
                        journal_entries::account_id,
                        sum(journal_entries::amount),
                        ledgers::base_currency,
                    ))
                    .load::<(Id, Option<MinorSum>, String)>(conn)?;

                let mut totals: HashMap<Uuid, i64> = HashMap::new();
                let mut currency: Option<String> = None;
                for (account_id, total, row_currency) in sums {
                    if currency.is_none() {
                        currency = Some(row_currency);
                    }
                    if let Some(total) = total {
                        totals.insert(account_id.0, total.0);
                    }
                }
                let currency = match currency {
                    Some(currency) => currency,
                    None => ledger_currency(conn, ledger_id)?,
                };

                Ok(accounts
                    .into_iter()
                    .map(|account| AccountBalance {
                        balance: Money::new(
                            totals.get(&account.id).copied().unwrap_or(0),
                            currency.clone(),
                        ),
                        account_id: account.id,
                        account_name: account.name,
                        account_code: account.code,
                        account_type: account.account_type,
                    })
                    .collect())
            })
            .await
    }

    async fn balance(&self, ledger_id: Uuid, id: Uuid) -> StorageResult<i64> {
        self.db
            .run(move |conn| {
                let total = journal_entries::table
                    .inner_join(transactions::table)
                    .filter(journal_entries::account_id.eq(Id(id)))
                    .filter(transactions::ledger_id.eq(Id(ledger_id)))
                    .select(sum(journal_entries::amount))
                    .get_result::<Option<MinorSum>>(conn)?;

                Ok(total.map(|sum| sum.0).unwrap_or(0))
            })
            .await
    }
}
