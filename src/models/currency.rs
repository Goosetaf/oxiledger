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

    fn format_unsigned_amount(&self) -> (bool, String) {
        let plain = self.input_amount();
        let unsigned = plain.trim_start_matches('-');
        let (whole, decimals) = unsigned.split_once('.').unwrap_or((unsigned, ""));

        let mut formatted = String::new();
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
        (self.amount < 0, formatted)
    }

    pub fn format_amount(&self) -> String {
        let (negative, unsigned) = self.format_unsigned_amount();
        if negative {
            format!("\u{2212}{unsigned}")
        } else {
            unsigned
        }
    }

    pub fn format_with_symbol(&self) -> String {
        let symbol = find_iso_currency(&self.currency)
            .and_then(|def| def.symbol)
            .map(|sym| (sym.text, sym.placement));
        self.format_with_parts(symbol)
    }

    pub fn format_with(&self, symbol: Option<&CurrencySymbol>) -> String {
        self.format_with_parts(symbol.map(|sym| (sym.text.as_str(), sym.placement)))
    }

    fn format_with_parts(&self, symbol: Option<(&str, SymbolPlacement)>) -> String {
        let (negative, unsigned) = self.format_unsigned_amount();
        match symbol {
            Some((text, placement)) => placement.format(negative, &unsigned, text),
            None => SymbolPlacement::AfterSpaced.format(negative, &unsigned, &self.currency),
        }
    }

    pub fn figure_parts(&self) -> FigureParts {
        let (negative, unsigned) = self.format_unsigned_amount();
        let split = unsigned.find(',').unwrap_or(unsigned.len());
        let (whole, decimals) = unsigned.split_at(split);
        let (prefix, suffix) = match find_iso_currency(&self.currency).and_then(|def| def.symbol) {
            Some(sym) => sym.placement.affix(sym.text),
            None => SymbolPlacement::AfterSpaced.affix(&self.currency),
        };
        FigureParts {
            sign: if negative { "\u{2212}" } else { "" },
            prefix,
            whole: whole.to_string(),
            decimals: decimals.to_string(),
            suffix,
        }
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

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, strum::EnumString)]
#[strum(serialize_all = "snake_case")]
pub enum SymbolPlacement {
    Before,
    BeforeSpaced,
    After,
    AfterSpaced,
}

impl SymbolPlacement {
    pub const fn as_str(self) -> &'static str {
        match self {
            SymbolPlacement::Before => "before",
            SymbolPlacement::BeforeSpaced => "before_spaced",
            SymbolPlacement::After => "after",
            SymbolPlacement::AfterSpaced => "after_spaced",
        }
    }

    pub fn format(self, negative: bool, unsigned_digits: &str, symbol: &str) -> String {
        let sign = if negative { "\u{2212}" } else { "" };
        match self {
            SymbolPlacement::Before => format!("{sign}{symbol}{unsigned_digits}"),
            SymbolPlacement::BeforeSpaced => format!("{sign}{symbol}\u{a0}{unsigned_digits}"),
            SymbolPlacement::After => format!("{sign}{unsigned_digits}{symbol}"),
            SymbolPlacement::AfterSpaced => format!("{sign}{unsigned_digits}\u{a0}{symbol}"),
        }
    }

    pub fn affix(self, symbol: &str) -> (Option<String>, Option<String>) {
        match self {
            SymbolPlacement::Before => (Some(symbol.to_string()), None),
            SymbolPlacement::BeforeSpaced => (Some(format!("{symbol}\u{a0}")), None),
            SymbolPlacement::After => (None, Some(symbol.to_string())),
            SymbolPlacement::AfterSpaced => (None, Some(format!("\u{a0}{symbol}"))),
        }
    }
}

impl std::fmt::Display for SymbolPlacement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CurrencySymbol {
    pub text: String,
    pub placement: SymbolPlacement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsoSymbolDef {
    pub text: &'static str,
    pub placement: SymbolPlacement,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigureParts {
    pub sign: &'static str,
    pub prefix: Option<String>,
    pub whole: String,
    pub decimals: String,
    pub suffix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Currency {
    pub code: String,
    pub numeric_code: Option<i16>,
    pub name: String,
    pub minor_unit: i16,
    pub symbol: Option<CurrencySymbol>,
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
    pub symbol: Option<IsoSymbolDef>,
}

const fn before(text: &'static str) -> Option<IsoSymbolDef> {
    Some(IsoSymbolDef {
        text,
        placement: SymbolPlacement::Before,
    })
}

const fn before_spaced(text: &'static str) -> Option<IsoSymbolDef> {
    Some(IsoSymbolDef {
        text,
        placement: SymbolPlacement::BeforeSpaced,
    })
}

const fn after(text: &'static str) -> Option<IsoSymbolDef> {
    Some(IsoSymbolDef {
        text,
        placement: SymbolPlacement::After,
    })
}

const fn after_spaced(text: &'static str) -> Option<IsoSymbolDef> {
    Some(IsoSymbolDef {
        text,
        placement: SymbolPlacement::AfterSpaced,
    })
}

const fn iso(
    code: &'static str,
    numeric_code: i16,
    name: &'static str,
    minor_unit: i16,
    symbol: Option<IsoSymbolDef>,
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
    iso("AED", 784, "UAE Dirham", 2, after_spaced("د.إ")),
    iso("AFN", 971, "Afghani", 2, after_spaced("؋")),
    iso("ALL", 8, "Lek", 2, after_spaced("L")),
    iso("AMD", 51, "Armenian Dram", 2, after_spaced("֏")),
    iso("AOA", 973, "Kwanza", 2, after_spaced("Kz")),
    iso("ARS", 32, "Argentine Peso", 2, before("$")),
    iso("AUD", 36, "Australian Dollar", 2, before("A$")),
    iso("AWG", 533, "Aruban Florin", 2, before_spaced("ƒ")),
    iso("AZN", 944, "Azerbaijan Manat", 2, after_spaced("₼")),
    iso("BAM", 977, "Convertible Mark", 2, after_spaced("KM")),
    iso("BBD", 52, "Barbados Dollar", 2, before("$")),
    iso("BDT", 50, "Taka", 2, before("৳")),
    iso("BGN", 975, "Bulgarian Lev", 2, after_spaced("лв")),
    iso("BHD", 48, "Bahraini Dinar", 3, after_spaced(".د.ب")),
    iso("BIF", 108, "Burundi Franc", 0, after_spaced("Fr")),
    iso("BMD", 60, "Bermudian Dollar", 2, before("$")),
    iso("BND", 96, "Brunei Dollar", 2, before("$")),
    iso("BOB", 68, "Boliviano", 2, before_spaced("Bs.")),
    iso("BRL", 986, "Brazilian Real", 2, before_spaced("R$")),
    iso("BSD", 44, "Bahamian Dollar", 2, before("$")),
    iso("BTN", 64, "Ngultrum", 2, before_spaced("Nu.")),
    iso("BWP", 72, "Pula", 2, before("P")),
    iso("BYN", 933, "Belarusian Ruble", 2, after_spaced("Br")),
    iso("BZD", 84, "Belize Dollar", 2, before("BZ$")),
    iso("CAD", 124, "Canadian Dollar", 2, before("CA$")),
    iso("CDF", 976, "Congolese Franc", 2, after_spaced("FC")),
    iso("CHF", 756, "Swiss Franc", 2, before_spaced("CHF")),
    iso("CLF", 990, "Unidad de Fomento", 4, None),
    iso("CLP", 152, "Chilean Peso", 0, before("$")),
    iso("CNY", 156, "Yuan Renminbi", 2, before("¥")),
    iso("COP", 170, "Colombian Peso", 2, before("$")),
    iso("CRC", 188, "Costa Rican Colon", 2, before("₡")),
    iso("CUP", 192, "Cuban Peso", 2, before("$")),
    iso("CVE", 132, "Cabo Verde Escudo", 2, after_spaced("$")),
    iso("CZK", 203, "Czech Koruna", 2, after_spaced("Kč")),
    iso("DJF", 262, "Djibouti Franc", 0, after_spaced("Fdj")),
    iso("DKK", 208, "Danish Krone", 2, after_spaced("kr")),
    iso("DOP", 214, "Dominican Peso", 2, before("RD$")),
    iso("DZD", 12, "Algerian Dinar", 2, after_spaced("د.ج")),
    iso("EGP", 818, "Egyptian Pound", 2, before("£")),
    iso("ERN", 232, "Nakfa", 2, before_spaced("Nfk")),
    iso("ETB", 230, "Ethiopian Birr", 2, before_spaced("Br")),
    iso("EUR", 978, "Euro", 2, after_spaced("€")),
    iso("FJD", 242, "Fiji Dollar", 2, before("$")),
    iso("FKP", 238, "Falkland Islands Pound", 2, before("£")),
    iso("GBP", 826, "Pound Sterling", 2, before("£")),
    iso("GEL", 981, "Lari", 2, after_spaced("₾")),
    iso("GHS", 936, "Ghana Cedi", 2, before("₵")),
    iso("GIP", 292, "Gibraltar Pound", 2, before("£")),
    iso("GMD", 270, "Dalasi", 2, before("D")),
    iso("GNF", 324, "Guinean Franc", 0, after_spaced("FG")),
    iso("GTQ", 320, "Quetzal", 2, before("Q")),
    iso("GYD", 328, "Guyana Dollar", 2, before("$")),
    iso("HKD", 344, "Hong Kong Dollar", 2, before("HK$")),
    iso("HNL", 340, "Lempira", 2, before("L")),
    iso("HTG", 332, "Gourde", 2, after_spaced("G")),
    iso("HUF", 348, "Forint", 2, after_spaced("Ft")),
    iso("IDR", 360, "Rupiah", 2, before("Rp")),
    iso("ILS", 376, "New Israeli Sheqel", 2, before("₪")),
    iso("INR", 356, "Indian Rupee", 2, before("₹")),
    iso("IQD", 368, "Iraqi Dinar", 3, after_spaced("ع.د")),
    iso("IRR", 364, "Iranian Rial", 2, after_spaced("﷼")),
    iso("ISK", 352, "Iceland Krona", 0, after_spaced("kr")),
    iso("JMD", 388, "Jamaican Dollar", 2, before("J$")),
    iso("JOD", 400, "Jordanian Dinar", 3, after_spaced("JD")),
    iso("JPY", 392, "Yen", 0, before("¥")),
    iso("KES", 404, "Kenyan Shilling", 2, before_spaced("KSh")),
    iso("KGS", 417, "Som", 2, after_spaced("с")),
    iso("KHR", 116, "Riel", 2, before("៛")),
    iso("KMF", 174, "Comorian Franc", 0, after_spaced("CF")),
    iso("KPW", 408, "North Korean Won", 2, before("₩")),
    iso("KRW", 410, "Won", 0, before("₩")),
    iso("KWD", 414, "Kuwaiti Dinar", 3, after_spaced("KD")),
    iso("KYD", 136, "Cayman Islands Dollar", 2, before("$")),
    iso("KZT", 398, "Tenge", 2, after_spaced("₸")),
    iso("LAK", 418, "Lao Kip", 2, before("₭")),
    iso("LBP", 422, "Lebanese Pound", 2, before("£")),
    iso("LKR", 144, "Sri Lanka Rupee", 2, before_spaced("Rs")),
    iso("LRD", 430, "Liberian Dollar", 2, before("$")),
    iso("LSL", 426, "Loti", 2, before("L")),
    iso("LYD", 434, "Libyan Dinar", 3, after_spaced("LD")),
    iso("MAD", 504, "Moroccan Dirham", 2, after_spaced("MAD")),
    iso("MDL", 498, "Moldovan Leu", 2, after_spaced("L")),
    iso("MGA", 969, "Malagasy Ariary", 2, after_spaced("Ar")),
    iso("MKD", 807, "Denar", 2, after_spaced("ден")),
    iso("MMK", 104, "Kyat", 2, before("K")),
    iso("MNT", 496, "Tugrik", 2, before("₮")),
    iso("MOP", 446, "Pataca", 2, before("MOP$")),
    iso("MRU", 929, "Ouguiya", 2, after_spaced("UM")),
    iso("MUR", 480, "Mauritius Rupee", 2, before_spaced("Rs")),
    iso("MVR", 462, "Rufiyaa", 2, before_spaced("Rf")),
    iso("MWK", 454, "Malawi Kwacha", 2, before_spaced("MK")),
    iso("MXN", 484, "Mexican Peso", 2, before("MX$")),
    iso("MYR", 458, "Malaysian Ringgit", 2, before("RM")),
    iso("MZN", 943, "Mozambique Metical", 2, after_spaced("MT")),
    iso("NAD", 516, "Namibia Dollar", 2, before("$")),
    iso("NGN", 566, "Naira", 2, before("₦")),
    iso("NIO", 558, "Cordoba Oro", 2, before("C$")),
    iso("NOK", 578, "Norwegian Krone", 2, after_spaced("kr")),
    iso("NPR", 524, "Nepalese Rupee", 2, before_spaced("Rs")),
    iso("NZD", 554, "New Zealand Dollar", 2, before("NZ$")),
    iso("OMR", 512, "Rial Omani", 3, after_spaced("﷼")),
    iso("PAB", 590, "Balboa", 2, before_spaced("B/.")),
    iso("PEN", 604, "Sol", 2, before_spaced("S/")),
    iso("PGK", 598, "Kina", 2, before("K")),
    iso("PHP", 608, "Philippine Peso", 2, before("₱")),
    iso("PKR", 586, "Pakistan Rupee", 2, before_spaced("Rs")),
    iso("PLN", 985, "Zloty", 2, after_spaced("zł")),
    iso("PYG", 600, "Guarani", 0, before("₲")),
    iso("QAR", 634, "Qatari Rial", 2, after_spaced("﷼")),
    iso("RON", 946, "Romanian Leu", 2, after_spaced("lei")),
    iso("RSD", 941, "Serbian Dinar", 2, after_spaced("din")),
    iso("RUB", 643, "Russian Ruble", 2, after_spaced("₽")),
    iso("RWF", 646, "Rwanda Franc", 0, before_spaced("FRw")),
    iso("SAR", 682, "Saudi Riyal", 2, after_spaced("﷼")),
    iso("SBD", 90, "Solomon Islands Dollar", 2, before("$")),
    iso("SCR", 690, "Seychelles Rupee", 2, before_spaced("Rs")),
    iso("SDG", 938, "Sudanese Pound", 2, before_spaced("SDG")),
    iso("SEK", 752, "Swedish Krona", 2, after_spaced("kr")),
    iso("SGD", 702, "Singapore Dollar", 2, before("S$")),
    iso("SHP", 654, "Saint Helena Pound", 2, before("£")),
    iso("SLE", 925, "Leone", 2, before_spaced("Le")),
    iso("SOS", 706, "Somali Shilling", 2, before_spaced("Sh")),
    iso("SRD", 968, "Surinam Dollar", 2, before("$")),
    iso("SSP", 728, "South Sudanese Pound", 2, before("£")),
    iso("STN", 930, "Dobra", 2, before_spaced("Db")),
    iso("SVC", 222, "El Salvador Colon", 2, before("₡")),
    iso("SYP", 760, "Syrian Pound", 2, before("£")),
    iso("SZL", 748, "Lilangeni", 2, before("E")),
    iso("THB", 764, "Baht", 2, before("฿")),
    iso("TJS", 972, "Somoni", 2, after_spaced("SM")),
    iso("TMT", 934, "Turkmenistan New Manat", 2, after_spaced("T")),
    iso("TND", 788, "Tunisian Dinar", 3, after_spaced("DT")),
    iso("TOP", 776, "Pa'anga", 2, before("T$")),
    iso("TRY", 949, "Turkish Lira", 2, before("₺")),
    iso("TTD", 780, "Trinidad and Tobago Dollar", 2, before("TT$")),
    iso("TWD", 901, "New Taiwan Dollar", 2, before("NT$")),
    iso("TZS", 834, "Tanzanian Shilling", 2, before_spaced("TSh")),
    iso("UAH", 980, "Hryvnia", 2, after_spaced("₴")),
    iso("UGX", 800, "Uganda Shilling", 0, before_spaced("USh")),
    iso("USD", 840, "US Dollar", 2, before("$")),
    iso("UYU", 858, "Peso Uruguayo", 2, before_spaced("$U")),
    iso("UZS", 860, "Uzbekistan Sum", 2, after_spaced("so'm")),
    iso("VED", 926, "Bolivar Soberano", 2, before_spaced("Bs.D")),
    iso("VES", 928, "Bolivar Soberano", 2, before_spaced("Bs.S")),
    iso("VND", 704, "Dong", 0, after("₫")),
    iso("VUV", 548, "Vatu", 0, after_spaced("VT")),
    iso("WST", 882, "Tala", 2, before("WS$")),
    iso("XAF", 950, "CFA Franc BEAC", 0, after_spaced("FCFA")),
    iso("XCD", 951, "East Caribbean Dollar", 2, before("EC$")),
    iso("XCG", 532, "Caribbean Guilder", 2, before_spaced("Cg")),
    iso("XOF", 952, "CFA Franc BCEAO", 0, after_spaced("CFA")),
    iso("XPF", 953, "CFP Franc", 0, after_spaced("₣")),
    iso("YER", 886, "Yemeni Rial", 2, after_spaced("﷼")),
    iso("ZAR", 710, "Rand", 2, before("R")),
    iso("ZMW", 967, "Zambian Kwacha", 2, before_spaced("ZK")),
    iso("ZWG", 924, "Zimbabwe Gold", 2, before_spaced("ZiG")),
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
        assert_eq!(find_iso_currency("CLF").unwrap().symbol, None);
        for currency in ISO_CURRENCIES {
            if let Some(symbol) = currency.symbol {
                assert!(!symbol.text.is_empty());
                assert_eq!(symbol.placement.as_str().parse(), Ok(symbol.placement));
            }
        }
    }

    #[test]
    fn symbol_placement_formats_positive_negative_and_fallback_amounts() {
        for (amount, currency, expected) in [
            (0, "USD", "$0,00"),
            (5000, "USD", "$50,00"),
            (-5000, "USD", "\u{2212}$50,00"),
            (5000, "CHF", "CHF\u{a0}50,00"),
            (-5000, "CHF", "\u{2212}CHF\u{a0}50,00"),
            (5000, "VND", "5\u{a0}000₫"),
            (-5000, "VND", "\u{2212}5\u{a0}000₫"),
            (5000, "EUR", "50,00\u{a0}€"),
            (-5000, "EUR", "\u{2212}50,00\u{a0}€"),
            (57500, "SEK", "575,00\u{a0}kr"),
            (1500, "JPY", "¥1\u{a0}500"),
            (12345, "CLF", "1,2345\u{a0}CLF"),
            (-12345, "CLF", "\u{2212}1,2345\u{a0}CLF"),
            (500, "ZZZ", "5,00\u{a0}ZZZ"),
        ] {
            assert_eq!(Money::new(amount, currency).format_with_symbol(), expected);
        }

        let custom = CurrencySymbol {
            text: "★".to_string(),
            placement: SymbolPlacement::BeforeSpaced,
        };
        assert_eq!(
            Money::new(-1250, "PTS").format_with(Some(&custom)),
            "\u{2212}★\u{a0}12,50"
        );
        assert_eq!(Money::new(1250, "PTS").format_with(None), "12,50\u{a0}PTS");
    }

    #[test]
    fn figure_parts_places_sign_before_leading_symbol() {
        assert_eq!(
            Money::new(-123_450, "USD").figure_parts(),
            FigureParts {
                sign: "\u{2212}",
                prefix: Some("$".to_string()),
                whole: "1\u{a0}234".to_string(),
                decimals: ",50".to_string(),
                suffix: None,
            }
        );
        assert_eq!(
            Money::new(-5_000, "CHF").figure_parts(),
            FigureParts {
                sign: "\u{2212}",
                prefix: Some("CHF\u{a0}".to_string()),
                whole: "50".to_string(),
                decimals: ",00".to_string(),
                suffix: None,
            }
        );
        assert_eq!(
            Money::new(-5_000, "VND").figure_parts(),
            FigureParts {
                sign: "\u{2212}",
                prefix: None,
                whole: "5\u{a0}000".to_string(),
                decimals: String::new(),
                suffix: Some("₫".to_string()),
            }
        );
        assert_eq!(
            Money::new(5_000, "EUR").figure_parts(),
            FigureParts {
                sign: "",
                prefix: None,
                whole: "50".to_string(),
                decimals: ",00".to_string(),
                suffix: Some("\u{a0}€".to_string()),
            }
        );
        assert_eq!(
            Money::new(12_345, "CLF").figure_parts(),
            FigureParts {
                sign: "",
                prefix: None,
                whole: "1".to_string(),
                decimals: ",2345".to_string(),
                suffix: Some("\u{a0}CLF".to_string()),
            }
        );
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
