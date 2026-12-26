use async_trait::async_trait;
use chrono::NaiveDate;
use diesel::prelude::*;

use super::connection::{on_backend, DbConnection};
use super::schema::currencies;
use crate::models::currency::{
    iso_currencies, normalize_currency_code, Currency, CurrencyKind, CurrencySymbol,
    SymbolPlacement,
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
    symbol_placement: Option<SymbolPlacement>,
    kind: CurrencyKind,
    withdrawn_on: Option<NaiveDate>,
    is_active: bool,
}

impl TryFrom<CurrencyRow> for Currency {
    type Error = StorageError;

    fn try_from(row: CurrencyRow) -> Result<Self, Self::Error> {
        let symbol = match (row.symbol, row.symbol_placement) {
            (Some(text), Some(placement)) => Some(CurrencySymbol { text, placement }),
            (None, None) => None,
            (symbol, placement) => {
                return Err(StorageError::Other(format!(
                    "Currency {} has mismatched symbol ({symbol:?}) and placement ({placement:?})",
                    row.code
                )));
            }
        };
        Ok(Currency {
            code: row.code,
            numeric_code: row.numeric_code,
            name: row.name,
            minor_unit: row.minor_unit,
            symbol,
            kind: row.kind,
            withdrawn_on: row.withdrawn_on,
            is_active: row.is_active,
        })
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
    symbol_placement: Option<SymbolPlacement>,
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
            let (symbol, symbol_placement) = match def.symbol {
                Some(sym) => (Some(sym.text), Some(sym.placement)),
                None => (None, None),
            };
            let row = NewCurrencyRow {
                code: def.code,
                numeric_code: Some(def.numeric_code),
                name: def.name,
                minor_unit: def.minor_unit,
                symbol,
                symbol_placement,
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
                rows.into_iter().map(Currency::try_from).collect()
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
                row.map(Currency::try_from).transpose()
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
        assert_eq!(
            jpy.symbol,
            Some(crate::models::currency::CurrencySymbol {
                text: "¥".to_string(),
                placement: crate::models::currency::SymbolPlacement::Before,
            })
        );
    }

    #[tokio::test]
    async fn mismatched_symbol_and_placement_row_errors_on_read() {
        let path = std::env::temp_dir().join(format!(
            "oxiledger-symbol-mismatch-{}.db",
            uuid::Uuid::new_v4()
        ));
        let url = format!("sqlite://{}", path.display());
        let _cleanup = test_support::Cleanup::SqliteFile(path.clone());

        drop(Storage::connect(&url).await.unwrap());

        let mut raw = SqliteConnection::establish(path.to_str().unwrap()).unwrap();
        raw.batch_execute("UPDATE currencies SET symbol_placement = NULL WHERE code = 'USD';")
            .unwrap();
        drop(raw);

        let storage = Storage::connect(&url).await.unwrap();
        assert!(storage.currencies.find("USD").await.is_err());
    }
}
