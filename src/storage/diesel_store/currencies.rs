use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use diesel::prelude::*;
use uuid::Uuid;

use super::connection::{on_backend, DbConnection};
use super::schema::{bank_accounts, currencies};
use super::types::{Id, Timestamp};
use crate::models::currency::{
    iso_currencies, normalize_currency_code, Currency, CurrencyKind, DEFAULT_CURRENCY,
};
use crate::storage::currencies::CurrencyRepository;
use crate::storage::StorageResult;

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

pub fn infer_user_currency(conn: &mut DbConnection, user_id: Uuid) -> QueryResult<String> {
    let rows = bank_accounts::table
        .filter(bank_accounts::user_id.eq(Id(user_id)))
        .select((bank_accounts::currency, bank_accounts::created_at))
        .load::<(String, Timestamp)>(conn)?;

    let mut stats: HashMap<String, (usize, chrono::DateTime<chrono::Utc>)> = HashMap::new();
    for (currency, created_at) in rows {
        stats
            .entry(currency)
            .and_modify(|(count, earliest)| {
                *count += 1;
                if created_at.0 < *earliest {
                    *earliest = created_at.0;
                }
            })
            .or_insert((1, created_at.0));
    }

    Ok(stats
        .into_iter()
        .max_by(
            |(code_a, (count_a, earliest_a)), (code_b, (count_b, earliest_b))| {
                count_a
                    .cmp(count_b)
                    .then_with(|| earliest_b.cmp(earliest_a))
                    .then_with(|| code_b.cmp(code_a))
            },
        )
        .map(|(code, _)| code)
        .unwrap_or_else(|| DEFAULT_CURRENCY.to_string()))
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

    async fn infer_for_user(&self, user_id: Uuid) -> StorageResult<String> {
        self.db
            .run(move |conn| Ok(infer_user_currency(conn, user_id)?))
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
