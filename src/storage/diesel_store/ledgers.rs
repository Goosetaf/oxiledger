use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use diesel::dsl::exists;
use diesel::prelude::*;
use diesel::upsert::excluded;
use uuid::Uuid;

use super::connection::{on_backend, DbConnection};
use super::schema::{
    bank_account_assignments as baa, bank_accounts, bank_transactions, currencies,
    ledger_invitations as li, ledger_members as lm, ledgers, transactions, users,
};
use super::types::{Id, Timestamp};
use crate::models::currency::{normalize_currency_code, DEFAULT_CURRENCY};
use crate::models::ledger::{
    InvitationStatus, LedgerDetails, LedgerInvitation, LedgerKind, LedgerMember, LedgerRole,
    LedgerSummary,
};
use crate::storage::ledgers::{LedgerRepository, NewLedger};
use crate::storage::{StorageError, StorageResult};

super::store!(LedgerStore);

const MAX_LEDGER_NAME_LEN: usize = 255;

fn validate_ledger_name(raw: &str) -> StorageResult<String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(StorageError::Other("Ledger name cannot be empty".into()));
    }
    if name.chars().count() > MAX_LEDGER_NAME_LEN {
        return Err(StorageError::Other(format!(
            "Ledger name must be at most {MAX_LEDGER_NAME_LEN} characters"
        )));
    }
    Ok(name.to_string())
}

fn insert_ledger_with_owner(
    conn: &mut DbConnection,
    name: &str,
    kind: LedgerKind,
    base_currency: &str,
    user_id: Uuid,
    now: Timestamp,
) -> QueryResult<Uuid> {
    let id = Uuid::new_v4();
    diesel::insert_into(ledgers::table)
        .values((
            ledgers::id.eq(Id(id)),
            ledgers::name.eq(name),
            ledgers::kind.eq(kind),
            ledgers::base_currency.eq(base_currency),
            ledgers::created_by.eq(Some(Id(user_id))),
            ledgers::created_at.eq(now),
            ledgers::updated_at.eq(now),
        ))
        .execute(conn)?;
    diesel::insert_into(lm::table)
        .values((
            lm::ledger_id.eq(Id(id)),
            lm::user_id.eq(Id(user_id)),
            lm::role.eq(LedgerRole::Owner),
            lm::joined_at.eq(now),
        ))
        .execute(conn)?;
    Ok(id)
}

pub fn provision_personal_ledger(
    conn: &mut DbConnection,
    user_id: Uuid,
    now: Timestamp,
) -> QueryResult<Uuid> {
    if let Some(existing) = lm::table
        .filter(lm::user_id.eq(Id(user_id)).and(lm::left_at.is_null()))
        .select(lm::ledger_id)
        .first::<Id>(conn)
        .optional()?
    {
        return Ok(existing.0);
    }
    insert_ledger_with_owner(
        conn,
        "Personal",
        LedgerKind::Personal,
        DEFAULT_CURRENCY,
        user_id,
        now,
    )
}

pub fn ledger_currency(conn: &mut DbConnection, ledger_id: Uuid) -> QueryResult<String> {
    Ok(ledgers::table
        .find(Id(ledger_id))
        .select(ledgers::base_currency)
        .first::<String>(conn)
        .optional()?
        .unwrap_or_else(|| DEFAULT_CURRENCY.to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LockMode {
    Shared,
    Exclusive,
}

pub(super) fn lock_ledger_state(
    conn: &mut DbConnection,
    ledger_id: Uuid,
    mode: LockMode,
) -> StorageResult<(LedgerKind, String, Option<Timestamp>)> {
    type Row = (LedgerKind, String, Option<Timestamp>);
    let found = match (conn, mode) {
        (DbConnection::Postgres(pg), LockMode::Exclusive) => ledgers::table
            .find(Id(ledger_id))
            .for_update()
            .select((ledgers::kind, ledgers::base_currency, ledgers::archived_at))
            .first::<Row>(pg)
            .optional()?,
        (DbConnection::Postgres(pg), LockMode::Shared) => ledgers::table
            .find(Id(ledger_id))
            .for_share()
            .select((ledgers::kind, ledgers::base_currency, ledgers::archived_at))
            .first::<Row>(pg)
            .optional()?,
        (conn, _) => ledgers::table
            .find(Id(ledger_id))
            .select((ledgers::kind, ledgers::base_currency, ledgers::archived_at))
            .first::<Row>(conn)
            .optional()?,
    };
    found.ok_or_else(|| StorageError::Other("Ledger not found".into()))
}

fn lock_user_row(conn: &mut DbConnection, user_id: Uuid) -> QueryResult<()> {
    if let DbConnection::Postgres(pg) = conn {
        let _ = users::table
            .find(Id(user_id))
            .for_update()
            .select(users::id)
            .first::<Id>(pg)
            .optional()?;
    }
    Ok(())
}

fn ensure_other_active_ledger(
    conn: &mut DbConnection,
    user_id: Uuid,
    excluding_ledger_id: Uuid,
) -> StorageResult<()> {
    let other_active: i64 = lm::table
        .inner_join(ledgers::table)
        .filter(
            lm::user_id
                .eq(Id(user_id))
                .and(lm::left_at.is_null())
                .and(ledgers::archived_at.is_null())
                .and(ledgers::id.ne(Id(excluding_ledger_id))),
        )
        .count()
        .get_result(conn)?;
    if other_active == 0 {
        return Err(StorageError::Conflict(
            "You must keep at least one active ledger".into(),
        ));
    }
    Ok(())
}

pub fn ledger_currency_for_posting(
    conn: &mut DbConnection,
    ledger_id: Uuid,
) -> StorageResult<String> {
    let (_, base_currency, archived_at) = lock_ledger_state(conn, ledger_id, LockMode::Shared)?;
    if archived_at.is_some() {
        return Err(StorageError::Conflict(
            "This ledger is archived and read-only".into(),
        ));
    }
    Ok(base_currency)
}

fn locked_ledger_ids(conn: &mut DbConnection, ids: &[Id]) -> QueryResult<HashSet<Uuid>> {
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    let mut locked: HashSet<Uuid> = transactions::table
        .filter(transactions::ledger_id.eq_any(ids))
        .select(transactions::ledger_id)
        .distinct()
        .load::<Id>(conn)?
        .into_iter()
        .map(|id| id.0)
        .collect();
    let assigned = baa::table
        .filter(baa::ledger_id.eq_any(ids).and(baa::effective_to.is_null()))
        .select(baa::ledger_id)
        .distinct()
        .load::<Id>(conn)?;
    locked.extend(assigned.into_iter().map(|id| id.0));
    let bank_txns = bank_transactions::table
        .filter(bank_transactions::ledger_id.eq_any(ids))
        .select(bank_transactions::ledger_id)
        .distinct()
        .load::<Option<Id>>(conn)?;
    locked.extend(bank_txns.into_iter().flatten().map(|id| id.0));
    Ok(locked)
}

fn load_user_ledgers(
    conn: &mut DbConnection,
    user_id: Uuid,
    ledger_id: Option<Uuid>,
    include_archived: bool,
) -> QueryResult<Vec<LedgerSummary>> {
    type Row = (Id, String, LedgerKind, String, LedgerRole, Option<Timestamp>);

    let mut query = lm::table
        .inner_join(ledgers::table)
        .filter(lm::user_id.eq(Id(user_id)).and(lm::left_at.is_null()))
        .select((
            ledgers::id,
            ledgers::name,
            ledgers::kind,
            ledgers::base_currency,
            lm::role,
            ledgers::archived_at,
        ))
        .order((
            ledgers::archived_at.is_not_null(),
            ledgers::kind.asc(),
            ledgers::created_at.asc(),
            ledgers::name.asc(),
        ))
        .into_boxed();

    if let Some(ledger_id) = ledger_id {
        query = query.filter(ledgers::id.eq(Id(ledger_id)));
    }
    if !include_archived {
        query = query.filter(ledgers::archived_at.is_null());
    }

    let rows = query.load::<Row>(conn)?;
    let ids: Vec<Id> = rows.iter().map(|row| row.0).collect();
    let locked = locked_ledger_ids(conn, &ids)?;

    Ok(rows
        .into_iter()
        .map(|(id, name, kind, base_currency, role, archived_at)| LedgerSummary {
            id: id.0,
            name,
            kind,
            base_currency,
            role,
            archived: archived_at.is_some(),
            currency_locked: locked.contains(&id.0),
        })
        .collect())
}

pub fn list_user_ledgers(
    conn: &mut DbConnection,
    user_id: Uuid,
    include_archived: bool,
) -> QueryResult<Vec<LedgerSummary>> {
    load_user_ledgers(conn, user_id, None, include_archived)
}

pub fn count_pending_invitations(conn: &mut DbConnection, user_id: Uuid) -> QueryResult<usize> {
    let count: i64 = li::table
        .filter(
            li::invited_user_id
                .eq(Id(user_id))
                .and(li::status.eq(InvitationStatus::Pending)),
        )
        .count()
        .get_result(conn)?;
    Ok(usize::try_from(count).unwrap_or(0))
}

fn load_invitations(
    conn: &mut DbConnection,
    ledger_ids: Option<&[Id]>,
    invited_user_id: Option<Uuid>,
) -> QueryResult<Vec<LedgerInvitation>> {
    type Row = (Id, Id, String, String, Id, Option<Id>, LedgerRole, InvitationStatus, Timestamp);

    let mut query = li::table
        .inner_join(ledgers::table)
        .filter(li::status.eq(InvitationStatus::Pending))
        .select((
            li::id,
            li::ledger_id,
            ledgers::name,
            ledgers::base_currency,
            li::invited_user_id,
            li::invited_by_user_id,
            li::role,
            li::status,
            li::created_at,
        ))
        .order(li::created_at.desc())
        .into_boxed();

    if let Some(ledger_ids) = ledger_ids {
        if ledger_ids.is_empty() {
            return Ok(Vec::new());
        }
        query = query.filter(li::ledger_id.eq_any(ledger_ids));
    }
    if let Some(invited_user_id) = invited_user_id {
        query = query.filter(li::invited_user_id.eq(Id(invited_user_id)));
    }

    let rows = query.load::<Row>(conn)?;
    let user_ids: Vec<Id> = rows
        .iter()
        .flat_map(|row| std::iter::once(row.4).chain(row.5))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let usernames: HashMap<Uuid, String> = if user_ids.is_empty() {
        HashMap::new()
    } else {
        users::table
            .filter(users::id.eq_any(user_ids))
            .select((users::id, users::username))
            .load::<(Id, String)>(conn)?
            .into_iter()
            .map(|(id, name)| (id.0, name))
            .collect()
    };

    Ok(rows
        .into_iter()
        .map(|(id, lid, lname, lcurr, uid, by, role, status, at)| LedgerInvitation {
            id: id.0,
            ledger_id: lid.0,
            ledger_name: lname,
            ledger_currency: lcurr,
            invited_user_id: uid.0,
            invited_username: usernames.get(&uid.0).cloned().unwrap_or_else(|| "Unknown".into()),
            invited_by_username: by.and_then(|id| usernames.get(&id.0).cloned()),
            role,
            status,
            created_at: at.0,
        })
        .collect())
}

fn ensure_active_currency(conn: &mut DbConnection, raw: &str) -> StorageResult<String> {
    let normalized = normalize_currency_code(raw)
        .ok_or_else(|| StorageError::Other("Currency must be a 3-letter ISO code".into()))?;
    let active = currencies::table
        .filter(currencies::code.eq(&normalized))
        .select(currencies::is_active)
        .first::<bool>(conn)
        .optional()?;
    if active != Some(true) {
        return Err(StorageError::Other(format!("Unsupported currency '{normalized}'")));
    }
    Ok(normalized)
}

fn mutate_member(
    conn: &mut DbConnection,
    ledger_id: Uuid,
    target_user_id: Uuid,
    next_role: Option<LedgerRole>,
    require_other_active: bool,
) -> StorageResult<()> {
    if next_role.is_none() && require_other_active {
        lock_user_row(conn, target_user_id)?;
    }
    let (_, _, archived_at) = lock_ledger_state(conn, ledger_id, LockMode::Exclusive)?;
    if archived_at.is_some() && (next_role.is_some() || !require_other_active) {
        return Err(StorageError::Conflict(
            "This ledger is archived and read-only".into(),
        ));
    }
    if next_role.is_none() && require_other_active && archived_at.is_none() {
        ensure_other_active_ledger(conn, target_user_id, ledger_id)?;
    }

    let member = lm::table
        .filter(lm::ledger_id.eq(Id(ledger_id)))
        .filter(lm::user_id.eq(Id(target_user_id)))
        .filter(lm::left_at.is_null());

    let current = member
        .select(lm::role)
        .first::<LedgerRole>(conn)
        .optional()?
        .ok_or_else(|| StorageError::Other("Member not found".into()))?;

    if current == LedgerRole::Owner && next_role != Some(LedgerRole::Owner) {
        let owners: i64 = lm::table
            .filter(
                lm::ledger_id
                    .eq(Id(ledger_id))
                    .and(lm::left_at.is_null())
                    .and(lm::role.eq(LedgerRole::Owner)),
            )
            .count()
            .get_result(conn)?;
        if owners <= 1 {
            return Err(StorageError::Conflict(
                "A ledger must keep at least one owner".into(),
            ));
        }
    }

    let now = Timestamp::now();
    match next_role {
        Some(role) => diesel::update(member).set(lm::role.eq(role)).execute(conn)?,
        None => diesel::update(member).set(lm::left_at.eq(Some(now))).execute(conn)?,
    };

    if next_role.is_none_or(|role| role < LedgerRole::Editor) {
        let user_banks = bank_accounts::table
            .filter(bank_accounts::user_id.eq(Id(target_user_id)))
            .select(bank_accounts::id)
            .load::<Id>(conn)?;
        if !user_banks.is_empty() {
            diesel::update(
                baa::table.filter(
                    baa::ledger_id
                        .eq(Id(ledger_id))
                        .and(baa::bank_account_id.eq_any(user_banks))
                        .and(baa::effective_to.is_null()),
                ),
            )
            .set(baa::effective_to.eq(Some(now)))
            .execute(conn)?;
        }
    }
    Ok(())
}

#[async_trait]
impl LedgerRepository for LedgerStore {
    async fn list_for_user(
        &self,
        user_id: Uuid,
        include_archived: bool,
    ) -> StorageResult<Vec<LedgerSummary>> {
        self.db
            .run(move |conn| Ok(load_user_ledgers(conn, user_id, None, include_archived)?))
            .await
    }

    async fn find_summary(
        &self,
        user_id: Uuid,
        ledger_id: Uuid,
    ) -> StorageResult<Option<LedgerSummary>> {
        self.db
            .run(move |conn| Ok(load_user_ledgers(conn, user_id, Some(ledger_id), true)?.pop()))
            .await
    }

    async fn list_details_for_user(
        &self,
        user_id: Uuid,
        include_archived: bool,
    ) -> StorageResult<Vec<LedgerDetails>> {
        self.db
            .run(move |conn| {
                let summaries = load_user_ledgers(conn, user_id, None, include_archived)?;
                let shared_ids: Vec<Id> = summaries
                    .iter()
                    .filter(|l| l.kind == LedgerKind::Shared)
                    .map(|l| Id(l.id))
                    .collect();
                let owner_shared_ids: HashSet<Uuid> = summaries
                    .iter()
                    .filter(|l| l.kind == LedgerKind::Shared && l.role.is_owner())
                    .map(|l| l.id)
                    .collect();
                let mut members_by_ledger: HashMap<Uuid, Vec<LedgerMember>> = HashMap::new();
                if !shared_ids.is_empty() {
                    type MemberRow = (Id, Id, String, String, LedgerRole, Timestamp);
                    let rows = lm::table
                        .inner_join(users::table)
                        .filter(lm::ledger_id.eq_any(&shared_ids).and(lm::left_at.is_null()))
                        .select((
                            lm::ledger_id,
                            users::id,
                            users::username,
                            users::email,
                            lm::role,
                            lm::joined_at,
                        ))
                        .order((lm::joined_at.asc(), users::username.asc()))
                        .load::<MemberRow>(conn)?;
                    for (lid, uid, username, email, role, joined_at) in rows {
                        let visible_email = (owner_shared_ids.contains(&lid.0) || uid.0 == user_id)
                            .then_some(email);
                        members_by_ledger.entry(lid.0).or_default().push(LedgerMember {
                            user_id: uid.0,
                            username,
                            email: visible_email,
                            role,
                            joined_at: joined_at.0,
                        });
                    }
                }
                let owner_shared_vec: Vec<Id> = owner_shared_ids.into_iter().map(Id).collect();
                let mut invites_by_ledger: HashMap<Uuid, Vec<LedgerInvitation>> = HashMap::new();
                for invite in load_invitations(conn, Some(&owner_shared_vec), None)? {
                    invites_by_ledger
                        .entry(invite.ledger_id)
                        .or_default()
                        .push(invite);
                }
                Ok(summaries
                    .into_iter()
                    .map(|ledger| {
                        let id = ledger.id;
                        LedgerDetails {
                            ledger,
                            members: members_by_ledger.remove(&id).unwrap_or_default(),
                            pending_invitations: invites_by_ledger.remove(&id).unwrap_or_default(),
                        }
                    })
                    .collect())
            })
            .await
    }

    async fn create(&self, user_id: Uuid, draft: NewLedger) -> StorageResult<LedgerSummary> {
        self.db
            .transaction(move |conn| {
                let name = validate_ledger_name(&draft.name)?;
                let base_currency = ensure_active_currency(conn, &draft.base_currency)?;
                let id = insert_ledger_with_owner(
                    conn,
                    &name,
                    draft.kind,
                    &base_currency,
                    user_id,
                    Timestamp::now(),
                )?;
                Ok(LedgerSummary {
                    id,
                    name,
                    kind: draft.kind,
                    base_currency,
                    role: LedgerRole::Owner,
                    archived: false,
                    currency_locked: false,
                })
            })
            .await
    }

    async fn update(
        &self,
        ledger_id: Uuid,
        name: Option<&str>,
        base_currency: Option<&str>,
    ) -> StorageResult<()> {
        let name = name.map(validate_ledger_name).transpose()?;
        let base_currency = base_currency.map(str::to_string);
        self.db
            .transaction(move |conn| {
                let (_, current_currency, archived_at) =
                    lock_ledger_state(conn, ledger_id, LockMode::Exclusive)?;
                if archived_at.is_some() {
                    return Err(StorageError::Conflict(
                        "This ledger is archived and read-only".into(),
                    ));
                }
                let next_currency = match base_currency {
                    Some(raw) => {
                        let normalized = ensure_active_currency(conn, &raw)?;
                        if normalized != current_currency {
                            if !locked_ledger_ids(conn, &[Id(ledger_id)])?.is_empty() {
                                return Err(StorageError::Conflict(
                                    "Ledger currency cannot be changed after transactions or bank assignments exist"
                                        .into(),
                                ));
                            }
                            Some(normalized)
                        } else {
                            None
                        }
                    }
                    None => None,
                };
                if name.is_none() && next_currency.is_none() {
                    return Ok(());
                }
                #[derive(AsChangeset)]
                #[diesel(table_name = ledgers)]
                struct LedgerPatch {
                    name: Option<String>,
                    base_currency: Option<String>,
                    updated_at: Timestamp,
                }
                diesel::update(ledgers::table.find(Id(ledger_id)))
                    .set(LedgerPatch {
                        name,
                        base_currency: next_currency,
                        updated_at: Timestamp::now(),
                    })
                    .execute(conn)?;
                Ok(())
            })
            .await
    }

    async fn set_archived(
        &self,
        user_id: Uuid,
        ledger_id: Uuid,
        archived: bool,
    ) -> StorageResult<()> {
        self.db
            .transaction(move |conn| {
                if archived {
                    lock_user_row(conn, user_id)?;
                }
                lock_ledger_state(conn, ledger_id, LockMode::Exclusive)?;
                if archived {
                    ensure_other_active_ledger(conn, user_id, ledger_id)?;
                }
                let now = Timestamp::now();
                diesel::update(ledgers::table.find(Id(ledger_id)))
                    .set((
                        ledgers::archived_at.eq(archived.then_some(now)),
                        ledgers::updated_at.eq(now),
                    ))
                    .execute(conn)?;
                if archived {
                    diesel::update(
                        baa::table
                            .filter(baa::ledger_id.eq(Id(ledger_id)).and(baa::effective_to.is_null())),
                    )
                    .set(baa::effective_to.eq(Some(now)))
                    .execute(conn)?;
                }
                Ok(())
            })
            .await
    }

    async fn invite(
        &self,
        ledger_id: Uuid,
        invited_by_user_id: Uuid,
        invited_user_id: Uuid,
        role: LedgerRole,
    ) -> StorageResult<Uuid> {
        self.db
            .transaction(move |conn| {
                let (kind, _, archived_at) = lock_ledger_state(conn, ledger_id, LockMode::Shared)?;
                if kind != LedgerKind::Shared {
                    return Err(StorageError::Conflict(
                        "Only shared ledgers can have invited members".into(),
                    ));
                }
                if archived_at.is_some() {
                    return Err(StorageError::Conflict(
                        "Cannot invite members to an archived ledger".into(),
                    ));
                }
                let already_member: bool = diesel::select(exists(
                    lm::table
                        .filter(
                            lm::ledger_id
                                .eq(Id(ledger_id))
                                .and(lm::user_id.eq(Id(invited_user_id)))
                                .and(lm::left_at.is_null()),
                        )
                        .select(lm::user_id),
                ))
                .get_result(conn)?;
                if already_member {
                    return Err(StorageError::Conflict(
                        "That user is already a member of this ledger".into(),
                    ));
                }
                let id = Uuid::new_v4();
                diesel::insert_into(li::table)
                    .values((
                        li::id.eq(Id(id)),
                        li::ledger_id.eq(Id(ledger_id)),
                        li::invited_user_id.eq(Id(invited_user_id)),
                        li::invited_by_user_id.eq(Some(Id(invited_by_user_id))),
                        li::role.eq(role),
                        li::status.eq(InvitationStatus::Pending),
                        li::created_at.eq(Timestamp::now()),
                    ))
                    .execute(conn)
                    .map_err(|err| match StorageError::from(err) {
                        StorageError::UniqueViolation(_) => {
                            StorageError::Conflict("That user already has a pending invitation".into())
                        }
                        other => other,
                    })?;
                Ok(id)
            })
            .await
    }

    async fn list_pending_invitations_for_user(
        &self,
        user_id: Uuid,
    ) -> StorageResult<Vec<LedgerInvitation>> {
        self.db
            .run(move |conn| Ok(load_invitations(conn, None, Some(user_id))?))
            .await
    }

    async fn respond_invitation(
        &self,
        user_id: Uuid,
        invitation_id: Uuid,
        accept: bool,
    ) -> StorageResult<Option<Uuid>> {
        self.db
            .transaction(move |conn| {
                let Some((ledger_id, role)) = li::table
                    .filter(
                        li::id
                            .eq(Id(invitation_id))
                            .and(li::invited_user_id.eq(Id(user_id)))
                            .and(li::status.eq(InvitationStatus::Pending)),
                    )
                    .select((li::ledger_id, li::role))
                    .first::<(Id, LedgerRole)>(conn)
                    .optional()?
                else {
                    return Ok(None);
                };
                let (_, _, archived_at) = lock_ledger_state(conn, ledger_id.0, LockMode::Shared)?;
                if accept && archived_at.is_some() {
                    return Err(StorageError::Conflict("This ledger has been archived".into()));
                }
                let now = Timestamp::now();
                let next_status = if accept {
                    InvitationStatus::Accepted
                } else {
                    InvitationStatus::Declined
                };
                let updated = diesel::update(
                    li::table.filter(
                        li::id
                            .eq(Id(invitation_id))
                            .and(li::invited_user_id.eq(Id(user_id)))
                            .and(li::status.eq(InvitationStatus::Pending)),
                    ),
                )
                .set((li::status.eq(next_status), li::responded_at.eq(Some(now))))
                .execute(conn)?;
                if updated == 0 {
                    return Ok(None);
                }
                if accept {
                    on_backend!(conn, |c| diesel::insert_into(lm::table)
                        .values((
                            lm::ledger_id.eq(ledger_id),
                            lm::user_id.eq(Id(user_id)),
                            lm::role.eq(role),
                            lm::joined_at.eq(now),
                            lm::left_at.eq(None::<Timestamp>),
                        ))
                        .on_conflict((lm::ledger_id, lm::user_id))
                        .do_update()
                        .set((
                            lm::role.eq(excluded(lm::role)),
                            lm::joined_at.eq(excluded(lm::joined_at)),
                            lm::left_at.eq(None::<Timestamp>),
                        ))
                        .execute(c))?;
                }
                Ok(Some(ledger_id.0))
            })
            .await
    }

    async fn revoke_invitation(
        &self,
        ledger_id: Uuid,
        invitation_id: Uuid,
    ) -> StorageResult<bool> {
        self.db
            .transaction(move |conn| {
                let (_, _, archived_at) = lock_ledger_state(conn, ledger_id, LockMode::Shared)?;
                if archived_at.is_some() {
                    return Err(StorageError::Conflict(
                        "This ledger is archived and read-only".into(),
                    ));
                }
                let updated = diesel::update(
                    li::table.filter(
                        li::id
                            .eq(Id(invitation_id))
                            .and(li::ledger_id.eq(Id(ledger_id)))
                            .and(li::status.eq(InvitationStatus::Pending)),
                    ),
                )
                .set((
                    li::status.eq(InvitationStatus::Revoked),
                    li::responded_at.eq(Some(Timestamp::now())),
                ))
                .execute(conn)?;
                Ok(updated > 0)
            })
            .await
    }

    async fn set_member_role(
        &self,
        ledger_id: Uuid,
        target_user_id: Uuid,
        role: LedgerRole,
    ) -> StorageResult<()> {
        self.db
            .transaction(move |conn| {
                mutate_member(conn, ledger_id, target_user_id, Some(role), false)
            })
            .await
    }

    async fn remove_member(
        &self,
        ledger_id: Uuid,
        target_user_id: Uuid,
        require_other_active: bool,
    ) -> StorageResult<()> {
        self.db
            .transaction(move |conn| {
                mutate_member(conn, ledger_id, target_user_id, None, require_other_active)
            })
            .await
    }
}
