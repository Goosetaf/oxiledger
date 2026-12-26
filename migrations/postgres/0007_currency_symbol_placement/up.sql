ALTER TABLE currencies
    ADD COLUMN symbol_placement TEXT
    CHECK (symbol_placement IN ('before', 'before_spaced', 'after', 'after_spaced'));

UPDATE currencies SET symbol_placement = 'before' WHERE symbol IS NOT NULL AND code IN (
    'ARS', 'AUD', 'BBD', 'BDT', 'BMD', 'BND', 'BSD', 'BWP', 'BZD', 'CAD',
    'CLP', 'CNY', 'COP', 'CRC', 'CUP', 'DOP', 'EGP', 'FJD', 'FKP', 'GBP',
    'GHS', 'GIP', 'GMD', 'GTQ', 'GYD', 'HKD', 'HNL', 'IDR', 'ILS', 'INR',
    'JMD', 'JPY', 'KHR', 'KPW', 'KRW', 'KYD', 'LAK', 'LBP', 'LRD', 'LSL',
    'MMK', 'MNT', 'MOP', 'MXN', 'MYR', 'NAD', 'NGN', 'NIO', 'NZD', 'PGK',
    'PHP', 'PYG', 'SBD', 'SGD', 'SHP', 'SRD', 'SSP', 'SVC', 'SYP', 'SZL',
    'THB', 'TOP', 'TRY', 'TTD', 'TWD', 'USD', 'WST', 'XCD', 'ZAR'
);

UPDATE currencies SET symbol_placement = 'before_spaced' WHERE symbol IS NOT NULL AND code IN (
    'AWG', 'BOB', 'BRL', 'BTN', 'CHF', 'ERN', 'ETB', 'KES', 'LKR', 'MUR',
    'MVR', 'MWK', 'NPR', 'PAB', 'PEN', 'PKR', 'RWF', 'SCR', 'SDG', 'SLE',
    'SOS', 'STN', 'TZS', 'UGX', 'UYU', 'VED', 'VES', 'XCG', 'ZMW', 'ZWG'
);

UPDATE currencies SET symbol_placement = 'after' WHERE symbol IS NOT NULL AND code IN (
    'VND'
);

UPDATE currencies SET symbol_placement = 'after_spaced' WHERE symbol IS NOT NULL AND code IN (
    'AED', 'AFN', 'ALL', 'AMD', 'AOA', 'AZN', 'BAM', 'BGN', 'BHD', 'BIF',
    'BYN', 'CDF', 'CVE', 'CZK', 'DJF', 'DKK', 'DZD', 'EUR', 'GEL', 'GNF',
    'HTG', 'HUF', 'IQD', 'IRR', 'ISK', 'JOD', 'KGS', 'KMF', 'KWD', 'KZT',
    'LYD', 'MAD', 'MDL', 'MGA', 'MKD', 'MRU', 'MZN', 'NOK', 'OMR', 'PLN',
    'QAR', 'RON', 'RSD', 'RUB', 'SAR', 'SEK', 'TJS', 'TMT', 'TND', 'UAH',
    'UZS', 'VUV', 'XAF', 'XOF', 'XPF', 'YER'
);

ALTER TABLE currencies
    ADD CONSTRAINT chk_currencies_symbol_pair
    CHECK ((symbol IS NULL) = (symbol_placement IS NULL));
