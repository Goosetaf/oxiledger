use chrono::NaiveDate;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Money {
    pub amount: i64,
    pub currency: String,
}

impl Money {
    pub fn new(amount: i64, currency: impl Into<String>) -> Self {
        Self {
            amount,
            currency: currency.into(),
        }
    }

    pub fn zero(currency: impl Into<String>) -> Self {
        Self::new(0, currency)
    }

    pub fn minor_unit(&self) -> u32 {
        minor_unit_for(&self.currency)
    }

    pub fn abs(&self) -> Self {
        Self::new(self.amount.saturating_abs(), self.currency.clone())
    }

    pub fn checked_add(&self, other: &Self) -> Option<Self> {
        if self.currency != other.currency {
            return None;
        }
        Some(Self::new(
            self.amount.checked_add(other.amount)?,
            self.currency.clone(),
        ))
    }

    pub fn checked_sub(&self, other: &Self) -> Option<Self> {
        if self.currency != other.currency {
            return None;
        }
        Some(Self::new(
            self.amount.checked_sub(other.amount)?,
            self.currency.clone(),
        ))
    }

    pub fn parse(input: &str, currency: impl Into<String>) -> Result<Self, String> {
        let currency = currency.into();
        let minor_unit = minor_unit_for(&currency);
        let amount = Decimal::from_str_exact(input.trim())
            .map_err(|_| "Invalid amount".to_string())?
            .normalize();
        if amount.scale() > minor_unit {
            return Err(format!(
                "Amount has more than {minor_unit} decimal place(s)"
            ));
        }
        Self::rounded(amount, minor_unit, currency)
    }

    pub fn from_decimal(amount: Decimal, currency: impl Into<String>) -> Result<Self, String> {
        let currency = currency.into();
        Self::rounded(amount, minor_unit_for(&currency), currency)
    }

    fn rounded(amount: Decimal, minor_unit: u32, currency: String) -> Result<Self, String> {
        let mut scaled =
            amount.round_dp_with_strategy(minor_unit, RoundingStrategy::MidpointAwayFromZero);
        scaled.rescale(minor_unit);
        match i64::try_from(scaled.mantissa()) {
            Ok(amount) if amount != i64::MIN => Ok(Self { amount, currency }),
            _ => Err("Amount out of range".to_string()),
        }
    }

    fn decimal(&self) -> Decimal {
        Decimal::new(self.amount, self.minor_unit())
    }

    pub fn input_amount(&self) -> String {
        self.decimal().to_string()
    }

    pub fn format_amount(&self) -> String {
        let plain = self.input_amount();
        let unsigned = plain.trim_start_matches('-');
        let (whole, decimals) = unsigned.split_once('.').unwrap_or((unsigned, ""));

        let mut formatted = String::new();
        if self.amount < 0 {
            formatted.push('\u{2212}');
        }
        for (index, digit) in whole.chars().enumerate() {
            if index > 0 && (whole.len() - index).is_multiple_of(3) {
                formatted.push('\u{a0}');
            }
            formatted.push(digit);
        }
        if !decimals.is_empty() {
            formatted.push(',');
            formatted.push_str(decimals);
        }
        formatted
    }

    pub fn implied_rate_to(&self, original: &Money) -> Option<String> {
        if self.amount == 0 || original.amount == 0 {
            return None;
        }
        let raw_rate = self.decimal().abs().checked_div(original.decimal().abs())?;
        let precision = if raw_rate >= Decimal::new(1, 2) {
            4
        } else if raw_rate >= Decimal::new(1, 4) {
            6
        } else {
            8
        };
        let rate = raw_rate
            .round_dp_with_strategy(precision, RoundingStrategy::MidpointAwayFromZero)
            .normalize();
        if rate.is_zero() {
            return None;
        }
        let rate = rate.to_string().replace('.', ",");
        Some(format!(
            "{rate}\u{a0}{}/{}",
            self.currency, original.currency
        ))
    }

    pub fn format_receipt(&self, prefix: &str, original: &Money) -> String {
        match self.implied_rate_to(original) {
            Some(rate) => format!("{prefix} {original} ({rate})"),
            None => format!("{prefix} {original}"),
        }
    }
}

impl std::fmt::Display for Money {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}\u{a0}{}", self.format_amount(), self.currency)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, strum::EnumString)]
#[strum(serialize_all = "lowercase")]
pub enum CurrencyKind {
    Iso,
    Custom,
}

impl CurrencyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            CurrencyKind::Iso => "iso",
            CurrencyKind::Custom => "custom",
        }
    }
}

impl std::fmt::Display for CurrencyKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Currency {
    pub code: String,
    pub numeric_code: Option<i16>,
    pub name: String,
    pub minor_unit: i16,
    pub symbol: Option<String>,
    pub kind: CurrencyKind,
    pub withdrawn_on: Option<NaiveDate>,
    pub is_active: bool,
}

impl Currency {
    pub fn money(&self, amount: Decimal) -> Result<Money, String> {
        let minor_unit = u32::try_from(self.minor_unit)
            .map_err(|_| format!("Invalid minor unit {}", self.minor_unit))?;
        Money::rounded(amount, minor_unit, self.code.clone())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsoCurrencyDef {
    pub code: &'static str,
    pub numeric_code: i16,
    pub name: &'static str,
    pub minor_unit: i16,
    pub symbol: Option<&'static str>,
}

const fn iso(
    code: &'static str,
    numeric_code: i16,
    name: &'static str,
    minor_unit: i16,
    symbol: Option<&'static str>,
) -> IsoCurrencyDef {
    IsoCurrencyDef {
        code,
        numeric_code,
        name,
        minor_unit,
        symbol,
    }
}

const ISO_CURRENCIES: &[IsoCurrencyDef] = &[
    iso("AED", 784, "UAE Dirham", 2, Some("د.إ")),
    iso("AFN", 971, "Afghani", 2, Some("؋")),
    iso("ALL", 8, "Lek", 2, Some("L")),
    iso("AMD", 51, "Armenian Dram", 2, Some("֏")),
    iso("AOA", 973, "Kwanza", 2, Some("Kz")),
    iso("ARS", 32, "Argentine Peso", 2, Some("$")),
    iso("AUD", 36, "Australian Dollar", 2, Some("A$")),
    iso("AWG", 533, "Aruban Florin", 2, Some("ƒ")),
    iso("AZN", 944, "Azerbaijan Manat", 2, Some("₼")),
    iso("BAM", 977, "Convertible Mark", 2, Some("KM")),
    iso("BBD", 52, "Barbados Dollar", 2, Some("$")),
    iso("BDT", 50, "Taka", 2, Some("৳")),
    iso("BGN", 975, "Bulgarian Lev", 2, Some("лв")),
    iso("BHD", 48, "Bahraini Dinar", 3, Some(".د.ب")),
    iso("BIF", 108, "Burundi Franc", 0, Some("Fr")),
    iso("BMD", 60, "Bermudian Dollar", 2, Some("$")),
    iso("BND", 96, "Brunei Dollar", 2, Some("$")),
    iso("BOB", 68, "Boliviano", 2, Some("Bs.")),
    iso("BRL", 986, "Brazilian Real", 2, Some("R$")),
    iso("BSD", 44, "Bahamian Dollar", 2, Some("$")),
    iso("BTN", 64, "Ngultrum", 2, Some("Nu.")),
    iso("BWP", 72, "Pula", 2, Some("P")),
    iso("BYN", 933, "Belarusian Ruble", 2, Some("Br")),
    iso("BZD", 84, "Belize Dollar", 2, Some("BZ$")),
    iso("CAD", 124, "Canadian Dollar", 2, Some("CA$")),
    iso("CDF", 976, "Congolese Franc", 2, Some("FC")),
    iso("CHF", 756, "Swiss Franc", 2, Some("CHF")),
    iso("CLF", 990, "Unidad de Fomento", 4, None),
    iso("CLP", 152, "Chilean Peso", 0, Some("$")),
    iso("CNY", 156, "Yuan Renminbi", 2, Some("¥")),
    iso("COP", 170, "Colombian Peso", 2, Some("$")),
    iso("CRC", 188, "Costa Rican Colon", 2, Some("₡")),
    iso("CUP", 192, "Cuban Peso", 2, Some("$")),
    iso("CVE", 132, "Cabo Verde Escudo", 2, Some("$")),
    iso("CZK", 203, "Czech Koruna", 2, Some("Kč")),
    iso("DJF", 262, "Djibouti Franc", 0, Some("Fdj")),
    iso("DKK", 208, "Danish Krone", 2, Some("kr")),
    iso("DOP", 214, "Dominican Peso", 2, Some("RD$")),
    iso("DZD", 12, "Algerian Dinar", 2, Some("د.ج")),
    iso("EGP", 818, "Egyptian Pound", 2, Some("£")),
    iso("ERN", 232, "Nakfa", 2, Some("Nfk")),
    iso("ETB", 230, "Ethiopian Birr", 2, Some("Br")),
    iso("EUR", 978, "Euro", 2, Some("€")),
    iso("FJD", 242, "Fiji Dollar", 2, Some("$")),
    iso("FKP", 238, "Falkland Islands Pound", 2, Some("£")),
    iso("GBP", 826, "Pound Sterling", 2, Some("£")),
    iso("GEL", 981, "Lari", 2, Some("₾")),
    iso("GHS", 936, "Ghana Cedi", 2, Some("₵")),
    iso("GIP", 292, "Gibraltar Pound", 2, Some("£")),
    iso("GMD", 270, "Dalasi", 2, Some("D")),
    iso("GNF", 324, "Guinean Franc", 0, Some("FG")),
    iso("GTQ", 320, "Quetzal", 2, Some("Q")),
    iso("GYD", 328, "Guyana Dollar", 2, Some("$")),
    iso("HKD", 344, "Hong Kong Dollar", 2, Some("HK$")),
    iso("HNL", 340, "Lempira", 2, Some("L")),
    iso("HTG", 332, "Gourde", 2, Some("G")),
    iso("HUF", 348, "Forint", 2, Some("Ft")),
    iso("IDR", 360, "Rupiah", 2, Some("Rp")),
    iso("ILS", 376, "New Israeli Sheqel", 2, Some("₪")),
    iso("INR", 356, "Indian Rupee", 2, Some("₹")),
    iso("IQD", 368, "Iraqi Dinar", 3, Some("ع.د")),
    iso("IRR", 364, "Iranian Rial", 2, Some("﷼")),
    iso("ISK", 352, "Iceland Krona", 0, Some("kr")),
    iso("JMD", 388, "Jamaican Dollar", 2, Some("J$")),
    iso("JOD", 400, "Jordanian Dinar", 3, Some("JD")),
    iso("JPY", 392, "Yen", 0, Some("¥")),
    iso("KES", 404, "Kenyan Shilling", 2, Some("KSh")),
    iso("KGS", 417, "Som", 2, Some("с")),
    iso("KHR", 116, "Riel", 2, Some("៛")),
    iso("KMF", 174, "Comorian Franc", 0, Some("CF")),
    iso("KPW", 408, "North Korean Won", 2, Some("₩")),
    iso("KRW", 410, "Won", 0, Some("₩")),
    iso("KWD", 414, "Kuwaiti Dinar", 3, Some("KD")),
    iso("KYD", 136, "Cayman Islands Dollar", 2, Some("$")),
    iso("KZT", 398, "Tenge", 2, Some("₸")),
    iso("LAK", 418, "Lao Kip", 2, Some("₭")),
    iso("LBP", 422, "Lebanese Pound", 2, Some("£")),
    iso("LKR", 144, "Sri Lanka Rupee", 2, Some("Rs")),
    iso("LRD", 430, "Liberian Dollar", 2, Some("$")),
    iso("LSL", 426, "Loti", 2, Some("L")),
    iso("LYD", 434, "Libyan Dinar", 3, Some("LD")),
    iso("MAD", 504, "Moroccan Dirham", 2, Some("MAD")),
    iso("MDL", 498, "Moldovan Leu", 2, Some("L")),
    iso("MGA", 969, "Malagasy Ariary", 2, Some("Ar")),
    iso("MKD", 807, "Denar", 2, Some("ден")),
    iso("MMK", 104, "Kyat", 2, Some("K")),
    iso("MNT", 496, "Tugrik", 2, Some("₮")),
    iso("MOP", 446, "Pataca", 2, Some("MOP$")),
    iso("MRU", 929, "Ouguiya", 2, Some("UM")),
    iso("MUR", 480, "Mauritius Rupee", 2, Some("Rs")),
    iso("MVR", 462, "Rufiyaa", 2, Some("Rf")),
    iso("MWK", 454, "Malawi Kwacha", 2, Some("MK")),
    iso("MXN", 484, "Mexican Peso", 2, Some("MX$")),
    iso("MYR", 458, "Malaysian Ringgit", 2, Some("RM")),
    iso("MZN", 943, "Mozambique Metical", 2, Some("MT")),
    iso("NAD", 516, "Namibia Dollar", 2, Some("$")),
    iso("NGN", 566, "Naira", 2, Some("₦")),
    iso("NIO", 558, "Cordoba Oro", 2, Some("C$")),
    iso("NOK", 578, "Norwegian Krone", 2, Some("kr")),
    iso("NPR", 524, "Nepalese Rupee", 2, Some("Rs")),
    iso("NZD", 554, "New Zealand Dollar", 2, Some("NZ$")),
    iso("OMR", 512, "Rial Omani", 3, Some("﷼")),
    iso("PAB", 590, "Balboa", 2, Some("B/.")),
    iso("PEN", 604, "Sol", 2, Some("S/")),
    iso("PGK", 598, "Kina", 2, Some("K")),
    iso("PHP", 608, "Philippine Peso", 2, Some("₱")),
    iso("PKR", 586, "Pakistan Rupee", 2, Some("Rs")),
    iso("PLN", 985, "Zloty", 2, Some("zł")),
    iso("PYG", 600, "Guarani", 0, Some("₲")),
    iso("QAR", 634, "Qatari Rial", 2, Some("﷼")),
    iso("RON", 946, "Romanian Leu", 2, Some("lei")),
    iso("RSD", 941, "Serbian Dinar", 2, Some("din")),
    iso("RUB", 643, "Russian Ruble", 2, Some("₽")),
    iso("RWF", 646, "Rwanda Franc", 0, Some("FRw")),
    iso("SAR", 682, "Saudi Riyal", 2, Some("﷼")),
    iso("SBD", 90, "Solomon Islands Dollar", 2, Some("$")),
    iso("SCR", 690, "Seychelles Rupee", 2, Some("Rs")),
    iso("SDG", 938, "Sudanese Pound", 2, Some("SDG")),
    iso("SEK", 752, "Swedish Krona", 2, Some("kr")),
    iso("SGD", 702, "Singapore Dollar", 2, Some("S$")),
    iso("SHP", 654, "Saint Helena Pound", 2, Some("£")),
    iso("SLE", 925, "Leone", 2, Some("Le")),
    iso("SOS", 706, "Somali Shilling", 2, Some("Sh")),
    iso("SRD", 968, "Surinam Dollar", 2, Some("$")),
    iso("SSP", 728, "South Sudanese Pound", 2, Some("£")),
    iso("STN", 930, "Dobra", 2, Some("Db")),
    iso("SVC", 222, "El Salvador Colon", 2, Some("₡")),
    iso("SYP", 760, "Syrian Pound", 2, Some("£")),
    iso("SZL", 748, "Lilangeni", 2, Some("E")),
    iso("THB", 764, "Baht", 2, Some("฿")),
    iso("TJS", 972, "Somoni", 2, Some("SM")),
    iso("TMT", 934, "Turkmenistan New Manat", 2, Some("T")),
    iso("TND", 788, "Tunisian Dinar", 3, Some("DT")),
    iso("TOP", 776, "Pa'anga", 2, Some("T$")),
    iso("TRY", 949, "Turkish Lira", 2, Some("₺")),
    iso("TTD", 780, "Trinidad and Tobago Dollar", 2, Some("TT$")),
    iso("TWD", 901, "New Taiwan Dollar", 2, Some("NT$")),
    iso("TZS", 834, "Tanzanian Shilling", 2, Some("TSh")),
    iso("UAH", 980, "Hryvnia", 2, Some("₴")),
    iso("UGX", 800, "Uganda Shilling", 0, Some("USh")),
    iso("USD", 840, "US Dollar", 2, Some("$")),
    iso("UYU", 858, "Peso Uruguayo", 2, Some("$U")),
    iso("UZS", 860, "Uzbekistan Sum", 2, Some("so'm")),
    iso("VED", 926, "Bolivar Soberano", 2, Some("Bs.D")),
    iso("VES", 928, "Bolivar Soberano", 2, Some("Bs.S")),
    iso("VND", 704, "Dong", 0, Some("₫")),
    iso("VUV", 548, "Vatu", 0, Some("VT")),
    iso("WST", 882, "Tala", 2, Some("WS$")),
    iso("XAF", 950, "CFA Franc BEAC", 0, Some("FCFA")),
    iso("XCD", 951, "East Caribbean Dollar", 2, Some("EC$")),
    iso("XCG", 532, "Caribbean Guilder", 2, Some("Cg")),
    iso("XOF", 952, "CFA Franc BCEAO", 0, Some("CFA")),
    iso("XPF", 953, "CFP Franc", 0, Some("₣")),
    iso("YER", 886, "Yemeni Rial", 2, Some("﷼")),
    iso("ZAR", 710, "Rand", 2, Some("R")),
    iso("ZMW", 967, "Zambian Kwacha", 2, Some("ZK")),
    iso("ZWG", 924, "Zimbabwe Gold", 2, Some("ZiG")),
];

pub const DEFAULT_CURRENCY: &str = "EUR";

pub fn iso_currencies() -> &'static [IsoCurrencyDef] {
    ISO_CURRENCIES
}

pub fn find_iso_currency(code: &str) -> Option<&'static IsoCurrencyDef> {
    let normalized = normalize_currency_code(code)?;
    ISO_CURRENCIES
        .binary_search_by_key(&normalized.as_str(), |c| c.code)
        .ok()
        .map(|idx| &ISO_CURRENCIES[idx])
}

pub fn normalize_currency_code(code: &str) -> Option<String> {
    let trimmed = code.trim();
    if trimmed.len() != 3 || !trimmed.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    Some(trimmed.to_ascii_uppercase())
}

fn minor_unit_for(code: &str) -> u32 {
    find_iso_currency(code)
        .map(|c| c.minor_unit as u32)
        .unwrap_or(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::strategies;
    use proptest::prelude::*;

    fn in_minor_units(amount: Decimal, minor_unit: i16) -> (i128, i128) {
        (
            amount.mantissa() * 10_i128.pow(minor_unit as u32),
            10_i128.pow(amount.scale()),
        )
    }

    fn storable(amount: i128) -> Option<i64> {
        i64::try_from(amount)
            .ok()
            .filter(|amount| *amount != i64::MIN)
    }

    proptest! {
        #[test]
        fn any_amount_is_read_back_unchanged(money in strategies::money()) {
            prop_assert_eq!(
                Money::parse(&money.input_amount(), money.currency.clone()),
                Ok(money)
            );
        }

        #[test]
        fn parsing_is_exact_or_refused(
            amount in strategies::decimal(),
            currency in strategies::iso_currency(),
        ) {
            let (numerator, denominator) = in_minor_units(amount, currency.minor_unit);
            let expected = (numerator % denominator == 0)
                .then_some(numerator / denominator)
                .and_then(storable)
                .map(|amount| Money::new(amount, currency.code));

            prop_assert_eq!(
                Money::parse(&amount.to_string(), currency.code).ok(),
                expected
            );
        }

        #[test]
        fn a_fraction_of_a_minor_unit_is_refused_however_small(
            money in strategies::money(),
            zeros in 0..=40_usize,
            digit in 1..=9_u8,
        ) {
            let amount = money.input_amount();
            let point = if amount.contains('.') { "" } else { "." };
            let input = format!("{amount}{point}{}{digit}", "0".repeat(zeros));

            prop_assert!(Money::parse(&input, money.currency).is_err(), "{}", input);
        }

        #[test]
        fn rounding_goes_to_the_nearest_minor_unit_and_halves_away_from_zero(
            amount in strategies::decimal(),
            minor_unit in 0..=8_i16,
        ) {
            let currency = Currency {
                code: "PTS".to_string(),
                numeric_code: None,
                name: "Points".to_string(),
                minor_unit,
                symbol: None,
                kind: CurrencyKind::Custom,
                withdrawn_on: None,
                is_active: true,
            };
            let (numerator, denominator) = in_minor_units(amount, minor_unit);
            let nearest =
                (numerator.abs() + denominator / 2) / denominator * numerator.signum();

            prop_assert_eq!(
                currency.money(amount).ok(),
                storable(nearest).map(|amount| Money::new(amount, "PTS"))
            );
        }

        #[test]
        fn formatting_only_changes_the_separators(money in strategies::money()) {
            let formatted = money.format_amount();
            let whole = formatted
                .trim_start_matches('\u{2212}')
                .split(',')
                .next()
                .unwrap();
            let mut groups = whole.split('\u{a0}');

            prop_assert!((1..=3).contains(&groups.next().unwrap().len()));
            prop_assert!(groups.all(|group| group.len() == 3));
            prop_assert_eq!(
                formatted
                    .replace('\u{a0}', "")
                    .replace('\u{2212}', "-")
                    .replace(',', "."),
                money.input_amount()
            );
        }
    }

    #[test]
    fn iso_catalog_is_sorted_unique_and_valid() {
        let mut prev: Option<&str> = None;
        for currency in ISO_CURRENCIES {
            assert_eq!(currency.code.len(), 3);
            assert!(currency.code.bytes().all(|b| b.is_ascii_uppercase()));
            assert!((0..=8).contains(&currency.minor_unit));
            if let Some(prev_code) = prev {
                assert!(
                    prev_code < currency.code,
                    "ISO_CURRENCIES must be strictly sorted: {prev_code} >= {}",
                    currency.code
                );
            }
            prev = Some(currency.code);
        }
        assert_eq!(find_iso_currency("eur").unwrap().minor_unit, 2);
        assert_eq!(find_iso_currency("SEK").unwrap().minor_unit, 2);
        assert_eq!(find_iso_currency("jpy").unwrap().minor_unit, 0);
        assert_eq!(find_iso_currency("kwd").unwrap().minor_unit, 3);
        assert_eq!(find_iso_currency("clf").unwrap().minor_unit, 4);
    }

    #[test]
    fn minor_unit_conversions_and_formatting_are_exact() {
        for (input, currency, expected) in [
            ("12.34", "EUR", 1234),
            ("-0.5", "EUR", -50),
            ("0.01", "EUR", 1),
            (" 5.00 ", "EUR", 500),
            ("1000", "JPY", 1000),
            ("1.234", "KWD", 1234),
        ] {
            assert_eq!(
                Money::parse(input, currency),
                Ok(Money::new(expected, currency))
            );
        }
        for (input, currency) in [
            ("0.009999999999999999999999999999", "EUR"),
            ("12.345", "EUR"),
            ("10.5", "JPY"),
            ("-9223372036854775808", "JPY"),
            ("ten", "EUR"),
        ] {
            assert!(Money::parse(input, currency).is_err(), "{input} {currency}");
        }
        assert!(Money::from_decimal(Decimal::from(i64::MIN), "JPY").is_err());

        assert_eq!(Money::new(57500, "SEK").to_string(), "575,00\u{a0}SEK");
        assert_eq!(Money::new(1500, "JPY").to_string(), "1\u{a0}500\u{a0}JPY");
        assert_eq!(
            Money::new(100, "EUR").checked_add(&Money::new(50, "EUR")),
            Some(Money::new(150, "EUR"))
        );
        assert_eq!(
            Money::new(100, "EUR").checked_add(&Money::new(50, "SEK")),
            None
        );
        assert_eq!(
            Money::new(i64::MAX, "EUR").checked_add(&Money::new(1, "EUR")),
            None
        );
    }

    #[test]
    fn a_currency_rounds_to_its_own_minor_unit() {
        let currency = Currency {
            code: "PTS".to_string(),
            numeric_code: None,
            name: "Points".to_string(),
            minor_unit: 3,
            symbol: None,
            kind: CurrencyKind::Custom,
            withdrawn_on: None,
            is_active: true,
        };
        assert_eq!(
            currency.money(Decimal::new(-12_345, 4)),
            Ok(Money::new(-1_235, "PTS"))
        );
        let invalid = Currency {
            minor_unit: -1,
            ..currency
        };
        assert!(invalid.money(Decimal::ONE).is_err());
    }

    #[test]
    fn amounts_are_grouped_for_reading() {
        for (amount, currency, expected) in [
            (0, "SEK", "0,00"),
            (5, "SEK", "0,05"),
            (-50, "SEK", "\u{2212}0,50"),
            (99_999, "SEK", "999,99"),
            (100_000, "SEK", "1\u{a0}000,00"),
            (-385_000_000, "SEK", "\u{2212}3\u{a0}850\u{a0}000,00"),
            (1_500, "JPY", "1\u{a0}500"),
            (-150, "JPY", "\u{2212}150"),
            (1_234_567, "KWD", "1\u{a0}234,567"),
        ] {
            assert_eq!(Money::new(amount, currency).format_amount(), expected);
        }
    }

    #[test]
    fn input_amounts_are_read_back_unchanged() {
        for (amount, currency, expected) in [
            (0, "SEK", "0.00"),
            (385_000_000, "SEK", "3850000.00"),
            (-50, "SEK", "-0.50"),
            (1_500, "JPY", "1500"),
        ] {
            let money = Money::new(amount, currency);
            assert_eq!(money.input_amount(), expected);
            assert_eq!(Money::parse(expected, currency), Ok(money));
        }
    }

    #[test]
    fn implied_rate_formats_cleanly() {
        assert_eq!(
            Money::new(57500, "SEK")
                .implied_rate_to(&Money::new(5000, "EUR"))
                .as_deref(),
            Some("11,5\u{a0}SEK/EUR")
        );
        assert_eq!(
            Money::new(-57500, "SEK")
                .implied_rate_to(&Money::new(-5000, "EUR"))
                .as_deref(),
            Some("11,5\u{a0}SEK/EUR")
        );
        assert_eq!(
            Money::new(185, "EUR")
                .implied_rate_to(&Money::new(50000, "VND"))
                .as_deref(),
            Some("0,000037\u{a0}EUR/VND")
        );
        assert!(Money::new(i64::MIN, "EUR")
            .implied_rate_to(&Money::new(i64::MIN, "USD"))
            .is_some());
        assert_eq!(
            Money::new(0, "SEK").implied_rate_to(&Money::new(5000, "EUR")),
            None
        );
    }
}
