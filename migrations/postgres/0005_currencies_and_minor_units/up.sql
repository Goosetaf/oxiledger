CREATE TABLE currencies (
    code         VARCHAR(3) PRIMARY KEY CHECK (code ~ '^[A-Z]{3}$'),
    numeric_code SMALLINT,
    name         TEXT NOT NULL,
    minor_unit   SMALLINT NOT NULL CHECK (minor_unit BETWEEN 0 AND 8),
    symbol       TEXT,
    kind         TEXT NOT NULL DEFAULT 'iso' CHECK (kind IN ('iso', 'custom')),
    withdrawn_on DATE,
    is_active    BOOLEAN NOT NULL DEFAULT TRUE
);

INSERT INTO currencies (code, numeric_code, name, minor_unit, symbol, kind, is_active) VALUES
    ('AED', 784, 'UAE Dirham', 2, 'د.إ', 'iso', TRUE),
    ('AFN', 971, 'Afghani', 2, '؋', 'iso', TRUE),
    ('ALL', 8, 'Lek', 2, 'L', 'iso', TRUE),
    ('AMD', 51, 'Armenian Dram', 2, '֏', 'iso', TRUE),
    ('AOA', 973, 'Kwanza', 2, 'Kz', 'iso', TRUE),
    ('ARS', 32, 'Argentine Peso', 2, '$', 'iso', TRUE),
    ('AUD', 36, 'Australian Dollar', 2, 'A$', 'iso', TRUE),
    ('AWG', 533, 'Aruban Florin', 2, 'ƒ', 'iso', TRUE),
    ('AZN', 944, 'Azerbaijan Manat', 2, '₼', 'iso', TRUE),
    ('BAM', 977, 'Convertible Mark', 2, 'KM', 'iso', TRUE),
    ('BBD', 52, 'Barbados Dollar', 2, '$', 'iso', TRUE),
    ('BDT', 50, 'Taka', 2, '৳', 'iso', TRUE),
    ('BGN', 975, 'Bulgarian Lev', 2, 'лв', 'iso', TRUE),
    ('BHD', 48, 'Bahraini Dinar', 3, '.د.ب', 'iso', TRUE),
    ('BIF', 108, 'Burundi Franc', 0, 'Fr', 'iso', TRUE),
    ('BMD', 60, 'Bermudian Dollar', 2, '$', 'iso', TRUE),
    ('BND', 96, 'Brunei Dollar', 2, '$', 'iso', TRUE),
    ('BOB', 68, 'Boliviano', 2, 'Bs.', 'iso', TRUE),
    ('BRL', 986, 'Brazilian Real', 2, 'R$', 'iso', TRUE),
    ('BSD', 44, 'Bahamian Dollar', 2, '$', 'iso', TRUE),
    ('BTN', 64, 'Ngultrum', 2, 'Nu.', 'iso', TRUE),
    ('BWP', 72, 'Pula', 2, 'P', 'iso', TRUE),
    ('BYN', 933, 'Belarusian Ruble', 2, 'Br', 'iso', TRUE),
    ('BZD', 84, 'Belize Dollar', 2, 'BZ$', 'iso', TRUE),
    ('CAD', 124, 'Canadian Dollar', 2, 'CA$', 'iso', TRUE),
    ('CDF', 976, 'Congolese Franc', 2, 'FC', 'iso', TRUE),
    ('CHF', 756, 'Swiss Franc', 2, 'CHF', 'iso', TRUE),
    ('CLF', 990, 'Unidad de Fomento', 4, NULL, 'iso', TRUE),
    ('CLP', 152, 'Chilean Peso', 0, '$', 'iso', TRUE),
    ('CNY', 156, 'Yuan Renminbi', 2, '¥', 'iso', TRUE),
    ('COP', 170, 'Colombian Peso', 2, '$', 'iso', TRUE),
    ('CRC', 188, 'Costa Rican Colon', 2, '₡', 'iso', TRUE),
    ('CUP', 192, 'Cuban Peso', 2, '$', 'iso', TRUE),
    ('CVE', 132, 'Cabo Verde Escudo', 2, '$', 'iso', TRUE),
    ('CZK', 203, 'Czech Koruna', 2, 'Kč', 'iso', TRUE),
    ('DJF', 262, 'Djibouti Franc', 0, 'Fdj', 'iso', TRUE),
    ('DKK', 208, 'Danish Krone', 2, 'kr', 'iso', TRUE),
    ('DOP', 214, 'Dominican Peso', 2, 'RD$', 'iso', TRUE),
    ('DZD', 12, 'Algerian Dinar', 2, 'د.ج', 'iso', TRUE),
    ('EGP', 818, 'Egyptian Pound', 2, '£', 'iso', TRUE),
    ('ERN', 232, 'Nakfa', 2, 'Nfk', 'iso', TRUE),
    ('ETB', 230, 'Ethiopian Birr', 2, 'Br', 'iso', TRUE),
    ('EUR', 978, 'Euro', 2, '€', 'iso', TRUE),
    ('FJD', 242, 'Fiji Dollar', 2, '$', 'iso', TRUE),
    ('FKP', 238, 'Falkland Islands Pound', 2, '£', 'iso', TRUE),
    ('GBP', 826, 'Pound Sterling', 2, '£', 'iso', TRUE),
    ('GEL', 981, 'Lari', 2, '₾', 'iso', TRUE),
    ('GHS', 936, 'Ghana Cedi', 2, '₵', 'iso', TRUE),
    ('GIP', 292, 'Gibraltar Pound', 2, '£', 'iso', TRUE),
    ('GMD', 270, 'Dalasi', 2, 'D', 'iso', TRUE),
    ('GNF', 324, 'Guinean Franc', 0, 'FG', 'iso', TRUE),
    ('GTQ', 320, 'Quetzal', 2, 'Q', 'iso', TRUE),
    ('GYD', 328, 'Guyana Dollar', 2, '$', 'iso', TRUE),
    ('HKD', 344, 'Hong Kong Dollar', 2, 'HK$', 'iso', TRUE),
    ('HNL', 340, 'Lempira', 2, 'L', 'iso', TRUE),
    ('HTG', 332, 'Gourde', 2, 'G', 'iso', TRUE),
    ('HUF', 348, 'Forint', 2, 'Ft', 'iso', TRUE),
    ('IDR', 360, 'Rupiah', 2, 'Rp', 'iso', TRUE),
    ('ILS', 376, 'New Israeli Sheqel', 2, '₪', 'iso', TRUE),
    ('INR', 356, 'Indian Rupee', 2, '₹', 'iso', TRUE),
    ('IQD', 368, 'Iraqi Dinar', 3, 'ع.د', 'iso', TRUE),
    ('IRR', 364, 'Iranian Rial', 2, '﷼', 'iso', TRUE),
    ('ISK', 352, 'Iceland Krona', 0, 'kr', 'iso', TRUE),
    ('JMD', 388, 'Jamaican Dollar', 2, 'J$', 'iso', TRUE),
    ('JOD', 400, 'Jordanian Dinar', 3, 'JD', 'iso', TRUE),
    ('JPY', 392, 'Yen', 0, '¥', 'iso', TRUE),
    ('KES', 404, 'Kenyan Shilling', 2, 'KSh', 'iso', TRUE),
    ('KGS', 417, 'Som', 2, 'с', 'iso', TRUE),
    ('KHR', 116, 'Riel', 2, '៛', 'iso', TRUE),
    ('KMF', 174, 'Comorian Franc', 0, 'CF', 'iso', TRUE),
    ('KPW', 408, 'North Korean Won', 2, '₩', 'iso', TRUE),
    ('KRW', 410, 'Won', 0, '₩', 'iso', TRUE),
    ('KWD', 414, 'Kuwaiti Dinar', 3, 'KD', 'iso', TRUE),
    ('KYD', 136, 'Cayman Islands Dollar', 2, '$', 'iso', TRUE),
    ('KZT', 398, 'Tenge', 2, '₸', 'iso', TRUE),
    ('LAK', 418, 'Lao Kip', 2, '₭', 'iso', TRUE),
    ('LBP', 422, 'Lebanese Pound', 2, '£', 'iso', TRUE),
    ('LKR', 144, 'Sri Lanka Rupee', 2, 'Rs', 'iso', TRUE),
    ('LRD', 430, 'Liberian Dollar', 2, '$', 'iso', TRUE),
    ('LSL', 426, 'Loti', 2, 'L', 'iso', TRUE),
    ('LYD', 434, 'Libyan Dinar', 3, 'LD', 'iso', TRUE),
    ('MAD', 504, 'Moroccan Dirham', 2, 'MAD', 'iso', TRUE),
    ('MDL', 498, 'Moldovan Leu', 2, 'L', 'iso', TRUE),
    ('MGA', 969, 'Malagasy Ariary', 2, 'Ar', 'iso', TRUE),
    ('MKD', 807, 'Denar', 2, 'ден', 'iso', TRUE),
    ('MMK', 104, 'Kyat', 2, 'K', 'iso', TRUE),
    ('MNT', 496, 'Tugrik', 2, '₮', 'iso', TRUE),
    ('MOP', 446, 'Pataca', 2, 'MOP$', 'iso', TRUE),
    ('MRU', 929, 'Ouguiya', 2, 'UM', 'iso', TRUE),
    ('MUR', 480, 'Mauritius Rupee', 2, 'Rs', 'iso', TRUE),
    ('MVR', 462, 'Rufiyaa', 2, 'Rf', 'iso', TRUE),
    ('MWK', 454, 'Malawi Kwacha', 2, 'MK', 'iso', TRUE),
    ('MXN', 484, 'Mexican Peso', 2, 'MX$', 'iso', TRUE),
    ('MYR', 458, 'Malaysian Ringgit', 2, 'RM', 'iso', TRUE),
    ('MZN', 943, 'Mozambique Metical', 2, 'MT', 'iso', TRUE),
    ('NAD', 516, 'Namibia Dollar', 2, '$', 'iso', TRUE),
    ('NGN', 566, 'Naira', 2, '₦', 'iso', TRUE),
    ('NIO', 558, 'Cordoba Oro', 2, 'C$', 'iso', TRUE),
    ('NOK', 578, 'Norwegian Krone', 2, 'kr', 'iso', TRUE),
    ('NPR', 524, 'Nepalese Rupee', 2, 'Rs', 'iso', TRUE),
    ('NZD', 554, 'New Zealand Dollar', 2, 'NZ$', 'iso', TRUE),
    ('OMR', 512, 'Rial Omani', 3, '﷼', 'iso', TRUE),
    ('PAB', 590, 'Balboa', 2, 'B/.', 'iso', TRUE),
    ('PEN', 604, 'Sol', 2, 'S/', 'iso', TRUE),
    ('PGK', 598, 'Kina', 2, 'K', 'iso', TRUE),
    ('PHP', 608, 'Philippine Peso', 2, '₱', 'iso', TRUE),
    ('PKR', 586, 'Pakistan Rupee', 2, 'Rs', 'iso', TRUE),
    ('PLN', 985, 'Zloty', 2, 'zł', 'iso', TRUE),
    ('PYG', 600, 'Guarani', 0, '₲', 'iso', TRUE),
    ('QAR', 634, 'Qatari Rial', 2, '﷼', 'iso', TRUE),
    ('RON', 946, 'Romanian Leu', 2, 'lei', 'iso', TRUE),
    ('RSD', 941, 'Serbian Dinar', 2, 'din', 'iso', TRUE),
    ('RUB', 643, 'Russian Ruble', 2, '₽', 'iso', TRUE),
    ('RWF', 646, 'Rwanda Franc', 0, 'FRw', 'iso', TRUE),
    ('SAR', 682, 'Saudi Riyal', 2, '﷼', 'iso', TRUE),
    ('SBD', 90, 'Solomon Islands Dollar', 2, '$', 'iso', TRUE),
    ('SCR', 690, 'Seychelles Rupee', 2, 'Rs', 'iso', TRUE),
    ('SDG', 938, 'Sudanese Pound', 2, 'SDG', 'iso', TRUE),
    ('SEK', 752, 'Swedish Krona', 2, 'kr', 'iso', TRUE),
    ('SGD', 702, 'Singapore Dollar', 2, 'S$', 'iso', TRUE),
    ('SHP', 654, 'Saint Helena Pound', 2, '£', 'iso', TRUE),
    ('SLE', 925, 'Leone', 2, 'Le', 'iso', TRUE),
    ('SOS', 706, 'Somali Shilling', 2, 'Sh', 'iso', TRUE),
    ('SRD', 968, 'Surinam Dollar', 2, '$', 'iso', TRUE),
    ('SSP', 728, 'South Sudanese Pound', 2, '£', 'iso', TRUE),
    ('STN', 930, 'Dobra', 2, 'Db', 'iso', TRUE),
    ('SVC', 222, 'El Salvador Colon', 2, '₡', 'iso', TRUE),
    ('SYP', 760, 'Syrian Pound', 2, '£', 'iso', TRUE),
    ('SZL', 748, 'Lilangeni', 2, 'E', 'iso', TRUE),
    ('THB', 764, 'Baht', 2, '฿', 'iso', TRUE),
    ('TJS', 972, 'Somoni', 2, 'SM', 'iso', TRUE),
    ('TMT', 934, 'Turkmenistan New Manat', 2, 'T', 'iso', TRUE),
    ('TND', 788, 'Tunisian Dinar', 3, 'DT', 'iso', TRUE),
    ('TOP', 776, 'Pa''anga', 2, 'T$', 'iso', TRUE),
    ('TRY', 949, 'Turkish Lira', 2, '₺', 'iso', TRUE),
    ('TTD', 780, 'Trinidad and Tobago Dollar', 2, 'TT$', 'iso', TRUE),
    ('TWD', 901, 'New Taiwan Dollar', 2, 'NT$', 'iso', TRUE),
    ('TZS', 834, 'Tanzanian Shilling', 2, 'TSh', 'iso', TRUE),
    ('UAH', 980, 'Hryvnia', 2, '₴', 'iso', TRUE),
    ('UGX', 800, 'Uganda Shilling', 0, 'USh', 'iso', TRUE),
    ('USD', 840, 'US Dollar', 2, '$', 'iso', TRUE),
    ('UYU', 858, 'Peso Uruguayo', 2, '$U', 'iso', TRUE),
    ('UZS', 860, 'Uzbekistan Sum', 2, 'so''m', 'iso', TRUE),
    ('VED', 926, 'Bolivar Soberano', 2, 'Bs.D', 'iso', TRUE),
    ('VES', 928, 'Bolivar Soberano', 2, 'Bs.S', 'iso', TRUE),
    ('VND', 704, 'Dong', 0, '₫', 'iso', TRUE),
    ('VUV', 548, 'Vatu', 0, 'VT', 'iso', TRUE),
    ('WST', 882, 'Tala', 2, 'WS$', 'iso', TRUE),
    ('XAF', 950, 'CFA Franc BEAC', 0, 'FCFA', 'iso', TRUE),
    ('XCD', 951, 'East Caribbean Dollar', 2, 'EC$', 'iso', TRUE),
    ('XCG', 532, 'Caribbean Guilder', 2, 'Cg', 'iso', TRUE),
    ('XOF', 952, 'CFA Franc BCEAO', 0, 'CFA', 'iso', TRUE),
    ('XPF', 953, 'CFP Franc', 0, '₣', 'iso', TRUE),
    ('YER', 886, 'Yemeni Rial', 2, '﷼', 'iso', TRUE),
    ('ZAR', 710, 'Rand', 2, 'R', 'iso', TRUE),
    ('ZMW', 967, 'Zambian Kwacha', 2, 'ZK', 'iso', TRUE),
    ('ZWG', 924, 'Zimbabwe Gold', 2, 'ZiG', 'iso', TRUE)
ON CONFLICT (code) DO NOTHING;

UPDATE bank_accounts
SET currency = CASE
    WHEN UPPER(TRIM(currency)) ~ '^[A-Z]{3}$' THEN UPPER(TRIM(currency))
    ELSE 'EUR'
END;

UPDATE bank_transactions
SET currency = CASE
    WHEN UPPER(TRIM(currency)) ~ '^[A-Z]{3}$' THEN UPPER(TRIM(currency))
    ELSE 'EUR'
END;

INSERT INTO currencies (code, name, minor_unit, kind, is_active)
SELECT DISTINCT code, code, 2, 'custom', TRUE
FROM (
    SELECT currency AS code FROM bank_accounts
    UNION
    SELECT currency AS code FROM bank_transactions
) existing
WHERE code NOT IN (SELECT code FROM currencies)
ON CONFLICT (code) DO NOTHING;

ALTER TABLE bank_accounts
    ALTER COLUMN currency TYPE VARCHAR(3),
    ADD CONSTRAINT fk_bank_accounts_currency FOREIGN KEY (currency) REFERENCES currencies(code);

ALTER TABLE bank_transactions
    ALTER COLUMN currency TYPE VARCHAR(3),
    ADD CONSTRAINT fk_bank_transactions_currency FOREIGN KEY (currency) REFERENCES currencies(code);

ALTER TABLE bank_accounts ADD COLUMN balance_minor BIGINT;

UPDATE bank_accounts ba
SET balance_minor = ROUND(ba.balance * POWER(10::numeric, c.minor_unit))::bigint
FROM currencies c
WHERE ba.currency = c.code AND ba.balance IS NOT NULL;

ALTER TABLE bank_accounts DROP COLUMN balance;
ALTER TABLE bank_accounts RENAME COLUMN balance_minor TO balance;

WITH ranked_links AS (
    SELECT id,
           ROW_NUMBER() OVER (
               PARTITION BY bank_transaction_id
               ORDER BY created_at ASC, id ASC
           ) AS rn
    FROM journal_entries
    WHERE bank_transaction_id IS NOT NULL
)
UPDATE journal_entries je
SET bank_transaction_id = NULL
FROM ranked_links rl
WHERE je.id = rl.id AND rl.rn > 1;

WITH legacy_links AS (
    SELECT DISTINCT ON (bt.linked_journal_entry_id)
           bt.id AS bank_transaction_id,
           bt.linked_journal_entry_id AS journal_entry_id
    FROM bank_transactions bt
    WHERE bt.linked_journal_entry_id IS NOT NULL
      AND NOT EXISTS (
          SELECT 1
          FROM journal_entries existing
          WHERE existing.bank_transaction_id = bt.id
      )
    ORDER BY bt.linked_journal_entry_id, bt.imported_at ASC, bt.id ASC
)
UPDATE journal_entries je
SET bank_transaction_id = ll.bank_transaction_id
FROM legacy_links ll
WHERE je.id = ll.journal_entry_id
  AND je.bank_transaction_id IS NULL;

UPDATE bank_transactions bt
SET status = 'pending'
WHERE bt.status = 'linked'
  AND NOT EXISTS (
      SELECT 1
      FROM journal_entries je
      WHERE je.bank_transaction_id = bt.id
  );

ALTER TABLE bank_transactions DROP CONSTRAINT IF EXISTS fk_bank_transactions_linked_entry;
DROP INDEX IF EXISTS idx_bank_transactions_linked_entry;
ALTER TABLE bank_transactions DROP COLUMN linked_journal_entry_id;

ALTER TABLE bank_transactions ADD COLUMN amount_minor BIGINT;

UPDATE bank_transactions bt
SET amount_minor = ROUND(bt.amount * POWER(10::numeric, c.minor_unit))::bigint
FROM currencies c
WHERE bt.currency = c.code;

ALTER TABLE bank_transactions ALTER COLUMN amount_minor SET NOT NULL;
ALTER TABLE bank_transactions DROP COLUMN amount;
ALTER TABLE bank_transactions RENAME COLUMN amount_minor TO amount;

ALTER TABLE bank_transactions
    ADD COLUMN original_amount BIGINT,
    ADD COLUMN original_currency VARCHAR(3) REFERENCES currencies(code),
    ADD CONSTRAINT chk_bank_transactions_original_pair
        CHECK ((original_amount IS NULL) = (original_currency IS NULL)),
    ADD CONSTRAINT chk_bank_transactions_original_nonzero
        CHECK (original_amount IS NULL OR original_amount <> 0);

ALTER TABLE users
    ADD COLUMN currency VARCHAR(3) NOT NULL DEFAULT 'EUR' REFERENCES currencies(code);

UPDATE users u
SET currency = COALESCE(
    (
        SELECT ba.currency
        FROM bank_accounts ba
        WHERE ba.user_id = u.id
        GROUP BY ba.currency
        ORDER BY COUNT(*) DESC, MIN(ba.created_at) ASC, ba.currency ASC
        LIMIT 1
    ),
    'EUR'
);

ALTER TABLE journal_entries ADD COLUMN amount_minor BIGINT;

UPDATE journal_entries je
SET amount_minor = CASE
    WHEN je.entry_type = 'Credit'
        THEN -GREATEST(1, ROUND(je.amount * POWER(10::numeric, c.minor_unit))::bigint)
    ELSE GREATEST(1, ROUND(je.amount * POWER(10::numeric, c.minor_unit))::bigint)
END
FROM transactions t
JOIN users u ON u.id = t.user_id
JOIN currencies c ON c.code = u.currency
WHERE je.transaction_id = t.id;

WITH unbalanced AS (
    SELECT transaction_id, SUM(amount_minor)::bigint AS delta
    FROM journal_entries
    GROUP BY transaction_id
    HAVING SUM(amount_minor) <> 0
),
target_entries AS (
    SELECT DISTINCT ON (je.transaction_id)
        je.id,
        u.delta
    FROM journal_entries je
    JOIN unbalanced u ON u.transaction_id = je.transaction_id
    WHERE (u.delta > 0 AND je.entry_type = 'Credit')
       OR (u.delta < 0 AND je.entry_type = 'Debit')
    ORDER BY je.transaction_id, (je.bank_transaction_id IS NOT NULL) ASC, ABS(je.amount_minor) DESC, je.id ASC
)
UPDATE journal_entries je
SET amount_minor = je.amount_minor - te.delta
FROM target_entries te
WHERE je.id = te.id;

ALTER TABLE journal_entries ALTER COLUMN amount_minor SET NOT NULL;
ALTER TABLE journal_entries DROP COLUMN amount;
ALTER TABLE journal_entries RENAME COLUMN amount_minor TO amount;

UPDATE journal_entries je
SET bank_transaction_id = NULL
FROM transactions t, users u, bank_transactions bt
WHERE je.bank_transaction_id = bt.id
  AND je.transaction_id = t.id
  AND t.user_id = u.id
  AND (bt.currency <> u.currency OR bt.amount <> je.amount);

UPDATE bank_transactions bt
SET status = 'pending'
WHERE bt.status = 'linked'
  AND NOT EXISTS (
      SELECT 1
      FROM journal_entries je
      WHERE je.bank_transaction_id = bt.id
  );

ALTER TABLE journal_entries
    ADD CONSTRAINT chk_journal_entries_amount_sign
        CHECK ((entry_type = 'Debit' AND amount > 0) OR (entry_type = 'Credit' AND amount < 0)),
    ADD COLUMN original_amount BIGINT,
    ADD COLUMN original_currency VARCHAR(3) REFERENCES currencies(code),
    ADD CONSTRAINT chk_journal_entries_original_pair
        CHECK ((original_amount IS NULL) = (original_currency IS NULL)),
    ADD CONSTRAINT chk_journal_entries_original_sign
        CHECK (
            original_amount IS NULL
            OR (amount > 0 AND original_amount > 0)
            OR (amount < 0 AND original_amount < 0)
        );

DROP INDEX IF EXISTS idx_journal_entries_bank_txn;
CREATE UNIQUE INDEX idx_journal_entries_bank_txn
    ON journal_entries(bank_transaction_id)
    WHERE bank_transaction_id IS NOT NULL;
