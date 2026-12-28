use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use diesel::dsl::{not, sql, sum};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Date, Nullable, Text};
use uuid::Uuid;

use super::coalesce;
use super::connection::DbConnection;
use super::ledgers::ledger_currency;
use super::schema::{accounts, journal_entries, ledgers, transactions};
use super::types::{DbAccountType, DbMinorSum, DbUuid, Id, MinorSum, Timestamp};
use crate::models::account::{Account, AccountType, NormalBalance};
use crate::models::currency::Money;
use crate::models::transaction::AccountBalance;
use crate::storage::accounts::{
    AccountDraft, AccountRepository, AccountWithBalance, Activity, ActivityBucket, GroupBy,
    Interval,
};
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

fn period(conn: &DbConnection, interval: Interval) -> &'static str {
    match (conn, interval) {
        (DbConnection::Postgres(_), Interval::Total) => "DATE '0001-01-01'",
        (_, Interval::Total) => "'0001-01-01'",
        (_, Interval::Day) => "transactions.date",
        (DbConnection::Postgres(_), Interval::Week) => "date_trunc('week', transactions.date::timestamp)::date",
        (DbConnection::Postgres(_), Interval::Month) => "date_trunc('month', transactions.date::timestamp)::date",
        (DbConnection::Postgres(_), Interval::Quarter) => "date_trunc('quarter', transactions.date::timestamp)::date",
        (DbConnection::Postgres(_), Interval::Year) => "date_trunc('year', transactions.date::timestamp)::date",
        (_, Interval::Week) => "date(transactions.date, '-6 days', 'weekday 1')",
        (_, Interval::Month) => "date(transactions.date, 'start of month')",
        (_, Interval::Quarter) => "date(transactions.date, 'start of month', '-' || ((cast(strftime('%m', transactions.date) as integer) - 1) % 3) || ' months')",
        (_, Interval::Year) => "date(transactions.date, 'start of year')",
    }
}

fn load_activity(conn: &mut DbConnection, q: Activity) -> QueryResult<Vec<ActivityBucket>> {
    let (id, name, kind) = match q.group_by {
        GroupBy::Account => ("accounts.id", "accounts.name", "accounts.account_type"),
        GroupBy::AccountType => ("NULL", "NULL", "accounts.account_type"),
        GroupBy::Total => ("NULL", "NULL", "NULL"),
    };
    let bucket = sql::<Nullable<Date>>("CASE WHEN transactions.date >= ")
        .bind::<Date, _>(q.from)
        .sql(" THEN ")
        .sql(period(conn, q.interval))
        .sql(" END");
    let mut query = accounts::table
        .left_join(
            journal_entries::table
                .inner_join(transactions::table)
                .on(journal_entries::account_id
                    .eq(accounts::id)
                    .and(journal_entries::ledger_id.eq(accounts::ledger_id))
                    .and(transactions::ledger_id.eq(accounts::ledger_id))
                    .and(transactions::date.le(q.to))),
        )
        .filter(accounts::ledger_id.eq(Id(q.ledger_id)))
        .group_by(sql::<BigInt>("1, 2, 3, 4"))
        .select((
            sql::<Nullable<DbUuid>>(id),
            sql::<Nullable<Text>>(name),
            sql::<Nullable<DbAccountType>>(kind),
            bucket,
            sql::<DbMinorSum>(
                "SUM(CASE WHEN journal_entries.amount > 0 THEN journal_entries.amount ELSE 0 END)",
            ),
            sql::<DbMinorSum>(
                "SUM(CASE WHEN journal_entries.amount < 0 THEN -journal_entries.amount ELSE 0 END)",
            ),
            sql::<BigInt>("COUNT(DISTINCT transactions.id)"),
        ))
        .order(sql::<BigInt>("1, 3, 4"))
        .limit(2001)
        .into_boxed();
    if let Some(ids) = q.account_ids {
        query = query.filter(accounts::id.eq_any(ids.into_iter().map(Id)));
    }
    if let Some(types) = q.account_types {
        query = query.filter(accounts::account_type.eq_any(types));
    }
    type Row = (
        Option<Id>,
        Option<String>,
        Option<AccountType>,
        Option<NaiveDate>,
        MinorSum,
        MinorSum,
        i64,
    );
    Ok(query
        .load::<Row>(conn)?
        .into_iter()
        .map(
            |(id, name, kind, period, debit, credit, count)| ActivityBucket {
                account_id: id.map(|id| id.0),
                account_name: name,
                account_type: kind,
                period,
                debits: debit.0,
                credits: credit.0,
                count,
            },
        )
        .collect())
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

    async fn list_with_balances(
        &self,
        ledger_id: Uuid,
        limit: i64,
    ) -> StorageResult<Vec<AccountWithBalance>> {
        self.db
            .run(move |conn| {
                let rows = accounts::table
                    .left_join(
                        journal_entries::table.on(journal_entries::account_id
                            .eq(accounts::id)
                            .and(journal_entries::ledger_id.eq(accounts::ledger_id))),
                    )
                    .filter(accounts::ledger_id.eq(Id(ledger_id)))
                    .group_by(accounts::id)
                    .select((
                        accounts::id,
                        accounts::name,
                        accounts::code,
                        accounts::account_type,
                        accounts::is_active,
                        sum(journal_entries::amount.nullable()),
                    ))
                    .order((accounts::name, accounts::id))
                    .limit(limit)
                    .load::<(
                        Id,
                        String,
                        Option<String>,
                        AccountType,
                        bool,
                        Option<MinorSum>,
                    )>(conn)?;
                Ok(rows
                    .into_iter()
                    .map(
                        |(id, name, code, account_type, active, amount)| AccountWithBalance {
                            id: id.0,
                            name,
                            code,
                            account_type,
                            active,
                            amount: amount.map_or(0, |n| n.0),
                        },
                    )
                    .collect())
            })
            .await
    }

    async fn activity(&self, query: Activity) -> StorageResult<Vec<ActivityBucket>> {
        self.db
            .run(move |conn| Ok(load_activity(conn, query)?))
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
