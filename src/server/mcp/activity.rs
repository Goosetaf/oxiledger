use chrono::{Datelike, Days, Months, NaiveDate};
use schemars::JsonSchema;
use serde::Serialize;
use uuid::Uuid;

use crate::{
    models::{account::AccountType, currency::Money},
    storage::accounts::{ActivityBucket, Interval},
};

const TOO_LARGE: &str =
    "Over 1000 activity rows. Narrow the date or account selection or use a coarser interval.";
const OVERFLOW: &str = "Balance exceeds the supported range.";

#[derive(Serialize, JsonSchema)]
pub(super) struct ActivityRow {
    account_id: Option<Uuid>,
    account_name: Option<String>,
    account_type: Option<AccountType>,
    from: NaiveDate,
    to: NaiveDate,
    opening_balance: String,
    debits: String,
    credits: String,
    net_change: String,
    closing_balance: String,
    transaction_count: i64,
}

fn next(date: NaiveDate, interval: Interval) -> Option<NaiveDate> {
    let months = match interval {
        Interval::Day => return date.succ_opt(),
        Interval::Week => {
            return date.checked_add_days(Days::new(
                7 - u64::from(date.weekday().num_days_from_monday()),
            ))
        }
        Interval::Month => 1,
        Interval::Quarter => 3 - date.month0() % 3,
        Interval::Year => 12 - date.month0(),
        Interval::Total => return None,
    };
    date.with_day(1)?.checked_add_months(Months::new(months))
}

pub(super) fn rows(
    buckets: Vec<ActivityBucket>,
    from: NaiveDate,
    to: NaiveDate,
    interval: Interval,
    currency: &str,
) -> Result<Vec<ActivityRow>, String> {
    if buckets.len() > 2000 {
        return Err(TOO_LARGE.into());
    }
    let money = |n| Money::new(n, currency).input_amount();
    let mut rows = vec![];
    for group in
        buckets.chunk_by(|a, b| a.account_id == b.account_id && a.account_type == b.account_type)
    {
        let key = &group[0];
        let mut balance = group
            .iter()
            .find(|b| b.period.is_none())
            .map_or(0, |b| b.debits - b.credits);
        let mut periods = group.iter().filter(|b| b.period.is_some()).peekable();
        let mut start = from;
        loop {
            if rows.len() == 1000 {
                return Err(TOO_LARGE.into());
            }
            let end = next(start, interval)
                .and_then(|d| d.pred_opt())
                .map_or(to, |d| d.min(to));
            let (debits, credits, count) = periods
                .next_if(|b| b.period.is_some_and(|p| p <= end))
                .map_or((0, 0, 0), |b| (b.debits, b.credits, b.count));
            let change = debits - credits;
            let closing = balance.checked_add(change).ok_or(OVERFLOW)?;
            rows.push(ActivityRow {
                account_id: key.account_id,
                account_name: key.account_name.clone(),
                account_type: key.account_type,
                from: start,
                to: end,
                opening_balance: money(balance),
                debits: money(debits),
                credits: money(credits),
                net_change: money(change),
                closing_balance: money(closing),
                transaction_count: count,
            });
            if end == to {
                break;
            }
            balance = closing;
            start = end.succ_opt().ok_or("Date out of range")?;
        }
    }
    Ok(rows)
}
