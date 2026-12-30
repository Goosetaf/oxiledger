use std::collections::BTreeMap;
use std::ops::Range;

use proptest::{
    collection::{btree_map, vec},
    prelude::*,
    sample::Index,
    test_runner::{TestCaseResult, TestRunner},
};

use super::*;
use crate::testing::strategies::{balanced_lines, minor_units, Line, ACCOUNTS};

fn check_on_each_database<S, F, Fut>(strategy: S, test: F)
where
    S: Strategy,
    F: Fn(Storage, S::Value) -> Fut,
    Fut: Future<Output = TestCaseResult>,
{
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let sqlite = runtime.block_on(test_support::sqlite());
    let postgres = runtime.block_on(test_support::postgres());

    let defaults = ProptestConfig::default();
    let config = ProptestConfig {
        cases: defaults.cases.div_ceil(4),
        source_file: Some(file!()),
        ..defaults
    };

    for database in std::iter::once(&sqlite).chain(&postgres) {
        TestRunner::new(config.clone())
            .run(&strategy, |input| {
                runtime.block_on(test(database.storage.clone(), input))
            })
            .unwrap_or_else(|failure| panic!("{failure}"));
    }
}

async fn new_user_ledger(storage: &Storage) -> (Uuid, Uuid) {
    user_ledger(storage, &Uuid::new_v4().to_string()).await
}

impl Line {
    fn signed_amount(&self) -> i64 {
        match self.entry_type {
            EntryType::Debit => self.amount,
            EntryType::Credit => -self.amount,
        }
    }
}

#[derive(Debug, Clone)]
enum Change {
    Create(Vec<Line>),
    Update(Index, Vec<Line>),
    Delete(Index),
    RejectedCreate(Vec<Line>),
    RejectedUpdate(Index, Vec<Line>),
}

fn change() -> impl Strategy<Value = Change> {
    prop_oneof![
        4 => balanced_lines().prop_map(Change::Create),
        2 => (any::<Index>(), balanced_lines())
            .prop_map(|(index, lines)| Change::Update(index, lines)),
        1 => any::<Index>().prop_map(Change::Delete),
        1 => balanced_lines().prop_map(Change::RejectedCreate),
        1 => (any::<Index>(), balanced_lines())
            .prop_map(|(index, lines)| Change::RejectedUpdate(index, lines)),
    ]
}

struct Ledger {
    storage: Storage,
    user_id: Uuid,
    id: Uuid,
    accounts: [Uuid; ACCOUNTS],
    expected: BTreeMap<Uuid, Vec<Line>>,
}

impl Ledger {
    async fn open(storage: Storage) -> Self {
        let (user_id, ledger_id) = new_user_ledger(&storage).await;
        let mut accounts = [Uuid::nil(); ACCOUNTS];
        for (index, id) in accounts.iter_mut().enumerate() {
            *id = account(
                &storage,
                ledger_id,
                &format!("Account {index}"),
                AccountType::Asset,
            )
            .await;
        }
        Self {
            storage,
            user_id,
            id: ledger_id,
            accounts,
            expected: BTreeMap::new(),
        }
    }

    fn draft(&self, lines: &[Line]) -> TransactionDraft {
        let entries = lines
            .iter()
            .map(|line| line.entry(&self.accounts, "EUR"))
            .collect();
        draft(day(1), "Generated", entries)
    }

    fn draft_rejected_at_its_last_entry(&self, lines: &[Line]) -> TransactionDraft {
        let mut draft = self.draft(lines);
        if let Some(entry) = draft.entries.last_mut() {
            entry.amount.currency = "USD".to_string();
        }
        draft
    }

    fn pick(&self, index: Index) -> Option<Uuid> {
        let ids: Vec<_> = self.expected.keys().copied().collect();
        (!ids.is_empty()).then(|| *index.get(&ids))
    }

    async fn apply(&mut self, change: Change) -> TestCaseResult {
        let transactions = self.storage.transactions.clone();
        let ledger_id = self.id;

        match change {
            Change::Create(lines) => {
                let id = transactions
                    .create(ledger_id, self.user_id, self.draft(&lines))
                    .await
                    .unwrap();
                self.expected.insert(id, lines);
            }
            Change::Update(index, lines) => {
                if let Some(id) = self.pick(index) {
                    let draft = self.draft(&lines);
                    prop_assert!(transactions.update(ledger_id, id, draft).await.unwrap());
                    self.expected.insert(id, lines);
                }
            }
            Change::Delete(index) => {
                if let Some(id) = self.pick(index) {
                    prop_assert!(transactions.delete(ledger_id, id).await.unwrap());
                    self.expected.remove(&id);
                }
            }
            Change::RejectedCreate(lines) => {
                let draft = self.draft_rejected_at_its_last_entry(&lines);
                let result = transactions.create(ledger_id, self.user_id, draft).await;
                prop_assert!(matches!(result, Err(StorageError::Conflict(_))));
            }
            Change::RejectedUpdate(index, lines) => {
                if let Some(id) = self.pick(index) {
                    let draft = self.draft_rejected_at_its_last_entry(&lines);
                    let result = transactions.update(ledger_id, id, draft).await;
                    prop_assert!(matches!(result, Err(StorageError::Conflict(_))));
                }
            }
        }
        Ok(())
    }

    async fn check(&self) -> TestCaseResult {
        self.check_transactions().await?;
        self.check_balances().await
    }

    async fn check_transactions(&self) -> TestCaseResult {
        let sorted = |mut entries: Vec<(Uuid, i64)>| {
            entries.sort_unstable();
            entries
        };
        let expected: BTreeMap<_, _> = self
            .expected
            .iter()
            .map(|(id, lines)| {
                let entries = lines
                    .iter()
                    .map(|line| (self.accounts[line.account], line.signed_amount()))
                    .collect();
                (*id, sorted(entries))
            })
            .collect();

        let stored = self.storage.transactions.list(self.id).await.unwrap();
        prop_assert_eq!(stored.len(), expected.len());
        let stored: BTreeMap<_, _> = stored
            .into_iter()
            .map(|transaction| {
                let entries = transaction
                    .entries
                    .iter()
                    .map(|entry| match entry.entry_type {
                        EntryType::Debit => (entry.account_id, entry.amount.amount),
                        EntryType::Credit => (entry.account_id, -entry.amount.amount),
                    })
                    .collect();
                (transaction.id, sorted(entries))
            })
            .collect();
        prop_assert_eq!(stored, expected);
        Ok(())
    }

    async fn check_balances(&self) -> TestCaseResult {
        let mut expected: BTreeMap<Uuid, i64> = self.accounts.iter().map(|id| (*id, 0)).collect();
        for line in self.expected.values().flatten() {
            *expected.entry(self.accounts[line.account]).or_default() += line.signed_amount();
        }

        let balances = self.storage.accounts.balances(self.id).await.unwrap();
        prop_assert_eq!(
            balances.iter().map(|b| b.balance.amount).sum::<i64>(),
            0,
            "debits and credits no longer cancel out"
        );
        let balances: BTreeMap<_, _> = balances
            .into_iter()
            .map(|balance| (balance.account_id, balance.balance.amount))
            .collect();
        prop_assert_eq!(&balances, &expected);

        for (account_id, balance) in balances {
            let single = self.storage.accounts.balance(self.id, account_id);
            prop_assert_eq!(single.await.unwrap(), balance);
        }
        Ok(())
    }
}

#[test]
fn the_ledger_stays_exact_and_balanced_through_any_changes() {
    check_on_each_database(vec(change(), 1..=10), |storage, changes| async move {
        let mut ledger = Ledger::open(storage).await;
        for change in changes {
            ledger.apply(change).await?;
            ledger.check().await?;
        }
        Ok(())
    });
}

fn statement_and_overlapping_syncs(
) -> impl Strategy<Value = (BTreeMap<String, i64>, Vec<Range<usize>>)> {
    btree_map("[a-z0-9]{1,6}", minor_units(), 1..=12).prop_flat_map(|statement| {
        let count = statement.len();
        let sync = (0..=count, 0..=count).prop_map(|(a, b)| a.min(b)..a.max(b));
        (Just(statement), vec(sync, 1..=4))
    })
}

#[test]
fn overlapping_bank_syncs_import_each_transaction_exactly_once() {
    check_on_each_database(
        statement_and_overlapping_syncs(),
        |storage, (statement, syncs)| async move {
            let (user_id, _) = new_user_ledger(&storage).await;
            let bank_account_id = storage
                .bank_accounts
                .create_manual(user_id, bank_details("Checking", None))
                .await
                .unwrap();
            let statement: Vec<_> = statement.into_iter().collect();
            let mut expected = BTreeMap::new();

            for sync in syncs {
                let fetched = &statement[sync];
                let known = expected.len();
                expected.extend(fetched.iter().cloned());

                let batch = fetched
                    .iter()
                    .map(|(external_id, amount)| NewBankTransaction {
                        amount: Money::new(*amount, "EUR"),
                        ..bank_transaction(external_id, day(1), "0")
                    })
                    .collect();
                let result = storage
                    .bank_transactions
                    .import(user_id, bank_account_id, "EUR", bank_statement(batch), None, true)
                    .await
                    .unwrap();

                let new = expected.len() - known;
                prop_assert_eq!(result.new_count as usize, new);
                prop_assert_eq!(result.skipped_count as usize, fetched.len() - new);
            }

            let stored = storage
                .bank_transactions
                .list_pending(user_id, bank_account_id)
                .await
                .unwrap();
            prop_assert_eq!(stored.len(), expected.len());
            let stored: BTreeMap<_, _> = stored
                .into_iter()
                .map(|transaction| (transaction.external_id, transaction.amount.amount))
                .collect();
            prop_assert_eq!(stored, expected);
            Ok(())
        },
    );
}
