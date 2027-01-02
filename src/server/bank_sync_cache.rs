use std::{
    collections::{HashMap, HashSet},
    future::pending,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use tokio::sync::Mutex as AsyncMutex;
use tokio_cron_scheduler::{Job, JobScheduler};
use uuid::Uuid;

use crate::{
    bank_sync::{
        provider::{AspspInfo, ProviderBalance},
        AnyBankSyncProvider,
    },
    models::{
        bank_sync::{AccountSyncResult, LazySyncOutcome, LazySyncState, SyncResult},
        currency::{Currency, Money},
    },
    storage::{
        bank_accounts::{SyncCandidate, SyncableBankAccount},
        bank_transactions::{FetchedTransactions, NewBankTransaction},
        Storage,
    },
};
use dioxus::prelude::ServerFnError;

const DEFAULT_ASPSP_CACHE_TTL_SECONDS: u64 = 60 * 60;
const DEFAULT_BACKGROUND_SCHEDULE: &str = "0 0 * * * *";
const LATE_BOOKING_OVERLAP: chrono::Duration = chrono::Duration::days(14);
const AVAILABLE_HISTORY: chrono::Duration = chrono::Duration::days(89);

#[derive(Clone, Debug, PartialEq, Eq)]
struct SyncMappingKey {
    connection_id: Uuid,
    provider_session_id: String,
    provider_account_uid: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SyncAttemptOutcome {
    InProgress,
    Succeeded { rejected_count: u32 },
    Failed(String),
}

#[derive(Clone, Debug)]
struct SyncAttempt {
    mapping: SyncMappingKey,
    at: DateTime<Utc>,
    outcome: SyncAttemptOutcome,
}

static ASPSP_CACHE: LazyLock<Mutex<HashMap<String, CachedAspspList>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static ACCOUNT_SYNC_LOCKS: LazyLock<Mutex<HashMap<Uuid, Arc<AsyncMutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static LAST_SYNC_ATTEMPT: LazyLock<Mutex<HashMap<Uuid, SyncAttempt>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static PENDING_CONNECTION_CLEANUPS: LazyLock<Mutex<HashSet<(Uuid, Uuid)>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

#[derive(Clone)]
struct CachedAspspList {
    value: Vec<AspspInfo>,
    expires_at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BankSyncMode {
    Off,
    Lazy,
    Background,
}

#[derive(Clone, Debug)]
pub struct BankSyncSettings {
    pub mode: BankSyncMode,
    pub ttl_seconds: Option<i64>,
    pub schedule: Option<String>,
}

impl BankSyncSettings {
    pub fn from_env() -> Self {
        let mode = match std::env::var("BANK_SYNC_MODE") {
            Ok(value) if value.eq_ignore_ascii_case("lazy") => BankSyncMode::Lazy,
            Ok(value) if value.eq_ignore_ascii_case("background") => BankSyncMode::Background,
            Ok(value) if value.eq_ignore_ascii_case("off") => BankSyncMode::Off,
            Ok(value) => {
                eprintln!("[bank-sync] Unknown BANK_SYNC_MODE '{value}', defaulting to 'off'");
                BankSyncMode::Off
            }
            Err(_) => BankSyncMode::Off,
        };

        let ttl_seconds = std::env::var("BANK_SYNC_TTL_SECONDS")
            .ok()
            .and_then(|value| match value.parse::<i64>() {
                Ok(parsed) if parsed > 0 => Some(parsed),
                Ok(_) => None,
                Err(err) => {
                    eprintln!(
                        "[bank-sync] Invalid BANK_SYNC_TTL_SECONDS '{value}': {err}. Ignoring TTL."
                    );
                    None
                }
            });

        let schedule = std::env::var("BANK_SYNC_SCHEDULE")
            .ok()
            .map(|value| normalize_cron_schedule(&value));

        Self {
            mode,
            ttl_seconds,
            schedule,
        }
    }

    pub fn should_lazy_sync(&self, last_synced_at: Option<DateTime<Utc>>) -> bool {
        self.mode == BankSyncMode::Lazy
            && self
                .ttl_seconds
                .is_some_and(|ttl_seconds| is_stale(last_synced_at, ttl_seconds))
    }

    pub fn should_background_sync(&self, last_synced_at: Option<DateTime<Utc>>) -> bool {
        if self.mode != BankSyncMode::Background {
            return false;
        }

        match self.ttl_seconds {
            Some(ttl_seconds) => is_stale(last_synced_at, ttl_seconds),
            None => true,
        }
    }

    pub fn background_schedule(&self) -> Option<String> {
        if self.mode != BankSyncMode::Background {
            return None;
        }

        Some(
            self.schedule
                .clone()
                .unwrap_or_else(|| DEFAULT_BACKGROUND_SCHEDULE.to_string()),
        )
    }
}

pub async fn list_aspsps_cached(
    provider_id: &str,
    country: Option<&str>,
) -> Result<Vec<AspspInfo>, ServerFnError> {
    let cache_key = format!("{provider_id}:{}", country.unwrap_or_default());

    {
        let cache = ASPSP_CACHE
            .lock()
            .map_err(|_| ServerFnError::new("ASPSP cache lock poisoned"))?;

        if let Some(entry) = cache.get(&cache_key) {
            if Instant::now() < entry.expires_at {
                return Ok(entry.value.clone());
            }
        }
    }

    let provider = crate::bank_sync::get_provider(provider_id).await?;
    let aspsps = provider
        .list_aspsps(country)
        .await
        .map_err(ServerFnError::from)?;

    let mut cache = ASPSP_CACHE
        .lock()
        .map_err(|_| ServerFnError::new("ASPSP cache lock poisoned"))?;
    cache.insert(
        cache_key,
        CachedAspspList {
            value: aspsps.clone(),
            expires_at: Instant::now() + Duration::from_secs(DEFAULT_ASPSP_CACHE_TTL_SECONDS),
        },
    );

    Ok(aspsps)
}

pub async fn lazy_sync_state(
    storage: &Storage,
    user_id: Uuid,
    id: Uuid,
) -> Result<LazySyncState, String> {
    let settings = BankSyncSettings::from_env();
    lazy_sync_state_with_settings(storage, user_id, id, &settings).await
}

async fn lazy_sync_state_with_settings(
    storage: &Storage,
    user_id: Uuid,
    id: Uuid,
    settings: &BankSyncSettings,
) -> Result<LazySyncState, String> {
    let lock = account_sync_lock(id);
    if lock.try_lock().is_err() {
        let Some(record) = load_syncable_bank_account(storage, id, Some(user_id)).await? else {
            return Err("Bank account not found".to_string());
        };
        return Ok(if record.is_manual {
            LazySyncState::Idle
        } else {
            LazySyncState::InProgress
        });
    }

    if settings.mode != BankSyncMode::Lazy {
        return Ok(LazySyncState::Idle);
    }

    let Some(record) = load_syncable_bank_account(storage, id, Some(user_id)).await? else {
        return Err("Bank account not found".to_string());
    };

    if is_lazy_sync_due(settings, &record) {
        Ok(LazySyncState::Stale)
    } else {
        Ok(LazySyncState::Idle)
    }
}

pub async fn maybe_lazy_sync_for_user(
    storage: &Storage,
    user_id: Uuid,
    id: Uuid,
) -> Result<LazySyncOutcome, String> {
    let settings = BankSyncSettings::from_env();
    maybe_lazy_sync_with_settings(storage, user_id, id, &settings).await
}

async fn maybe_lazy_sync_with_settings(
    storage: &Storage,
    user_id: Uuid,
    id: Uuid,
    settings: &BankSyncSettings,
) -> Result<LazySyncOutcome, String> {
    let lock = account_sync_lock(id);
    let (waited, _guard) = match lock.try_lock() {
        Ok(guard) => (false, guard),
        Err(_) => {
            if load_syncable_bank_account(storage, id, Some(user_id))
                .await?
                .is_none()
            {
                return Err("Bank account not found".to_string());
            }
            (true, lock.lock().await)
        }
    };

    let Some(record) = load_syncable_bank_account(storage, id, Some(user_id)).await? else {
        return Err("Bank account not found".to_string());
    };

    if settings.mode != BankSyncMode::Lazy || !is_lazy_sync_due(settings, &record) {
        return Ok(if waited {
            outcome_after_wait(id, sync_mapping_key(&record).as_ref())
        } else {
            LazySyncOutcome::Skipped
        });
    }

    let result = sync_bank_account_record(storage, record, true).await?;
    Ok(LazySyncOutcome::Synced(result))
}

fn outcome_after_wait(id: Uuid, mapping: Option<&SyncMappingKey>) -> LazySyncOutcome {
    let attempt = mapping.and_then(|mapping| last_sync_attempt(id, mapping));

    match attempt.map(|attempt| attempt.outcome) {
        Some(SyncAttemptOutcome::Failed(err)) => LazySyncOutcome::FailedElsewhere(err),
        Some(SyncAttemptOutcome::Succeeded { rejected_count }) => {
            LazySyncOutcome::RefreshedElsewhere { rejected_count }
        }
        Some(SyncAttemptOutcome::InProgress) | None => {
            LazySyncOutcome::RefreshedElsewhere { rejected_count: 0 }
        }
    }
}

fn is_lazy_sync_due(settings: &BankSyncSettings, record: &SyncableBankAccount) -> bool {
    if record.is_manual {
        return false;
    }

    let Some(mapping) = sync_mapping_key(record) else {
        return false;
    };

    settings.should_lazy_sync(effective_sync_timestamp(
        record.id,
        Some(&mapping),
        record.last_synced_at,
    ))
}

pub async fn sync_all_for_user(
    storage: &Storage,
    user_id: Uuid,
) -> Result<Vec<AccountSyncResult>, String> {
    let accounts = storage
        .bank_accounts
        .list(user_id)
        .await
        .map_err(|err| err.to_string())?;
    let mut results = Vec::new();
    for account in accounts.iter().filter(|account| account.can_sync()) {
        results.push(AccountSyncResult {
            id: account.id,
            result: sync_bank_account_for_user(storage, user_id, account.id, true).await,
        });
    }
    Ok(results)
}

pub async fn sync_bank_account_for_user(
    storage: &Storage,
    user_id: Uuid,
    id: Uuid,
    force: bool,
) -> Result<SyncResult, String> {
    let lock = account_sync_lock(id);
    let _guard = lock.lock().await;

    let record = load_syncable_bank_account(storage, id, Some(user_id))
        .await?
        .ok_or_else(|| "Bank account not found".to_string())?;

    if record.is_manual {
        return Err("Manual accounts do not support automatic sync.".to_string());
    }

    sync_bank_account_record(storage, record, force).await
}

pub async fn sync_bank_account_internal(
    storage: &Storage,
    id: Uuid,
    force: bool,
) -> Result<SyncResult, String> {
    let lock = account_sync_lock(id);
    let _guard = lock.lock().await;

    let Some(record) = load_syncable_bank_account(storage, id, None).await? else {
        return Ok(SyncResult::default());
    };

    if record.is_manual {
        return Ok(SyncResult::default());
    }

    sync_bank_account_record(storage, record, force).await
}

pub async fn start_background_scheduler(storage: Storage) {
    let settings = BankSyncSettings::from_env();
    let Some(schedule) = settings.background_schedule() else {
        return;
    };

    let job = match Job::new_async(schedule.clone(), move |_job_id, _scheduler| {
        let storage = storage.clone();
        Box::pin(async move {
            if let Err(err) = sync_stale_accounts(&storage).await {
                eprintln!("[bank-sync] Background sync failed: {err}");
            }
        })
    }) {
        Ok(job) => job,
        Err(err) => {
            eprintln!(
                "[bank-sync] Invalid BANK_SYNC_SCHEDULE '{schedule}': {err}. Background sync disabled."
            );
            return;
        }
    };

    let scheduler = match JobScheduler::new().await {
        Ok(scheduler) => scheduler,
        Err(err) => {
            eprintln!("[bank-sync] Failed to create background scheduler: {err}");
            return;
        }
    };

    if let Err(err) = scheduler.add(job).await {
        eprintln!("[bank-sync] Failed to register background sync job: {err}");
        return;
    }

    if let Err(err) = scheduler.start().await {
        eprintln!("[bank-sync] Failed to start background scheduler: {err}");
        return;
    }

    tokio::spawn(async move {
        let _scheduler = scheduler;
        pending::<()>().await;
    });
}

pub fn preferred_balance(balances: &[ProviderBalance], expected_currency: &str) -> Option<Decimal> {
    let matching: Vec<&ProviderBalance> = balances
        .iter()
        .filter(|b| b.currency.eq_ignore_ascii_case(expected_currency))
        .collect();
    matching
        .iter()
        .find(|balance| balance.balance_type == "CLBD")
        .or_else(|| {
            matching
                .iter()
                .find(|balance| balance.balance_type == "CLAV")
        })
        .or_else(|| matching.first())
        .map(|balance| balance.amount)
}

async fn sync_stale_accounts(storage: &Storage) -> Result<(), String> {
    retry_pending_connection_cleanups(storage).await;

    let settings = BankSyncSettings::from_env();
    if settings.mode != BankSyncMode::Background {
        return Ok(());
    }

    let candidates = storage
        .bank_accounts
        .list_sync_candidates()
        .await
        .map_err(|err| err.to_string())?;

    for candidate in candidates {
        let id = candidate.id;
        let mapping = candidate_mapping_key(&candidate);
        if !settings.should_background_sync(effective_sync_timestamp(
            id,
            Some(&mapping),
            candidate.last_synced_at,
        )) {
            continue;
        }

        let force = settings.ttl_seconds.is_none();
        if let Err(err) = sync_bank_account_internal(storage, id, force).await {
            eprintln!("[bank-sync] Failed to sync account {id}: {err}");
        }
    }

    Ok(())
}

async fn sync_bank_account_record(
    storage: &Storage,
    record: SyncableBankAccount,
    force: bool,
) -> Result<SyncResult, String> {
    let settings = BankSyncSettings::from_env();
    let mapping = sync_mapping_key(&record);
    if !force {
        let Some(ttl_seconds) = settings.ttl_seconds else {
            return Ok(SyncResult::default());
        };

        if !is_stale(
            effective_sync_timestamp(record.id, mapping.as_ref(), record.last_synced_at),
            ttl_seconds,
        ) {
            return Ok(SyncResult::default());
        }
    }

    let session = record
        .session
        .ok_or_else(|| "Bank account has no provider connection".to_string())?;
    let provider_id = session.provider_id;
    let provider_session_id = session.provider_session_id;
    let provider_account_uid = record
        .provider_account_uid
        .ok_or_else(|| "Bank account has no provider account UID".to_string())?;
    let mapping = SyncMappingKey {
        connection_id: session.connection_id,
        provider_session_id: provider_session_id.clone(),
        provider_account_uid: provider_account_uid.clone(),
    };
    let started_at = Utc::now();
    record_sync_attempt(
        record.id,
        mapping.clone(),
        started_at,
        SyncAttemptOutcome::InProgress,
    );

    let outcome = match crate::bank_sync::get_provider(&provider_id).await {
        Ok(provider) => {
            perform_bank_account_sync(
                storage,
                record.user_id,
                record.id,
                &record.currency,
                record.last_synced_at,
                &provider,
                &provider_session_id,
                &provider_account_uid,
            )
            .await
        }
        Err(err) => Err(err.to_string()),
    };

    match &outcome {
        Ok(result) => {
            record_sync_attempt(
                record.id,
                mapping,
                Utc::now(),
                SyncAttemptOutcome::Succeeded {
                    rejected_count: result.rejected_count,
                },
            );
        }
        Err(err) => {
            record_sync_attempt(
                record.id,
                mapping,
                started_at,
                SyncAttemptOutcome::Failed(err.clone()),
            );
        }
    }

    outcome
}

fn fetch_from(last_synced: NaiveDate, today: NaiveDate) -> NaiveDate {
    let with_overlap = last_synced - LATE_BOOKING_OVERLAP;
    last_synced.min(with_overlap.max(today - AVAILABLE_HISTORY))
}

#[allow(clippy::too_many_arguments)]
async fn perform_bank_account_sync(
    storage: &Storage,
    user_id: Uuid,
    account_id: Uuid,
    account_currency: &str,
    last_synced_at: Option<DateTime<Utc>>,
    provider: &AnyBankSyncProvider,
    provider_session_id: &str,
    provider_account_uid: &str,
) -> Result<SyncResult, String> {
    let today = Utc::now().date_naive();
    let since = last_synced_at.map(|at| fetch_from(at.date_naive(), today));
    let transactions = provider
        .fetch_transactions(provider_session_id, provider_account_uid, since)
        .await
        .map_err(|err| err.to_string())?;
    let balances = provider
        .get_balances(provider_session_id, provider_account_uid)
        .await
        .map_err(|err| err.to_string())?;

    let mut currency_cache = HashMap::new();
    let balance = match preferred_balance(&balances, account_currency) {
        Some(amount) => {
            let balance =
                match resolve_currency(storage, &mut currency_cache, account_currency).await? {
                    Some(currency) => currency.money(amount),
                    None => Money::from_decimal(amount, account_currency),
                };
            match balance {
                Ok(money) => Some(money),
                Err(err) => {
                    eprintln!(
                        "[bank-sync] Clearing cached balance for account {account_id}: out-of-range balance ({err})"
                    );
                    None
                }
            }
        }
        None => {
            if !balances.is_empty() {
                eprintln!(
                    "[bank-sync] Clearing cached balance for account {account_id}: no provider balance matched currency {account_currency}"
                );
            }
            None
        }
    };

    let mut mapped = Vec::with_capacity(transactions.len());
    let mut rejected_count = 0u32;
    for txn in transactions {
        let label = txn.external_id.as_deref().unwrap_or("without an ID");
        let Some(currency) = resolve_currency(storage, &mut currency_cache, &txn.currency).await?
        else {
            eprintln!(
                "[bank-sync] Skipping transaction {label} for account {account_id}: unknown currency '{}'",
                txn.currency
            );
            rejected_count += 1;
            continue;
        };
        let amount = match currency.money(txn.amount) {
            Ok(money) => money,
            Err(err) => {
                eprintln!(
                    "[bank-sync] Skipping transaction {label} for account {account_id}: {err}"
                );
                rejected_count += 1;
                continue;
            }
        };

        let original = match (txn.original_amount, txn.original_currency) {
            (Some(orig_amt), Some(orig_curr)) => {
                match resolve_currency(storage, &mut currency_cache, &orig_curr).await? {
                    Some(orig_currency) if orig_currency.code != amount.currency => orig_currency
                        .money(orig_amt)
                        .ok()
                        .filter(|money| money.amount != 0),
                    _ => None,
                }
            }
            _ => None,
        };

        mapped.push(NewBankTransaction {
            external_id: txn.external_id,
            date: txn.date,
            amount,
            original,
            description: txn.description,
            reference: txn.reference,
        });
    }

    if rejected_count > 0 {
        eprintln!(
            "[bank-sync] Holding sync cursor for account {account_id}: {rejected_count} transaction(s) rejected"
        );
    }

    let mut result = storage
        .bank_transactions
        .import(
            user_id,
            account_id,
            account_currency,
            FetchedTransactions {
                since: since.unwrap_or(today - AVAILABLE_HISTORY),
                transactions: mapped,
            },
            balance,
            rejected_count == 0,
        )
        .await
        .map_err(|err| err.to_string())?;
    result.rejected_count = rejected_count;
    Ok(result)
}

async fn resolve_currency(
    storage: &Storage,
    cache: &mut HashMap<String, Option<Currency>>,
    code: &str,
) -> Result<Option<Currency>, String> {
    let normalized = code.trim().to_ascii_uppercase();
    if let Some(cached) = cache.get(&normalized) {
        return Ok(cached.clone());
    }
    let found = storage
        .currencies
        .find(&normalized)
        .await
        .map_err(|err| err.to_string())?
        .filter(|currency| currency.is_active);
    cache.insert(normalized, found.clone());
    Ok(found)
}

async fn load_syncable_bank_account(
    storage: &Storage,
    id: Uuid,
    user_id: Option<Uuid>,
) -> Result<Option<SyncableBankAccount>, String> {
    storage
        .bank_accounts
        .find_syncable(id, user_id)
        .await
        .map_err(|err| err.to_string())
}

pub fn account_sync_lock(id: Uuid) -> Arc<AsyncMutex<()>> {
    let mut locks = ACCOUNT_SYNC_LOCKS
        .lock()
        .expect("bank sync lock map should not be poisoned");
    locks
        .entry(id)
        .or_insert_with(|| Arc::new(AsyncMutex::new(())))
        .clone()
}

pub fn queue_connection_cleanup(user_id: Uuid, connection_id: Uuid) {
    if let Ok(mut pending) = PENDING_CONNECTION_CLEANUPS.lock() {
        pending.insert((user_id, connection_id));
    }
}

pub async fn retry_pending_connection_cleanups(storage: &Storage) {
    let pending: Vec<(Uuid, Uuid)> = match PENDING_CONNECTION_CLEANUPS.lock() {
        Ok(set) => set.iter().copied().collect(),
        Err(_) => return,
    };

    for (user_id, connection_id) in pending {
        match storage
            .bank_accounts
            .delete_unused_connection(user_id, connection_id)
            .await
        {
            Ok(Some(deleted_session)) => {
                if let Ok(mut set) = PENDING_CONNECTION_CLEANUPS.lock() {
                    set.remove(&(user_id, connection_id));
                }
                if let Ok(provider) =
                    crate::bank_sync::get_provider(&deleted_session.provider_id).await
                {
                    let _ = provider
                        .revoke_session(&deleted_session.provider_session_id)
                        .await;
                }
            }
            Ok(None) => {
                if let Ok(mut set) = PENDING_CONNECTION_CLEANUPS.lock() {
                    set.remove(&(user_id, connection_id));
                }
            }
            Err(err) => {
                eprintln!(
                    "[bank-sync] Retry cleanup failed for connection {connection_id}: {err}"
                );
            }
        }
    }
}

fn sync_mapping_key(record: &SyncableBankAccount) -> Option<SyncMappingKey> {
    let session = record.session.as_ref()?;
    let provider_account_uid = record.provider_account_uid.as_ref()?;
    Some(SyncMappingKey {
        connection_id: session.connection_id,
        provider_session_id: session.provider_session_id.clone(),
        provider_account_uid: provider_account_uid.clone(),
    })
}

fn candidate_mapping_key(candidate: &SyncCandidate) -> SyncMappingKey {
    SyncMappingKey {
        connection_id: candidate.connection_id,
        provider_session_id: candidate.provider_session_id.clone(),
        provider_account_uid: candidate.provider_account_uid.clone(),
    }
}

pub fn clear_sync_attempt(id: Uuid) {
    if let Ok(mut attempts) = LAST_SYNC_ATTEMPT.lock() {
        attempts.remove(&id);
    }
}

fn record_sync_attempt(
    id: Uuid,
    mapping: SyncMappingKey,
    at: DateTime<Utc>,
    outcome: SyncAttemptOutcome,
) {
    if let Ok(mut attempts) = LAST_SYNC_ATTEMPT.lock() {
        attempts.insert(
            id,
            SyncAttempt {
                mapping,
                at,
                outcome,
            },
        );
    }
}

fn last_sync_attempt(id: Uuid, mapping: &SyncMappingKey) -> Option<SyncAttempt> {
    LAST_SYNC_ATTEMPT
        .lock()
        .ok()
        .and_then(|attempts| match attempts.get(&id) {
            Some(attempt) if &attempt.mapping == mapping => Some(attempt.clone()),
            _ => None,
        })
}

fn effective_sync_timestamp(
    id: Uuid,
    mapping: Option<&SyncMappingKey>,
    last_synced_at: Option<DateTime<Utc>>,
) -> Option<DateTime<Utc>> {
    let attempted = mapping.and_then(|mapping| last_sync_attempt(id, mapping).map(|a| a.at));
    match (last_synced_at, attempted) {
        (Some(synced), Some(attempted)) => Some(synced.max(attempted)),
        (synced, attempted) => synced.or(attempted),
    }
}

fn is_stale(last_synced_at: Option<DateTime<Utc>>, ttl_seconds: i64) -> bool {
    match last_synced_at {
        Some(last_synced_at) => {
            Utc::now().signed_duration_since(last_synced_at)
                >= chrono::Duration::seconds(ttl_seconds)
        }
        None => true,
    }
}

fn normalize_cron_schedule(value: &str) -> String {
    let trimmed = value.trim();
    let part_count = trimmed.split_whitespace().count();
    if part_count == 5 {
        format!("0 {trimmed}")
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        bank_sync::{
            provider::ProviderBankAccount, EnableBankingProvider, GoCardlessProvider,
        },
        storage::{
            bank_accounts::{BankAccountDetails, NewBankConnection, ProviderAccount},
            users::NewUser,
        },
        testing::bank::StubBank,
    };
    use serde_json::json;
    use std::path::PathBuf;

    struct TempSqlite {
        storage: Storage,
        path: PathBuf,
    }

    impl Drop for TempSqlite {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm"] {
                let mut file = self.path.clone().into_os_string();
                file.push(suffix);
                let _ = std::fs::remove_file(file);
            }
        }
    }

    async fn temp_storage() -> TempSqlite {
        let path = std::env::temp_dir().join(format!("oxiledger-sync-test-{}.db", Uuid::new_v4()));
        let storage = Storage::connect(&format!("sqlite://{}", path.display()))
            .await
            .unwrap();
        TempSqlite { storage, path }
    }

    async fn create_user(storage: &Storage, name: &str) -> Uuid {
        storage
            .users
            .create(NewUser {
                username: name.to_string(),
                email: format!("{name}@example.com"),
                password_hash: Some("hash".to_string()),
                oidc: None,
            })
            .await
            .unwrap()
    }

    async fn create_connected_account(
        storage: &Storage,
        user_id: Uuid,
        provider_id: &str,
    ) -> Uuid {
        let connection_id = storage
            .bank_accounts
            .create_connection(NewBankConnection {
                user_id,
                provider_id: provider_id.to_string(),
                provider_session_id: format!("session-{}", Uuid::new_v4()),
                aspsp_name: Some("Test Bank".to_string()),
                aspsp_country: Some("SE".to_string()),
                access_valid_until: Utc::now() + chrono::Duration::days(90),
                provider_accounts: vec![ProviderBankAccount {
                    uid: "uid-1".to_string(),
                    name: Some("Checking".to_string()),
                    iban: None,
                    currency: "SEK".to_string(),
                }],
                source_bank_account_id: None,
            })
            .await
            .unwrap();

        storage
            .bank_accounts
            .map_provider_account(
                user_id,
                connection_id,
                ProviderAccount {
                    uid: "uid-1".to_string(),
                    name: Some("Checking".to_string()),
                    iban: None,
                    currency: "SEK".to_string(),
                },
                None,
            )
            .await
            .unwrap()
    }

    fn mapping(connection_id: Uuid, session_id: &str, uid: &str) -> SyncMappingKey {
        SyncMappingKey {
            connection_id,
            provider_session_id: session_id.to_string(),
            provider_account_uid: uid.to_string(),
        }
    }

    #[test]
    fn retry_cooldown_prevents_repeated_lazy_syncs_when_cursor_is_held() {
        let account_id = Uuid::new_v4();
        let active_mapping = mapping(Uuid::new_v4(), "session-1", "uid-1");
        let settings = BankSyncSettings {
            mode: BankSyncMode::Lazy,
            ttl_seconds: Some(300),
            schedule: None,
        };

        assert!(settings.should_lazy_sync(effective_sync_timestamp(
            account_id,
            Some(&active_mapping),
            None,
        )));

        let now = Utc::now();
        record_sync_attempt(
            account_id,
            active_mapping.clone(),
            now,
            SyncAttemptOutcome::Succeeded { rejected_count: 0 },
        );
        assert!(!settings.should_lazy_sync(effective_sync_timestamp(
            account_id,
            Some(&active_mapping),
            None,
        )));

        let old_cursor = now - chrono::Duration::hours(2);
        assert!(!settings.should_lazy_sync(effective_sync_timestamp(
            account_id,
            Some(&active_mapping),
            Some(old_cursor),
        )));

        record_sync_attempt(
            account_id,
            active_mapping.clone(),
            now - chrono::Duration::seconds(301),
            SyncAttemptOutcome::Succeeded { rejected_count: 0 },
        );
        assert!(settings.should_lazy_sync(effective_sync_timestamp(
            account_id,
            Some(&active_mapping),
            Some(old_cursor),
        )));
    }

    #[test]
    fn retry_cooldown_does_not_carry_across_mapping_changes_or_clear() {
        let account_id = Uuid::new_v4();
        let old_mapping = mapping(Uuid::new_v4(), "session-old", "uid-1");
        let new_mapping = mapping(Uuid::new_v4(), "session-new", "uid-1");
        let settings = BankSyncSettings {
            mode: BankSyncMode::Lazy,
            ttl_seconds: Some(300),
            schedule: None,
        };

        record_sync_attempt(
            account_id,
            old_mapping.clone(),
            Utc::now(),
            SyncAttemptOutcome::Succeeded { rejected_count: 0 },
        );
        assert!(!settings.should_lazy_sync(effective_sync_timestamp(
            account_id,
            Some(&old_mapping),
            None,
        )));
        assert!(settings.should_lazy_sync(effective_sync_timestamp(
            account_id,
            Some(&new_mapping),
            None,
        )));

        clear_sync_attempt(account_id);
        assert!(settings.should_lazy_sync(effective_sync_timestamp(
            account_id,
            Some(&old_mapping),
            None,
        )));
    }

    #[tokio::test]
    async fn sync_all_only_attempts_the_users_connected_accounts_and_continues_after_errors() {
        let db = temp_storage().await;
        let storage = &db.storage;
        let user = create_user(storage, "alice").await;
        let other = create_user(storage, "bob").await;
        create_connected_account(storage, other, "other_bank").await;
        storage
            .bank_accounts
            .create_manual(
                user,
                BankAccountDetails {
                    name: "Cash".to_string(),
                    iban: None,
                    currency: "SEK".to_string(),
                    assignment: None,
                },
            )
            .await
            .unwrap();
        assert!(sync_all_for_user(storage, user).await.unwrap().is_empty());

        let first = create_connected_account(storage, user, "first_bank").await;
        let second = create_connected_account(storage, user, "second_bank").await;
        let results = sync_all_for_user(storage, user).await.unwrap();
        assert_eq!(results.len(), 2);
        for (id, provider) in [(first, "first_bank"), (second, "second_bank")] {
            let outcome = results.iter().find(|outcome| outcome.id == id).unwrap();
            assert!(outcome
                .result
                .as_ref()
                .is_err_and(|err| err.contains(provider)));
        }
    }

    #[tokio::test]
    async fn lazy_sync_state_honors_configured_sync_mode_and_lock() {
        let db = temp_storage().await;
        let user_id = create_user(&db.storage, "alice").await;
        let other_user_id = create_user(&db.storage, "bob").await;
        let connected_id = create_connected_account(&db.storage, user_id, "enable_banking").await;
        let manual_id = db
            .storage
            .bank_accounts
            .create_manual(
                user_id,
                BankAccountDetails {
                    name: "Cash".to_string(),
                    iban: None,
                    currency: "SEK".to_string(),
                    assignment: None,
                },
            )
            .await
            .unwrap();

        let off = BankSyncSettings {
            mode: BankSyncMode::Off,
            ttl_seconds: Some(300),
            schedule: None,
        };
        let background = BankSyncSettings {
            mode: BankSyncMode::Background,
            ttl_seconds: Some(300),
            schedule: Some("0 0 * * * *".to_string()),
        };
        let lazy_no_ttl = BankSyncSettings {
            mode: BankSyncMode::Lazy,
            ttl_seconds: None,
            schedule: None,
        };
        let lazy = BankSyncSettings {
            mode: BankSyncMode::Lazy,
            ttl_seconds: Some(300),
            schedule: None,
        };

        assert_eq!(
            lazy_sync_state_with_settings(&db.storage, user_id, connected_id, &off)
                .await
                .unwrap(),
            LazySyncState::Idle
        );
        assert_eq!(
            lazy_sync_state_with_settings(&db.storage, user_id, connected_id, &background)
                .await
                .unwrap(),
            LazySyncState::Idle
        );
        assert_eq!(
            lazy_sync_state_with_settings(&db.storage, user_id, connected_id, &lazy_no_ttl)
                .await
                .unwrap(),
            LazySyncState::Idle
        );
        assert_eq!(
            lazy_sync_state_with_settings(&db.storage, user_id, manual_id, &lazy)
                .await
                .unwrap(),
            LazySyncState::Idle
        );
        assert_eq!(
            lazy_sync_state_with_settings(&db.storage, user_id, connected_id, &lazy)
                .await
                .unwrap(),
            LazySyncState::Stale
        );

        let lock = account_sync_lock(connected_id);
        let guard = lock.lock().await;
        assert_eq!(
            lazy_sync_state_with_settings(&db.storage, user_id, connected_id, &background)
                .await
                .unwrap(),
            LazySyncState::InProgress
        );
        assert!(
            lazy_sync_state_with_settings(&db.storage, other_user_id, connected_id, &background)
                .await
                .is_err()
        );
        drop(guard);
    }

    #[tokio::test]
    async fn failed_lazy_sync_records_attempt_cooldown_and_waiter_refreshes_without_resync() {
        let db = temp_storage().await;
        let user_id = create_user(&db.storage, "carol").await;
        let account_id = create_connected_account(&db.storage, user_id, "unknown_provider").await;

        let off = BankSyncSettings {
            mode: BankSyncMode::Off,
            ttl_seconds: Some(300),
            schedule: None,
        };
        assert_eq!(
            maybe_lazy_sync_with_settings(&db.storage, user_id, account_id, &off)
                .await
                .unwrap(),
            LazySyncOutcome::Skipped
        );

        let lazy = BankSyncSettings {
            mode: BankSyncMode::Lazy,
            ttl_seconds: Some(300),
            schedule: None,
        };
        assert!(
            maybe_lazy_sync_with_settings(&db.storage, user_id, account_id, &lazy)
                .await
                .is_err()
        );
        assert_eq!(
            lazy_sync_state_with_settings(&db.storage, user_id, account_id, &lazy)
                .await
                .unwrap(),
            LazySyncState::Idle
        );
        assert_eq!(
            maybe_lazy_sync_with_settings(&db.storage, user_id, account_id, &lazy)
                .await
                .unwrap(),
            LazySyncOutcome::Skipped
        );

        let lock = account_sync_lock(account_id);
        let guard = lock.lock().await;
        let storage = db.storage.clone();
        let waiter_settings = lazy.clone();
        let waiter = tokio::spawn(async move {
            maybe_lazy_sync_with_settings(&storage, user_id, account_id, &waiter_settings).await
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!waiter.is_finished());
        drop(guard);

        assert!(matches!(
            waiter.await.unwrap().unwrap(),
            LazySyncOutcome::FailedElsewhere(err) if err.contains("unknown_provider")
        ));

        let record = load_syncable_bank_account(&db.storage, account_id, Some(user_id))
            .await
            .unwrap()
            .unwrap();
        let active_mapping = sync_mapping_key(&record).unwrap();
        record_sync_attempt(
            account_id,
            active_mapping,
            Utc::now(),
            SyncAttemptOutcome::Succeeded { rejected_count: 2 },
        );
        let guard = lock.lock().await;
        let storage = db.storage.clone();
        let waiter = tokio::spawn(async move {
            maybe_lazy_sync_with_settings(&storage, user_id, account_id, &lazy).await
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!waiter.is_finished());
        drop(guard);

        assert_eq!(
            waiter.await.unwrap().unwrap(),
            LazySyncOutcome::RefreshedElsewhere { rejected_count: 2 }
        );
    }

    struct SyncedAccount {
        db: TempSqlite,
        bank: StubBank,
        provider: AnyBankSyncProvider,
        user_id: Uuid,
        id: Uuid,
    }

    impl SyncedAccount {
        async fn enable_banking() -> Self {
            Self::open("enable_banking", |url| {
                AnyBankSyncProvider::EnableBanking(EnableBankingProvider::for_test(url))
            })
            .await
        }

        async fn gocardless() -> Self {
            Self::open("gocardless", |url| {
                AnyBankSyncProvider::GoCardless(GoCardlessProvider::for_test(url))
            })
            .await
        }

        async fn open(
            provider_id: &str,
            provider: impl FnOnce(&str) -> AnyBankSyncProvider,
        ) -> Self {
            let db = temp_storage().await;
            let bank = StubBank::open().await;
            let user_id = create_user(&db.storage, "dana").await;
            let id = create_connected_account(&db.storage, user_id, provider_id).await;
            Self {
                provider: provider(&bank.base_url),
                db,
                bank,
                user_id,
                id,
            }
        }

        async fn record(&self) -> SyncableBankAccount {
            load_syncable_bank_account(&self.db.storage, self.id, Some(self.user_id))
                .await
                .unwrap()
                .unwrap()
        }

        async fn sync(&self) -> Result<SyncResult, String> {
            let record = self.record().await;
            perform_bank_account_sync(
                &self.db.storage,
                record.user_id,
                record.id,
                &record.currency,
                record.last_synced_at,
                &self.provider,
                &record.session.unwrap().provider_session_id,
                &record.provider_account_uid.unwrap(),
            )
            .await
        }

        async fn descriptions(&self) -> Vec<String> {
            let mut descriptions: Vec<String> = self
                .db
                .storage
                .bank_transactions
                .list_pending(self.user_id, self.id)
                .await
                .unwrap()
                .into_iter()
                .map(|transaction| transaction.description)
                .collect();
            descriptions.sort();
            descriptions
        }
    }

    fn days_ago(days: i64) -> String {
        (Utc::now().date_naive() - chrono::Duration::days(days)).to_string()
    }

    fn purchase(date: String, text: &str, ids: serde_json::Value) -> serde_json::Value {
        let mut transaction = json!({
            "booking_date": date,
            "credit_debit_indicator": "DBIT",
            "transaction_amount": { "amount": "39.00", "currency": "SEK" },
            "remittance_information": [text],
        });
        transaction
            .as_object_mut()
            .unwrap()
            .extend(ids.as_object().unwrap().clone());
        transaction
    }

    fn gocardless_purchase(date: String, text: &str) -> serde_json::Value {
        json!({
            "bookingDate": date,
            "transactionAmount": { "amount": "-39.00", "currency": "SEK" },
            "remittanceInformationUnstructured": text,
        })
    }

    #[tokio::test]
    async fn every_page_is_imported_including_those_behind_an_empty_page() {
        let account = SyncedAccount::enable_banking().await;
        account.bank.page_size(2);
        account.bank.empty_pages_first(1);
        account.bank.booked(
            (0..5)
                .map(|i| {
                    let reference = json!({ "entry_reference": format!("ref-{i}") });
                    purchase(days_ago(i), &format!("Purchase {i}"), reference)
                })
                .collect(),
        );

        assert_eq!(account.sync().await.unwrap().new_count, 5);
        assert_eq!(account.descriptions().await.len(), 5);

        let mut requests = account.bank.requests();
        assert_eq!(requests.len(), 4);
        assert_eq!(requests[0].get("continuation_key"), None);
        for request in &mut requests[1..] {
            assert!(request.remove("continuation_key").is_some());
        }
        assert!(requests.iter().all(|request| request == &requests[0]));
    }

    #[tokio::test]
    async fn a_sync_that_fails_between_pages_is_repeated_in_full() {
        let account = SyncedAccount::enable_banking().await;
        account.bank.page_size(1);
        account.bank.fail_request(2);
        account.bank.booked(vec![
            purchase(days_ago(1), "New", json!({ "entry_reference": "b" })),
            purchase(days_ago(40), "Old", json!({ "entry_reference": "a" })),
        ]);

        assert!(account.sync().await.is_err());
        assert_eq!(account.record().await.last_synced_at, None);

        assert_eq!(account.sync().await.unwrap().new_count, 2);
        assert_eq!(account.descriptions().await, ["New", "Old"]);
    }

    #[tokio::test]
    async fn a_changed_transaction_id_does_not_import_the_transaction_again() {
        let account = SyncedAccount::enable_banking().await;
        for ids in [
            json!({ "transaction_id": "first", "entry_reference": "ref" }),
            json!({ "transaction_id": "second", "entry_reference": "ref" }),
        ] {
            account.bank.booked(vec![purchase(days_ago(0), "Bus", ids)]);
            account.sync().await.unwrap();
        }
        assert_eq!(account.descriptions().await, ["Bus"]);

        let account = SyncedAccount::enable_banking().await;
        for id in ["first", "second"] {
            let ids = json!({ "transaction_id": id });
            account.bank.booked(vec![purchase(days_ago(0), "Bus", ids)]);
            account.sync().await.unwrap();
        }
        assert_eq!(account.descriptions().await, ["Bus"]);
    }

    #[tokio::test]
    async fn transactions_without_ids_are_kept_when_newer_ones_are_listed_first() {
        let account = SyncedAccount::enable_banking().await;
        let bus = || purchase(days_ago(0), "Bus", json!({}));
        let coffee = || purchase(days_ago(0), "Coffee", json!({}));

        account.bank.booked(vec![bus()]);
        account.sync().await.unwrap();
        account.bank.booked(vec![coffee(), bus(), bus()]);
        let second = account.sync().await.unwrap();
        account.sync().await.unwrap();

        assert_eq!((second.new_count, second.skipped_count), (2, 1));
        assert_eq!(account.descriptions().await, ["Bus", "Bus", "Coffee"]);
    }

    #[tokio::test]
    async fn gocardless_transactions_without_ids_are_kept_when_newer_ones_are_listed_first() {
        let account = SyncedAccount::gocardless().await;
        let bus = || gocardless_purchase(days_ago(0), "Bus");
        let coffee = || gocardless_purchase(days_ago(0), "Coffee");

        account.bank.booked(vec![bus()]);
        account.sync().await.unwrap();
        account.bank.booked(vec![coffee(), bus(), bus()]);
        account.sync().await.unwrap();

        assert_eq!(account.descriptions().await, ["Bus", "Bus", "Coffee"]);
    }

    #[tokio::test]
    async fn transactions_published_after_their_booking_date_are_imported() {
        let account = SyncedAccount::enable_banking().await;
        let on_time = purchase(days_ago(1), "On time", json!({ "entry_reference": "a" }));
        let late = purchase(days_ago(7), "Late", json!({ "entry_reference": "b" }));

        account.bank.booked(vec![on_time.clone()]);
        account.sync().await.unwrap();
        account.bank.booked(vec![on_time, late]);
        account.sync().await.unwrap();

        assert_eq!(account.descriptions().await, ["Late", "On time"]);

        let account = SyncedAccount::gocardless().await;
        account.sync().await.unwrap();
        account.bank.booked(vec![gocardless_purchase(days_ago(7), "Late")]);
        account.sync().await.unwrap();

        assert_eq!(account.descriptions().await, ["Late"]);
    }

    #[tokio::test]
    async fn moved_booking_dates_do_not_import_the_earliest_transactions_again() {
        let account = SyncedAccount::enable_banking().await;
        let booked = |days, text: &str| {
            let reference = json!({ "entry_reference": format!("ref-{text}") });
            purchase(days_ago(days), text, reference)
        };

        account.bank.booked(vec![
            booked(2, "Lunch"),
            booked(9, "Pharmacy"),
            booked(10, "Groceries"),
        ]);
        assert_eq!(account.sync().await.unwrap().new_count, 3);
        assert_eq!(
            account.descriptions().await,
            ["Groceries", "Lunch", "Pharmacy"]
        );

        account.bank.booked(vec![
            booked(2, "Lunch"),
            booked(7, "Pharmacy"),
            booked(8, "Groceries"),
        ]);
        let second = account.sync().await.unwrap();

        assert_eq!(
            account.descriptions().await,
            ["Groceries", "Lunch", "Pharmacy"]
        );
        assert_eq!((second.new_count, second.skipped_count), (0, 3));
    }

    #[test]
    fn the_overlap_does_not_reach_past_the_history_banks_keep_available() {
        let today = NaiveDate::from_ymd_opt(2026, 6, 30).unwrap();
        let synced = |days| today - chrono::Duration::days(days);

        assert_eq!(fetch_from(synced(0), today), synced(14));
        assert_eq!(fetch_from(synced(75), today), synced(89));
        assert_eq!(fetch_from(synced(80), today), synced(89));
        assert_eq!(fetch_from(synced(100), today), synced(100));
    }
}
