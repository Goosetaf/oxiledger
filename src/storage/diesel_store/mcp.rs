mod writes;

use async_trait::async_trait;
use diesel::prelude::*;
use serde_json::json;
use uuid::Uuid;

use super::{
    connection::{on_backend, DbConnection},
    schema::{mcp_clients, mcp_grants, mcp_spent_tokens},
    types::{Id, Json, Timestamp},
};
use crate::models::mcp::{AccessChange, Scopes};
use crate::storage::{
    mcp::{
        writes::{Receipt, Write},
        ClientMetadata, Grant, McpRepository, TokenHashes,
    },
    StorageError, StorageResult,
};

super::store!(McpStore);

fn decode<T: serde::de::DeserializeOwned>(data: Json) -> StorageResult<T> {
    serde_json::from_value(data.0).map_err(|_| StorageError::Other("Invalid MCP grant data".into()))
}

fn scopes(value: &str) -> StorageResult<Scopes> {
    Scopes::parse(value).ok_or_else(|| StorageError::Other("Invalid stored MCP scope".into()))
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = mcp_grants)]
struct GrantRow {
    resource: String,
    name: String,
    access_version: i32,
    id: Id,
    user_id: Id,
    client_id: Id,
    ledger_ids: Json,
    scope: String,
    redirect_uri: String,
}

impl TryFrom<GrantRow> for Grant {
    type Error = StorageError;

    fn try_from(row: GrantRow) -> StorageResult<Self> {
        Ok(Self {
            resource: row.resource,
            name: row.name,
            version: row.access_version,
            id: row.id.0,
            user: row.user_id.0,
            client: row.client_id.0,
            ledgers: decode(row.ledger_ids)?,
            scopes: scopes(&row.scope)?,
            redirect: row.redirect_uri,
        })
    }
}

fn save_client(
    conn: &mut DbConnection,
    client: Uuid,
    resource: &str,
    metadata: ClientMetadata,
) -> StorageResult<()> {
    let now = Timestamp::now();
    on_backend!(conn, |c| diesel::insert_into(mcp_clients::table)
        .values((
            mcp_clients::id.eq(Id(client)),
            mcp_clients::resource.eq(resource),
            mcp_clients::scope.eq(metadata.scopes.scope()),
            mcp_clients::registered_at.eq(now),
            mcp_clients::redirect_uris.eq(Json(json!(metadata.callbacks))),
        ))
        .on_conflict(mcp_clients::id)
        .do_update()
        .set(mcp_clients::registered_at.eq(now))
        .execute(c))?;
    Ok(())
}

#[async_trait]
impl McpRepository for McpStore {
    async fn write(
        &self,
        access_hash: String,
        resource: String,
        write: Write,
    ) -> StorageResult<Receipt> {
        self.db
            .run(move |conn| {
                super::connection::run_transaction(conn, write.key.is_some(), |conn| {
                    writes::execute(conn, access_hash, resource, write)
                })
            })
            .await
    }

    async fn register(
        &self,
        client: Uuid,
        resource: String,
        metadata: ClientMetadata,
    ) -> StorageResult<()> {
        self.db.transaction(move |conn| {
            diesel::delete(mcp_grants::table.filter(mcp_grants::refresh_expires_at.le(Timestamp::now()))).execute(conn)?;
            diesel::sql_query(
                "DELETE FROM mcp_clients WHERE id IN (
                    SELECT id FROM mcp_clients
                    WHERE NOT EXISTS (SELECT 1 FROM mcp_grants WHERE mcp_grants.client_id = mcp_clients.id)
                    ORDER BY registered_at DESC, id DESC LIMIT 100 OFFSET 4095
                )"
            ).execute(conn)?;
            save_client(conn, client, &resource, metadata)?;
            Ok(())
        }).await
    }

    async fn client(
        &self,
        client: Uuid,
        resource: String,
    ) -> StorageResult<Option<ClientMetadata>> {
        self.db
            .run(move |conn| {
                mcp_clients::table
                    .find(Id(client))
                    .filter(mcp_clients::resource.eq(resource))
                    .select((mcp_clients::redirect_uris, mcp_clients::scope))
                    .first::<(Json, String)>(conn)
                    .optional()?
                    .map(|(uris, scope)| {
                        Ok(ClientMetadata {
                            callbacks: decode(uris)?,
                            scopes: scopes(&scope)?,
                        })
                    })
                    .transpose()
            })
            .await
    }

    async fn issue(
        &self,
        grant: Grant,
        metadata: ClientMetadata,
        requested: Scopes,
        tokens: TokenHashes,
    ) -> StorageResult<()> {
        self.db
            .transaction(move |conn| {
                save_client(conn, grant.client, &grant.resource, metadata)?;
                diesel::insert_into(mcp_grants::table)
                    .values((
                        mcp_grants::id.eq(Id(grant.id)),
                        mcp_grants::name.eq(grant.name),
                        mcp_grants::user_id.eq(Id(grant.user)),
                        mcp_grants::client_id.eq(Id(grant.client)),
                        mcp_grants::resource.eq(grant.resource),
                        mcp_grants::ledger_ids.eq(Json(json!(grant.ledgers))),
                        mcp_grants::scope.eq(grant.scopes.scope()),
                        mcp_grants::requested_scope.eq(requested.scope()),
                        mcp_grants::redirect_uri.eq(grant.redirect),
                        mcp_grants::access_hash.eq(tokens.access),
                        mcp_grants::access_expires_at.eq(Timestamp(tokens.access_expires_at)),
                        mcp_grants::refresh_hash.eq(tokens.refresh),
                        mcp_grants::refresh_expires_at.eq(Timestamp(tokens.refresh_expires_at)),
                    ))
                    .execute(conn)?;
                Ok(())
            })
            .await
    }

    async fn rotate(
        &self,
        client: Uuid,
        resource: String,
        previous: String,
        requested: Option<Scopes>,
        tokens: TokenHashes,
    ) -> StorageResult<Option<Scopes>> {
        self.db
            .transaction(move |conn| {
                let matching = || {
                    mcp_grants::table
                        .filter(mcp_grants::client_id.eq(Id(client)))
                        .filter(mcp_grants::resource.eq(&resource))
                };
                let grant = diesel::update(
                    matching()
                        .filter(mcp_grants::refresh_hash.eq(&previous))
                        .filter(mcp_grants::refresh_expires_at.gt(Timestamp::now())),
                )
                .set((
                    mcp_grants::access_hash.eq(tokens.access),
                    mcp_grants::access_expires_at.eq(Timestamp(tokens.access_expires_at)),
                    mcp_grants::refresh_hash.eq(tokens.refresh),
                    mcp_grants::refresh_expires_at.eq(Timestamp(tokens.refresh_expires_at)),
                ))
                .returning((
                    mcp_grants::id,
                    mcp_grants::scope,
                    mcp_grants::issued_scope,
                    mcp_grants::initial_scope,
                    mcp_grants::requested_scope,
                ))
                .get_result::<(Id, String, Option<String>, Option<String>, Option<String>)>(conn)
                .optional()?;
                if let Some((id, scope, issued, initial, original_request)) = grant {
                    let granted = scopes(&scope)?;
                    if requested.is_some_and(|requested| {
                        let requested = requested.scope();
                        requested != scope
                            && issued.as_ref() != Some(&requested)
                            && initial.as_ref() != Some(&requested)
                            && original_request.as_ref() != Some(&requested)
                    }) {
                        return Err(StorageError::Conflict(
                            "Refresh scope must match the grant".into(),
                        ));
                    }
                    if issued.is_some() {
                        diesel::update(mcp_grants::table.find(id))
                            .set(mcp_grants::issued_scope.eq(None::<String>))
                            .execute(conn)?;
                    }
                    diesel::insert_into(mcp_spent_tokens::table)
                        .values((
                            mcp_spent_tokens::refresh_hash.eq(previous),
                            mcp_spent_tokens::grant_id.eq(id),
                        ))
                        .execute(conn)?;
                    return Ok(Some(granted));
                }
                if let Some(id) = mcp_spent_tokens::table
                    .find(previous)
                    .select(mcp_spent_tokens::grant_id)
                    .first::<Id>(conn)
                    .optional()?
                {
                    diesel::delete(matching().filter(mcp_grants::id.eq(id))).execute(conn)?;
                }
                Ok(None)
            })
            .await
    }

    async fn authenticate(&self, resource: String, access: String) -> StorageResult<Option<Grant>> {
        self.db
            .run(move |conn| {
                mcp_grants::table
                    .filter(mcp_grants::resource.eq(resource))
                    .filter(mcp_grants::access_hash.eq(access))
                    .filter(mcp_grants::access_expires_at.gt(Timestamp::now()))
                    .select(GrantRow::as_select())
                    .first(conn)
                    .optional()?
                    .map(Grant::try_from)
                    .transpose()
            })
            .await
    }

    async fn connections(&self, user: Uuid) -> StorageResult<Vec<Grant>> {
        self.db
            .run(move |conn| {
                mcp_grants::table
                    .filter(mcp_grants::user_id.eq(Id(user)))
                    .filter(mcp_grants::refresh_expires_at.gt(Timestamp::now()))
                    .order(mcp_grants::id)
                    .select(GrantRow::as_select())
                    .load(conn)?
                    .into_iter()
                    .map(Grant::try_from)
                    .collect()
            })
            .await
    }

    async fn update_access(
        &self,
        user: Uuid,
        resource: String,
        change: AccessChange,
    ) -> StorageResult<()> {
        use super::schema::{ledger_members, ledgers};
        use crate::models::ledger::LedgerRole;

        if let Some(error) = change.validation_error() {
            return Err(StorageError::Conflict(error.into()));
        }
        self.db
            .transaction(move |conn| {
                let grant = mcp_grants::table
                    .find(Id(change.id))
                    .filter(mcp_grants::user_id.eq(Id(user)))
                    .filter(mcp_grants::resource.eq(resource))
                    .filter(mcp_grants::refresh_expires_at.gt(Timestamp::now()))
                    .filter(mcp_grants::access_version.eq(change.version));
                let existing = grant.clone().select(mcp_grants::ledger_ids);
                let previous = match conn {
                    DbConnection::Postgres(pg) => existing.for_update().first::<Json>(pg),
                    DbConnection::Sqlite(sqlite) => existing.first::<Json>(sqlite),
                }
                .optional()?
                .ok_or_else(|| {
                    StorageError::Conflict(
                        "This connection changed or is unavailable. Reload Customize and try again."
                            .into(),
                    )
                })?;
                let shared: std::collections::BTreeSet<Uuid> = decode(previous)?;

                let selected = ledgers::table
                    .filter(ledgers::id.eq_any(change.ledgers.iter().copied().map(Id)))
                    .order(ledgers::id)
                    .select((ledgers::id, ledgers::archived_at.is_not_null()));
                let states = match conn {
                    DbConnection::Postgres(pg) => selected.for_share().load::<(Id, bool)>(pg)?,
                    DbConnection::Sqlite(sqlite) => selected.load::<(Id, bool)>(sqlite)?,
                };
                let roles = ledger_members::table
                    .filter(ledger_members::user_id.eq(Id(user)))
                    .filter(ledger_members::left_at.is_null())
                    .filter(
                        ledger_members::ledger_id.eq_any(change.ledgers.iter().copied().map(Id)),
                    )
                    .select(ledger_members::role)
                    .load::<LedgerRole>(conn)?;
                if states
                    .iter()
                    .any(|(id, archived)| *archived && !shared.contains(&id.0))
                    || roles.len() != change.ledgers.len()
                    || (change.scopes.can_write() && !roles.into_iter().all(LedgerRole::can_edit))
                {
                    return Err(StorageError::Conflict(
                        "Check that you still have the selected access on every ledger.".into(),
                    ));
                }

                diesel::update(grant)
                    .set((
                        mcp_grants::initial_scope.eq(super::coalesce(
                            mcp_grants::initial_scope,
                            mcp_grants::scope,
                        )
                        .nullable()),
                        mcp_grants::issued_scope.eq(super::coalesce(
                            mcp_grants::issued_scope,
                            mcp_grants::scope,
                        )
                        .nullable()),
                        mcp_grants::name.eq(change.name.trim()),
                        mcp_grants::scope.eq(change.scopes.scope()),
                        mcp_grants::ledger_ids.eq(Json(json!(change.ledgers))),
                        mcp_grants::access_version.eq(mcp_grants::access_version + 1),
                    ))
                    .execute(conn)?;
                Ok(())
            })
            .await
    }

    async fn revoke(&self, user: Uuid, grant: Uuid) -> StorageResult<()> {
        self.db
            .run(move |conn| {
                diesel::delete(
                    mcp_grants::table
                        .find(Id(grant))
                        .filter(mcp_grants::user_id.eq(Id(user))),
                )
                .execute(conn)?;
                Ok(())
            })
            .await
    }
}

#[tokio::test]
async fn newly_registered_clients_survive_capacity_pressure() {
    use super::{connection::Database, migrations};
    let db = Database::open(":memory:").unwrap();
    db.run(migrations::run).await.unwrap();
    db.run(|conn| {
        diesel::sql_query(
            "WITH RECURSIVE clients(n) AS (
                VALUES(1) UNION ALL SELECT n+1 FROM clients WHERE n < 4096
            )
            INSERT INTO mcp_clients (id, resource, scope, registered_at, redirect_uris)
            SELECT printf('00000000-0000-0000-0000-%012d', n), 'https://ledger.example.org/mcp', 'ledgers:read',
                   '2020-01-01 00:00:00.000000', '[]' FROM clients",
        )
        .execute(conn)?;
        Ok(())
    })
    .await
    .unwrap();
    let store = McpStore::new(db.clone());
    let resource = "https://ledger.example.org/mcp";
    let metadata = ClientMetadata {
        callbacks: vec!["https://client.example.org".to_string()],
        scopes: Scopes::read_only(),
    };
    let newest = Uuid::new_v4();
    store
        .register(newest, resource.into(), metadata.clone())
        .await
        .unwrap();
    assert_eq!(
        store.client(newest, resource.into()).await.unwrap(),
        Some(metadata)
    );
    let count = db
        .run(|conn| Ok(mcp_clients::table.count().get_result::<i64>(conn)?))
        .await
        .unwrap();
    assert_eq!(count, 4096);
}
