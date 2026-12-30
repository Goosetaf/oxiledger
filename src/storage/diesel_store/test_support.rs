use std::path::{Path, PathBuf};

use chrono::{DateTime, SecondsFormat, Utc};
use diesel::connection::SimpleConnection;
use diesel::{Connection, PgConnection, SqliteConnection};
use uuid::Uuid;

use crate::storage::Storage;

pub const POSTGRES_URL_VAR: &str = "OXILEDGER_TEST_POSTGRES_URL";

const SETUP_LOCK: i64 = 0x6f78_6974_6573_7473;

pub struct TestDatabase {
    pub storage: Storage,
    _cleanup: Cleanup,
}

pub enum Cleanup {
    SqliteFile(PathBuf),
    PostgresSchema { url: String, schema: String },
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        match self {
            Cleanup::SqliteFile(path) => {
                for suffix in ["", "-wal", "-shm"] {
                    let mut file = path.clone().into_os_string();
                    file.push(suffix);
                    let _ = std::fs::remove_file(file);
                }
            }
            Cleanup::PostgresSchema { url, schema } => {
                if let Ok(mut conn) = PgConnection::establish(url) {
                    let _ = conn.batch_execute(&format!("DROP SCHEMA \"{schema}\" CASCADE"));
                }
            }
        }
    }
}

pub async fn sqlite() -> TestDatabase {
    let path = std::env::temp_dir().join(format!("oxiledger-test-{}.db", Uuid::new_v4()));
    let storage = Storage::connect(&format!("sqlite://{}", path.display()))
        .await
        .expect("failed to open the SQLite test database");

    TestDatabase {
        storage,
        _cleanup: Cleanup::SqliteFile(path),
    }
}

pub async fn postgres() -> Option<TestDatabase> {
    let (url, cleanup) = postgres_schema()?;
    let storage = Storage::connect(&url)
        .await
        .expect("failed to open the Postgres test database");

    Some(TestDatabase {
        storage,
        _cleanup: cleanup,
    })
}

pub fn postgres_schema() -> Option<(String, Cleanup)> {
    let url = std::env::var(POSTGRES_URL_VAR).ok()?;
    let schema = format!("test_{}", Uuid::new_v4().simple());

    let mut conn = PgConnection::establish(&url).expect("failed to connect to test Postgres");
    conn.batch_execute(&format!(
        "SELECT pg_advisory_xact_lock({SETUP_LOCK});
         CREATE EXTENSION IF NOT EXISTS pgcrypto WITH SCHEMA public;
         CREATE SCHEMA \"{schema}\""
    ))
    .expect("failed to create the test schema");

    let separator = if url.contains('?') { '&' } else { '?' };
    let scoped_url = format!("{url}{separator}options=-c%20search_path%3D{schema}");

    Some((scoped_url, Cleanup::PostgresSchema { url, schema }))
}

fn execute_sqlite(path: &Path, sql: &str) {
    SqliteConnection::establish(&path.to_string_lossy())
        .expect("failed to connect to the SQLite test database")
        .batch_execute(sql)
        .expect("failed to prepare the SQLite test database");
}

pub fn seed_mcp_clients(sqlite_path: &Path, count: u32) {
    execute_sqlite(
        sqlite_path,
        &format!(
            "WITH RECURSIVE clients(n) AS (
                VALUES(1) UNION ALL SELECT n+1 FROM clients WHERE n < {count}
            )
            INSERT INTO mcp_clients (id, resource, scope, registered_at, redirect_uris)
            SELECT printf('00000000-0000-0000-0000-%012d', n), 'https://ledger.example.org/mcp', 'ledgers:read',
                   '2099-01-01T00:00:00.000000Z', '[]' FROM clients"
        ),
    );
}

pub fn remap_bank_accounts(sqlite_path: &Path, internal_account_id: Uuid) {
    execute_sqlite(
        sqlite_path,
        &format!(
            "UPDATE bank_account_assignments SET internal_account_id = '{internal_account_id}'"
        ),
    );
}

pub fn clear_bank_transaction_assignments(sqlite_path: &Path) {
    execute_sqlite(
        sqlite_path,
        "UPDATE bank_transactions SET assignment_id = NULL",
    );
}

pub fn set_balance_time(sqlite_path: &Path, at: Option<DateTime<Utc>>) {
    let at = at.map_or("NULL".into(), |at| {
        format!("'{}'", at.to_rfc3339_opts(SecondsFormat::Micros, true))
    });
    execute_sqlite(
        sqlite_path,
        &format!("UPDATE bank_accounts SET balance_synced_at = {at}"),
    );
}
