use async_trait::async_trait;
use chrono::NaiveDate;
use diesel::dsl::exists;
use diesel::prelude::*;
use uuid::Uuid;

use super::connection::{on_backend, DbConnection};
use super::schema::{bank_accounts, currencies, transactions, users};
use super::types::Id;
use crate::models::currency::{
    iso_currencies, normalize_currency_code, Currency, CurrencyKind, LedgerCurrencySettings,
    DEFAULT_CURRENCY,
};
use crate::storage::currencies::CurrencyRepository;
use crate::storage::{StorageError, StorageResult};

super::store!(CurrencyStore);

#[derive(Queryable, Selectable)]
#[diesel(table_name = currencies)]
struct CurrencyRow {
    code: String,
    numeric_code: Option<i16>,
    name: String,
    minor_unit: i16,
    symbol: Option<String>,
    kind: CurrencyKind,
    withdrawn_on: Option<NaiveDate>,
    is_active: bool,
}

impl From<CurrencyRow> for Currency {
    fn from(row: CurrencyRow) -> Self {
        Currency {
            code: row.code,
            numeric_code: row.numeric_code,
            name: row.name,
            minor_unit: row.minor_unit,
            symbol: row.symbol,
            kind: row.kind,
            withdrawn_on: row.withdrawn_on,
            is_active: row.is_active,
        }
    }
}

#[derive(Insertable)]
#[diesel(table_name = currencies)]
struct NewCurrencyRow<'a> {
    code: &'a str,
    numeric_code: Option<i16>,
    name: &'a str,
    minor_unit: i16,
    symbol: Option<&'a str>,
    kind: CurrencyKind,
    withdrawn_on: Option<NaiveDate>,
    is_active: bool,
}

pub fn sync_iso_catalog(conn: &mut DbConnection) -> StorageResult<()> {
    use std::collections::HashSet;

    let existing: HashSet<String> = currencies::table
        .select(currencies::code)
        .load::<String>(conn)?
        .into_iter()
        .collect();

    let missing: Vec<_> = iso_currencies()
        .iter()
        .filter(|def| !existing.contains(def.code))
        .collect();

    if missing.is_empty() {
        return Ok(());
    }

    super::connection::write_transaction(conn, |conn| {
        for def in missing {
            let row = NewCurrencyRow {
                code: def.code,
                numeric_code: Some(def.numeric_code),
                name: def.name,
                minor_unit: def.minor_unit,
                symbol: def.symbol,
                kind: CurrencyKind::Iso,
                withdrawn_on: None,
                is_active: true,
            };
            on_backend!(conn, |c| diesel::insert_into(currencies::table)
                .values(row)
                .on_conflict(currencies::code)
                .do_nothing()
                .execute(c))?;
        }
        Ok(())
    })
}

pub fn user_currency(conn: &mut DbConnection, user_id: Uuid) -> QueryResult<String> {
    Ok(users::table
        .find(Id(user_id))
        .select(users::currency)
        .first::<String>(conn)
        .optional()?
        .unwrap_or_else(|| DEFAULT_CURRENCY.to_string()))
}

/// Reads the user's ledger currency inside a posting transaction, taking a
/// shared row lock on Postgres so a concurrent first bank account cannot
/// change `users.currency` before the transaction commits.
pub fn user_currency_for_posting(conn: &mut DbConnection, user_id: Uuid) -> QueryResult<String> {
    if let DbConnection::Postgres(pg) = conn {
        return Ok(users::table
            .find(Id(user_id))
            .for_share()
            .select(users::currency)
            .first::<String>(pg)
            .optional()?
            .unwrap_or_else(|| DEFAULT_CURRENCY.to_string()));
    }
    user_currency(conn, user_id)
}

fn has_transactions(conn: &mut DbConnection, user_id: Uuid) -> QueryResult<bool> {
    diesel::select(exists(
        transactions::table
            .filter(transactions::user_id.eq(Id(user_id)))
            .select(transactions::id),
    ))
    .get_result(conn)
}

/// Adopts the currency of a user's first bank account when they have no
/// transactions or existing bank accounts yet, leaving historical postings intact.
pub fn maybe_initialize_user_currency(
    conn: &mut DbConnection,
    user_id: Uuid,
    currency: &str,
) -> QueryResult<()> {
    if let DbConnection::Postgres(pg) = conn {
        users::table
            .find(Id(user_id))
            .for_update()
            .select(users::id)
            .first::<Id>(pg)
            .optional()?;
    }

    let has_bank_accounts: bool = diesel::select(exists(
        bank_accounts::table
            .filter(bank_accounts::user_id.eq(Id(user_id)))
            .select(bank_accounts::id),
    ))
    .get_result(conn)?;
    if has_bank_accounts || has_transactions(conn, user_id)? {
        return Ok(());
    }

    diesel::update(users::table.find(Id(user_id)))
        .set(users::currency.eq(currency))
        .execute(conn)?;
    Ok(())
}

#[async_trait]
impl CurrencyRepository for CurrencyStore {
    async fn list_active(&self) -> StorageResult<Vec<Currency>> {
        self.db
            .run(move |conn| {
                let rows = currencies::table
                    .filter(currencies::is_active.eq(true))
                    .select(CurrencyRow::as_select())
                    .order(currencies::code.asc())
                    .load(conn)?;
                Ok(rows.into_iter().map(Currency::from).collect())
            })
            .await
    }

    async fn find(&self, code: &str) -> StorageResult<Option<Currency>> {
        let Some(normalized) = normalize_currency_code(code) else {
            return Ok(None);
        };
        self.db
            .run(move |conn| {
                let row = currencies::table
                    .filter(currencies::code.eq(normalized))
                    .select(CurrencyRow::as_select())
                    .first(conn)
                    .optional()?;
                Ok(row.map(Currency::from))
            })
            .await
    }

    async fn for_user(&self, user_id: Uuid) -> StorageResult<String> {
        self.db
            .run(move |conn| Ok(user_currency(conn, user_id)?))
            .await
    }

    async fn user_settings(&self, user_id: Uuid) -> StorageResult<LedgerCurrencySettings> {
        self.db
            .run(move |conn| {
                let currency = user_currency(conn, user_id)?;
                let locked = has_transactions(conn, user_id)?;
                Ok(LedgerCurrencySettings { currency, locked })
            })
            .await
    }

    async fn set_for_user(&self, user_id: Uuid, code: &str) -> StorageResult<()> {
        let normalized = normalize_currency_code(code)
            .ok_or_else(|| StorageError::Other("Currency must be a 3-letter ISO code".into()))?;
        self.db
            .transaction(move |conn| {
                let is_active = currencies::table
                    .filter(currencies::code.eq(&normalized))
                    .select(currencies::is_active)
                    .first::<bool>(conn)
                    .optional()?;
                if is_active != Some(true) {
                    return Err(StorageError::Other(format!(
                        "Unsupported currency '{normalized}'"
                    )));
                }

                if let DbConnection::Postgres(pg) = conn {
                    let exists = users::table
                        .find(Id(user_id))
                        .for_update()
                        .select(users::id)
                        .first::<Id>(pg)
                        .optional()?;
                    if exists.is_none() {
                        return Err(StorageError::Other("User not found".into()));
                    }
                }

                if has_transactions(conn, user_id)? {
                    return Err(StorageError::Conflict(
                        "Ledger currency cannot be changed after transactions exist".into(),
                    ));
                }

                let updated = diesel::update(users::table.find(Id(user_id)))
                    .set(users::currency.eq(&normalized))
                    .execute(conn)?;
                if updated == 0 {
                    return Err(StorageError::Other("User not found".into()));
                }
                Ok(())
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use diesel::connection::SimpleConnection;
    use diesel::{Connection, SqliteConnection};

    use crate::storage::diesel_store::test_support;
    use crate::storage::Storage;

    #[tokio::test]
    async fn connect_reseeds_missing_iso_currency_without_nested_transaction_error() {
        let path =
            std::env::temp_dir().join(format!("oxiledger-reseed-{}.db", uuid::Uuid::new_v4()));
        let url = format!("sqlite://{}", path.display());
        let _cleanup = test_support::Cleanup::SqliteFile(path.clone());

        let storage = Storage::connect(&url).await.unwrap();
        assert!(storage.currencies.find("JPY").await.unwrap().is_some());
        drop(storage);

        let mut raw = SqliteConnection::establish(path.to_str().unwrap()).unwrap();
        raw.batch_execute("DELETE FROM currencies WHERE code = 'JPY';")
            .unwrap();
        drop(raw);

        let storage = Storage::connect(&url).await.unwrap();
        let jpy = storage
            .currencies
            .find("JPY")
            .await
            .unwrap()
            .expect("missing ISO currency should be re-inserted on startup");
        assert_eq!(jpy.minor_unit, 0);
    }
}
