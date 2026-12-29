ALTER TABLE mcp_grants ADD COLUMN access_version INTEGER NOT NULL DEFAULT 0;
ALTER TABLE mcp_grants ADD COLUMN issued_scope TEXT;
