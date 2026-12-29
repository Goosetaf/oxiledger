use std::{
    collections::{HashMap, HashSet},
    future::pending,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use tokio::sync::Mutex as AsyncMutex;
use tokio_cron_scheduler::{Job, JobScheduler};
use uuid::Uuid;

use crate::{
    bank_sync::provider::{AspspInfo, ProviderBalance},
    models::{
        bank_sync::SyncResult,
        currency::{Currency, Money},
    },
    storage::{
        bank_accounts::{SyncCandidate, SyncableBankAccount},
        bank_transactions::NewBankTransaction,
        Storage,
    },
};
use dioxus::prelude::ServerFnError;

const DEFAULT_ASPSP_CACHE_TTL_SECONDS: u64 = 60 * 60;
const DEFAULT_BACKGROUND_SCHEDULE: &str = "0 0 * * * *";

#[derive(Clone, Debug, PartialEq, Eq)]
struct SyncMappingKey {
    connection_id: Uuid,
    provider_session_id: String,
    provider_account_uid: String,
}

static ASPSP_CACHE: LazyLock<Mutex<HashMap<String, CachedAspspList>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static ACCOUNT_SYNC_LOCKS: LazyLock<Mutex<HashMap<Uuid, Arc<AsyncMutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static LAST_SYNC_ATTEMPT: LazyLock<Mutex<HashMap<Uuid, (SyncMappingKey, DateTime<Utc>)>>> =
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

pub async fn maybe_lazy_sync_for_user(
    storage: &Storage,
    user_id: Uuid,
    id: Uuid,
) -> Result<(), String> {
    let lock = account_sync_lock(id);
    let _guard = lock.lock().await;

    let settings = BankSyncSettings::from_env();
    if settings.mode != BankSyncMode::Lazy {
        return Ok(());
    }

    let Some(record) = load_syncable_bank_account(storage, id, Some(user_id)).await? else {
        return Err("Bank account not found".to_string());
    };

    let mapping = sync_mapping_key(&record);
    if record.is_manual
        || !settings.should_lazy_sync(effective_sync_timestamp(
            record.id,
            mapping.as_ref(),
            record.last_synced_at,
        ))
    {
        return Ok(());
    }

    sync_bank_account_record(storage, record, true).await?;
    Ok(())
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

    let provider = crate::bank_sync::get_provider(&provider_id)
        .await
        .map_err(|err| err.to_string())?;

    let since = record.last_synced_at.map(|dt| dt.date_naive());
    let transactions = provider
        .fetch_transactions(&provider_session_id, &provider_account_uid, since)
        .await
        .map_err(|err| err.to_string())?;
    let balances = provider
        .get_balances(&provider_session_id, &provider_account_uid)
        .await
        .map_err(|err| err.to_string())?;

    let mut currency_cache = HashMap::new();
    let balance = match preferred_balance(&balances, &record.currency) {
        Some(amount) => {
            let balance =
                match resolve_currency(storage, &mut currency_cache, &record.currency).await? {
                    Some(currency) => currency.money(amount),
                    None => Money::from_decimal(amount, &record.currency),
                };
            match balance {
                Ok(money) => Some(money),
                Err(err) => {
                    eprintln!(
                        "[bank-sync] Clearing cached balance for account {}: out-of-range balance ({err})",
                        record.id
                    );
                    None
                }
            }
        }
        None => {
            if !balances.is_empty() {
                eprintln!(
                    "[bank-sync] Clearing cached balance for account {}: no provider balance matched currency {}",
                    record.id, record.currency
                );
            }
            None
        }
    };

    let mut mapped = Vec::with_capacity(transactions.len());
    let mut rejected_count = 0u32;
    for txn in transactions {
        let Some(currency) = resolve_currency(storage, &mut currency_cache, &txn.currency).await?
        else {
            eprintln!(
                "[bank-sync] Skipping transaction {} for account {}: unknown currency '{}'",
                txn.external_id, record.id, txn.currency
            );
            rejected_count += 1;
            continue;
        };
        let amount = match currency.money(txn.amount) {
            Ok(money) => money,
            Err(err) => {
                eprintln!(
                    "[bank-sync] Skipping transaction {} for account {}: {err}",
                    txn.external_id, record.id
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
            "[bank-sync] Holding sync cursor for account {}: {rejected_count} transaction(s) rejected",
            record.id
        );
    }

    let mut result = storage
        .bank_transactions
        .import(
            record.user_id,
            record.id,
            &record.currency,
            mapped,
            balance,
            rejected_count == 0,
        )
        .await
        .map_err(|err| err.to_string())?;
    record_sync_attempt(record.id, mapping, Utc::now());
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

fn record_sync_attempt(id: Uuid, mapping: SyncMappingKey, at: DateTime<Utc>) {
    if let Ok(mut attempts) = LAST_SYNC_ATTEMPT.lock() {
        attempts.insert(id, (mapping, at));
    }
}

fn last_sync_attempt(id: Uuid, mapping: &SyncMappingKey) -> Option<DateTime<Utc>> {
    LAST_SYNC_ATTEMPT
        .lock()
        .ok()
        .and_then(|attempts| match attempts.get(&id) {
            Some((recorded_mapping, at)) if recorded_mapping == mapping => Some(*at),
            _ => None,
        })
}

fn effective_sync_timestamp(
    id: Uuid,
    mapping: Option<&SyncMappingKey>,
    last_synced_at: Option<DateTime<Utc>>,
) -> Option<DateTime<Utc>> {
    let attempted = mapping.and_then(|mapping| last_sync_attempt(id, mapping));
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
        record_sync_attempt(account_id, active_mapping.clone(), now);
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

        record_sync_attempt(account_id, old_mapping.clone(), Utc::now());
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
}
