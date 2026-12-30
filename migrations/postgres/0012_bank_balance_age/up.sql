ALTER TABLE bank_accounts ADD COLUMN balance_synced_at TIMESTAMPTZ;

UPDATE bank_accounts SET balance_synced_at = last_synced_at WHERE balance IS NOT NULL;
