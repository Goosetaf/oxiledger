mod properties;

use std::future::Future;

use chrono::{Duration, NaiveDate, Utc};
use uuid::Uuid;

use super::accounts::AccountDraft;
use super::bank_accounts::{
    BankAccountAssignmentTarget, BankAccountDetails, BankAccountUpdate, BankAuthState,
    NewBankConnection, ProviderAccount,
};
use super::bank_transactions::{FetchedTransactions, NewBankTransaction};
use super::diesel_store::test_support;
use super::ledgers::NewLedger;
use super::sessions::OidcState;
use super::transactions::TransactionDraft;
use super::users::{NewUser, OidcIdentity};
use super::{Storage, StorageError};
use crate::bank_sync::provider::ProviderBankAccount;
use crate::models::account::{AccountType, NormalBalance};
use crate::models::currency::{Money, DEFAULT_CURRENCY};
use crate::models::ledger::{LedgerKind, LedgerRole, LedgerSummary};
use crate::models::transaction::{EntryType, JournalEntryInput};
use crate::navigation::Destination;
use crate::preferences::Preferences;
use crate::server::auth::LedgerAccess;

async fn on_each_database<F, Fut>(test: F)
where
    F: Fn(Storage) -> Fut,
    Fut: Future<Output = ()>,
{
    let sqlite = test_support::sqlite().await;
    test(sqlite.storage.clone()).await;

    if let Some(postgres) = test_support::postgres().await {
        test(postgres.storage.clone()).await;
    }
}

fn eur(value: &str) -> Money {
    Money::parse(value, "EUR").unwrap()
}

pub(super) fn day(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, day).unwrap()
}

fn password_user(name: &str) -> NewUser {
    NewUser {
        username: name.to_string(),
        email: format!("{name}@example.com"),
        password_hash: Some("hash".to_string()),
        oidc: None,
    }
}

async fn user(storage: &Storage, name: &str) -> Uuid {
    storage.users.create(password_user(name)).await.unwrap()
}

async fn personal_ledger(storage: &Storage, user_id: Uuid) -> Uuid {
    storage
        .ledgers
        .list_for_user(user_id, false)
        .await
        .unwrap()
        .into_iter()
        .find(|ledger| ledger.kind == LedgerKind::Personal)
        .unwrap()
        .id
}

pub(super) async fn user_ledger(storage: &Storage, name: &str) -> (Uuid, Uuid) {
    let id = user(storage, name).await;
    (id, personal_ledger(storage, id).await)
}

async fn shared_ledger(storage: &Storage, owner: Uuid, name: &str, currency: &str) -> LedgerSummary {
    storage
        .ledgers
        .create(
            owner,
            NewLedger {
                name: name.to_string(),
                kind: LedgerKind::Shared,
                base_currency: currency.to_string(),
            },
        )
        .await
        .unwrap()
}

async fn role_of(storage: &Storage, user_id: Uuid, ledger_id: Uuid) -> Option<LedgerRole> {
    storage
        .ledgers
        .find_summary(user_id, ledger_id)
        .await
        .unwrap()
        .map(|s| s.role)
}

fn assign(ledger_id: Uuid, internal_account_id: Uuid) -> BankAccountAssignmentTarget {
    BankAccountAssignmentTarget {
        ledger_id,
        internal_account_id,
    }
}

fn account_draft(name: &str, code: Option<&str>, account_type: AccountType) -> AccountDraft {
    AccountDraft {
        name: name.to_string(),
        code: code.map(str::to_string),
        account_type,
        normal_balance: account_type.default_normal_balance(),
        description: None,
    }
}

pub(super) async fn account(storage: &Storage, ledger_id: Uuid, name: &str, kind: AccountType) -> Uuid {
    storage
        .accounts
        .create(ledger_id, account_draft(name, None, kind))
        .await
        .unwrap()
        .id
}

pub(super) fn entry(account_id: Uuid, entry_type: EntryType, amount: &str) -> JournalEntryInput {
    JournalEntryInput {
        account_id,
        entry_type,
        amount: eur(amount),
        original: None,
        memo: None,
        bank_transaction_id: None,
    }
}

fn linked_entry(
    account_id: Uuid,
    entry_type: EntryType,
    amount: &str,
    bank_transaction_id: Uuid,
) -> JournalEntryInput {
    JournalEntryInput {
        bank_transaction_id: Some(bank_transaction_id),
        ..entry(account_id, entry_type, amount)
    }
}

pub(super) fn draft(date: NaiveDate, description: &str, entries: Vec<JournalEntryInput>) -> TransactionDraft {
    TransactionDraft {
        date,
        description: description.to_string(),
        reference: None,
        entries,
    }
}

fn bank_details(
    name: &str,
    assignment: Option<BankAccountAssignmentTarget>,
) -> BankAccountDetails {
    BankAccountDetails {
        name: name.to_string(),
        iban: None,
        currency: "EUR".to_string(),
        assignment,
    }
}

fn bank_transaction(external_id: &str, date: NaiveDate, amount: &str) -> NewBankTransaction {
    NewBankTransaction {
        external_id: Some(external_id.to_string()),
        date,
        amount: eur(amount),
        original: None,
        description: format!("Payment {external_id}"),
        reference: None,
    }
}

fn provider_account(uid: &str, name: Option<&str>) -> ProviderAccount {
    ProviderAccount {
        uid: uid.to_string(),
        name: name.map(str::to_string),
        iban: None,
        currency: "SEK".to_string(),
    }
}

async fn connection(storage: &Storage, user_id: Uuid, source: Option<Uuid>) -> Uuid {
    storage
        .bank_accounts
        .create_connection(NewBankConnection {
            user_id,
            provider_id: "enable_banking".to_string(),
            provider_session_id: "session-1".to_string(),
            aspsp_name: Some("Nordea".to_string()),
            aspsp_country: Some("SE".to_string()),
            access_valid_until: Utc::now() + Duration::days(90),
            provider_accounts: vec![ProviderBankAccount {
                uid: "uid-1".to_string(),
                name: Some("Salary".to_string()),
                iban: None,
                currency: "SEK".to_string(),
            }],
            source_bank_account_id: source,
        })
        .await
        .unwrap()
}

async fn pending_bank_transaction(
    storage: &Storage,
    user_id: Uuid,
    assignment: Option<BankAccountAssignmentTarget>,
    amount: &str,
) -> (Uuid, Uuid) {
    let bank_account_id = storage
        .bank_accounts
        .create_manual(user_id, bank_details("Checking", assignment))
        .await
        .unwrap();
    storage
        .bank_transactions
        .create(
            user_id,
            bank_account_id,
            bank_transaction(&Uuid::new_v4().to_string(), day(5), amount),
        )
        .await
        .unwrap();
    let pending = storage
        .bank_transactions
        .list_pending(user_id, bank_account_id)
        .await
        .unwrap();
    (bank_account_id, pending[0].id)
}

async fn status_of(storage: &Storage, user_id: Uuid, bank_account_id: Uuid, id: Uuid) -> String {
    storage
        .bank_transactions
        .list_overview(user_id, bank_account_id)
        .await
        .unwrap()
        .into_iter()
        .find(|transaction| transaction.id == id)
        .unwrap()
        .status
}

#[tokio::test]
async fn only_one_first_user_can_be_created() {
    on_each_database(|storage| async move {
        assert!(!storage.users.any_exist().await.unwrap());

        let attempts = (0..8).map(|n| {
            let storage = storage.clone();
            tokio::spawn(async move {
                storage
                    .users
                    .create_first(password_user(&format!("first{n}")))
                    .await
                    .unwrap()
            })
        });

        let mut created = 0;
        for attempt in attempts.collect::<Vec<_>>() {
            if attempt.await.unwrap().is_some() {
                created += 1;
            }
        }

        assert_eq!(created, 1);
        assert!(storage.users.any_exist().await.unwrap());
    })
    .await;
}

#[tokio::test]
async fn users_are_found_by_username_and_names_stay_unique() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;

        let credentials = storage
            .users
            .find_credentials("ada")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(credentials.id, id);
        assert_eq!(credentials.password_hash.as_deref(), Some("hash"));
        assert!(storage
            .users
            .find_credentials("bob")
            .await
            .unwrap()
            .is_none());

        assert!(storage
            .users
            .is_taken("ada", "other@example.com")
            .await
            .unwrap());
        assert!(storage
            .users
            .is_taken("other", "ada@example.com")
            .await
            .unwrap());
        assert!(!storage
            .users
            .is_taken("other", "other@example.com")
            .await
            .unwrap());

        let duplicate = storage.users.create(password_user("ada")).await;
        assert!(matches!(duplicate, Err(StorageError::UniqueViolation(_))));
    })
    .await;
}

#[tokio::test]
async fn preferences_are_saved_per_user() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;

        let current = storage.users.find_current(id).await.unwrap().unwrap();
        assert_eq!(current.username, "ada");
        assert_eq!(current.preferences, Preferences::default());

        let mut preferences = Preferences::default();
        preferences.navigation.move_later(Destination::Dashboard);
        storage
            .users
            .save_preferences(id, &preferences)
            .await
            .unwrap();

        let current = storage.users.find_current(id).await.unwrap().unwrap();
        assert_eq!(current.preferences, preferences);
        assert!(storage
            .users
            .find_current(Uuid::new_v4())
            .await
            .unwrap()
            .is_none());
    })
    .await;
}

#[tokio::test]
async fn an_oidc_identity_maps_to_one_user_whose_email_is_refreshed() {
    on_each_database(|storage| async move {
        let identity = OidcIdentity {
            provider: "1".to_string(),
            subject: "subject-1".to_string(),
        };
        assert!(!storage.users.has_oidc_identity(&identity).await.unwrap());

        let id = storage
            .users
            .upsert_oidc("ada", "old@example.com", &identity)
            .await
            .unwrap();
        assert!(storage.users.has_oidc_identity(&identity).await.unwrap());

        let again = storage
            .users
            .upsert_oidc("renamed", "new@example.com", &identity)
            .await
            .unwrap();
        assert_eq!(again, id);
        assert!(storage
            .users
            .is_taken("-", "new@example.com")
            .await
            .unwrap());
        assert!(!storage
            .users
            .is_taken("-", "old@example.com")
            .await
            .unwrap());
        assert!(!storage.users.is_taken("renamed", "-").await.unwrap());

        let other_identity = OidcIdentity {
            provider: "1".to_string(),
            subject: "subject-2".to_string(),
        };
        let clash = storage
            .users
            .upsert_oidc("ada", "third@example.com", &other_identity)
            .await;
        assert!(matches!(clash, Err(StorageError::UniqueViolation(_))));
    })
    .await;
}

#[tokio::test]
async fn sessions_resolve_to_their_user_until_they_expire_or_are_deleted() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let sessions = &storage.sessions;

        sessions
            .create(id, "live", Utc::now() + Duration::days(1))
            .await
            .unwrap();
        sessions
            .create(id, "expired", Utc::now() - Duration::seconds(1))
            .await
            .unwrap();

        assert_eq!(sessions.find_active_user("live").await.unwrap(), Some(id));
        assert_eq!(sessions.find_active_user("expired").await.unwrap(), None);
        assert_eq!(sessions.find_active_user("unknown").await.unwrap(), None);

        sessions.delete("live").await.unwrap();
        assert_eq!(sessions.find_active_user("live").await.unwrap(), None);
    })
    .await;
}

#[tokio::test]
async fn an_oidc_state_can_be_consumed_once_and_only_before_it_expires() {
    on_each_database(|storage| async move {
        let state = |csrf_token: &str, expires_in: Duration| OidcState {
            provider_id: "1".to_string(),
            csrf_token: csrf_token.to_string(),
            pkce_verifier: "verifier".to_string(),
            nonce: "nonce".to_string(),
            expires_at: Utc::now() + expires_in,
        };
        let sessions = &storage.sessions;

        sessions
            .create_oidc_state(state("live", Duration::minutes(10)))
            .await
            .unwrap();
        sessions
            .create_oidc_state(state("expired", Duration::seconds(-1)))
            .await
            .unwrap();

        let consumed = sessions.consume_oidc_state("live").await.unwrap().unwrap();
        assert_eq!(consumed.provider_id, "1");
        assert_eq!(consumed.pkce_verifier, "verifier");
        assert_eq!(consumed.nonce, "nonce");

        assert!(sessions.consume_oidc_state("live").await.unwrap().is_none());
        assert!(sessions
            .consume_oidc_state("expired")
            .await
            .unwrap()
            .is_none());
    })
    .await;
}

#[tokio::test]
async fn accounts_are_listed_by_type_then_code_then_name() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let other = user(&storage, "bob").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let other_ledger = personal_ledger(&storage, other).await;
        let accounts = &storage.accounts;

        for (name, code, kind) in [
            ("Groceries", Some("5000"), AccountType::Expense),
            ("Salary", Some("4000"), AccountType::Revenue),
            ("Savings", Some("1100"), AccountType::Asset),
            ("Cash", Some("1000"), AccountType::Asset),
            ("Loan", None, AccountType::Liability),
            ("Opening balance", None, AccountType::Equity),
        ] {
            accounts
                .create(ledger_id, account_draft(name, code, kind))
                .await
                .unwrap();
        }
        accounts
            .create(
                other_ledger,
                account_draft("Not mine", None, AccountType::Asset),
            )
            .await
            .unwrap();

        let names = |list: Vec<crate::models::account::Account>| {
            list.into_iter()
                .map(|account| account.name)
                .collect::<Vec<_>>()
        };

        let listed = accounts.list(ledger_id).await.unwrap();
        assert_eq!(listed[0].normal_balance, NormalBalance::Debit);
        assert_eq!(
            names(listed.clone()),
            [
                "Cash",
                "Savings",
                "Loan",
                "Opening balance",
                "Salary",
                "Groceries"
            ]
        );

        assert!(accounts.toggle_active(ledger_id, listed[1].id).await.unwrap());
        assert!(!accounts
            .toggle_active(other_ledger, listed[0].id)
            .await
            .unwrap());
        assert_eq!(
            names(accounts.list_active(ledger_id).await.unwrap()),
            ["Cash", "Loan", "Opening balance", "Salary", "Groceries"]
        );
        assert!(
            !accounts
                .find(ledger_id, listed[1].id)
                .await
                .unwrap()
                .unwrap()
                .is_active
        );
    })
    .await;
}

#[tokio::test]
async fn accounts_can_be_changed_only_by_their_owner_and_codes_stay_unique() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let other = user(&storage, "bob").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let other_ledger = personal_ledger(&storage, other).await;
        let accounts = &storage.accounts;

        let cash = accounts
            .create(
                ledger_id,
                account_draft("Cash", Some("1000"), AccountType::Asset),
            )
            .await
            .unwrap();
        assert!(cash.is_active);
        assert_eq!(
            accounts.find(ledger_id, cash.id).await.unwrap(),
            Some(cash.clone())
        );
        assert_eq!(accounts.find(other_ledger, cash.id).await.unwrap(), None);

        let duplicate = accounts
            .create(
                ledger_id,
                account_draft("Wallet", Some("1000"), AccountType::Asset),
            )
            .await;
        assert!(matches!(duplicate, Err(StorageError::UniqueViolation(_))));
        accounts
            .create(
                other_ledger,
                account_draft("Cash", Some("1000"), AccountType::Asset),
            )
            .await
            .unwrap();

        let mut changed = account_draft("Petty cash", None, AccountType::Liability);
        changed.description = Some("Coins".to_string());
        assert!(!accounts
            .update(other_ledger, cash.id, changed.clone())
            .await
            .unwrap());
        assert!(accounts.update(ledger_id, cash.id, changed).await.unwrap());

        let found = accounts.find(ledger_id, cash.id).await.unwrap().unwrap();
        assert_eq!(found.name, "Petty cash");
        assert_eq!(found.code, None);
        assert_eq!(found.account_type, AccountType::Liability);
        assert_eq!(found.normal_balance, NormalBalance::Credit);
        assert_eq!(found.description.as_deref(), Some("Coins"));

        assert!(!accounts.delete(other_ledger, cash.id).await.unwrap());
        assert!(accounts.delete(ledger_id, cash.id).await.unwrap());
        assert_eq!(accounts.find(ledger_id, cash.id).await.unwrap(), None);
    })
    .await;
}

#[tokio::test]
async fn an_account_with_journal_entries_cannot_be_deleted() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let cash = account(&storage, ledger_id, "Cash", AccountType::Asset).await;
        let food = account(&storage, ledger_id, "Food", AccountType::Expense).await;

        storage
            .transactions
            .create(
                ledger_id,
                id,
                draft(
                    day(1),
                    "Lunch",
                    vec![
                        entry(food, EntryType::Debit, "9.50"),
                        entry(cash, EntryType::Credit, "9.50"),
                    ],
                ),
            )
            .await
            .unwrap();

        let deleted = storage.accounts.delete(ledger_id, cash).await;
        assert!(matches!(deleted, Err(StorageError::ForeignKeyViolation(_))));
    })
    .await;
}

#[tokio::test]
async fn dashboard_activity_preserves_opening_balances_and_monthly_expenses() {
    on_each_database(|storage| async move {
        let (owner, ledger) = user_ledger(&storage, "ada").await;
        let cash = account(&storage, ledger, "Cash", AccountType::Asset).await;
        let food = account(&storage, ledger, "Food", AccountType::Expense).await;
        let hidden = account(&storage, ledger, "Hidden", AccountType::Asset).await;
        for (date, amount) in [
            (day(1).pred_opt().unwrap(), "100"),
            (day(1), "25"),
            (day(3), "50"),
        ] {
            let entries = vec![
                entry(food, EntryType::Debit, amount),
                entry(cash, EntryType::Credit, amount),
            ];
            storage
                .transactions
                .create(ledger, owner, draft(date, "Lunch", entries))
                .await
                .unwrap();
        }
        let equity = account(&storage, ledger, "Equity", AccountType::Equity).await;
        let opening = draft(
            day(1).pred_opt().unwrap(),
            "Opening balance",
            vec![
                entry(hidden, EntryType::Debit, "100"),
                entry(equity, EntryType::Credit, "100"),
            ],
        );
        storage
            .transactions
            .create(ledger, owner, opening)
            .await
            .unwrap();
        let transfer = draft(
            day(2),
            "Close old account",
            vec![
                entry(cash, EntryType::Debit, "100"),
                entry(hidden, EntryType::Credit, "100"),
            ],
        );
        storage
            .transactions
            .create(ledger, owner, transfer)
            .await
            .unwrap();
        for id in [food, hidden] {
            storage.accounts.toggle_active(ledger, id).await.unwrap();
        }
        let rows = storage
            .accounts
            .monthly_activity(ledger, day(2))
            .await
            .unwrap();
        let activity = |id| {
            rows.iter()
                .filter(|row| row.account_id == Some(id))
                .map(|row| (row.period, row.debits - row.credits))
                .collect::<Vec<_>>()
        };
        let mut cash_rows = activity(cash);
        cash_rows.sort();
        assert_eq!(
            cash_rows,
            [(None, -10000), (Some(day(1)), -2500), (Some(day(2)), 10000)]
        );
        assert!(activity(food).contains(&(Some(day(1)), 2500)));
        let mut closed = activity(hidden);
        closed.sort();
        assert_eq!(closed, [(None, 10000), (Some(day(2)), -10000)]);
        let (_, other) = user_ledger(&storage, "bob").await;
        assert!(storage
            .accounts
            .monthly_activity(other, day(2))
            .await
            .unwrap()
            .is_empty());
    })
    .await;
}

#[tokio::test]
async fn dashboard_recent_limits_transactions_without_truncating_their_entries() {
    on_each_database(|storage| async move {
        let (owner, ledger) = user_ledger(&storage, "ada").await;
        let cash = account(&storage, ledger, "Cash", AccountType::Asset).await;
        let food = account(&storage, ledger, "Food", AccountType::Expense).await;
        for date in (1..=7).map(day) {
            let mut entries = vec![entry(food, EntryType::Debit, "1"); 400];
            entries.push(entry(cash, EntryType::Credit, "400"));
            storage
                .transactions
                .create(ledger, owner, draft(date, "Split", entries))
                .await
                .unwrap();
        }
        let recent = storage.transactions.recent(ledger, day(6)).await.unwrap();
        assert_eq!(
            recent.iter().map(|t| t.date).collect::<Vec<_>>(),
            [6, 5, 4, 3, 2].map(day)
        );
        assert!(recent.iter().all(|t| t.entries.len() == 401));
    })
    .await;
}

#[tokio::test]
async fn balances_are_exact_sums_of_debits_minus_credits() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let cash = account(&storage, ledger_id, "Cash", AccountType::Asset).await;
        let food = account(&storage, ledger_id, "Food", AccountType::Expense).await;
        let unused = account(&storage, ledger_id, "Unused", AccountType::Equity).await;
        let hidden = account(&storage, ledger_id, "Hidden", AccountType::Asset).await;
        storage
            .accounts
            .toggle_active(ledger_id, hidden)
            .await
            .unwrap();

        for amount in ["0.10", "0.20", "1234.56", "9000000000.00"] {
            storage
                .transactions
                .create(
                    ledger_id,
                    id,
                    draft(
                        day(1),
                        "Spend",
                        vec![
                            entry(food, EntryType::Debit, amount),
                            entry(cash, EntryType::Credit, amount),
                        ],
                    ),
                )
                .await
                .unwrap();
        }

        let balances = storage.accounts.balances(ledger_id).await.unwrap();
        let balance_of = |account_id: Uuid| {
            balances
                .iter()
                .find(|balance| balance.account_id == account_id)
                .map(|balance| balance.balance.clone())
        };

        assert_eq!(balance_of(food), Some(eur("9000001234.86")));
        assert_eq!(balance_of(cash), Some(eur("-9000001234.86")));
        assert_eq!(balance_of(unused), Some(Money::zero("EUR")));
        assert_eq!(balance_of(hidden), None);
        assert_eq!(
            balances
                .iter()
                .map(|balance| (balance.account_id, balance.account_type))
                .collect::<Vec<_>>(),
            [
                (cash, AccountType::Asset),
                (unused, AccountType::Equity),
                (food, AccountType::Expense),
            ]
        );

        let all_balances = storage.accounts.all_balances(ledger_id).await.unwrap();
        assert_eq!(
            all_balances
                .iter()
                .map(|row| (row.account.id, row.account.account_type, row.amount))
                .collect::<Vec<_>>(),
            [
                (cash, AccountType::Asset, eur("-9000001234.86").amount),
                (hidden, AccountType::Asset, 0),
                (unused, AccountType::Equity, 0),
                (food, AccountType::Expense, eur("9000001234.86").amount),
            ]
        );

        assert_eq!(
            storage.accounts.balance(ledger_id, food).await.unwrap(),
            eur("9000001234.86").amount
        );
        assert_eq!(storage.accounts.balance(ledger_id, unused).await.unwrap(), 0);
        let stranger = user(&storage, "bob").await;
        let stranger_ledger = personal_ledger(&storage, stranger).await;
        assert_eq!(
            storage
                .accounts
                .balance(stranger_ledger, food)
                .await
                .unwrap(),
            0
        );
    })
    .await;
}

#[tokio::test]
async fn transactions_keep_their_entries_and_list_newest_first() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let other = user(&storage, "bob").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let other_ledger = personal_ledger(&storage, other).await;
        let cash = account(&storage, ledger_id, "Cash", AccountType::Asset).await;
        let food = account(&storage, ledger_id, "Food", AccountType::Expense).await;
        let transactions = &storage.transactions;

        let mut lunch = draft(
            day(1),
            "Lunch",
            vec![
                entry(cash, EntryType::Credit, "12.34"),
                entry(food, EntryType::Debit, "12.34"),
            ],
        );
        lunch.reference = Some("R-1".to_string());
        lunch.entries[0].memo = Some("Card".to_string());
        let lunch_id = transactions.create(ledger_id, id, lunch).await.unwrap();

        let dinner_id = transactions
            .create(
                ledger_id,
                id,
                draft(
                    day(2),
                    "Dinner",
                    vec![
                        entry(food, EntryType::Debit, "30"),
                        entry(cash, EntryType::Credit, "30"),
                    ],
                ),
            )
            .await
            .unwrap();

        let listed = transactions.list(ledger_id).await.unwrap();
        assert_eq!(
            listed
                .iter()
                .map(|transaction| transaction.id)
                .collect::<Vec<_>>(),
            [dinner_id, lunch_id]
        );
        assert!(listed.iter().all(|transaction| {
            transaction.entries.len() == 2
                && transaction.entries[0].entry_type == EntryType::Debit
                && transaction.entries[1].entry_type == EntryType::Credit
        }));
        assert!(transactions.list(other_ledger).await.unwrap().is_empty());

        let found = transactions
            .find(ledger_id, lunch_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.date, day(1));
        assert_eq!(found.description, "Lunch");
        assert_eq!(found.reference.as_deref(), Some("R-1"));
        let credit = found
            .entries
            .iter()
            .find(|entry| entry.entry_type == EntryType::Credit)
            .unwrap();
        assert_eq!(credit.account_id, cash);
        assert_eq!(credit.account_name.as_deref(), Some("Cash"));
        assert_eq!(credit.amount, eur("12.34"));
        assert_eq!(credit.memo.as_deref(), Some("Card"));
        assert!(transactions
            .find(other_ledger, lunch_id)
            .await
            .unwrap()
            .is_none());

        let replacement = draft(
            day(3),
            "Late lunch",
            vec![
                entry(food, EntryType::Debit, "5"),
                entry(food, EntryType::Debit, "6"),
                entry(cash, EntryType::Credit, "11"),
            ],
        );
        assert!(!transactions
            .update(other_ledger, lunch_id, replacement.clone())
            .await
            .unwrap());
        assert!(transactions
            .update(ledger_id, lunch_id, replacement)
            .await
            .unwrap());

        let found = transactions
            .find(ledger_id, lunch_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.date, day(3));
        assert_eq!(found.description, "Late lunch");
        assert_eq!(found.reference, None);
        assert_eq!(found.entries.len(), 3);

        assert!(!transactions.delete(other_ledger, lunch_id).await.unwrap());
        assert!(transactions.delete(ledger_id, lunch_id).await.unwrap());
        assert!(transactions
            .find(ledger_id, lunch_id)
            .await
            .unwrap()
            .is_none());
        assert_eq!(transactions.list(ledger_id).await.unwrap().len(), 1);
    })
    .await;
}

#[tokio::test]
async fn a_bank_transaction_is_linked_while_a_journal_entry_names_it() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let checking = account(&storage, ledger_id, "Checking", AccountType::Asset).await;
        let income = account(&storage, ledger_id, "Income", AccountType::Revenue).await;
        let (bank_account_id, bank_transaction_id) =
            pending_bank_transaction(&storage, id, Some(assign(ledger_id, checking)), "100").await;

        let linking = || {
            draft(
                day(5),
                "Salary",
                vec![
                    linked_entry(checking, EntryType::Debit, "100", bank_transaction_id),
                    entry(income, EntryType::Credit, "100"),
                ],
            )
        };
        let plain = || {
            draft(
                day(5),
                "Salary",
                vec![
                    entry(checking, EntryType::Debit, "100"),
                    entry(income, EntryType::Credit, "100"),
                ],
            )
        };

        let transaction_id = storage
            .transactions
            .create(ledger_id, id, linking())
            .await
            .unwrap();
        assert_eq!(
            status_of(&storage, id, bank_account_id, bank_transaction_id).await,
            "linked"
        );

        let info = storage
            .bank_transactions
            .link_info(ledger_id, vec![bank_transaction_id], None)
            .await
            .unwrap();
        assert_eq!(info.len(), 1);
        assert_eq!(info[0].internal_account_id, Some(checking));
        assert_eq!(info[0].linked_transaction_id, Some(transaction_id));
        assert_eq!(info[0].amount, eur("100"));

        let found = storage
            .transactions
            .find(ledger_id, transaction_id)
            .await
            .unwrap()
            .unwrap();
        assert!(found
            .entries
            .iter()
            .any(|entry| entry.bank_transaction_id == Some(bank_transaction_id)));

        assert!(storage
            .transactions
            .update(ledger_id, transaction_id, linking())
            .await
            .unwrap());
        assert_eq!(
            status_of(&storage, id, bank_account_id, bank_transaction_id).await,
            "linked"
        );

        let taken = storage.transactions.create(ledger_id, id, linking()).await;
        assert!(matches!(taken, Err(StorageError::Conflict(_))));
        assert_eq!(storage.transactions.list(ledger_id).await.unwrap().len(), 1);

        assert!(storage
            .transactions
            .update(ledger_id, transaction_id, plain())
            .await
            .unwrap());
        assert_eq!(
            status_of(&storage, id, bank_account_id, bank_transaction_id).await,
            "pending"
        );

        assert!(storage
            .transactions
            .update(ledger_id, transaction_id, linking())
            .await
            .unwrap());
        assert!(storage
            .transactions
            .delete(ledger_id, transaction_id)
            .await
            .unwrap());
        assert_eq!(
            status_of(&storage, id, bank_account_id, bank_transaction_id).await,
            "pending"
        );
        let info = storage
            .bank_transactions
            .link_info(ledger_id, vec![bank_transaction_id], None)
            .await
            .unwrap();
        assert_eq!(info[0].linked_transaction_id, None);
    })
    .await;
}

#[tokio::test]
async fn another_users_bank_transaction_cannot_be_linked() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let other = user(&storage, "bob").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let other_ledger = personal_ledger(&storage, other).await;
        let checking = account(&storage, ledger_id, "Checking", AccountType::Asset).await;
        let income = account(&storage, ledger_id, "Income", AccountType::Revenue).await;
        let other_checking = account(&storage, other_ledger, "Checking", AccountType::Asset).await;
        let (_, foreign_bank_transaction_id) = pending_bank_transaction(
            &storage,
            other,
            Some(assign(other_ledger, other_checking)),
            "100",
        )
        .await;

        assert!(storage
            .bank_transactions
            .link_info(ledger_id, vec![foreign_bank_transaction_id], None)
            .await
            .unwrap()
            .is_empty());

        let created = storage
            .transactions
            .create(
                ledger_id,
                id,
                draft(
                    day(5),
                    "Salary",
                    vec![
                        linked_entry(
                            checking,
                            EntryType::Debit,
                            "100",
                            foreign_bank_transaction_id,
                        ),
                        entry(income, EntryType::Credit, "100"),
                    ],
                ),
            )
            .await;

        assert!(matches!(created, Err(StorageError::Conflict(_))));
        assert!(storage.transactions.list(ledger_id).await.unwrap().is_empty());
    })
    .await;
}

#[tokio::test]
async fn manual_bank_accounts_can_be_created_changed_and_deleted() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let other = user(&storage, "bob").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let checking = account(&storage, ledger_id, "Checking", AccountType::Asset).await;
        let bank_accounts = &storage.bank_accounts;

        let bank_account_id = bank_accounts
            .create_manual(id, bank_details("Wallet", Some(assign(ledger_id, checking))))
            .await
            .unwrap();

        let found = bank_accounts
            .find(id, bank_account_id)
            .await
            .unwrap()
            .unwrap();
        assert!(found.is_manual);
        assert_eq!(found.name.as_deref(), Some("Wallet"));
        assert_eq!(found.currency, "EUR");
        let assignment = found.assignment.as_ref().unwrap();
        assert_eq!(assignment.ledger_id, ledger_id);
        assert_eq!(assignment.internal_account_id, checking);
        assert_eq!(assignment.internal_account_name, "Checking");
        assert_eq!(found.bank_connection_id, None);
        assert_eq!(found.balance, None);
        assert!(bank_accounts
            .find(other, bank_account_id)
            .await
            .unwrap()
            .is_none());

        let summary = bank_accounts
            .find_summary(id, bank_account_id)
            .await
            .unwrap()
            .unwrap();
        assert!(summary.is_manual);
        assert_eq!(
            summary
                .assignment
                .as_ref()
                .map(|a| a.internal_account_name.as_str()),
            Some("Checking")
        );
        assert_eq!(summary.provider_id, None);
        assert!(bank_accounts
            .find_summary(other, bank_account_id)
            .await
            .unwrap()
            .is_none());

        let changed = BankAccountUpdate {
            name: "Purse".to_string(),
            iban: Some("SE00".to_string()),
            assignment: None,
        };
        assert!(!bank_accounts
            .update(other, bank_account_id, changed.clone())
            .await
            .unwrap());
        assert!(bank_accounts
            .update(id, bank_account_id, changed)
            .await
            .unwrap());

        let found = bank_accounts
            .find(id, bank_account_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.name.as_deref(), Some("Purse"));
        assert_eq!(found.iban.as_deref(), Some("SE00"));
        assert_eq!(found.currency, "EUR");
        assert_eq!(found.assignment, None);

        assert!(!bank_accounts.delete(other, bank_account_id).await.unwrap());
        assert!(bank_accounts.delete(id, bank_account_id).await.unwrap());
        assert!(bank_accounts
            .find(id, bank_account_id)
            .await
            .unwrap()
            .is_none());
    })
    .await;
}

#[tokio::test]
async fn bank_accounts_are_listed_by_bank_name_then_account_name() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let connection_id = connection(&storage, id, None).await;
        let bank_accounts = &storage.bank_accounts;

        bank_accounts
            .create_manual(id, bank_details("Zebra", None))
            .await
            .unwrap();
        bank_accounts
            .create_manual(id, bank_details("Alpha", None))
            .await
            .unwrap();
        bank_accounts
            .map_provider_account(
                id,
                connection_id,
                provider_account("uid-2", Some("Savings")),
                None,
            )
            .await
            .unwrap();
        bank_accounts
            .map_provider_account(
                id,
                connection_id,
                provider_account("uid-1", Some("Card")),
                None,
            )
            .await
            .unwrap();
        bank_accounts
            .map_provider_account(id, connection_id, provider_account("uid-3", None), None)
            .await
            .unwrap();

        let listed = bank_accounts.list(id).await.unwrap();
        let names: Vec<_> = listed
            .iter()
            .map(|account| account.name.as_deref())
            .collect();
        assert_eq!(
            names,
            [
                Some("Alpha"),
                Some("Card"),
                Some("Savings"),
                None,
                Some("Zebra")
            ]
        );
        assert_eq!(listed[1].aspsp_name.as_deref(), Some("Nordea"));
        assert_eq!(listed[1].provider_id.as_deref(), Some("enable_banking"));
        assert!(listed[1].access_valid_until.is_some());
        assert!(!listed[1].is_manual);
    })
    .await;
}

#[tokio::test]
async fn mapping_a_provider_account_twice_updates_the_same_bank_account() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let ledger_id = personal_ledger(&storage, id).await;
        storage
            .ledgers
            .update(ledger_id, None, Some("SEK"))
            .await
            .unwrap();
        let checking = account(&storage, ledger_id, "Checking", AccountType::Asset).await;
        let connection_id = connection(&storage, id, None).await;
        let other_connection_id = connection(&storage, id, None).await;
        let bank_accounts = &storage.bank_accounts;

        let first = bank_accounts
            .map_provider_account(
                id,
                connection_id,
                provider_account("uid-1", Some("Salary")),
                None,
            )
            .await
            .unwrap();
        storage
            .bank_transactions
            .import(
                id,
                first,
                "SEK",
                bank_statement(vec![]),
                Some(Money::parse("10", "SEK").unwrap()),
                true,
            )
            .await
            .unwrap();

        let second = bank_accounts
            .map_provider_account(
                id,
                connection_id,
                provider_account("uid-1", Some("Renamed")),
                Some(assign(ledger_id, checking)),
            )
            .await
            .unwrap();
        assert_eq!(second, first);

        let found = bank_accounts.find(id, first).await.unwrap().unwrap();
        assert_eq!(found.name.as_deref(), Some("Renamed"));
        assert_eq!(
            found.assignment.as_ref().map(|a| a.internal_account_id),
            Some(checking)
        );
        assert_eq!(found.balance, None);
        assert_eq!(found.last_synced_at, None);

        let elsewhere = bank_accounts
            .map_provider_account(
                id,
                other_connection_id,
                provider_account("uid-1", None),
                None,
            )
            .await
            .unwrap();
        assert_ne!(elsewhere, first);

        assert_eq!(
            bank_accounts
                .count_for_connection(connection_id)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            bank_accounts
                .list_for_connection(id, connection_id)
                .await
                .unwrap()[0]
                .id,
            first
        );

        let mut linked = bank_accounts
            .linked_provider_uids(
                id,
                vec!["uid-1".to_string(), "uid-9".to_string()],
                other_connection_id,
            )
            .await
            .unwrap();
        linked.sort();
        assert_eq!(linked, ["uid-1"]);
        bank_accounts.delete(id, first).await.unwrap();
        assert!(bank_accounts
            .linked_provider_uids(id, vec!["uid-1".to_string()], other_connection_id)
            .await
            .unwrap()
            .is_empty());
    })
    .await;
}

#[tokio::test]
async fn mapping_the_same_provider_account_at_once_yields_one_bank_account() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let connection_id = connection(&storage, id, None).await;

        let attempts = (0..8).map(|_| {
            let storage = storage.clone();
            tokio::spawn(async move {
                storage
                    .bank_accounts
                    .map_provider_account(id, connection_id, provider_account("uid-1", None), None)
                    .await
                    .unwrap()
            })
        });

        let mut mapped = Vec::new();
        for attempt in attempts.collect::<Vec<_>>() {
            mapped.push(attempt.await.unwrap());
        }

        assert!(mapped
            .iter()
            .all(|bank_account_id| *bank_account_id == mapped[0]));
        assert_eq!(
            storage
                .bank_accounts
                .count_for_connection(connection_id)
                .await
                .unwrap(),
            1
        );
    })
    .await;
}

#[tokio::test]
async fn a_manual_bank_account_can_be_connected_and_disconnected() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let other = user(&storage, "bob").await;
        let bank_accounts = &storage.bank_accounts;

        let bank_account_id = bank_accounts
            .create_manual(id, bank_details("Wallet", None))
            .await
            .unwrap();
        let connection_id = connection(&storage, id, Some(bank_account_id)).await;

        let details = storage
            .bank_accounts
            .find_connection(id, connection_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(details.source_bank_account_id, Some(bank_account_id));
        assert_eq!(details.provider_accounts.len(), 1);
        assert_eq!(details.provider_accounts[0].uid, "uid-1");
        assert!(storage
            .bank_accounts
            .find_connection(other, connection_id)
            .await
            .unwrap()
            .is_none());

        assert!(bank_accounts
            .list_sync_candidates()
            .await
            .unwrap()
            .is_empty());
        let syncable = bank_accounts
            .find_syncable(bank_account_id, None)
            .await
            .unwrap()
            .unwrap();
        assert!(syncable.is_manual);
        assert_eq!(syncable.session, None);

        assert!(!bank_accounts
            .connect_to_provider(
                other,
                bank_account_id,
                connection_id,
                provider_account("uid-1", None)
            )
            .await
            .unwrap());
        assert!(bank_accounts
            .connect_to_provider(
                id,
                bank_account_id,
                connection_id,
                provider_account("uid-1", None)
            )
            .await
            .unwrap());

        let found = bank_accounts
            .find(id, bank_account_id)
            .await
            .unwrap()
            .unwrap();
        assert!(!found.is_manual);
        assert_eq!(found.name.as_deref(), Some("Wallet"));
        assert_eq!(found.currency, "SEK");
        assert_eq!(found.provider_account_uid.as_deref(), Some("uid-1"));

        let syncable = bank_accounts
            .find_syncable(bank_account_id, Some(id))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(syncable.user_id, id);
        let session = syncable.session.unwrap();
        assert_eq!(session.connection_id, connection_id);
        assert_eq!(session.provider_id, "enable_banking");
        assert_eq!(session.provider_session_id, "session-1");
        assert!(bank_accounts
            .find_syncable(bank_account_id, Some(other))
            .await
            .unwrap()
            .is_none());

        let candidates = bank_accounts.list_sync_candidates().await.unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].id, bank_account_id);
        assert_eq!(candidates[0].last_synced_at, None);
        assert_eq!(candidates[0].connection_id, connection_id);
        assert_eq!(candidates[0].provider_session_id, "session-1");
        assert_eq!(candidates[0].provider_account_uid, "uid-1");

        assert!(bank_accounts
            .disconnect_from_provider(id, bank_account_id)
            .await
            .unwrap());
        let found = bank_accounts
            .find(id, bank_account_id)
            .await
            .unwrap()
            .unwrap();
        assert!(found.is_manual);
        assert_eq!(found.bank_connection_id, None);
        assert_eq!(found.provider_account_uid, None);
        assert_eq!(
            bank_accounts
                .count_for_connection(connection_id)
                .await
                .unwrap(),
            0
        );

        assert!(!storage
            .bank_accounts
            .delete_connection(other, connection_id)
            .await
            .unwrap());
        assert!(storage
            .bank_accounts
            .delete_connection(id, connection_id)
            .await
            .unwrap());
        assert!(storage
            .bank_accounts
            .find_connection(id, connection_id)
            .await
            .unwrap()
            .is_none());
    })
    .await;
}

#[tokio::test]
async fn reconnecting_an_existing_account_preserves_identity_name_and_sync_state() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let ledger_id = personal_ledger(&storage, id).await;
        storage
            .ledgers
            .update(ledger_id, None, Some("SEK"))
            .await
            .unwrap();
        let checking = account(&storage, ledger_id, "Checking", AccountType::Asset).await;
        let old_conn = connection(&storage, id, None).await;
        let new_conn = connection(&storage, id, None).await;
        let bank_accounts = &storage.bank_accounts;

        let bank_account_id = bank_accounts
            .map_provider_account(
                id,
                old_conn,
                ProviderAccount {
                    uid: "old-uid".to_string(),
                    name: Some("Provider Name".to_string()),
                    iban: Some("SE35 5000 0000 0549 1000 0003".to_string()),
                    currency: "SEK".to_string(),
                },
                Some(assign(ledger_id, checking)),
            )
            .await
            .unwrap();
        bank_accounts
            .update(
                id,
                bank_account_id,
                BankAccountUpdate {
                    name: "My Checking".to_string(),
                    iban: Some("SE35 5000 0000 0549 1000 0003".to_string()),
                    assignment: Some(assign(ledger_id, checking)),
                },
            )
            .await
            .unwrap();

        storage
            .bank_transactions
            .import(
                id,
                bank_account_id,
                "SEK",
                bank_statement(vec![NewBankTransaction {
                    external_id: Some("tx-1".to_string()),
                    date: day(4),
                    amount: Money::parse("250", "SEK").unwrap(),
                    original: None,
                    description: "Salary".to_string(),
                    reference: None,
                }]),
                Some(Money::parse("250", "SEK").unwrap()),
                true,
            )
            .await
            .unwrap();
        let before = bank_accounts
            .find(id, bank_account_id)
            .await
            .unwrap()
            .unwrap();
        assert!(before.last_synced_at.is_some());

        assert!(bank_accounts
            .connect_to_provider(
                id,
                bank_account_id,
                new_conn,
                ProviderAccount {
                    uid: "new-uid".to_string(),
                    name: Some("Renamed By Provider".to_string()),
                    iban: None,
                    currency: "SEK".to_string(),
                },
            )
            .await
            .unwrap());

        let after = bank_accounts
            .find(id, bank_account_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(after.bank_connection_id, Some(new_conn));
        assert_eq!(after.provider_account_uid.as_deref(), Some("new-uid"));
        assert_eq!(after.name.as_deref(), Some("My Checking"));
        assert_eq!(after.iban.as_deref(), Some("SE35 5000 0000 0549 1000 0003"));
        assert_eq!(after.balance, before.balance);
        assert_eq!(after.last_synced_at, before.last_synced_at);
        assert_eq!(
            after.assignment.as_ref().map(|a| a.internal_account_id),
            Some(checking)
        );
        assert_eq!(bank_accounts.count_for_connection(old_conn).await.unwrap(), 0);
        assert_eq!(bank_accounts.count_for_connection(new_conn).await.unwrap(), 1);
        assert_eq!(
            storage
                .bank_transactions
                .list_pending(id, bank_account_id)
                .await
                .unwrap()
                .len(),
            1
        );

        let listed = bank_accounts.list(id).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].bank_connection_id, Some(new_conn));
        assert_eq!(listed[0].provider_account_uid.as_deref(), Some("new-uid"));

        bank_accounts
            .set_assignment(id, bank_account_id, None)
            .await
            .unwrap();
        assert!(bank_accounts
            .connect_to_provider(
                id,
                bank_account_id,
                new_conn,
                ProviderAccount {
                    uid: "new-uid".to_string(),
                    name: Some("EUR Name".to_string()),
                    iban: None,
                    currency: "EUR".to_string(),
                },
            )
            .await
            .unwrap());
        let after_currency_change = bank_accounts
            .find(id, bank_account_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(after_currency_change.currency, "EUR");
        assert_eq!(after_currency_change.balance, None);
        assert_eq!(after_currency_change.last_synced_at, None);
    })
    .await;
}

#[tokio::test]
async fn delete_unused_connection_refuses_in_use_connections_and_returns_deleted_session() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let other = user(&storage, "bob").await;
        let conn = connection(&storage, id, None).await;
        let bank_accounts = &storage.bank_accounts;

        let bank_account_id = bank_accounts
            .map_provider_account(id, conn, provider_account("uid-1", Some("Checking")), None)
            .await
            .unwrap();

        assert_eq!(
            bank_accounts
                .delete_unused_connection(other, conn)
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            bank_accounts
                .delete_unused_connection(id, conn)
                .await
                .unwrap(),
            None
        );
        assert!(bank_accounts
            .find_connection(id, conn)
            .await
            .unwrap()
            .is_some());

        bank_accounts
            .disconnect_from_provider(id, bank_account_id)
            .await
            .unwrap();
        let deleted = bank_accounts
            .delete_unused_connection(id, conn)
            .await
            .unwrap()
            .expect("empty connection should be deleted");
        assert_eq!(deleted.connection_id, conn);
        assert_eq!(deleted.provider_id, "enable_banking");
        assert_eq!(deleted.provider_session_id, "session-1");
        assert!(bank_accounts
            .find_connection(id, conn)
            .await
            .unwrap()
            .is_none());

        assert!(!bank_accounts
            .connect_to_provider(id, bank_account_id, conn, provider_account("uid-1", None))
            .await
            .unwrap());
    })
    .await;
}

fn fetched(external_id: Option<&str>, date: u32, text: &str) -> NewBankTransaction {
    NewBankTransaction {
        external_id: external_id.map(str::to_string),
        date: day(date),
        amount: eur("-39"),
        original: None,
        description: text.to_string(),
        reference: None,
    }
}

fn bank_statement(transactions: Vec<NewBankTransaction>) -> FetchedTransactions {
    FetchedTransactions {
        since: day(1),
        transactions,
    }
}

async fn import(
    storage: &Storage,
    user_id: Uuid,
    bank_account_id: Uuid,
    transactions: Vec<NewBankTransaction>,
) -> u32 {
    let fetched = transactions.len() as u32;
    let result = storage
        .bank_transactions
        .import(user_id, bank_account_id, "EUR", bank_statement(transactions), None, true)
        .await
        .unwrap();
    assert_eq!(result.new_count + result.skipped_count, fetched);
    result.new_count
}

#[tokio::test]
async fn transactions_imported_under_older_ids_are_recognized_whatever_their_status() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let checking = account(&storage, ledger_id, "Checking", AccountType::Asset).await;
        let food = account(&storage, ledger_id, "Food", AccountType::Expense).await;
        let old_connection = connection(&storage, id, None).await;
        let new_connection = connection(&storage, id, None).await;
        let provider_account = |uid: &str| ProviderAccount {
            currency: "EUR".to_string(),
            ..provider_account(uid, Some("Main"))
        };
        let bank_account_id = storage
            .bank_accounts
            .map_provider_account(
                id,
                old_connection,
                provider_account("old-uid"),
                Some(assign(ledger_id, checking)),
            )
            .await
            .unwrap();

        let stored = vec![
            fetched(Some("old-uid_0"), 4, "Pending"),
            fetched(Some("old-uid_1"), 4, "Dismissed"),
            fetched(Some("transaction-id"), 4, "Booked"),
        ];
        assert_eq!(import(&storage, id, bank_account_id, stored).await, 3);

        let pending = storage
            .bank_transactions
            .list_pending(id, bank_account_id)
            .await
            .unwrap();
        let id_of = |text: &str| pending.iter().find(|t| t.description == text).unwrap().id;
        assert!(storage
            .bank_transactions
            .dismiss(id, id_of("Dismissed"))
            .await
            .unwrap());
        storage
            .transactions
            .create(
                ledger_id,
                id,
                draft(
                    day(4),
                    "Lunch",
                    vec![
                        linked_entry(checking, EntryType::Credit, "39", id_of("Booked")),
                        entry(food, EntryType::Debit, "39"),
                    ],
                ),
            )
            .await
            .unwrap();
        assert!(storage
            .bank_accounts
            .connect_to_provider(
                id,
                bank_account_id,
                new_connection,
                provider_account("new-uid"),
            )
            .await
            .unwrap());

        let refetched = vec![
            fetched(None, 4, "New"),
            fetched(Some("ref-1"), 4, "Booked"),
            fetched(None, 4, "Dismissed"),
            fetched(Some("ref-2"), 4, "Pending"),
        ];
        assert_eq!(
            import(&storage, id, bank_account_id, refetched.clone()).await,
            1
        );
        assert_eq!(import(&storage, id, bank_account_id, refetched).await, 0);

        for (text, status) in [
            ("Pending", "pending"),
            ("Dismissed", "dismissed"),
            ("Booked", "linked"),
        ] {
            assert_eq!(
                status_of(&storage, id, bank_account_id, id_of(text)).await,
                status
            );
        }
    })
    .await;
}

#[tokio::test]
async fn unreliable_references_neither_hide_nor_repeat_transactions() {
    let scenarios = [
        (
            "one reference is shared by different and by identical transactions",
            vec![fetched(Some("r"), 4, "Bus")],
            vec![
                fetched(Some("r"), 4, "Coffee"),
                fetched(Some("r"), 4, "Bus"),
                fetched(Some("r"), 4, "Bus"),
                fetched(Some("r"), 5, "Bus"),
            ],
            vec![(4, "Coffee"), (4, "Bus"), (5, "Bus")],
        ),
        (
            "references move when an earlier transaction appears",
            vec![fetched(Some("1"), 4, "Bus"), fetched(Some("2"), 4, "Tea")],
            vec![
                fetched(Some("1"), 4, "Coffee"),
                fetched(Some("2"), 4, "Bus"),
                fetched(Some("3"), 4, "Tea"),
            ],
            vec![(4, "Coffee")],
        ),
        (
            "the text of a referenced transaction changes",
            vec![fetched(Some("a"), 4, "Bus"), fetched(Some("b"), 4, "Bus")],
            vec![
                fetched(Some("c"), 4, "Tea"),
                fetched(Some("b"), 4, "Bus ticket"),
                fetched(Some("a"), 4, "Bus"),
            ],
            vec![(4, "Tea")],
        ),
        (
            "the date of a referenced transaction changes",
            vec![fetched(Some("a"), 5, "Bus"), fetched(Some("b"), 4, "Tea")],
            vec![fetched(Some("a"), 6, "Bus"), fetched(Some("b"), 4, "Tea")],
            vec![],
        ),
        (
            "the text of a transaction without a reference changes",
            vec![fetched(None, 4, "Bus"), fetched(None, 4, "Tea")],
            vec![fetched(None, 4, "Tea"), fetched(None, 4, "Bus ticket")],
            vec![],
        ),
        (
            "a changed text cannot be told from a new transaction",
            vec![fetched(None, 4, "Bus"), fetched(None, 4, "Tea")],
            vec![
                fetched(None, 4, "Coffee"),
                fetched(None, 4, "Tea"),
                fetched(None, 4, "Bus ticket"),
            ],
            vec![(4, "Coffee"), (4, "Bus ticket")],
        ),
    ];

    on_each_database(|storage| {
        let scenarios = scenarios.clone();
        async move {
            let id = user(&storage, "ada").await;
            for (scenario, stored, refetched, added) in scenarios {
                let bank_account_id = storage
                    .bank_accounts
                    .create_manual(id, bank_details(scenario, None))
                    .await
                    .unwrap();
                let import = |batch| import(&storage, id, bank_account_id, batch);

                let mut expected: Vec<_> = stored
                    .iter()
                    .map(|transaction| (transaction.date, transaction.description.clone()))
                    .collect();
                let known = stored.len() as u32;
                assert_eq!(import(stored).await, known, "{scenario}");
                assert_eq!(
                    import(refetched.clone()).await,
                    added.len() as u32,
                    "{scenario}"
                );
                assert_eq!(import(refetched).await, 0, "{scenario}");

                expected.extend(
                    added
                        .into_iter()
                        .map(|(date, text): (u32, &str)| (day(date), text.to_string())),
                );
                expected.sort();
                let mut imported: Vec<_> = storage
                    .bank_transactions
                    .list_pending(id, bank_account_id)
                    .await
                    .unwrap()
                    .into_iter()
                    .map(|transaction| (transaction.date, transaction.description))
                    .collect();
                imported.sort();
                assert_eq!(imported, expected, "{scenario}");
            }
        }
    })
    .await;
}

#[tokio::test]
async fn a_reference_reused_after_the_fetched_period_does_not_hide_a_transaction() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let bank_account_id = storage
            .bank_accounts
            .create_manual(id, bank_details("Checking", None))
            .await
            .unwrap();
        let rent = |date| vec![fetched(Some("rent"), date, "Rent")];

        assert_eq!(import(&storage, id, bank_account_id, rent(1)).await, 1);
        let next = FetchedTransactions {
            since: day(10),
            transactions: rent(15),
        };
        let result = storage
            .bank_transactions
            .import(id, bank_account_id, "EUR", next, None, true)
            .await
            .unwrap();
        assert_eq!((result.new_count, result.skipped_count), (1, 0));
    })
    .await;
}

#[tokio::test]
async fn a_bank_auth_state_can_be_consumed_once_by_its_user() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let other = user(&storage, "bob").await;
        let source = storage
            .bank_accounts
            .create_manual(id, bank_details("Wallet", None))
            .await
            .unwrap();
        let bank_accounts = &storage.bank_accounts;

        let state = |state: &str, expires_in: Duration| BankAuthState {
            user_id: id,
            provider_id: "gocardless".to_string(),
            state: state.to_string(),
            aspsp_name: Some("Nordea".to_string()),
            aspsp_country: Some("SE".to_string()),
            provider_reference: Some("requisition".to_string()),
            source_bank_account_id: Some(source),
            expires_at: Utc::now() + expires_in,
        };

        bank_accounts
            .create_auth_state(state("live", Duration::minutes(15)))
            .await
            .unwrap();
        bank_accounts
            .create_auth_state(state("expired", Duration::seconds(-1)))
            .await
            .unwrap();

        assert!(bank_accounts
            .consume_auth_state(other, "live")
            .await
            .unwrap()
            .is_none());
        let consumed = bank_accounts
            .consume_auth_state(id, "live")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(consumed.provider_id, "gocardless");
        assert_eq!(consumed.aspsp_name.as_deref(), Some("Nordea"));
        assert_eq!(consumed.provider_reference.as_deref(), Some("requisition"));
        assert_eq!(consumed.source_bank_account_id, Some(source));

        assert!(bank_accounts
            .consume_auth_state(id, "live")
            .await
            .unwrap()
            .is_none());
        assert!(bank_accounts
            .consume_auth_state(id, "expired")
            .await
            .unwrap()
            .is_none());
    })
    .await;
}

#[tokio::test]
async fn importing_skips_bank_transactions_seen_before() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let bank_account_id = storage
            .bank_accounts
            .create_manual(id, bank_details("Checking", None))
            .await
            .unwrap();
        let bank_transactions = &storage.bank_transactions;

        let first = bank_transactions
            .import(
                id,
                bank_account_id,
                "EUR",
                bank_statement(vec![
                    bank_transaction("a", day(1), "10.00"),
                    bank_transaction("b", day(2), "-4.25"),
                ]),
                Some(eur("105.75")),
                true,
            )
            .await
            .unwrap();
        assert_eq!((first.new_count, first.skipped_count), (2, 0));

        let before = Utc::now() - Duration::seconds(5);
        let second = bank_transactions
            .import(
                id,
                bank_account_id,
                "EUR",
                bank_statement(vec![
                    bank_transaction("b", day(2), "-4.25"),
                    bank_transaction("c", day(3), "1"),
                ]),
                None,
                true,
            )
            .await
            .unwrap();
        assert_eq!((second.new_count, second.skipped_count), (1, 1));

        let account = storage
            .bank_accounts
            .find(id, bank_account_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(account.balance, None);
        assert!(account.last_synced_at.unwrap() > before);

        let pending = bank_transactions
            .list_pending(id, bank_account_id)
            .await
            .unwrap();
        assert_eq!(
            pending
                .iter()
                .map(|transaction| transaction.external_id.as_str())
                .collect::<Vec<_>>(),
            ["c", "b", "a"]
        );
        assert_eq!(pending[1].amount, eur("-4.25"));
        assert_eq!(pending[1].status, "pending");
        assert_eq!(pending[1].user_id, id);

        let stranger = user(&storage, "bob").await;
        assert!(bank_transactions
            .list_pending(stranger, bank_account_id)
            .await
            .unwrap()
            .is_empty());
    })
    .await;
}

#[tokio::test]
async fn bank_transactions_can_be_dismissed_and_restored() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let other = user(&storage, "bob").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let checking = account(&storage, ledger_id, "Checking", AccountType::Asset).await;
        let (bank_account_id, bank_transaction_id) =
            pending_bank_transaction(&storage, id, Some(assign(ledger_id, checking)), "10").await;
        let bank_transactions = &storage.bank_transactions;

        assert!(!bank_transactions
            .restore(id, bank_transaction_id)
            .await
            .unwrap());
        assert!(!bank_transactions
            .dismiss(other, bank_transaction_id)
            .await
            .unwrap());
        assert!(bank_transactions
            .dismiss(id, bank_transaction_id)
            .await
            .unwrap());
        assert!(!bank_transactions
            .dismiss(id, bank_transaction_id)
            .await
            .unwrap());

        assert!(bank_transactions
            .list_pending(id, bank_account_id)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(
            status_of(&storage, id, bank_account_id, bank_transaction_id).await,
            "dismissed"
        );
        assert!(bank_transactions
            .find_pending_prefill(ledger_id, bank_transaction_id)
            .await
            .unwrap()
            .is_none());

        assert!(bank_transactions
            .restore(id, bank_transaction_id)
            .await
            .unwrap());
        assert_eq!(
            status_of(&storage, id, bank_account_id, bank_transaction_id).await,
            "pending"
        );
        assert!(bank_transactions
            .find_pending_prefill(ledger_id, bank_transaction_id)
            .await
            .unwrap()
            .is_some());
    })
    .await;
}

#[tokio::test]
async fn pending_bank_transactions_prefill_new_transactions() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let checking = account(&storage, ledger_id, "Checking", AccountType::Asset).await;
        let savings = account(&storage, ledger_id, "Savings", AccountType::Asset).await;
        let bank_accounts = &storage.bank_accounts;
        let bank_transactions = &storage.bank_transactions;

        let checking_bank = bank_accounts
            .create_manual(
                id,
                bank_details("Checking", Some(assign(ledger_id, checking))),
            )
            .await
            .unwrap();
        let savings_bank = bank_accounts
            .create_manual(
                id,
                bank_details("Savings", Some(assign(ledger_id, savings))),
            )
            .await
            .unwrap();
        let unlinked_bank = bank_accounts
            .create_manual(id, bank_details("Unlinked", None))
            .await
            .unwrap();

        bank_transactions
            .import(
                id,
                checking_bank,
                "EUR",
                bank_statement(vec![
                    bank_transaction("out", day(7), "-250"),
                    bank_transaction("small", day(7), "-3"),
                    bank_transaction("other-day", day(8), "-250"),
                ]),
                None,
                true,
            )
            .await
            .unwrap();
        bank_transactions
            .import(
                id,
                savings_bank,
                "EUR",
                bank_statement(vec![
                    bank_transaction("in", day(7), "250"),
                    bank_transaction("in-later", day(8), "250"),
                ]),
                None,
                true,
            )
            .await
            .unwrap();
        bank_transactions
            .import(
                id,
                unlinked_bank,
                "EUR",
                bank_statement(vec![bank_transaction("loose", day(7), "250")]),
                None,
                true,
            )
            .await
            .unwrap();

        let id_of = |pending: &[crate::models::bank_sync::BankTransaction], external_id: &str| {
            pending
                .iter()
                .find(|transaction| transaction.external_id == external_id)
                .unwrap()
                .id
        };
        let checking_pending = bank_transactions
            .list_pending(id, checking_bank)
            .await
            .unwrap();
        let out = id_of(&checking_pending, "out");

        let prefill = bank_transactions
            .find_pending_prefill(ledger_id, out)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(prefill.bank_transaction_id, out);
        assert_eq!(prefill.ledger_id, Some(ledger_id));
        assert_eq!(prefill.date, day(7));
        assert_eq!(prefill.amount, eur("-250"));
        assert_eq!(prefill.internal_account_id, Some(checking));
        assert_eq!(prefill.internal_account_name.as_deref(), Some("Checking"));

        let for_day = bank_transactions
            .list_pending_prefills(ledger_id, day(7))
            .await
            .unwrap();
        let described: Vec<_> = for_day
            .iter()
            .map(|prefill| {
                (
                    prefill.internal_account_name.as_deref(),
                    prefill.amount.clone(),
                )
            })
            .collect();
        assert_eq!(
            described,
            [
                (Some("Checking"), eur("-3")),
                (Some("Checking"), eur("-250")),
                (Some("Savings"), eur("250")),
            ]
        );

        let matches = bank_transactions
            .list_transfer_matches(ledger_id, out)
            .await
            .unwrap();
        let matched: Vec<_> = matches
            .iter()
            .map(|prefill| prefill.internal_account_name.as_deref())
            .collect();
        assert_eq!(matched, [Some("Savings")]);
        assert!(matches.iter().all(|prefill| prefill.amount == eur("250")));

        let stranger = user(&storage, "bob").await;
        let stranger_ledger = personal_ledger(&storage, stranger).await;
        assert!(bank_transactions
            .find_pending_prefill(stranger_ledger, out)
            .await
            .unwrap()
            .is_none());
        assert!(bank_transactions
            .list_transfer_matches(stranger_ledger, out)
            .await
            .unwrap()
            .is_empty());
    })
    .await;
}

#[tokio::test]
async fn deleting_a_bank_account_removes_its_bank_transactions_and_unlinks_entries() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let checking = account(&storage, ledger_id, "Checking", AccountType::Asset).await;
        let income = account(&storage, ledger_id, "Income", AccountType::Revenue).await;
        let (bank_account_id, bank_transaction_id) =
            pending_bank_transaction(&storage, id, Some(assign(ledger_id, checking)), "100").await;

        let transaction_id = storage
            .transactions
            .create(
                ledger_id,
                id,
                draft(
                    day(5),
                    "Salary",
                    vec![
                        linked_entry(checking, EntryType::Debit, "100", bank_transaction_id),
                        entry(income, EntryType::Credit, "100"),
                    ],
                ),
            )
            .await
            .unwrap();

        assert!(storage
            .bank_accounts
            .delete(id, bank_account_id)
            .await
            .unwrap());

        let found = storage
            .transactions
            .find(ledger_id, transaction_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.entries.len(), 2);
        assert!(found
            .entries
            .iter()
            .all(|entry| entry.bank_transaction_id.is_none()));
    })
    .await;
}

#[tokio::test]
async fn currencies_catalog_is_seeded_and_ledger_currency_is_persisted() {
    on_each_database(|storage| async move {
        let currencies = storage.currencies.list_active().await.unwrap();
        assert!(currencies.len() >= 150);

        let eur_curr = storage.currencies.find("eur").await.unwrap().unwrap();
        assert_eq!(eur_curr.code, "EUR");
        assert_eq!(eur_curr.minor_unit, 2);

        let jpy = storage.currencies.find("JPY").await.unwrap().unwrap();
        assert_eq!(jpy.minor_unit, 0);

        let kwd = storage.currencies.find("KWD").await.unwrap().unwrap();
        assert_eq!(kwd.minor_unit, 3);

        assert!(storage.currencies.find("ZZZ").await.unwrap().is_none());

        let carol = user(&storage, "carol").await;
        let ledger_id = personal_ledger(&storage, carol).await;
        let summary = storage
            .ledgers
            .find_summary(carol, ledger_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(summary.base_currency, DEFAULT_CURRENCY);
        assert!(!summary.currency_locked);

        assert!(storage
            .ledgers
            .update(ledger_id, None, Some("ZZZ"))
            .await
            .is_err());
        storage
            .ledgers
            .update(ledger_id, None, Some("sek"))
            .await
            .unwrap();
        let summary = storage
            .ledgers
            .find_summary(carol, ledger_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(summary.base_currency, "SEK");
        assert!(!summary.currency_locked);

        let carol_cash = account(&storage, ledger_id, "Cash", AccountType::Asset).await;
        let carol_food = account(&storage, ledger_id, "Food", AccountType::Expense).await;

        let mut sek_bank = bank_details("SEK Main", Some(assign(ledger_id, carol_cash)));
        sek_bank.currency = "SEK".to_string();
        let sek_bank_id = storage
            .bank_accounts
            .create_manual(carol, sek_bank)
            .await
            .unwrap();

        let locked_by_bank = storage
            .ledgers
            .find_summary(carol, ledger_id)
            .await
            .unwrap()
            .unwrap();
        assert!(locked_by_bank.currency_locked);
        assert!(matches!(
            storage.ledgers.update(ledger_id, None, Some("USD")).await,
            Err(StorageError::Conflict(_))
        ));

        storage
            .bank_accounts
            .set_assignment(carol, sek_bank_id, None)
            .await
            .unwrap();
        let unlocked = storage
            .ledgers
            .find_summary(carol, ledger_id)
            .await
            .unwrap()
            .unwrap();
        assert!(!unlocked.currency_locked);

        storage
            .transactions
            .create(
                ledger_id,
                carol,
                TransactionDraft {
                    date: day(1),
                    description: "Fika".to_string(),
                    reference: None,
                    entries: vec![
                        JournalEntryInput {
                            account_id: carol_food,
                            entry_type: EntryType::Debit,
                            amount: Money::parse("45.00", "SEK").unwrap(),
                            original: None,
                            memo: None,
                            bank_transaction_id: None,
                        },
                        JournalEntryInput {
                            account_id: carol_cash,
                            entry_type: EntryType::Credit,
                            amount: Money::parse("45.00", "SEK").unwrap(),
                            original: None,
                            memo: None,
                            bank_transaction_id: None,
                        },
                    ],
                },
            )
            .await
            .unwrap();

        let locked_by_txn = storage
            .ledgers
            .find_summary(carol, ledger_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(locked_by_txn.base_currency, "SEK");
        assert!(locked_by_txn.currency_locked);
        assert!(matches!(
            storage.ledgers.update(ledger_id, None, Some("USD")).await,
            Err(StorageError::Conflict(_))
        ));
    })
    .await;
}

#[tokio::test]
async fn original_receipt_metadata_persists_and_transfer_matches_require_same_currency() {
    on_each_database(|storage| async move {
        let id = user(&storage, "ada").await;
        let ledger_id = personal_ledger(&storage, id).await;
        storage
            .ledgers
            .update(ledger_id, None, Some("SEK"))
            .await
            .unwrap();
        let card = account(&storage, ledger_id, "SEK Card", AccountType::Asset).await;
        let dining = account(&storage, ledger_id, "Dining", AccountType::Expense).await;

        let mut sek_bank = bank_details("SEK Card", Some(assign(ledger_id, card)));
        sek_bank.currency = "SEK".to_string();
        let sek_bank_id = storage
            .bank_accounts
            .create_manual(id, sek_bank)
            .await
            .unwrap();

        let eur_bank_id = storage
            .bank_accounts
            .create_manual(id, bank_details("EUR Savings", None))
            .await
            .unwrap();

        storage
            .bank_transactions
            .import(
                id,
                sek_bank_id,
                "SEK",
                bank_statement(vec![NewBankTransaction {
                    external_id: Some("paris-dinner".to_string()),
                    date: day(10),
                    amount: Money::new(-57500, "SEK"),
                    original: Some(Money::new(-5000, "EUR")),
                    description: "Bistro Paris".to_string(),
                    reference: None,
                }]),
                Some(Money::new(42500, "SEK")),
                true,
            )
            .await
            .unwrap();

        storage
            .bank_transactions
            .import(
                id,
                eur_bank_id,
                "EUR",
                bank_statement(vec![NewBankTransaction {
                    external_id: Some("eur-inflow".to_string()),
                    date: day(10),
                    amount: Money::new(57500, "EUR"),
                    original: None,
                    description: "EUR Deposit".to_string(),
                    reference: None,
                }]),
                None,
                true,
            )
            .await
            .unwrap();

        let pending = storage
            .bank_transactions
            .list_pending(id, sek_bank_id)
            .await
            .unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].amount, Money::new(-57500, "SEK"));
        assert_eq!(pending[0].original, Some(Money::new(-5000, "EUR")));

        let bank_txn_id = pending[0].id;
        assert!(storage
            .bank_transactions
            .list_transfer_matches(ledger_id, bank_txn_id)
            .await
            .unwrap()
            .is_empty());

        let prefill = storage
            .bank_transactions
            .find_pending_prefill(ledger_id, bank_txn_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(prefill.original, Some(Money::new(-5000, "EUR")));

        let txn_id = storage
            .transactions
            .create(
                ledger_id,
                id,
                draft(
                    day(10),
                    "Bistro Paris",
                    vec![
                        JournalEntryInput {
                            account_id: dining,
                            entry_type: EntryType::Debit,
                            amount: Money::new(57500, "SEK"),
                            original: Some(Money::new(5000, "EUR")),
                            memo: None,
                            bank_transaction_id: None,
                        },
                        JournalEntryInput {
                            account_id: card,
                            entry_type: EntryType::Credit,
                            amount: Money::new(57500, "SEK"),
                            original: Some(Money::new(5000, "EUR")),
                            memo: None,
                            bank_transaction_id: Some(bank_txn_id),
                        },
                    ],
                ),
            )
            .await
            .unwrap();

        let found = storage
            .transactions
            .find(ledger_id, txn_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(found.currency, "SEK");
        for entry in &found.entries {
            assert_eq!(entry.amount, Money::new(57500, "SEK"));
            assert_eq!(entry.original, Some(Money::new(5000, "EUR")));
        }

        assert_eq!(
            storage.accounts.balance(ledger_id, dining).await.unwrap(),
            57500
        );
        assert_eq!(
            storage.accounts.balance(ledger_id, card).await.unwrap(),
            -57500
        );
    })
    .await;
}

#[tokio::test]
async fn bank_import_guards_currency_and_zero_or_min_transfer_edge_cases() {
    on_each_database(|storage| async move {
        let id = user(&storage, "bob").await;
        let ledger_id = personal_ledger(&storage, id).await;
        let main_acc = account(&storage, ledger_id, "Main", AccountType::Asset).await;
        let savings_acc = account(&storage, ledger_id, "Savings", AccountType::Asset).await;
        let bank_a = storage
            .bank_accounts
            .create_manual(id, bank_details("Main", Some(assign(ledger_id, main_acc))))
            .await
            .unwrap();
        let bank_b = storage
            .bank_accounts
            .create_manual(
                id,
                bank_details("Savings", Some(assign(ledger_id, savings_acc))),
            )
            .await
            .unwrap();

        let held = storage
            .bank_transactions
            .import(
                id,
                bank_a,
                "EUR",
                bank_statement(vec![
                    NewBankTransaction {
                        external_id: Some("zero-a".to_string()),
                        date: day(5),
                        amount: Money::new(0, "EUR"),
                        original: None,
                        description: "Zero A".to_string(),
                        reference: None,
                    },
                    NewBankTransaction {
                        external_id: Some("min-a".to_string()),
                        date: day(6),
                        amount: Money::new(i64::MIN, "EUR"),
                        original: None,
                        description: "Min A".to_string(),
                        reference: None,
                    },
                ]),
                Some(Money::new(10000, "EUR")),
                false,
            )
            .await
            .unwrap();
        assert_eq!(held.new_count, 2);

        let after_held = storage
            .bank_accounts
            .find(id, bank_a)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(after_held.last_synced_at, None);
        assert_eq!(after_held.balance, Some(Money::new(10000, "EUR")));

        storage
            .bank_transactions
            .create(
                id,
                bank_b,
                NewBankTransaction {
                    external_id: Some("zero-b".to_string()),
                    date: day(5),
                    amount: Money::new(0, "EUR"),
                    original: None,
                    description: "Zero B".to_string(),
                    reference: None,
                },
            )
            .await
            .unwrap();

        let pending_a = storage
            .bank_transactions
            .list_pending(id, bank_a)
            .await
            .unwrap();
        for txn in &pending_a {
            assert!(storage
                .bank_transactions
                .list_transfer_matches(ledger_id, txn.id)
                .await
                .unwrap()
                .is_empty());
        }

        let stale_err = storage
            .bank_transactions
            .import(
                id,
                bank_a,
                "JPY",
                bank_statement(vec![NewBankTransaction {
                    external_id: Some("stale-jpy".to_string()),
                    date: day(6),
                    amount: Money::new(-1000, "JPY"),
                    original: None,
                    description: "Stale JPY".to_string(),
                    reference: None,
                }]),
                Some(Money::new(99999, "JPY")),
                true,
            )
            .await
            .unwrap_err();
        assert!(matches!(stale_err, StorageError::Conflict(_)));

        let connection_id = connection(&storage, id, Some(bank_a)).await;
        let connect_mismatch = storage
            .bank_accounts
            .connect_to_provider(id, bank_a, connection_id, provider_account("uid-1", None))
            .await;
        assert!(matches!(connect_mismatch, Err(StorageError::Conflict(_))));

        let after_stale = storage
            .bank_accounts
            .find(id, bank_a)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(after_stale.currency, "EUR");
        assert_eq!(after_stale.balance, Some(Money::new(10000, "EUR")));
        assert_eq!(after_stale.last_synced_at, None);
        assert_eq!(
            storage
                .bank_transactions
                .list_pending(id, bank_a)
                .await
                .unwrap()
                .len(),
            2
        );
    })
    .await;
}

#[tokio::test]
async fn transaction_draft_and_store_reject_currency_mismatches() {
    use crate::models::transaction::CreateTransactionRequest;
    use crate::pages::transactions::new::transaction_draft;

    on_each_database(|storage| async move {
        let id = user(&storage, "carol").await;
        let ledger_id = personal_ledger(&storage, id).await;
        storage
            .ledgers
            .update(ledger_id, None, Some("SEK"))
            .await
            .unwrap();
        let cash = account(&storage, ledger_id, "Cash", AccountType::Asset).await;
        let food = account(&storage, ledger_id, "Food", AccountType::Expense).await;
        let access = LedgerAccess::test_access(id, ledger_id, LedgerRole::Owner, "SEK");

        let eur_bank = storage
            .bank_accounts
            .create_manual(id, bank_details("EUR Card", None))
            .await
            .unwrap();
        storage
            .bank_transactions
            .create(
                id,
                eur_bank,
                NewBankTransaction {
                    external_id: Some("eur-1".to_string()),
                    date: day(12),
                    amount: Money::new(-5000, "EUR"),
                    original: None,
                    description: "Paris cafe".to_string(),
                    reference: None,
                },
            )
            .await
            .unwrap();
        let eur_bank_txn = storage
            .bank_transactions
            .list_pending(id, eur_bank)
            .await
            .unwrap()[0]
            .id;

        let cross_currency_req = CreateTransactionRequest {
            date: day(12),
            description: "Paris cafe".to_string(),
            reference: None,
            entries: vec![
                JournalEntryInput {
                    account_id: food,
                    entry_type: EntryType::Debit,
                    amount: Money::new(5000, "SEK"),
                    original: None,
                    memo: None,
                    bank_transaction_id: None,
                },
                JournalEntryInput {
                    account_id: cash,
                    entry_type: EntryType::Credit,
                    amount: Money::new(5000, "SEK"),
                    original: None,
                    memo: None,
                    bank_transaction_id: Some(eur_bank_txn),
                },
            ],
        };
        assert!(transaction_draft(&storage, cross_currency_req, &access, None)
            .await
            .is_err());

        let same_orig_req = CreateTransactionRequest {
            date: day(12),
            description: "Local lunch".to_string(),
            reference: None,
            entries: vec![
                JournalEntryInput {
                    account_id: food,
                    entry_type: EntryType::Debit,
                    amount: Money::new(12000, "SEK"),
                    original: Some(Money::new(12000, "SEK")),
                    memo: None,
                    bank_transaction_id: None,
                },
                JournalEntryInput {
                    account_id: cash,
                    entry_type: EntryType::Credit,
                    amount: Money::new(12000, "SEK"),
                    original: None,
                    memo: None,
                    bank_transaction_id: None,
                },
            ],
        };
        assert!(transaction_draft(&storage, same_orig_req, &access, None)
            .await
            .is_err());

        let wrong_entry_currency = CreateTransactionRequest {
            date: day(12),
            description: "Stale currency".to_string(),
            reference: None,
            entries: vec![
                entry(food, EntryType::Debit, "10.00"),
                entry(cash, EntryType::Credit, "10.00"),
            ],
        };
        assert!(transaction_draft(&storage, wrong_entry_currency, &access, None)
            .await
            .is_err());

        let direct = storage
            .transactions
            .create(
                ledger_id,
                id,
                draft(
                    day(12),
                    "Direct mismatch",
                    vec![
                        entry(food, EntryType::Debit, "10.00"),
                        entry(cash, EntryType::Credit, "10.00"),
                    ],
                ),
            )
            .await;
        assert!(matches!(direct, Err(StorageError::Conflict(_))));
    })
    .await;
}

#[tokio::test]
async fn another_ledgers_account_cannot_be_posted_to() {
    on_each_database(|storage| async move {
        let (_, alice_ledger) = user_ledger(&storage, "alice").await;
        let (bob, bob_ledger) = user_ledger(&storage, "bob").await;
        let alice_cash = account(&storage, alice_ledger, "Alice Cash", AccountType::Asset).await;
        let bob_cash = account(&storage, bob_ledger, "Bob Cash", AccountType::Asset).await;
        let bob_food = account(&storage, bob_ledger, "Bob Food", AccountType::Expense).await;

        let cross = draft(
            day(15),
            "Cross-ledger",
            vec![entry(alice_cash, EntryType::Debit, "20.00"), entry(bob_cash, EntryType::Credit, "20.00")],
        );
        assert!(matches!(storage.transactions.create(bob_ledger, bob, cross.clone()).await, Err(StorageError::Conflict(_))));

        let bob_txn = storage
            .transactions
            .create(bob_ledger, bob, draft(day(15), "Valid", vec![entry(bob_food, EntryType::Debit, "20.00"), entry(bob_cash, EntryType::Credit, "20.00")]))
            .await
            .unwrap();
        assert!(matches!(storage.transactions.update(bob_ledger, bob_txn, cross).await, Err(StorageError::Conflict(_))));

        let alice_balances = storage.accounts.balances(alice_ledger).await.unwrap();
        assert_eq!(alice_balances.len(), 1);
        assert_eq!(alice_balances[0].balance, Money::new(0, "EUR"));
    })
    .await;
}

#[tokio::test]
async fn personal_ledger_is_provisioned_for_all_user_creation_paths() {
    on_each_database(|storage| async move {
        let first = storage.users.create_first(password_user("first")).await.unwrap().unwrap();
        let second = user(&storage, "second").await;
        let oidc = storage
            .users
            .upsert_oidc("oidc_user", "oidc@example.com", &OidcIdentity { provider: "1".into(), subject: "sub-1".into() })
            .await
            .unwrap();

        for uid in [first, second, oidc] {
            let ledgers = storage.ledgers.list_for_user(uid, false).await.unwrap();
            assert_eq!(ledgers.len(), 1);
            assert_eq!((ledgers[0].kind, ledgers[0].role), (LedgerKind::Personal, LedgerRole::Owner));
            assert_eq!(ledgers[0].base_currency, DEFAULT_CURRENCY);
            assert_eq!(storage.users.find_current(uid).await.unwrap().unwrap().pending_invitations, 0);
        }

        assert_eq!(storage.users.find_by_identifier("first").await.unwrap().map(|u| u.id), Some(first));
        assert_eq!(storage.users.find_by_identifier("second@example.com").await.unwrap().map(|u| u.id), Some(second));
        assert_eq!(storage.users.find_by_identifier("nobody").await.unwrap(), None);
    })
    .await;
}

#[tokio::test]
async fn shared_ledger_members_invitations_archiving_and_last_owner_guard() {
    on_each_database(|storage| async move {
        let (ada, ada_personal) = user_ledger(&storage, "ada").await;
        let bob = user(&storage, "bob").await;
        let carol = user(&storage, "carol").await;
        let ledgers = &storage.ledgers;

        assert!(matches!(ledgers.invite(ada_personal, ada, bob, LedgerRole::Editor).await, Err(StorageError::Conflict(_))));
        assert!(matches!(ledgers.set_archived(ada, ada_personal, true).await, Err(StorageError::Conflict(_))));

        let shared = shared_ledger(&storage, ada, "Household", "SEK").await;
        assert_eq!((shared.kind, shared.role, shared.base_currency.as_str()), (LedgerKind::Shared, LedgerRole::Owner, "SEK"));
        ledgers.update(shared.id, Some("Home Budget"), None).await.unwrap();

        let invite_id = ledgers.invite(shared.id, ada, bob, LedgerRole::Editor).await.unwrap();
        assert_eq!(storage.users.find_current(bob).await.unwrap().unwrap().pending_invitations, 1);
        assert!(matches!(ledgers.invite(shared.id, ada, bob, LedgerRole::Viewer).await, Err(StorageError::Conflict(_))));

        assert_eq!(ledgers.respond_invitation(bob, invite_id, false).await.unwrap(), Some(shared.id));
        assert_eq!(storage.users.find_current(bob).await.unwrap().unwrap().pending_invitations, 0);
        assert_eq!(role_of(&storage, bob, shared.id).await, None);

        let reinvite_id = ledgers.invite(shared.id, ada, bob, LedgerRole::Editor).await.unwrap();
        let pending = ledgers.list_pending_invitations_for_user(bob).await.unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].ledger_name, "Home Budget");

        assert_eq!(ledgers.respond_invitation(bob, reinvite_id, true).await.unwrap(), Some(shared.id));
        assert_eq!(role_of(&storage, bob, shared.id).await, Some(LedgerRole::Editor));
        assert!(matches!(ledgers.invite(shared.id, ada, bob, LedgerRole::Viewer).await, Err(StorageError::Conflict(_))));

        let carol_invite_id = ledgers.invite(shared.id, ada, carol, LedgerRole::Viewer).await.unwrap();
        assert!(ledgers.revoke_invitation(shared.id, carol_invite_id).await.unwrap());
        assert!(ledgers.list_pending_invitations_for_user(carol).await.unwrap().is_empty());

        assert!(matches!(ledgers.set_member_role(shared.id, ada, LedgerRole::Editor).await, Err(StorageError::Conflict(_))));
        assert!(matches!(ledgers.remove_member(shared.id, ada, true).await, Err(StorageError::Conflict(_))));

        ledgers.set_member_role(shared.id, bob, LedgerRole::Owner).await.unwrap();
        ledgers.set_member_role(shared.id, ada, LedgerRole::Viewer).await.unwrap();
        assert_eq!(role_of(&storage, ada, shared.id).await, Some(LedgerRole::Viewer));
        ledgers.remove_member(shared.id, ada, true).await.unwrap();
        assert_eq!(role_of(&storage, ada, shared.id).await, None);

        ledgers.set_archived(bob, shared.id, true).await.unwrap();
        assert!(ledgers.list_for_user(bob, false).await.unwrap().iter().all(|l| l.id != shared.id));
        assert!(ledgers.list_for_user(bob, true).await.unwrap().iter().any(|l| l.id == shared.id && l.archived));
        ledgers.set_archived(bob, shared.id, false).await.unwrap();
        let details = ledgers
            .list_details_for_user(bob, true)
            .await
            .unwrap()
            .into_iter()
            .find(|d| d.ledger.id == shared.id)
            .unwrap();
        assert!(!details.ledger.archived);
        assert_eq!(details.members.len(), 1);
        assert!(details.members[0].email.is_some());

        let reinvite_ada = ledgers.invite(shared.id, bob, ada, LedgerRole::Viewer).await.unwrap();
        ledgers.respond_invitation(ada, reinvite_ada, true).await.unwrap();
        let ada_details = ledgers
            .list_details_for_user(ada, true)
            .await
            .unwrap()
            .into_iter()
            .find(|d| d.ledger.id == shared.id)
            .unwrap();
        let bob_view = ada_details.members.iter().find(|m| m.user_id == bob).unwrap();
        let self_view = ada_details.members.iter().find(|m| m.user_id == ada).unwrap();
        assert_eq!(bob_view.email, None);
        assert!(self_view.email.is_some());

        let pending_carol = ledgers.invite(shared.id, bob, carol, LedgerRole::Viewer).await.unwrap();
        ledgers.set_archived(bob, shared.id, true).await.unwrap();
        assert!(matches!(ledgers.update(shared.id, Some("Nope"), None).await, Err(StorageError::Conflict(_))));
        assert!(matches!(ledgers.revoke_invitation(shared.id, pending_carol).await, Err(StorageError::Conflict(_))));
        assert!(matches!(ledgers.remove_member(shared.id, ada, false).await, Err(StorageError::Conflict(_))));
        ledgers.remove_member(shared.id, ada, true).await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn bank_assignments_enforce_rules_and_preserve_historical_isolation() {
    on_each_database(|storage| async move {
        let (ada, ada_personal) = user_ledger(&storage, "ada").await;
        let bob = user(&storage, "bob").await;
        let ada_cash = account(&storage, ada_personal, "Ada Cash", AccountType::Asset).await;

        let shared = shared_ledger(&storage, ada, "Shared EUR", "EUR").await;
        let shared_bank_acc = account(&storage, shared.id, "Shared Checking", AccountType::Asset).await;
        let shared_expense = account(&storage, shared.id, "Groceries", AccountType::Expense).await;

        let sek_shared = shared_ledger(&storage, ada, "Shared SEK", "SEK").await;
        let sek_acc = account(&storage, sek_shared.id, "SEK Cash", AccountType::Asset).await;

        let inv_id = storage.ledgers.invite(shared.id, ada, bob, LedgerRole::Viewer).await.unwrap();
        storage.ledgers.respond_invitation(bob, inv_id, true).await.unwrap();

        let ba = &storage.bank_accounts;
        assert!(matches!(ba.create_manual(bob, bank_details("Bob Bank", Some(assign(shared.id, shared_bank_acc)))).await, Err(StorageError::Conflict(_))));
        assert!(matches!(ba.create_manual(ada, bank_details("EUR Bank", Some(assign(sek_shared.id, sek_acc)))).await, Err(StorageError::Conflict(_))));
        assert!(matches!(ba.create_manual(ada, bank_details("EUR Bank", Some(assign(shared.id, ada_cash)))).await, Err(StorageError::Conflict(_))));

        storage.ledgers.set_archived(ada, sek_shared.id, true).await.unwrap();
        let mut sek_bank = bank_details("SEK Bank", Some(assign(sek_shared.id, sek_acc)));
        sek_bank.currency = "SEK".to_string();
        assert!(matches!(ba.create_manual(ada, sek_bank).await, Err(StorageError::Conflict(_))));

        storage.ledgers.set_member_role(shared.id, bob, LedgerRole::Editor).await.unwrap();

        let bank_id = ba.create_manual(ada, bank_details("Ada EUR", Some(assign(ada_personal, ada_cash)))).await.unwrap();
        storage.bank_transactions.import(ada, bank_id, "EUR", bank_statement(vec![bank_transaction("hist-a", day(1), "-20.00")]), None, true).await.unwrap();

        ba.set_assignment(ada, bank_id, Some(assign(shared.id, shared_bank_acc))).await.unwrap();
        storage.bank_transactions.import(ada, bank_id, "EUR", bank_statement(vec![bank_transaction("shared-b", day(2), "-35.00")]), None, true).await.unwrap();

        let pending = storage.bank_transactions.list_pending(ada, bank_id).await.unwrap();
        let hist_a = pending.iter().find(|t| t.external_id == "hist-a").unwrap();
        let shared_b = pending.iter().find(|t| t.external_id == "shared-b").unwrap();
        assert_eq!((hist_a.ledger_id, shared_b.ledger_id), (Some(ada_personal), Some(shared.id)));
        assert_ne!(hist_a.assignment_id, shared_b.assignment_id);

        let prefill_a = storage.bank_transactions.find_pending_prefill(ada_personal, hist_a.id).await.unwrap().unwrap();
        assert_eq!(prefill_a.internal_account_id, Some(ada_cash));
        assert!(storage.bank_transactions.find_pending_prefill(shared.id, hist_a.id).await.unwrap().is_none());
        assert!(storage.bank_transactions.find_pending_prefill(ada_personal, shared_b.id).await.unwrap().is_none());

        let bob_posted = storage
            .transactions
            .create(
                shared.id,
                bob,
                draft(day(2), "Shared Groceries", vec![entry(shared_expense, EntryType::Debit, "35.00"), linked_entry(shared_bank_acc, EntryType::Credit, "35.00", shared_b.id)]),
            )
            .await
            .unwrap();
        assert_eq!(status_of(&storage, ada, bank_id, shared_b.id).await, "linked");
        assert_eq!(storage.transactions.find(shared.id, bob_posted).await.unwrap().unwrap().created_by_user_id, Some(bob));

        let bob_bank = ba.create_manual(bob, bank_details("Bob EUR", Some(assign(shared.id, shared_bank_acc)))).await.unwrap();
        assert!(ba.find(bob, bob_bank).await.unwrap().unwrap().assignment.is_some());
        storage.ledgers.set_member_role(shared.id, bob, LedgerRole::Viewer).await.unwrap();
        assert!(ba.find(bob, bob_bank).await.unwrap().unwrap().assignment.is_none());
    })
    .await;
}
mod mcp;
