CREATE TABLE mcp_writes (
    grant_id UUID NOT NULL REFERENCES mcp_grants(id) ON DELETE CASCADE,
    ledger_id UUID NOT NULL REFERENCES ledgers(id) ON DELETE CASCADE,
    request_key TEXT NOT NULL,
    payload_hash TEXT NOT NULL,
    receipt JSONB NOT NULL,
    PRIMARY KEY (grant_id, ledger_id, request_key)
);
