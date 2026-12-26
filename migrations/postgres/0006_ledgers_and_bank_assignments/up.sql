CREATE TABLE ledgers (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name          VARCHAR(255) NOT NULL,
    kind          TEXT NOT NULL CHECK (kind IN ('personal', 'shared')),
    base_currency VARCHAR(3) NOT NULL REFERENCES currencies(code),
    archived_at   TIMESTAMPTZ,
    created_by    UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE ledger_members (
    ledger_id UUID NOT NULL REFERENCES ledgers(id) ON DELETE CASCADE,
    user_id   UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role      TEXT NOT NULL CHECK (role IN ('owner', 'editor', 'viewer')),
    joined_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    left_at   TIMESTAMPTZ,
    PRIMARY KEY (ledger_id, user_id)
);

CREATE INDEX idx_ledger_members_active_user
    ON ledger_members(user_id)
    WHERE left_at IS NULL;

CREATE TABLE ledger_invitations (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ledger_id          UUID NOT NULL REFERENCES ledgers(id) ON DELETE CASCADE,
    invited_user_id    UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    invited_by_user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    role               TEXT NOT NULL CHECK (role IN ('owner', 'editor', 'viewer')),
    status             TEXT NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'accepted', 'declined', 'revoked')),
    created_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    responded_at       TIMESTAMPTZ
);

CREATE UNIQUE INDEX idx_ledger_invitations_pending_unique
    ON ledger_invitations(ledger_id, invited_user_id)
    WHERE status = 'pending';

CREATE INDEX idx_ledger_invitations_invited_pending
    ON ledger_invitations(invited_user_id)
    WHERE status = 'pending';

INSERT INTO ledgers (name, kind, base_currency, created_by, created_at, updated_at)
SELECT 'Personal', 'personal', u.currency, u.id, u.created_at, u.updated_at
FROM users u;

INSERT INTO ledger_members (ledger_id, user_id, role, joined_at)
SELECT l.id, l.created_by, 'owner', l.created_at
FROM ledgers l
WHERE l.created_by IS NOT NULL;

ALTER TABLE accounts
    ADD COLUMN ledger_id UUID REFERENCES ledgers(id) ON DELETE CASCADE;

UPDATE accounts a
SET ledger_id = l.id
FROM ledgers l
WHERE l.created_by = a.user_id;

ALTER TABLE accounts
    ALTER COLUMN ledger_id SET NOT NULL,
    ADD CONSTRAINT accounts_ledger_id_code_key UNIQUE (ledger_id, code),
    ADD CONSTRAINT accounts_id_ledger_id_key UNIQUE (id, ledger_id),
    DROP COLUMN user_id;

DROP INDEX IF EXISTS idx_accounts_user;
CREATE INDEX idx_accounts_ledger ON accounts(ledger_id);

ALTER TABLE transactions
    ADD COLUMN ledger_id UUID REFERENCES ledgers(id) ON DELETE CASCADE,
    ADD COLUMN created_by_user_id UUID REFERENCES users(id) ON DELETE SET NULL;

UPDATE transactions t
SET ledger_id = l.id,
    created_by_user_id = t.user_id
FROM ledgers l
WHERE l.created_by = t.user_id;

ALTER TABLE transactions
    ALTER COLUMN ledger_id SET NOT NULL,
    ADD CONSTRAINT transactions_id_ledger_id_key UNIQUE (id, ledger_id),
    DROP COLUMN user_id;

DROP INDEX IF EXISTS idx_transactions_user_date;
CREATE INDEX idx_transactions_ledger_date ON transactions(ledger_id, date);

ALTER TABLE journal_entries
    ADD COLUMN ledger_id UUID;

UPDATE journal_entries je
SET ledger_id = t.ledger_id
FROM transactions t
WHERE t.id = je.transaction_id;

ALTER TABLE journal_entries
    ALTER COLUMN ledger_id SET NOT NULL,
    DROP CONSTRAINT journal_entries_transaction_id_fkey,
    DROP CONSTRAINT journal_entries_account_id_fkey,
    ADD CONSTRAINT fk_journal_entries_transaction_ledger
        FOREIGN KEY (transaction_id, ledger_id)
        REFERENCES transactions(id, ledger_id) ON DELETE CASCADE,
    ADD CONSTRAINT fk_journal_entries_account_ledger
        FOREIGN KEY (account_id, ledger_id)
        REFERENCES accounts(id, ledger_id);

CREATE INDEX idx_journal_entries_ledger ON journal_entries(ledger_id);

CREATE TABLE bank_account_assignments (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    bank_account_id     UUID NOT NULL REFERENCES bank_accounts(id) ON DELETE CASCADE,
    ledger_id           UUID NOT NULL REFERENCES ledgers(id) ON DELETE CASCADE,
    internal_account_id UUID NOT NULL,
    effective_from      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    effective_to        TIMESTAMPTZ,
    FOREIGN KEY (internal_account_id, ledger_id) REFERENCES accounts(id, ledger_id)
);

CREATE UNIQUE INDEX idx_bank_account_assignments_active
    ON bank_account_assignments(bank_account_id)
    WHERE effective_to IS NULL;

CREATE INDEX idx_bank_account_assignments_ledger
    ON bank_account_assignments(ledger_id);

CREATE INDEX idx_bank_account_assignments_internal_account
    ON bank_account_assignments(internal_account_id);

INSERT INTO bank_account_assignments (bank_account_id, ledger_id, internal_account_id, effective_from)
SELECT ba.id, a.ledger_id, ba.internal_account_id, ba.created_at
FROM bank_accounts ba
JOIN accounts a ON a.id = ba.internal_account_id
JOIN ledgers l ON l.id = a.ledger_id
WHERE ba.internal_account_id IS NOT NULL
  AND ba.currency = l.base_currency;

DROP INDEX IF EXISTS idx_bank_accounts_internal_account;
ALTER TABLE bank_accounts DROP COLUMN internal_account_id;

ALTER TABLE bank_transactions
    ADD COLUMN assignment_id UUID REFERENCES bank_account_assignments(id) ON DELETE SET NULL,
    ADD COLUMN ledger_id UUID REFERENCES ledgers(id) ON DELETE SET NULL;

UPDATE bank_transactions bt
SET ledger_id = je.ledger_id,
    assignment_id = (
        SELECT baa.id
        FROM bank_account_assignments baa
        WHERE baa.bank_account_id = bt.bank_account_id
          AND baa.ledger_id = je.ledger_id
          AND baa.effective_to IS NULL
        LIMIT 1
    )
FROM journal_entries je
WHERE je.bank_transaction_id = bt.id;

UPDATE bank_transactions bt
SET assignment_id = baa.id,
    ledger_id = baa.ledger_id
FROM bank_account_assignments baa
JOIN ledgers l ON l.id = baa.ledger_id
WHERE bt.ledger_id IS NULL
  AND baa.bank_account_id = bt.bank_account_id
  AND baa.effective_to IS NULL
  AND bt.currency = l.base_currency;

CREATE INDEX idx_bank_transactions_ledger_status
    ON bank_transactions(ledger_id, status)
    WHERE ledger_id IS NOT NULL;

ALTER TABLE users DROP COLUMN currency;
