use async_trait::async_trait;
use diesel::dsl::exists;
use diesel::prelude::*;
use diesel::upsert::excluded;
use uuid::Uuid;

use super::connection::{on_backend, write_transaction, DbConnection};
use super::ledgers::{count_pending_invitations, list_user_ledgers, provision_personal_ledger};
use super::schema::users;
use super::types::{Id, Json, Timestamp};
use crate::models::user::{CurrentUser, User};
use crate::preferences::Preferences;
use crate::storage::users::{NewUser, OidcIdentity, UserCredentials, UserRepository};
use crate::storage::{StorageError, StorageResult};

super::store!(UserStore);

#[derive(Insertable)]
#[diesel(table_name = users)]
struct NewUserRow {
    id: Id,
    username: String,
    email: String,
    password_hash: Option<String>,
    oidc_provider: Option<String>,
    oidc_subject: Option<String>,
    preferences: Json,
    created_at: Timestamp,
    updated_at: Timestamp,
}

impl From<NewUser> for NewUserRow {
    fn from(user: NewUser) -> Self {
        let now = Timestamp::now();
        let (oidc_provider, oidc_subject) = match user.oidc {
            Some(identity) => (Some(identity.provider), Some(identity.subject)),
            None => (None, None),
        };

        Self {
            id: Id::new(),
            username: user.username,
            email: user.email,
            password_hash: user.password_hash,
            oidc_provider,
            oidc_subject,
            preferences: Json(serde_json::json!({})),
            created_at: now,
            updated_at: now,
        }
    }
}

fn any_users(conn: &mut DbConnection) -> QueryResult<bool> {
    diesel::select(exists(users::table.select(users::id))).get_result(conn)
}

#[async_trait]
impl UserRepository for UserStore {
    async fn any_exist(&self) -> StorageResult<bool> {
        self.db.run(|conn| Ok(any_users(conn)?)).await
    }

    async fn find_current(&self, id: Uuid) -> StorageResult<Option<CurrentUser>> {
        self.db
            .run(move |conn| {
                let row = users::table
                    .find(Id(id))
                    .select((users::username, users::preferences))
                    .first::<(String, Json)>(conn)
                    .optional()?;

                let Some((username, preferences)) = row else {
                    return Ok(None);
                };

                let ledgers = list_user_ledgers(conn, id, false)?;
                let pending_invitations = count_pending_invitations(conn, id)?;

                Ok(Some(CurrentUser {
                    id,
                    username,
                    preferences: serde_json::from_value(preferences.0).unwrap_or_default(),
                    ledgers,
                    pending_invitations,
                }))
            })
            .await
    }

    async fn find_by_identifier(&self, identifier: &str) -> StorageResult<Option<User>> {
        let identifier = identifier.trim().to_string();
        if identifier.is_empty() {
            return Ok(None);
        }
        self.db
            .run(move |conn| {
                let row = users::table
                    .filter(users::username.eq(&identifier).or(users::email.eq(&identifier)))
                    .select((users::id, users::username, users::email))
                    .first::<(Id, String, String)>(conn)
                    .optional()?;

                Ok(row.map(|(id, username, email)| User {
                    id: id.0,
                    username,
                    email,
                }))
            })
            .await
    }

    async fn find_credentials(&self, username: &str) -> StorageResult<Option<UserCredentials>> {
        let username = username.to_string();
        self.db
            .run(move |conn| {
                let row = users::table
                    .filter(users::username.eq(username))
                    .select((users::id, users::password_hash))
                    .first::<(Id, Option<String>)>(conn)
                    .optional()?;

                Ok(row.map(|(id, password_hash)| UserCredentials {
                    id: id.0,
                    password_hash,
                }))
            })
            .await
    }

    async fn is_taken(&self, username: &str, email: &str) -> StorageResult<bool> {
        let username = username.to_string();
        let email = email.to_string();
        self.db
            .run(move |conn| {
                Ok(diesel::select(exists(
                    users::table
                        .filter(users::username.eq(username).or(users::email.eq(email)))
                        .select(users::id),
                ))
                .get_result(conn)?)
            })
            .await
    }

    async fn create(&self, user: NewUser) -> StorageResult<Uuid> {
        let row = NewUserRow::from(user);
        self.db
            .run(move |conn| {
                write_transaction(conn, |conn| {
                    diesel::insert_into(users::table)
                        .values(&row)
                        .execute(conn)?;
                    provision_personal_ledger(conn, row.id.0, row.created_at)?;
                    Ok(row.id.0)
                })
            })
            .await
    }

    async fn create_first(&self, user: NewUser) -> StorageResult<Option<Uuid>> {
        let row = NewUserRow::from(user);
        self.db
            .run(move |conn| {
                if any_users(conn)? {
                    return Ok(None);
                }

                write_transaction(conn, |conn| {
                    if let DbConnection::Postgres(pg) = conn {
                        diesel::sql_query("LOCK TABLE users IN SHARE ROW EXCLUSIVE MODE")
                            .execute(pg)?;
                    }

                    if any_users(conn)? {
                        return Ok(None);
                    }

                    diesel::insert_into(users::table)
                        .values(&row)
                        .execute(conn)?;
                    provision_personal_ledger(conn, row.id.0, row.created_at)?;
                    Ok(Some(row.id.0))
                })
            })
            .await
    }

    async fn has_oidc_identity(&self, identity: &OidcIdentity) -> StorageResult<bool> {
        let identity = identity.clone();
        self.db
            .run(move |conn| {
                Ok(diesel::select(exists(
                    users::table
                        .filter(users::oidc_provider.eq(identity.provider))
                        .filter(users::oidc_subject.eq(identity.subject))
                        .select(users::id),
                ))
                .get_result(conn)?)
            })
            .await
    }

    async fn upsert_oidc(
        &self,
        username: &str,
        email: &str,
        identity: &OidcIdentity,
    ) -> StorageResult<Uuid> {
        let row = NewUserRow::from(NewUser {
            username: username.to_string(),
            email: email.to_string(),
            password_hash: None,
            oidc: Some(identity.clone()),
        });

        self.db
            .run(move |conn| {
                write_transaction(conn, |conn| {
                    let id = on_backend!(conn, |c| diesel::insert_into(users::table)
                        .values(&row)
                        .on_conflict((users::oidc_provider, users::oidc_subject))
                        .do_update()
                        .set((
                            users::email.eq(excluded(users::email)),
                            users::updated_at.eq(excluded(users::updated_at)),
                        ))
                        .returning(users::id)
                        .get_result::<Id>(c))?;
                    provision_personal_ledger(conn, id.0, row.created_at)?;
                    Ok(id.0)
                })
            })
            .await
    }

    async fn save_preferences(&self, id: Uuid, preferences: &Preferences) -> StorageResult<()> {
        let stored = serde_json::to_value(preferences)
            .map_err(|err| StorageError::Other(err.to_string()))?;
        self.db
            .run(move |conn| {
                diesel::update(users::table.find(Id(id)))
                    .set(users::preferences.eq(Json(stored)))
                    .execute(conn)?;
                Ok(())
            })
            .await
    }
}
