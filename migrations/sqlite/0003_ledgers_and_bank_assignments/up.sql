CREATE TABLE ledgers (
    id            TEXT PRIMARY KEY NOT NULL,
    name          TEXT NOT NULL,
    kind          TEXT NOT NULL CHECK (kind IN ('personal', 'shared')),
    base_currency TEXT NOT NULL REFERENCES currencies(code),
    archived_at   TEXT,
    created_by    TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
) STRICT;

CREATE TABLE ledger_members (
    ledger_id TEXT NOT NULL REFERENCES ledgers(id) ON DELETE CASCADE,
    user_id   TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role      TEXT NOT NULL CHECK (role IN ('owner', 'editor', 'viewer')),
    joined_at TEXT NOT NULL,
    left_at   TEXT,
    PRIMARY KEY (ledger_id, user_id)
) STRICT;

CREATE INDEX idx_ledger_members_active_user
    ON ledger_members(user_id)
    WHERE left_at IS NULL;

CREATE TABLE ledger_invitations (
    id                 TEXT PRIMARY KEY NOT NULL,
    ledger_id          TEXT NOT NULL REFERENCES ledgers(id) ON DELETE CASCADE,
    invited_user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    invited_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    role               TEXT NOT NULL CHECK (role IN ('owner', 'editor', 'viewer')),
    status             TEXT NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'accepted', 'declined', 'revoked')),
    created_at         TEXT NOT NULL,
    responded_at       TEXT
) STRICT;

CREATE UNIQUE INDEX idx_ledger_invitations_pending_unique
    ON ledger_invitations(ledger_id, invited_user_id)
    WHERE status = 'pending';

CREATE INDEX idx_ledger_invitations_invited_pending
    ON ledger_invitations(invited_user_id)
    WHERE status = 'pending';

INSERT INTO ledgers (id, name, kind, base_currency, created_by, created_at, updated_at)
SELECT
    lower(
        hex(randomblob(4)) || '-' ||
        hex(randomblob(2)) || '-4' ||
        substr(hex(randomblob(2)), 2) || '-' ||
        substr('89ab', abs(random()) % 4 + 1, 1) ||
        substr(hex(randomblob(2)), 2) || '-' ||
        hex(randomblob(6))
    ),
    'Personal',
    'personal',
    u.currency,
    u.id,
    u.created_at,
    u.updated_at
FROM users u;

INSERT INTO ledger_members (ledger_id, user_id, role, joined_at)
SELECT l.id, l.created_by, 'owner', l.created_at
FROM ledgers l
WHERE l.created_by IS NOT NULL;

CREATE TABLE accounts_new (
    id             TEXT PRIMARY KEY NOT NULL,
    ledger_id      TEXT NOT NULL REFERENCES ledgers(id) ON DELETE CASCADE,
    name           TEXT NOT NULL,
    code           TEXT,
    account_type   TEXT NOT NULL
        CHECK (account_type IN ('Asset', 'Liability', 'Equity', 'Revenue', 'Expense')),
    normal_balance TEXT NOT NULL CHECK (normal_balance IN ('Debit', 'Credit')),
    description    TEXT,
    is_active      INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL,
    UNIQUE (ledger_id, code),
    UNIQUE (id, ledger_id)
) STRICT;

INSERT INTO accounts_new (
    id, ledger_id, name, code, account_type, normal_balance,
    description, is_active, created_at, updated_at
)
SELECT
    a.id, l.id, a.name, a.code, a.account_type, a.normal_balance,
    a.description, a.is_active, a.created_at, a.updated_at
FROM accounts a
JOIN ledgers l ON l.created_by = a.user_id;

DROP TABLE accounts;
ALTER TABLE accounts_new RENAME TO accounts;
CREATE INDEX idx_accounts_ledger ON accounts(ledger_id);

CREATE TABLE transactions_new (
    id                 TEXT PRIMARY KEY NOT NULL,
    ledger_id          TEXT NOT NULL REFERENCES ledgers(id) ON DELETE CASCADE,
    created_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    date               TEXT NOT NULL,
    description        TEXT NOT NULL,
    reference          TEXT,
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL,
    UNIQUE (id, ledger_id)
) STRICT;

INSERT INTO transactions_new (
    id, ledger_id, created_by_user_id, date, description, reference, created_at, updated_at
)
SELECT
    t.id, l.id, t.user_id, t.date, t.description, t.reference, t.created_at, t.updated_at
FROM transactions t
JOIN ledgers l ON l.created_by = t.user_id;

DROP TABLE transactions;
ALTER TABLE transactions_new RENAME TO transactions;
CREATE INDEX idx_transactions_ledger_date ON transactions(ledger_id, date);

CREATE TABLE journal_entries_new (
    id                  TEXT PRIMARY KEY NOT NULL,
    transaction_id      TEXT NOT NULL,
    ledger_id           TEXT NOT NULL,
    account_id          TEXT NOT NULL,
    entry_type          TEXT NOT NULL CHECK (entry_type IN ('Debit', 'Credit')),
    amount              INTEGER NOT NULL
        CHECK ((entry_type = 'Debit' AND amount > 0) OR (entry_type = 'Credit' AND amount < 0)),
    original_amount     INTEGER,
    original_currency   TEXT REFERENCES currencies(code),
    memo                TEXT,
    bank_transaction_id TEXT REFERENCES bank_transactions(id) ON DELETE SET NULL,
    created_at          TEXT NOT NULL,
    FOREIGN KEY (transaction_id, ledger_id) REFERENCES transactions(id, ledger_id) ON DELETE CASCADE,
    FOREIGN KEY (account_id, ledger_id) REFERENCES accounts(id, ledger_id),
    CHECK ((original_amount IS NULL) = (original_currency IS NULL)),
    CHECK (
        original_amount IS NULL
        OR (amount > 0 AND original_amount > 0)
        OR (amount < 0 AND original_amount < 0)
    )
) STRICT;

INSERT INTO journal_entries_new (
    id, transaction_id, ledger_id, account_id, entry_type, amount,
    original_amount, original_currency, memo, bank_transaction_id, created_at
)
SELECT
    je.id, je.transaction_id, t.ledger_id, je.account_id, je.entry_type, je.amount,
    je.original_amount, je.original_currency, je.memo, je.bank_transaction_id, je.created_at
FROM journal_entries je
JOIN transactions t ON t.id = je.transaction_id;

DROP TABLE journal_entries;
ALTER TABLE journal_entries_new RENAME TO journal_entries;
CREATE INDEX idx_journal_entries_transaction ON journal_entries(transaction_id);
CREATE INDEX idx_journal_entries_account ON journal_entries(account_id);
CREATE INDEX idx_journal_entries_ledger ON journal_entries(ledger_id);
CREATE UNIQUE INDEX idx_journal_entries_bank_txn
    ON journal_entries(bank_transaction_id)
    WHERE bank_transaction_id IS NOT NULL;

CREATE TABLE bank_account_assignments (
    id                  TEXT PRIMARY KEY NOT NULL,
    bank_account_id     TEXT NOT NULL REFERENCES bank_accounts(id) ON DELETE CASCADE,
    ledger_id           TEXT NOT NULL REFERENCES ledgers(id) ON DELETE CASCADE,
    internal_account_id TEXT NOT NULL,
    effective_from      TEXT NOT NULL,
    effective_to        TEXT,
    FOREIGN KEY (internal_account_id, ledger_id) REFERENCES accounts(id, ledger_id)
) STRICT;

CREATE UNIQUE INDEX idx_bank_account_assignments_active
    ON bank_account_assignments(bank_account_id)
    WHERE effective_to IS NULL;

CREATE INDEX idx_bank_account_assignments_ledger
    ON bank_account_assignments(ledger_id);

CREATE INDEX idx_bank_account_assignments_internal_account
    ON bank_account_assignments(internal_account_id);

INSERT INTO bank_account_assignments (
    id, bank_account_id, ledger_id, internal_account_id, effective_from
)
SELECT
    lower(
        hex(randomblob(4)) || '-' ||
        hex(randomblob(2)) || '-4' ||
        substr(hex(randomblob(2)), 2) || '-' ||
        substr('89ab', abs(random()) % 4 + 1, 1) ||
        substr(hex(randomblob(2)), 2) || '-' ||
        hex(randomblob(6))
    ),
    ba.id,
    a.ledger_id,
    ba.internal_account_id,
    ba.created_at
FROM bank_accounts ba
JOIN accounts a ON a.id = ba.internal_account_id
JOIN ledgers l ON l.id = a.ledger_id
WHERE ba.internal_account_id IS NOT NULL
  AND ba.currency = l.base_currency;

CREATE TABLE bank_accounts_new (
    id                   TEXT PRIMARY KEY NOT NULL,
    user_id              TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    bank_connection_id   TEXT REFERENCES bank_connections(id) ON DELETE CASCADE,
    provider_account_uid TEXT,
    iban                 TEXT,
    name                 TEXT,
    currency             TEXT NOT NULL REFERENCES currencies(code),
    is_manual            INTEGER NOT NULL DEFAULT 0 CHECK (is_manual IN (0, 1)),
    balance              INTEGER,
    last_synced_at       TEXT,
    created_at           TEXT NOT NULL
) STRICT;

INSERT INTO bank_accounts_new (
    id, user_id, bank_connection_id, provider_account_uid, iban, name,
    currency, is_manual, balance, last_synced_at, created_at
)
SELECT
    id, user_id, bank_connection_id, provider_account_uid, iban, name,
    currency, is_manual, balance, last_synced_at, created_at
FROM bank_accounts;

DROP TABLE bank_accounts;
ALTER TABLE bank_accounts_new RENAME TO bank_accounts;
CREATE INDEX idx_bank_accounts_user ON bank_accounts(user_id);
CREATE UNIQUE INDEX idx_bank_accounts_provider_uid
    ON bank_accounts(bank_connection_id, provider_account_uid)
    WHERE bank_connection_id IS NOT NULL AND provider_account_uid IS NOT NULL;

ALTER TABLE bank_transactions
    ADD COLUMN assignment_id TEXT REFERENCES bank_account_assignments(id) ON DELETE SET NULL;
ALTER TABLE bank_transactions
    ADD COLUMN ledger_id TEXT REFERENCES ledgers(id) ON DELETE SET NULL;

UPDATE bank_transactions
SET ledger_id = (
        SELECT je.ledger_id FROM journal_entries je
        WHERE je.bank_transaction_id = bank_transactions.id LIMIT 1
    ),
    assignment_id = (
        SELECT baa.id
        FROM journal_entries je
        JOIN bank_account_assignments baa
          ON baa.bank_account_id = bank_transactions.bank_account_id
         AND baa.ledger_id = je.ledger_id
         AND baa.effective_to IS NULL
        WHERE je.bank_transaction_id = bank_transactions.id
        LIMIT 1
    )
WHERE EXISTS (
    SELECT 1 FROM journal_entries je WHERE je.bank_transaction_id = bank_transactions.id
);

UPDATE bank_transactions
SET assignment_id = (
        SELECT baa.id
        FROM bank_account_assignments baa
        JOIN ledgers l ON l.id = baa.ledger_id
        WHERE baa.bank_account_id = bank_transactions.bank_account_id
          AND baa.effective_to IS NULL
          AND bank_transactions.currency = l.base_currency
        LIMIT 1
    ),
    ledger_id = (
        SELECT baa.ledger_id
        FROM bank_account_assignments baa
        JOIN ledgers l ON l.id = baa.ledger_id
        WHERE baa.bank_account_id = bank_transactions.bank_account_id
          AND baa.effective_to IS NULL
          AND bank_transactions.currency = l.base_currency
        LIMIT 1
    )
WHERE ledger_id IS NULL;

CREATE INDEX idx_bank_transactions_ledger_status
    ON bank_transactions(ledger_id, status)
    WHERE ledger_id IS NOT NULL;

CREATE TABLE users_new (
    id            TEXT PRIMARY KEY NOT NULL,
    username      TEXT NOT NULL UNIQUE,
    email         TEXT NOT NULL UNIQUE,
    password_hash TEXT,
    oidc_provider TEXT,
    oidc_subject  TEXT,
    preferences   TEXT NOT NULL DEFAULT '{}',
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    UNIQUE (oidc_provider, oidc_subject)
) STRICT;

INSERT INTO users_new (
    id, username, email, password_hash, oidc_provider, oidc_subject,
    preferences, created_at, updated_at
)
SELECT
    id, username, email, password_hash, oidc_provider, oidc_subject,
    preferences, created_at, updated_at
FROM users;

DROP TABLE users;
ALTER TABLE users_new RENAME TO users;
