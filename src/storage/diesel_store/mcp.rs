use async_trait::async_trait;
use diesel::prelude::*;
use serde_json::json;
use uuid::Uuid;

use super::{
    connection::{on_backend, DbConnection},
    schema::{mcp_clients, mcp_grants, mcp_spent_tokens},
    types::{Id, Json, Timestamp},
};
use crate::storage::{
    mcp::{Grant, McpRepository, TokenHashes},
    StorageError, StorageResult,
};

super::store!(McpStore);

fn decode<T: serde::de::DeserializeOwned>(data: Json) -> StorageResult<T> {
    serde_json::from_value(data.0).map_err(|_| StorageError::Other("Invalid MCP grant data".into()))
}

fn grant(
    (id, user, client, ledgers, redirect): (Id, Id, Id, Json, String),
) -> StorageResult<Grant> {
    Ok(Grant {
        id: id.0,
        user: user.0,
        client: client.0,
        ledgers: decode(ledgers)?,
        redirect,
    })
}

fn save_client(
    conn: &mut DbConnection,
    client: Uuid,
    resource: &str,
    callbacks: Vec<String>,
) -> StorageResult<()> {
    let now = Timestamp::now();
    on_backend!(conn, |c| diesel::insert_into(mcp_clients::table)
        .values((
            mcp_clients::id.eq(Id(client)),
            mcp_clients::resource.eq(resource),
            mcp_clients::registered_at.eq(now),
            mcp_clients::redirect_uris.eq(Json(json!(callbacks))),
        ))
        .on_conflict(mcp_clients::id)
        .do_update()
        .set(mcp_clients::registered_at.eq(now))
        .execute(c))?;
    Ok(())
}

#[async_trait]
impl McpRepository for McpStore {
    async fn register(
        &self,
        client: Uuid,
        resource: String,
        callbacks: Vec<String>,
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
            save_client(conn, client, &resource, callbacks)?;
            Ok(())
        }).await
    }

    async fn callbacks(
        &self,
        client: Uuid,
        resource: String,
    ) -> StorageResult<Option<Vec<String>>> {
        self.db
            .run(move |conn| {
                mcp_clients::table
                    .find(Id(client))
                    .filter(mcp_clients::resource.eq(resource))
                    .select(mcp_clients::redirect_uris)
                    .first::<Json>(conn)
                    .optional()?
                    .map(decode)
                    .transpose()
            })
            .await
    }

    async fn issue(
        &self,
        resource: String,
        grant: Grant,
        callbacks: Vec<String>,
        tokens: TokenHashes,
    ) -> StorageResult<()> {
        self.db
            .transaction(move |conn| {
                save_client(conn, grant.client, &resource, callbacks)?;
                diesel::insert_into(mcp_grants::table)
                    .values((
                        mcp_grants::id.eq(Id(grant.id)),
                        mcp_grants::user_id.eq(Id(grant.user)),
                        mcp_grants::client_id.eq(Id(grant.client)),
                        mcp_grants::resource.eq(resource),
                        mcp_grants::ledger_ids.eq(Json(json!(grant.ledgers))),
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
        tokens: TokenHashes,
    ) -> StorageResult<bool> {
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
                .returning(mcp_grants::id)
                .get_result::<Id>(conn)
                .optional()?;
                if let Some(id) = grant {
                    diesel::insert_into(mcp_spent_tokens::table)
                        .values((
                            mcp_spent_tokens::refresh_hash.eq(previous),
                            mcp_spent_tokens::grant_id.eq(id),
                        ))
                        .execute(conn)?;
                    return Ok(true);
                }
                if let Some(id) = mcp_spent_tokens::table
                    .find(previous)
                    .select(mcp_spent_tokens::grant_id)
                    .first::<Id>(conn)
                    .optional()?
                {
                    diesel::delete(matching().filter(mcp_grants::id.eq(id))).execute(conn)?;
                }
                Ok(false)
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
                    .select((
                        mcp_grants::id,
                        mcp_grants::user_id,
                        mcp_grants::client_id,
                        mcp_grants::ledger_ids,
                        mcp_grants::redirect_uri,
                    ))
                    .first(conn)
                    .optional()?
                    .map(grant)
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
                    .select((
                        mcp_grants::id,
                        mcp_grants::user_id,
                        mcp_grants::client_id,
                        mcp_grants::ledger_ids,
                        mcp_grants::redirect_uri,
                    ))
                    .load(conn)?
                    .into_iter()
                    .map(grant)
                    .collect()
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
            INSERT INTO mcp_clients (id, resource, registered_at, redirect_uris)
            SELECT printf('00000000-0000-0000-0000-%012d', n), 'https://ledger.example.org/mcp',
                   '2020-01-01 00:00:00.000000', '[]' FROM clients",
        )
        .execute(conn)?;
        Ok(())
    })
    .await
    .unwrap();
    let store = McpStore::new(db.clone());
    let resource = "https://ledger.example.org/mcp";
    let callbacks = vec!["https://client.example.org".to_string()];
    let newest = Uuid::new_v4();
    store
        .register(newest, resource.into(), callbacks.clone())
        .await
        .unwrap();
    assert_eq!(
        store.callbacks(newest, resource.into()).await.unwrap(),
        Some(callbacks)
    );
    let count = db
        .run(|conn| Ok(mcp_clients::table.count().get_result::<i64>(conn)?))
        .await
        .unwrap();
    assert_eq!(count, 4096);
}
