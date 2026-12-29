use proptest::{collection::vec, prelude::*, sample::select};
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::models::{
    currency::{iso_currencies, IsoCurrencyDef, Money},
    transaction::{EntryType, JournalEntryInput},
};

pub const ACCOUNTS: usize = 4;

const LARGEST_LINE: i64 = 1_000_000_000_000;

pub fn iso_currency() -> impl Strategy<Value = IsoCurrencyDef> {
    select(iso_currencies())
}

pub fn minor_units() -> impl Strategy<Value = i64> {
    prop_oneof![-100_000..=100_000_i64, -i64::MAX..=i64::MAX]
}

pub fn money() -> impl Strategy<Value = Money> {
    (minor_units(), iso_currency()).prop_map(|(amount, currency)| Money::new(amount, currency.code))
}

pub fn decimal() -> impl Strategy<Value = Decimal> {
    let largest = Decimal::MAX.mantissa();
    prop_oneof![
        3 => (-10_000_000..=10_000_000_i128, 0..=6_u32),
        2 => (i128::from(i64::MIN)..=i128::from(i64::MAX), 0..=10_u32),
        1 => (-largest..=largest, 0..=Decimal::MAX_SCALE),
    ]
    .prop_map(|(mantissa, scale)| Decimal::from_i128_with_scale(mantissa, scale))
}

#[derive(Debug, Clone)]
pub struct Line {
    pub account: usize,
    pub entry_type: EntryType,
    pub amount: i64,
}

impl Line {
    pub fn entry(&self, accounts: &[Uuid; ACCOUNTS], currency: &str) -> JournalEntryInput {
        JournalEntryInput {
            account_id: accounts[self.account],
            entry_type: self.entry_type,
            amount: Money::new(self.amount, currency),
            original: None,
            memo: None,
            bank_transaction_id: None,
        }
    }
}

pub fn balanced_lines() -> impl Strategy<Value = Vec<Line>> {
    vec(1..=LARGEST_LINE, 1..=4)
        .prop_flat_map(|debits| {
            let total = debits.iter().sum::<i64>();
            (Just(debits), Just(total), vec(0..=total, 0..=3))
        })
        .prop_map(|(debits, total, mut cuts)| {
            cuts.extend([0, total]);
            cuts.sort_unstable();
            let credits = cuts
                .windows(2)
                .map(|cut| cut[1] - cut[0])
                .filter(|amount| *amount > 0);

            debits
                .iter()
                .map(|amount| (EntryType::Debit, *amount))
                .chain(credits.map(|amount| (EntryType::Credit, amount)))
                .collect::<Vec<_>>()
        })
        .prop_shuffle()
        .prop_flat_map(|amounts| {
            let count = amounts.len();
            (Just(amounts), vec(0..ACCOUNTS, count))
        })
        .prop_map(|(amounts, accounts)| {
            amounts
                .into_iter()
                .zip(accounts)
                .map(|((entry_type, amount), account)| Line {
                    account,
                    entry_type,
                    amount,
                })
                .collect()
        })
}
