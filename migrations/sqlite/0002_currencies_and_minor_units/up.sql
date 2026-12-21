CREATE TABLE currencies (
    code         TEXT PRIMARY KEY NOT NULL
        CHECK (length(code) = 3 AND code = upper(code) AND code GLOB '[A-Z][A-Z][A-Z]'),
    numeric_code INTEGER,
    name         TEXT NOT NULL,
    minor_unit   INTEGER NOT NULL CHECK (minor_unit BETWEEN 0 AND 8),
    symbol       TEXT,
    kind         TEXT NOT NULL DEFAULT 'iso' CHECK (kind IN ('iso', 'custom')),
    withdrawn_on TEXT,
    is_active    INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
) STRICT;

INSERT OR IGNORE INTO currencies (code, numeric_code, name, minor_unit, symbol, kind, is_active) VALUES
    ('AED', 784, 'UAE Dirham', 2, 'د.إ', 'iso', 1),
    ('AFN', 971, 'Afghani', 2, '؋', 'iso', 1),
    ('ALL', 8, 'Lek', 2, 'L', 'iso', 1),
    ('AMD', 51, 'Armenian Dram', 2, '֏', 'iso', 1),
    ('AOA', 973, 'Kwanza', 2, 'Kz', 'iso', 1),
    ('ARS', 32, 'Argentine Peso', 2, '$', 'iso', 1),
    ('AUD', 36, 'Australian Dollar', 2, 'A$', 'iso', 1),
    ('AWG', 533, 'Aruban Florin', 2, 'ƒ', 'iso', 1),
    ('AZN', 944, 'Azerbaijan Manat', 2, '₼', 'iso', 1),
    ('BAM', 977, 'Convertible Mark', 2, 'KM', 'iso', 1),
    ('BBD', 52, 'Barbados Dollar', 2, '$', 'iso', 1),
    ('BDT', 50, 'Taka', 2, '৳', 'iso', 1),
    ('BGN', 975, 'Bulgarian Lev', 2, 'лв', 'iso', 1),
    ('BHD', 48, 'Bahraini Dinar', 3, '.د.ب', 'iso', 1),
    ('BIF', 108, 'Burundi Franc', 0, 'Fr', 'iso', 1),
    ('BMD', 60, 'Bermudian Dollar', 2, '$', 'iso', 1),
    ('BND', 96, 'Brunei Dollar', 2, '$', 'iso', 1),
    ('BOB', 68, 'Boliviano', 2, 'Bs.', 'iso', 1),
    ('BRL', 986, 'Brazilian Real', 2, 'R$', 'iso', 1),
    ('BSD', 44, 'Bahamian Dollar', 2, '$', 'iso', 1),
    ('BTN', 64, 'Ngultrum', 2, 'Nu.', 'iso', 1),
    ('BWP', 72, 'Pula', 2, 'P', 'iso', 1),
    ('BYN', 933, 'Belarusian Ruble', 2, 'Br', 'iso', 1),
    ('BZD', 84, 'Belize Dollar', 2, 'BZ$', 'iso', 1),
    ('CAD', 124, 'Canadian Dollar', 2, 'CA$', 'iso', 1),
    ('CDF', 976, 'Congolese Franc', 2, 'FC', 'iso', 1),
    ('CHF', 756, 'Swiss Franc', 2, 'CHF', 'iso', 1),
    ('CLF', 990, 'Unidad de Fomento', 4, NULL, 'iso', 1),
    ('CLP', 152, 'Chilean Peso', 0, '$', 'iso', 1),
    ('CNY', 156, 'Yuan Renminbi', 2, '¥', 'iso', 1),
    ('COP', 170, 'Colombian Peso', 2, '$', 'iso', 1),
    ('CRC', 188, 'Costa Rican Colon', 2, '₡', 'iso', 1),
    ('CUP', 192, 'Cuban Peso', 2, '$', 'iso', 1),
    ('CVE', 132, 'Cabo Verde Escudo', 2, '$', 'iso', 1),
    ('CZK', 203, 'Czech Koruna', 2, 'Kč', 'iso', 1),
    ('DJF', 262, 'Djibouti Franc', 0, 'Fdj', 'iso', 1),
    ('DKK', 208, 'Danish Krone', 2, 'kr', 'iso', 1),
    ('DOP', 214, 'Dominican Peso', 2, 'RD$', 'iso', 1),
    ('DZD', 12, 'Algerian Dinar', 2, 'د.ج', 'iso', 1),
    ('EGP', 818, 'Egyptian Pound', 2, '£', 'iso', 1),
    ('ERN', 232, 'Nakfa', 2, 'Nfk', 'iso', 1),
    ('ETB', 230, 'Ethiopian Birr', 2, 'Br', 'iso', 1),
    ('EUR', 978, 'Euro', 2, '€', 'iso', 1),
    ('FJD', 242, 'Fiji Dollar', 2, '$', 'iso', 1),
    ('FKP', 238, 'Falkland Islands Pound', 2, '£', 'iso', 1),
    ('GBP', 826, 'Pound Sterling', 2, '£', 'iso', 1),
    ('GEL', 981, 'Lari', 2, '₾', 'iso', 1),
    ('GHS', 936, 'Ghana Cedi', 2, '₵', 'iso', 1),
    ('GIP', 292, 'Gibraltar Pound', 2, '£', 'iso', 1),
    ('GMD', 270, 'Dalasi', 2, 'D', 'iso', 1),
    ('GNF', 324, 'Guinean Franc', 0, 'FG', 'iso', 1),
    ('GTQ', 320, 'Quetzal', 2, 'Q', 'iso', 1),
    ('GYD', 328, 'Guyana Dollar', 2, '$', 'iso', 1),
    ('HKD', 344, 'Hong Kong Dollar', 2, 'HK$', 'iso', 1),
    ('HNL', 340, 'Lempira', 2, 'L', 'iso', 1),
    ('HTG', 332, 'Gourde', 2, 'G', 'iso', 1),
    ('HUF', 348, 'Forint', 2, 'Ft', 'iso', 1),
    ('IDR', 360, 'Rupiah', 2, 'Rp', 'iso', 1),
    ('ILS', 376, 'New Israeli Sheqel', 2, '₪', 'iso', 1),
    ('INR', 356, 'Indian Rupee', 2, '₹', 'iso', 1),
    ('IQD', 368, 'Iraqi Dinar', 3, 'ع.د', 'iso', 1),
    ('IRR', 364, 'Iranian Rial', 2, '﷼', 'iso', 1),
    ('ISK', 352, 'Iceland Krona', 0, 'kr', 'iso', 1),
    ('JMD', 388, 'Jamaican Dollar', 2, 'J$', 'iso', 1),
    ('JOD', 400, 'Jordanian Dinar', 3, 'JD', 'iso', 1),
    ('JPY', 392, 'Yen', 0, '¥', 'iso', 1),
    ('KES', 404, 'Kenyan Shilling', 2, 'KSh', 'iso', 1),
    ('KGS', 417, 'Som', 2, 'с', 'iso', 1),
    ('KHR', 116, 'Riel', 2, '៛', 'iso', 1),
    ('KMF', 174, 'Comorian Franc', 0, 'CF', 'iso', 1),
    ('KPW', 408, 'North Korean Won', 2, '₩', 'iso', 1),
    ('KRW', 410, 'Won', 0, '₩', 'iso', 1),
    ('KWD', 414, 'Kuwaiti Dinar', 3, 'KD', 'iso', 1),
    ('KYD', 136, 'Cayman Islands Dollar', 2, '$', 'iso', 1),
    ('KZT', 398, 'Tenge', 2, '₸', 'iso', 1),
    ('LAK', 418, 'Lao Kip', 2, '₭', 'iso', 1),
    ('LBP', 422, 'Lebanese Pound', 2, '£', 'iso', 1),
    ('LKR', 144, 'Sri Lanka Rupee', 2, 'Rs', 'iso', 1),
    ('LRD', 430, 'Liberian Dollar', 2, '$', 'iso', 1),
    ('LSL', 426, 'Loti', 2, 'L', 'iso', 1),
    ('LYD', 434, 'Libyan Dinar', 3, 'LD', 'iso', 1),
    ('MAD', 504, 'Moroccan Dirham', 2, 'MAD', 'iso', 1),
    ('MDL', 498, 'Moldovan Leu', 2, 'L', 'iso', 1),
    ('MGA', 969, 'Malagasy Ariary', 2, 'Ar', 'iso', 1),
    ('MKD', 807, 'Denar', 2, 'ден', 'iso', 1),
    ('MMK', 104, 'Kyat', 2, 'K', 'iso', 1),
    ('MNT', 496, 'Tugrik', 2, '₮', 'iso', 1),
    ('MOP', 446, 'Pataca', 2, 'MOP$', 'iso', 1),
    ('MRU', 929, 'Ouguiya', 2, 'UM', 'iso', 1),
    ('MUR', 480, 'Mauritius Rupee', 2, 'Rs', 'iso', 1),
    ('MVR', 462, 'Rufiyaa', 2, 'Rf', 'iso', 1),
    ('MWK', 454, 'Malawi Kwacha', 2, 'MK', 'iso', 1),
    ('MXN', 484, 'Mexican Peso', 2, 'MX$', 'iso', 1),
    ('MYR', 458, 'Malaysian Ringgit', 2, 'RM', 'iso', 1),
    ('MZN', 943, 'Mozambique Metical', 2, 'MT', 'iso', 1),
    ('NAD', 516, 'Namibia Dollar', 2, '$', 'iso', 1),
    ('NGN', 566, 'Naira', 2, '₦', 'iso', 1),
    ('NIO', 558, 'Cordoba Oro', 2, 'C$', 'iso', 1),
    ('NOK', 578, 'Norwegian Krone', 2, 'kr', 'iso', 1),
    ('NPR', 524, 'Nepalese Rupee', 2, 'Rs', 'iso', 1),
    ('NZD', 554, 'New Zealand Dollar', 2, 'NZ$', 'iso', 1),
    ('OMR', 512, 'Rial Omani', 3, '﷼', 'iso', 1),
    ('PAB', 590, 'Balboa', 2, 'B/.', 'iso', 1),
    ('PEN', 604, 'Sol', 2, 'S/', 'iso', 1),
    ('PGK', 598, 'Kina', 2, 'K', 'iso', 1),
    ('PHP', 608, 'Philippine Peso', 2, '₱', 'iso', 1),
    ('PKR', 586, 'Pakistan Rupee', 2, 'Rs', 'iso', 1),
    ('PLN', 985, 'Zloty', 2, 'zł', 'iso', 1),
    ('PYG', 600, 'Guarani', 0, '₲', 'iso', 1),
    ('QAR', 634, 'Qatari Rial', 2, '﷼', 'iso', 1),
    ('RON', 946, 'Romanian Leu', 2, 'lei', 'iso', 1),
    ('RSD', 941, 'Serbian Dinar', 2, 'din', 'iso', 1),
    ('RUB', 643, 'Russian Ruble', 2, '₽', 'iso', 1),
    ('RWF', 646, 'Rwanda Franc', 0, 'FRw', 'iso', 1),
    ('SAR', 682, 'Saudi Riyal', 2, '﷼', 'iso', 1),
    ('SBD', 90, 'Solomon Islands Dollar', 2, '$', 'iso', 1),
    ('SCR', 690, 'Seychelles Rupee', 2, 'Rs', 'iso', 1),
    ('SDG', 938, 'Sudanese Pound', 2, 'SDG', 'iso', 1),
    ('SEK', 752, 'Swedish Krona', 2, 'kr', 'iso', 1),
    ('SGD', 702, 'Singapore Dollar', 2, 'S$', 'iso', 1),
    ('SHP', 654, 'Saint Helena Pound', 2, '£', 'iso', 1),
    ('SLE', 925, 'Leone', 2, 'Le', 'iso', 1),
    ('SOS', 706, 'Somali Shilling', 2, 'Sh', 'iso', 1),
    ('SRD', 968, 'Surinam Dollar', 2, '$', 'iso', 1),
    ('SSP', 728, 'South Sudanese Pound', 2, '£', 'iso', 1),
    ('STN', 930, 'Dobra', 2, 'Db', 'iso', 1),
    ('SVC', 222, 'El Salvador Colon', 2, '₡', 'iso', 1),
    ('SYP', 760, 'Syrian Pound', 2, '£', 'iso', 1),
    ('SZL', 748, 'Lilangeni', 2, 'E', 'iso', 1),
    ('THB', 764, 'Baht', 2, '฿', 'iso', 1),
    ('TJS', 972, 'Somoni', 2, 'SM', 'iso', 1),
    ('TMT', 934, 'Turkmenistan New Manat', 2, 'T', 'iso', 1),
    ('TND', 788, 'Tunisian Dinar', 3, 'DT', 'iso', 1),
    ('TOP', 776, 'Pa''anga', 2, 'T$', 'iso', 1),
    ('TRY', 949, 'Turkish Lira', 2, '₺', 'iso', 1),
    ('TTD', 780, 'Trinidad and Tobago Dollar', 2, 'TT$', 'iso', 1),
    ('TWD', 901, 'New Taiwan Dollar', 2, 'NT$', 'iso', 1),
    ('TZS', 834, 'Tanzanian Shilling', 2, 'TSh', 'iso', 1),
    ('UAH', 980, 'Hryvnia', 2, '₴', 'iso', 1),
    ('UGX', 800, 'Uganda Shilling', 0, 'USh', 'iso', 1),
    ('USD', 840, 'US Dollar', 2, '$', 'iso', 1),
    ('UYU', 858, 'Peso Uruguayo', 2, '$U', 'iso', 1),
    ('UZS', 860, 'Uzbekistan Sum', 2, 'so''m', 'iso', 1),
    ('VED', 926, 'Bolivar Soberano', 2, 'Bs.D', 'iso', 1),
    ('VES', 928, 'Bolivar Soberano', 2, 'Bs.S', 'iso', 1),
    ('VND', 704, 'Dong', 0, '₫', 'iso', 1),
    ('VUV', 548, 'Vatu', 0, 'VT', 'iso', 1),
    ('WST', 882, 'Tala', 2, 'WS$', 'iso', 1),
    ('XAF', 950, 'CFA Franc BEAC', 0, 'FCFA', 'iso', 1),
    ('XCD', 951, 'East Caribbean Dollar', 2, 'EC$', 'iso', 1),
    ('XCG', 532, 'Caribbean Guilder', 2, 'Cg', 'iso', 1),
    ('XOF', 952, 'CFA Franc BCEAO', 0, 'CFA', 'iso', 1),
    ('XPF', 953, 'CFP Franc', 0, '₣', 'iso', 1),
    ('YER', 886, 'Yemeni Rial', 2, '﷼', 'iso', 1),
    ('ZAR', 710, 'Rand', 2, 'R', 'iso', 1),
    ('ZMW', 967, 'Zambian Kwacha', 2, 'ZK', 'iso', 1),
    ('ZWG', 924, 'Zimbabwe Gold', 2, 'ZiG', 'iso', 1);

UPDATE bank_accounts
SET currency = CASE
    WHEN length(upper(trim(currency))) = 3 AND upper(trim(currency)) GLOB '[A-Z][A-Z][A-Z]'
        THEN upper(trim(currency))
    ELSE 'EUR'
END;

UPDATE bank_transactions
SET currency = CASE
    WHEN length(upper(trim(currency))) = 3 AND upper(trim(currency)) GLOB '[A-Z][A-Z][A-Z]'
        THEN upper(trim(currency))
    ELSE 'EUR'
END;

INSERT OR IGNORE INTO currencies (code, name, minor_unit, kind, is_active)
SELECT DISTINCT code, code, 2, 'custom', 1
FROM (
    SELECT currency AS code FROM bank_accounts
    UNION
    SELECT currency AS code FROM bank_transactions
) existing
WHERE code NOT IN (SELECT code FROM currencies);

UPDATE journal_entries
SET bank_transaction_id = (
    SELECT bt.id
    FROM bank_transactions bt
    WHERE bt.linked_journal_entry_id = journal_entries.id
      AND NOT EXISTS (
          SELECT 1
          FROM journal_entries existing
          WHERE existing.bank_transaction_id = bt.id
      )
    ORDER BY bt.imported_at ASC, bt.id ASC
    LIMIT 1
)
WHERE bank_transaction_id IS NULL
  AND EXISTS (
      SELECT 1
      FROM bank_transactions bt
      WHERE bt.linked_journal_entry_id = journal_entries.id
        AND NOT EXISTS (
            SELECT 1
            FROM journal_entries existing
            WHERE existing.bank_transaction_id = bt.id
        )
  );

CREATE TABLE bank_accounts_new (
    id                   TEXT PRIMARY KEY NOT NULL,
    user_id              TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    bank_connection_id   TEXT REFERENCES bank_connections(id) ON DELETE CASCADE,
    internal_account_id  TEXT REFERENCES accounts(id),
    provider_account_uid TEXT,
    iban                 TEXT,
    name                 TEXT,
    currency             TEXT NOT NULL DEFAULT 'EUR' REFERENCES currencies(code),
    is_manual            INTEGER NOT NULL DEFAULT 0 CHECK (is_manual IN (0, 1)),
    balance              INTEGER,
    last_synced_at       TEXT,
    created_at           TEXT NOT NULL
) STRICT;

INSERT INTO bank_accounts_new (
    id, user_id, bank_connection_id, internal_account_id, provider_account_uid,
    iban, name, currency, is_manual, balance, last_synced_at, created_at
)
SELECT
    ba.id,
    ba.user_id,
    ba.bank_connection_id,
    ba.internal_account_id,
    ba.provider_account_uid,
    ba.iban,
    ba.name,
    ba.currency,
    ba.is_manual,
    CASE
        WHEN ba.balance IS NULL THEN NULL
        WHEN c.minor_unit = 0 THEN CAST(ROUND(ba.balance / 10000.0) AS INTEGER)
        WHEN c.minor_unit = 1 THEN CAST(ROUND(ba.balance / 1000.0) AS INTEGER)
        WHEN c.minor_unit = 2 THEN CAST(ROUND(ba.balance / 100.0) AS INTEGER)
        WHEN c.minor_unit = 3 THEN CAST(ROUND(ba.balance / 10.0) AS INTEGER)
        WHEN c.minor_unit = 4 THEN ba.balance
        WHEN c.minor_unit = 5 THEN ba.balance * 10
        WHEN c.minor_unit = 6 THEN ba.balance * 100
        WHEN c.minor_unit = 7 THEN ba.balance * 1000
        WHEN c.minor_unit = 8 THEN ba.balance * 10000
    END,
    ba.last_synced_at,
    ba.created_at
FROM bank_accounts ba
JOIN currencies c ON c.code = ba.currency;

DROP TABLE bank_accounts;
ALTER TABLE bank_accounts_new RENAME TO bank_accounts;

CREATE INDEX idx_bank_accounts_user ON bank_accounts(user_id);
CREATE INDEX idx_bank_accounts_internal_account
    ON bank_accounts(internal_account_id)
    WHERE internal_account_id IS NOT NULL;
CREATE UNIQUE INDEX idx_bank_accounts_provider_uid
    ON bank_accounts(bank_connection_id, provider_account_uid)
    WHERE bank_connection_id IS NOT NULL AND provider_account_uid IS NOT NULL;

CREATE TABLE bank_transactions_new (
    id                TEXT PRIMARY KEY NOT NULL,
    bank_account_id   TEXT NOT NULL REFERENCES bank_accounts(id) ON DELETE CASCADE,
    user_id           TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    external_id       TEXT NOT NULL,
    date              TEXT NOT NULL,
    amount            INTEGER NOT NULL,
    currency          TEXT NOT NULL REFERENCES currencies(code),
    original_amount   INTEGER,
    original_currency TEXT REFERENCES currencies(code),
    description       TEXT NOT NULL,
    reference         TEXT,
    status            TEXT NOT NULL DEFAULT 'pending',
    imported_at       TEXT NOT NULL,
    UNIQUE (bank_account_id, external_id),
    CHECK ((original_amount IS NULL) = (original_currency IS NULL)),
    CHECK (original_amount IS NULL OR original_amount <> 0)
) STRICT;

INSERT INTO bank_transactions_new (
    id, bank_account_id, user_id, external_id, date, amount, currency,
    original_amount, original_currency, description, reference, status, imported_at
)
SELECT
    bt.id,
    bt.bank_account_id,
    bt.user_id,
    bt.external_id,
    bt.date,
    CASE
        WHEN c.minor_unit = 0 THEN CAST(ROUND(bt.amount / 10000.0) AS INTEGER)
        WHEN c.minor_unit = 1 THEN CAST(ROUND(bt.amount / 1000.0) AS INTEGER)
        WHEN c.minor_unit = 2 THEN CAST(ROUND(bt.amount / 100.0) AS INTEGER)
        WHEN c.minor_unit = 3 THEN CAST(ROUND(bt.amount / 10.0) AS INTEGER)
        WHEN c.minor_unit = 4 THEN bt.amount
        WHEN c.minor_unit = 5 THEN bt.amount * 10
        WHEN c.minor_unit = 6 THEN bt.amount * 100
        WHEN c.minor_unit = 7 THEN bt.amount * 1000
        WHEN c.minor_unit = 8 THEN bt.amount * 10000
    END,
    bt.currency,
    NULL,
    NULL,
    bt.description,
    bt.reference,
    bt.status,
    bt.imported_at
FROM bank_transactions bt
JOIN currencies c ON c.code = bt.currency;

DROP TABLE bank_transactions;
ALTER TABLE bank_transactions_new RENAME TO bank_transactions;

CREATE INDEX idx_bank_transactions_user ON bank_transactions(user_id);
CREATE INDEX idx_bank_transactions_status ON bank_transactions(bank_account_id, status);

ALTER TABLE users
    ADD COLUMN currency TEXT NOT NULL DEFAULT 'EUR' REFERENCES currencies(code);

UPDATE users
SET currency = COALESCE(
    (
        SELECT ba.currency
        FROM bank_accounts ba
        WHERE ba.user_id = users.id
        GROUP BY ba.currency
        ORDER BY COUNT(*) DESC, MIN(ba.created_at) ASC, ba.currency ASC
        LIMIT 1
    ),
    'EUR'
);

CREATE TABLE journal_entries_new (
    id                  TEXT PRIMARY KEY NOT NULL,
    transaction_id      TEXT NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
    account_id          TEXT NOT NULL REFERENCES accounts(id),
    entry_type          TEXT NOT NULL CHECK (entry_type IN ('Debit', 'Credit')),
    amount              INTEGER NOT NULL
        CHECK ((entry_type = 'Debit' AND amount > 0) OR (entry_type = 'Credit' AND amount < 0)),
    original_amount     INTEGER,
    original_currency   TEXT REFERENCES currencies(code),
    memo                TEXT,
    bank_transaction_id TEXT REFERENCES bank_transactions(id) ON DELETE SET NULL,
    created_at          TEXT NOT NULL,
    CHECK ((original_amount IS NULL) = (original_currency IS NULL)),
    CHECK (
        original_amount IS NULL
        OR (amount > 0 AND original_amount > 0)
        OR (amount < 0 AND original_amount < 0)
    )
) STRICT;

WITH ranked_entries AS (
    SELECT je.*,
           ROW_NUMBER() OVER (
               PARTITION BY je.bank_transaction_id
               ORDER BY je.created_at ASC, je.id ASC
           ) AS bank_txn_rn
    FROM journal_entries je
)
INSERT INTO journal_entries_new (
    id, transaction_id, account_id, entry_type, amount,
    original_amount, original_currency, memo, bank_transaction_id, created_at
)
SELECT
    je.id,
    je.transaction_id,
    je.account_id,
    je.entry_type,
    (CASE WHEN je.entry_type = 'Credit' THEN -1 ELSE 1 END) *
    MAX(1, CASE
        WHEN c.minor_unit = 0 THEN CAST(ROUND(je.amount / 10000.0) AS INTEGER)
        WHEN c.minor_unit = 1 THEN CAST(ROUND(je.amount / 1000.0) AS INTEGER)
        WHEN c.minor_unit = 2 THEN CAST(ROUND(je.amount / 100.0) AS INTEGER)
        WHEN c.minor_unit = 3 THEN CAST(ROUND(je.amount / 10.0) AS INTEGER)
        WHEN c.minor_unit = 4 THEN je.amount
        WHEN c.minor_unit = 5 THEN je.amount * 10
        WHEN c.minor_unit = 6 THEN je.amount * 100
        WHEN c.minor_unit = 7 THEN je.amount * 1000
        WHEN c.minor_unit = 8 THEN je.amount * 10000
    END),
    NULL,
    NULL,
    je.memo,
    CASE
        WHEN je.bank_transaction_id IS NOT NULL AND je.bank_txn_rn = 1 THEN je.bank_transaction_id
        ELSE NULL
    END,
    je.created_at
FROM ranked_entries je
JOIN transactions t ON t.id = je.transaction_id
JOIN users u ON u.id = t.user_id
JOIN currencies c ON c.code = u.currency;

DROP TABLE journal_entries;
ALTER TABLE journal_entries_new RENAME TO journal_entries;

WITH unbalanced AS (
    SELECT transaction_id, SUM(amount) AS delta
    FROM journal_entries
    GROUP BY transaction_id
    HAVING SUM(amount) <> 0
),
ranked_targets AS (
    SELECT
        je.id,
        u.delta,
        ROW_NUMBER() OVER (
            PARTITION BY je.transaction_id
            ORDER BY CASE WHEN je.bank_transaction_id IS NULL THEN 0 ELSE 1 END ASC,
                     ABS(je.amount) DESC,
                     je.id ASC
        ) AS rn
    FROM journal_entries je
    JOIN unbalanced u ON u.transaction_id = je.transaction_id
    WHERE (u.delta > 0 AND je.entry_type = 'Credit')
       OR (u.delta < 0 AND je.entry_type = 'Debit')
)
UPDATE journal_entries
SET amount = amount - (
    SELECT rt.delta
    FROM ranked_targets rt
    WHERE rt.id = journal_entries.id AND rt.rn = 1
)
WHERE id IN (SELECT id FROM ranked_targets WHERE rn = 1);

UPDATE journal_entries
SET bank_transaction_id = NULL
WHERE bank_transaction_id IS NOT NULL
  AND EXISTS (
      SELECT 1
      FROM transactions t
      JOIN users u ON u.id = t.user_id
      JOIN bank_transactions bt ON bt.id = journal_entries.bank_transaction_id
      WHERE t.id = journal_entries.transaction_id
        AND (bt.currency <> u.currency OR bt.amount <> journal_entries.amount)
  );

UPDATE bank_transactions
SET status = 'pending'
WHERE status = 'linked'
  AND NOT EXISTS (
      SELECT 1
      FROM journal_entries je
      WHERE je.bank_transaction_id = bank_transactions.id
  );

CREATE INDEX idx_journal_entries_transaction ON journal_entries(transaction_id);
CREATE INDEX idx_journal_entries_account ON journal_entries(account_id);
CREATE UNIQUE INDEX idx_journal_entries_bank_txn
    ON journal_entries(bank_transaction_id)
    WHERE bank_transaction_id IS NOT NULL;
