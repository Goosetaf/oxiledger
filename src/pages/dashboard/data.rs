use super::{Category, DashboardData, Import, Recent, RecentKind, Renewal, Summary};
use crate::{
    models::{account::AccountType, currency::Money, transaction::EntryType},
    server::auth::LedgerAccess,
    storage::{
        accounts::ActivityBucket,
        bank_transactions::{BankSearch, BankStatus},
        transactions::{Order, PostedSearch, Sort},
        Storage, StorageResult,
    },
};
use chrono::{Datelike, NaiveDate, Utc};
use std::collections::BTreeMap;

pub(super) async fn load(
    storage: &Storage,
    access: &LedgerAccess,
    today: NaiveDate,
) -> StorageResult<DashboardData> {
    let ledger_id = access.ledger_id();
    let user_id = access.user_id();
    let activity = storage.accounts.monthly_activity(ledger_id, today).await?;
    let has_accounts = !activity.is_empty();
    let revenue = activity
        .iter()
        .filter(|row| row.account_type == Some(AccountType::Revenue))
        .filter_map(|row| row.account_id)
        .collect::<std::collections::HashSet<_>>();
    let summary = summarize(today, access.base_currency(), activity);
    let (transactions, _) = storage
        .transactions
        .search(PostedSearch {
            ledger_id,
            transaction_ids: None,
            account_ids: None,
            account_types: None,
            from: None,
            to: Some(today),
            text: None,
            min: None,
            max: None,
            sort: Sort::Date,
            order: Order::Desc,
            after: None,
            limit: 5,
        })
        .await?;
    let recent = transactions
        .into_iter()
        .map(|txn| Recent {
            kind: if txn
                .entries
                .iter()
                .filter(|e| e.entry_type == EntryType::Credit)
                .all(|e| revenue.contains(&e.account_id))
            {
                RecentKind::Income
            } else {
                summary
                    .as_ref()
                    .and_then(|s| {
                        s.categories
                            .iter()
                            .position(|c| txn.entries.iter().any(|e| e.account_id == c.id))
                    })
                    .map_or(RecentKind::Other, RecentKind::Expense)
            },
            amount: txn.total(),
            accounts: txn.accounts_label(),
            description: txn.description,
            date: txn.date,
        })
        .collect();
    let mut imports = Vec::new();
    let mut renewal = None;
    if access.role().can_edit() && !access.is_archived() {
        imports = storage
            .bank_transactions
            .search(BankSearch {
                user_id,
                ledger_id,
                bank_account_id: None,
                from: None,
                to: None,
                status: Some(BankStatus::Pending),
                after: None,
                limit: 4,
            })
            .await?
            .into_iter()
            .filter(|row| row.amount.currency == access.base_currency())
            .map(|row| Import {
                id: row.id,
                bank: row.bank_account_name,
                description: row.description,
                amount: row.amount,
                date: row.date,
            })
            .collect();
        let now = Utc::now();
        renewal = storage
            .bank_accounts
            .list(user_id)
            .await?
            .into_iter()
            .filter(|a| {
                !a.is_manual
                    && a.assignment
                        .as_ref()
                        .is_some_and(|a| a.ledger_id == ledger_id)
            })
            .filter_map(|account| {
                let until = account.access_valid_until?;
                let days = (until.date_naive() - now.date_naive()).num_days();
                (days <= 14).then(|| Renewal {
                    id: account.id,
                    name: account.display_name().to_owned(),
                    days: if until <= now { -1 } else { days },
                })
            })
            .min_by_key(|r| r.days);
    }
    Ok(DashboardData {
        ledger_id,
        today,
        has_accounts,
        summary,
        recent,
        imports,
        renewal,
    })
}

fn summarize(today: NaiveDate, currency: &str, activity: Vec<ActivityBucket>) -> Option<Summary> {
    let mut changes = vec![0_i128; today.day() as usize + 1];
    let mut income = 0_i128;
    let mut expenses = BTreeMap::new();
    for row in activity {
        let amount = i128::from(row.debits) - i128::from(row.credits);
        match row.account_type? {
            AccountType::Asset | AccountType::Liability => {
                let day = row.period.map_or(0, |date| date.day() as usize);
                changes[day] += amount;
            }
            AccountType::Revenue if row.period.is_some() => income -= amount,
            AccountType::Expense if row.period.is_some() => {
                let (_, total) = expenses
                    .entry(row.account_id?)
                    .or_insert((row.account_name?, 0_i128));
                *total += amount;
            }
            _ => {}
        }
    }
    let money = |v: i128| Some(Money::new(i64::try_from(v).ok()?, currency));
    let mut balance = 0;
    let daily = changes
        .into_iter()
        .map(|change| {
            balance += change;
            money(balance)
        })
        .collect::<Option<Vec<_>>>()?;
    let spent = expenses.values().map(|(_, v)| *v).sum::<i128>();
    let mut categories = expenses
        .into_iter()
        .filter(|(_, (_, v))| *v != 0)
        .map(|(id, (name, v))| {
            Some(Category {
                id,
                name,
                amount: money(v)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    categories.sort_by_key(|c| std::cmp::Reverse(c.amount.amount));
    Some(Summary {
        daily,
        income: money(income)?,
        spent: money(spent)?,
        kept: money(income - spent)?,
        categories,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn activity(kind: AccountType, day: Option<u32>, amount: i64) -> ActivityBucket {
        ActivityBucket {
            account_id: Some(Uuid::nil()),
            account_name: Some(kind.to_string()),
            account_type: Some(kind),
            period: day.and_then(|day| NaiveDate::from_ymd_opt(2026, 1, day)),
            debits: amount.max(0),
            credits: (-amount).max(0),
            count: 1,
        }
    }

    #[test]
    fn opening_position_and_month_to_date_flows_are_distinct() {
        use AccountType::*;
        let today = NaiveDate::from_ymd_opt(2026, 1, 4).unwrap();
        let summary = summarize(
            today,
            "JPY",
            vec![
                activity(Asset, None, 1000),
                activity(Liability, None, -300),
                activity(Expense, None, 500),
                activity(Revenue, None, -200),
                activity(Equity, None, -1000),
                activity(Asset, Some(1), 300),
                activity(Revenue, Some(1), -300),
                activity(Asset, Some(2), -100),
                activity(Liability, Some(2), 100),
                activity(Expense, Some(2), 90),
                activity(Asset, Some(2), -90),
                activity(Expense, Some(4), -15),
                activity(Asset, Some(4), 15),
            ],
        )
        .unwrap();
        assert_eq!(
            summary.daily,
            [700, 1000, 910, 910, 925].map(|v| Money::new(v, "JPY"))
        );
        assert_eq!(summary.income.amount, 300);
        assert_eq!(summary.spent.amount, 75);
        assert_eq!(summary.kept.amount, 225);
        assert_eq!(summary.categories.len(), 1);
        assert_eq!(summary.categories[0].amount, summary.spent);
    }

    #[test]
    fn first_day_and_overflow() {
        let today = NaiveDate::from_ymd_opt(2024, 2, 1).unwrap();
        let empty = summarize(today, "SEK", vec![]).unwrap();
        assert_eq!(empty.daily, vec![Money::zero("SEK"); 2]);
        assert!(summarize(
            today,
            "SEK",
            vec![
                activity(AccountType::Asset, None, i64::MAX),
                activity(AccountType::Asset, Some(1), 1),
            ]
        )
        .is_none());
    }
}
