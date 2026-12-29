use std::collections::HashSet;

use diesel::prelude::*;
use serde_json::json;
use uuid::Uuid;

use super::super::{
    accounts, bank_transactions,
    connection::DbConnection,
    ledgers::{lock_ledger_state, LockMode},
    schema::{
        accounts as account_rows, currencies, journal_entries, ledger_members, mcp_grants,
        mcp_writes,
    },
    transactions,
    types::{DbMinorSum, Id, Json, MinorSum, Timestamp},
};
use crate::{
    models::{
        account::{Account, CreateAccountRequest},
        ledger::LedgerRole,
        mcp::Scope,
        transaction::{CreateTransactionRequest, JournalEntryInput},
    },
    storage::{
        accounts::AccountDraft,
        mcp::{
            writes::{fingerprint, AccountChange, ChangeResult, Changes, Edit, Receipt, Write},
            Grant,
        },
        transactions::TransactionDraft,
        StorageError, StorageResult,
    },
};

fn conflict(message: &str) -> StorageError {
    StorageError::Conflict(message.into())
}

fn denied() -> StorageError {
    conflict("Write unavailable. Check the connection, ledger, permissions and current role.")
}

pub(super) fn execute(
    conn: &mut DbConnection,
    hash: String,
    resource: String,
    write: Write,
) -> StorageResult<Receipt> {
    let matching = mcp_grants::table
        .filter(mcp_grants::access_hash.eq(hash))
        .filter(mcp_grants::resource.eq(resource));
    let (row, expiry): (super::GrantRow, Timestamp) = match conn {
        DbConnection::Postgres(pg) => matching
            .select((super::GrantRow::as_select(), mcp_grants::access_expires_at))
            .for_update()
            .first(pg)
            .optional()?,
        DbConnection::Sqlite(sqlite) => matching
            .select((super::GrantRow::as_select(), mcp_grants::access_expires_at))
            .first(sqlite)
            .optional()?,
    }
    .ok_or_else(denied)?;
    let id = row.id;
    let user = row.user_id;
    let grant = Grant::try_from(row)?;
    let ledger = write.ledger_id;
    if !grant.ledgers.contains(&ledger) || !grant.scopes.contains(write.changes.scope()) {
        return Err(denied());
    }
    let (_, currency, archived) = lock_ledger_state(conn, ledger, LockMode::Exclusive)?;
    let role = ledger_members::table
        .find((Id(ledger), user))
        .filter(ledger_members::left_at.is_null())
        .select(ledger_members::role)
        .first::<LedgerRole>(conn)
        .optional()?;
    if expiry.0 <= Timestamp::now().0
        || archived.is_some()
        || !role.is_some_and(LedgerRole::can_edit)
    {
        return Err(denied());
    }
    let digest = fingerprint(&write.changes)?;
    if let Some(key) = &write.key {
        if let Some((saved, receipt)) = mcp_writes::table
            .find((id, Id(ledger), key))
            .select((mcp_writes::payload_hash, mcp_writes::receipt))
            .first::<(String, Json)>(conn)
            .optional()?
        {
            if saved != digest {
                return Err(conflict("Idempotency key already used for a different batch. Use a new key for a new operation."));
            }
            return super::decode(receipt);
        }
    }
    let dry_run = write.key.is_none();
    let mut batch = Bookkeeping {
        conn,
        grant,
        ledger,
        currency,
        dry_run,
        affected: HashSet::new(),
    };
    let results = match write.changes {
        Changes::Accounts(items) => apply(items, |item| batch.account(item)),
        Changes::Create(items) => apply(items, |item| {
            check_reference(item.reference.as_deref())?;
            batch.post(item.request()?, Save::Create)
        }),
        Changes::Update(items) => apply(items, |item| batch.edit(item)),
    }?;
    batch.check_totals()?;
    let receipt = Receipt {
        ledger_id: ledger,
        dry_run,
        results,
    };
    if let Some(key) = write.key {
        diesel::insert_into(mcp_writes::table)
            .values((
                mcp_writes::grant_id.eq(id),
                mcp_writes::ledger_id.eq(Id(ledger)),
                mcp_writes::request_key.eq(key),
                mcp_writes::payload_hash.eq(digest),
                mcp_writes::receipt.eq(Json(json!(receipt))),
            ))
            .execute(conn)?;
    }
    Ok(receipt)
}

fn apply<T>(
    items: Vec<T>,
    mut change: impl FnMut(T) -> StorageResult<ChangeResult>,
) -> StorageResult<Vec<ChangeResult>> {
    items
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            change(item).map_err(|error| {
                let reason = match error {
                    StorageError::UniqueViolation(_) => {
                        "Duplicate account code or bank link".into()
                    }
                    StorageError::Conflict(message) => message,
                    other => return other,
                };
                StorageError::Conflict(format!("Item {}: {reason}. No changes saved.", index + 1))
            })
        })
        .collect()
}

struct Bookkeeping<'a> {
    conn: &'a mut DbConnection,
    grant: Grant,
    ledger: Uuid,
    currency: String,
    dry_run: bool,
    affected: HashSet<Id>,
}

enum Save {
    Create,
    Replace(Uuid, Vec<JournalEntryInput>),
    Header(Uuid),
}

impl Save {
    fn current(&self) -> Option<Uuid> {
        match self {
            Self::Create => None,
            Self::Replace(id, _) | Self::Header(id) => Some(*id),
        }
    }
}

fn check_reference(reference: Option<&str>) -> StorageResult<()> {
    if reference.is_some_and(|s| s.trim().chars().count() > 100) {
        return Err(conflict("Use at most 100 characters for the reference"));
    }
    Ok(())
}

fn account_draft(
    request: CreateAccountRequest,
    previous: Option<&Account>,
) -> StorageResult<AccountDraft> {
    let draft = AccountDraft::try_from(request).map_err(StorageError::Conflict)?;
    if draft.name.chars().count() > 255 && previous.is_none_or(|a| a.name != draft.name) {
        return Err(conflict("Use at most 255 characters for the account name"));
    }
    if draft.code.as_ref().is_some_and(|s| s.chars().count() > 20)
        && previous.is_none_or(|a| a.code != draft.code)
    {
        return Err(conflict("Use at most 20 characters for the account code"));
    }
    Ok(draft)
}

fn check_version(value: &impl serde::Serialize, expected: &str) -> StorageResult<()> {
    if fingerprint(value)? != expected {
        return Err(conflict(
            "Version conflict. Read the latest record and reapply your changes",
        ));
    }
    Ok(())
}

impl Bookkeeping<'_> {
    fn check_totals(&mut self) -> StorageResult<()> {
        if self.affected.is_empty() {
            return Ok(());
        }
        use diesel::dsl::sql;
        journal_entries::table
            .filter(journal_entries::ledger_id.eq(Id(self.ledger)))
            .filter(journal_entries::account_id.eq_any(&self.affected))
            .group_by(journal_entries::account_id)
            .select((
                sql::<DbMinorSum>("SUM(CASE WHEN amount > 0 THEN amount ELSE 0 END)"),
                sql::<DbMinorSum>("SUM(CASE WHEN amount < 0 THEN -amount ELSE 0 END)"),
            ))
            .load::<(MinorSum, MinorSum)>(self.conn)
            .map_err(|_| {
                conflict("Account totals exceed the supported range. No changes saved.")
            })?;
        Ok(())
    }

    fn account(&mut self, action: AccountChange) -> StorageResult<ChangeResult> {
        let ledger = self.ledger;
        match action {
            AccountChange::Create { account } => {
                let draft = account_draft(account, None)?;
                let saved = accounts::create(self.conn, ledger, draft)?;
                Ok(ChangeResult::Create {
                    account_id: (!self.dry_run).then_some(saved.id),
                    name: saved.name,
                })
            }
            AccountChange::Update {
                account_id,
                version,
                account,
            } => {
                let previous = self.check_account(account_id, &version)?;
                let draft = account_draft(account, Some(&previous))?;
                let name = draft.name.clone();
                accounts::update(self.conn, ledger, account_id, draft)?;
                Ok(ChangeResult::Update { account_id, name })
            }
            AccountChange::Archive {
                account_id,
                version,
            } => {
                if self.check_account(account_id, &version)?.is_active {
                    accounts::toggle_active(self.conn, ledger, account_id)?;
                }
                Ok(ChangeResult::Archive { account_id })
            }
        }
    }

    fn check_account(&mut self, id: Uuid, version: &str) -> StorageResult<Account> {
        let account = accounts::find(self.conn, self.ledger, id)?
            .ok_or_else(|| conflict("Account unavailable in this ledger"))?;
        check_version(&account, version)?;
        Ok(account)
    }

    fn edit(&mut self, edit: Edit) -> StorageResult<ChangeResult> {
        if edit.date.is_none()
            && edit.reference.is_none()
            && edit.description.is_none()
            && edit.entries.is_none()
        {
            return Err(conflict("Specify at least one transaction field to change"));
        }
        let id = edit.transaction_id;
        let old = transactions::load_page(self.conn, Id(self.ledger), &[Id(id)])?
            .pop()
            .ok_or_else(|| conflict("Transaction unavailable in this ledger"))?;
        check_version(&old, &edit.version)?;
        if edit.reference != old.reference {
            check_reference(edit.reference.as_deref())?;
        }
        let previous: Vec<_> = old
            .entries
            .into_iter()
            .map(|e| JournalEntryInput {
                account_id: e.account_id,
                entry_type: e.entry_type,
                amount: e.amount,
                original: e.original,
                memo: e.memo,
                bank_transaction_id: e.bank_transaction_id,
            })
            .collect();
        let (entries, save) = match edit.entries {
            Some(lines) => {
                if lines.len() > 100
                    || previous.iter().any(|e| {
                        e.bank_transaction_id.is_some()
                            && !lines
                                .iter()
                                .any(|line| line.bank_transaction_id == e.bank_transaction_id)
                    })
                {
                    return Err(conflict("Supply at most 100 entries and preserve all existing links on their original accounts"));
                }
                let entries = lines
                    .into_iter()
                    .map(|line| line.parse(&self.currency))
                    .collect::<StorageResult<_>>()?;
                (entries, Save::Replace(id, previous))
            }
            None => (previous, Save::Header(id)),
        };
        self.post(
            CreateTransactionRequest {
                date: edit.date.unwrap_or(old.date),
                description: edit.description.unwrap_or(old.description),
                reference: edit.reference.or(old.reference),
                entries,
            },
            save,
        )
    }

    fn post(
        &mut self,
        request: CreateTransactionRequest,
        mut save: Save,
    ) -> StorageResult<ChangeResult> {
        let draft = TransactionDraft::prepare(request, &self.currency)?;
        let ids = draft.bank_ids();
        let linked_imports = ids.len();
        if !ids.is_empty() {
            if !self.grant.scopes.contains(Scope::LinkImports) {
                return Err(conflict("Bank linking requires bank_imports:write"));
            }
            let rows =
                bank_transactions::link_info(self.conn, self.ledger, ids, Some(self.grant.user))?;
            draft.validate_links(rows, save.current())?;
        }
        if !matches!(save, Save::Header(_)) {
            let accounts: HashSet<_> = draft.entries.iter().map(|e| Id(e.account_id)).collect();
            let active = account_rows::table
                .filter(account_rows::ledger_id.eq(Id(self.ledger)))
                .filter(account_rows::id.eq_any(&accounts))
                .filter(account_rows::is_active.eq(true))
                .select(account_rows::id)
                .load::<Id>(self.conn)?;
            for entry in &draft.entries {
                if active.contains(&Id(entry.account_id)) {
                    continue;
                }
                if let Save::Replace(_, previous) = &mut save {
                    if let Some(index) = previous.iter().position(|old| old == entry) {
                        previous.swap_remove(index);
                        continue;
                    }
                }
                return Err(conflict(
                    "Use active accounts in this ledger for new or changed entries",
                ));
            }
            for original in draft.entries.iter().filter_map(|e| e.original.as_ref()) {
                if currencies::table
                    .find(&original.currency)
                    .count()
                    .get_result::<i64>(self.conn)?
                    == 0
                {
                    return Err(conflict("Unsupported original currency"));
                }
            }
            self.affected.extend(accounts);
        }
        let currency = self.currency.clone();
        let total = crate::models::currency::Money::new(
            draft
                .entries
                .iter()
                .filter(|e| e.entry_type == crate::models::transaction::EntryType::Debit)
                .map(|e| e.amount.amount)
                .sum(),
            &currency,
        )
        .input_amount();
        if let Some(transaction_id) = save.current() {
            if matches!(save, Save::Header(_)) {
                transactions::update_header(
                    self.conn,
                    self.ledger,
                    transaction_id,
                    &draft,
                    Timestamp::now(),
                )?;
            } else {
                transactions::update(self.conn, self.ledger, transaction_id, draft)?;
            }
            Ok(ChangeResult::Edit {
                transaction_id,
                total,
                currency,
                linked_imports,
            })
        } else {
            let id = transactions::create(self.conn, self.ledger, self.grant.user, draft)?;
            Ok(ChangeResult::Post {
                transaction_id: (!self.dry_run).then_some(id),
                total,
                currency,
                linked_imports,
            })
        }
    }
}
