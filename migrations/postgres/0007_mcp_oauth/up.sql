CREATE TABLE mcp_clients (
    id UUID PRIMARY KEY NOT NULL,
    resource TEXT NOT NULL,
    scope TEXT NOT NULL CHECK (scope <> ''),
    registered_at TIMESTAMPTZ NOT NULL,
    redirect_uris JSONB NOT NULL
);

CREATE INDEX idx_mcp_clients_registered ON mcp_clients(registered_at);

CREATE TABLE mcp_grants (
    id UUID PRIMARY KEY NOT NULL,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    client_id UUID NOT NULL REFERENCES mcp_clients(id),
    resource TEXT NOT NULL,
    scope TEXT NOT NULL CHECK (scope <> ''),
    redirect_uri TEXT NOT NULL,
    ledger_ids JSONB NOT NULL,
    access_hash TEXT NOT NULL UNIQUE,
    access_expires_at TIMESTAMPTZ NOT NULL,
    refresh_hash TEXT NOT NULL UNIQUE,
    refresh_expires_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_mcp_grants_client ON mcp_grants(client_id);
CREATE INDEX idx_mcp_grants_user ON mcp_grants(user_id);
CREATE INDEX idx_mcp_grants_expiry ON mcp_grants(refresh_expires_at);

CREATE TABLE mcp_spent_tokens (
    refresh_hash TEXT PRIMARY KEY NOT NULL,
    grant_id UUID NOT NULL REFERENCES mcp_grants(id) ON DELETE CASCADE
);

CREATE INDEX idx_mcp_spent_tokens_grant ON mcp_spent_tokens(grant_id);
