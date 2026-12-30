diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    currencies (code) {
        code -> Text,
        numeric_code -> Nullable<SmallInt>,
        name -> Text,
        minor_unit -> SmallInt,
        symbol -> Nullable<Text>,
        kind -> DbCurrencyKind,
        withdrawn_on -> Nullable<Date>,
        is_active -> Bool,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    users (id) {
        id -> DbUuid,
        username -> Text,
        email -> Text,
        password_hash -> Nullable<Text>,
        oidc_provider -> Nullable<Text>,
        oidc_subject -> Nullable<Text>,
        preferences -> DbJson,
        created_at -> DbTimestamp,
        updated_at -> DbTimestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    sessions (id) {
        id -> DbUuid,
        user_id -> DbUuid,
        token -> Text,
        expires_at -> DbTimestamp,
        created_at -> DbTimestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    oidc_states (id) {
        id -> DbUuid,
        provider_id -> Text,
        csrf_token -> Text,
        pkce_verifier -> Text,
        nonce -> Text,
        expires_at -> DbTimestamp,
        created_at -> DbTimestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    ledgers (id) {
        id -> DbUuid,
        name -> Text,
        kind -> DbLedgerKind,
        base_currency -> Text,
        archived_at -> Nullable<DbTimestamp>,
        created_by -> Nullable<DbUuid>,
        created_at -> DbTimestamp,
        updated_at -> DbTimestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    ledger_members (ledger_id, user_id) {
        ledger_id -> DbUuid,
        user_id -> DbUuid,
        role -> DbLedgerRole,
        joined_at -> DbTimestamp,
        left_at -> Nullable<DbTimestamp>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    ledger_invitations (id) {
        id -> DbUuid,
        ledger_id -> DbUuid,
        invited_user_id -> DbUuid,
        invited_by_user_id -> Nullable<DbUuid>,
        role -> DbLedgerRole,
        status -> DbInvitationStatus,
        created_at -> DbTimestamp,
        responded_at -> Nullable<DbTimestamp>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    accounts (id) {
        id -> DbUuid,
        ledger_id -> DbUuid,
        name -> Text,
        code -> Nullable<Text>,
        account_type -> DbAccountType,
        normal_balance -> DbNormalBalance,
        description -> Nullable<Text>,
        is_active -> Bool,
        created_at -> DbTimestamp,
        updated_at -> DbTimestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    transactions (id) {
        id -> DbUuid,
        ledger_id -> DbUuid,
        created_by_user_id -> Nullable<DbUuid>,
        date -> Date,
        description -> Text,
        reference -> Nullable<Text>,
        created_at -> DbTimestamp,
        updated_at -> DbTimestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    journal_entries (id) {
        id -> DbUuid,
        transaction_id -> DbUuid,
        ledger_id -> DbUuid,
        account_id -> DbUuid,
        entry_type -> DbEntryType,
        amount -> DbMinorUnits,
        original_amount -> Nullable<DbMinorUnits>,
        original_currency -> Nullable<Text>,
        memo -> Nullable<Text>,
        bank_transaction_id -> Nullable<DbUuid>,
        created_at -> DbTimestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    bank_connections (id) {
        id -> DbUuid,
        user_id -> DbUuid,
        provider_id -> Text,
        provider_session_id -> Text,
        aspsp_name -> Nullable<Text>,
        aspsp_country -> Nullable<Text>,
        access_valid_until -> Nullable<DbTimestamp>,
        provider_accounts_json -> Nullable<DbJson>,
        source_bank_account_id -> Nullable<DbUuid>,
        created_at -> DbTimestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    bank_accounts (id) {
        id -> DbUuid,
        user_id -> DbUuid,
        bank_connection_id -> Nullable<DbUuid>,
        provider_account_uid -> Nullable<Text>,
        iban -> Nullable<Text>,
        name -> Nullable<Text>,
        currency -> Text,
        is_manual -> Bool,
        balance -> Nullable<DbMinorUnits>,
        balance_synced_at -> Nullable<DbTimestamp>,
        last_synced_at -> Nullable<DbTimestamp>,
        created_at -> DbTimestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    bank_account_assignments (id) {
        id -> DbUuid,
        bank_account_id -> DbUuid,
        ledger_id -> DbUuid,
        internal_account_id -> DbUuid,
        effective_from -> DbTimestamp,
        effective_to -> Nullable<DbTimestamp>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    bank_transactions (id) {
        id -> DbUuid,
        bank_account_id -> DbUuid,
        user_id -> DbUuid,
        assignment_id -> Nullable<DbUuid>,
        ledger_id -> Nullable<DbUuid>,
        external_id -> Text,
        date -> Date,
        amount -> DbMinorUnits,
        currency -> Text,
        original_amount -> Nullable<DbMinorUnits>,
        original_currency -> Nullable<Text>,
        description -> Text,
        reference -> Nullable<Text>,
        status -> Text,
        imported_at -> DbTimestamp,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    bank_auth_states (id) {
        id -> DbUuid,
        user_id -> DbUuid,
        provider_id -> Text,
        state -> Text,
        aspsp_name -> Nullable<Text>,
        aspsp_country -> Nullable<Text>,
        provider_reference -> Nullable<Text>,
        source_bank_account_id -> Nullable<DbUuid>,
        expires_at -> DbTimestamp,
        created_at -> DbTimestamp,
    }
}

diesel::joinable!(ledger_members -> ledgers (ledger_id));
diesel::joinable!(ledger_members -> users (user_id));
diesel::joinable!(ledger_invitations -> ledgers (ledger_id));
diesel::joinable!(accounts -> ledgers (ledger_id));
diesel::joinable!(transactions -> ledgers (ledger_id));
diesel::joinable!(journal_entries -> transactions (transaction_id));
diesel::joinable!(journal_entries -> accounts (account_id));
diesel::joinable!(journal_entries -> bank_transactions (bank_transaction_id));
diesel::joinable!(bank_accounts -> bank_connections (bank_connection_id));
diesel::joinable!(bank_account_assignments -> bank_accounts (bank_account_id));
diesel::joinable!(bank_account_assignments -> ledgers (ledger_id));
diesel::joinable!(bank_account_assignments -> accounts (internal_account_id));
diesel::joinable!(bank_transactions -> bank_accounts (bank_account_id));
diesel::joinable!(bank_transactions -> bank_account_assignments (assignment_id));

diesel::allow_tables_to_appear_in_same_query!(
    currencies,
    users,
    sessions,
    oidc_states,
    ledgers,
    ledger_members,
    ledger_invitations,
    accounts,
    transactions,
    journal_entries,
    bank_connections,
    bank_accounts,
    bank_account_assignments,
    bank_transactions,
    bank_auth_states,
);

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    mcp_clients (id) {
        id -> DbUuid,
        resource -> Text,
        scope -> Text,
        registered_at -> DbTimestamp,
        redirect_uris -> DbJson,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    mcp_grants (id) {
        id -> DbUuid,
        user_id -> DbUuid,
        client_id -> DbUuid,
        resource -> Text,
        scope -> Text,
        redirect_uri -> Text,
        ledger_ids -> DbJson,
        access_hash -> Text,
        access_expires_at -> DbTimestamp,
        refresh_hash -> Text,
        refresh_expires_at -> DbTimestamp,
        access_version -> Integer,
        issued_scope -> Nullable<Text>,
        initial_scope -> Nullable<Text>,
        requested_scope -> Nullable<Text>,
        name -> Text,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    mcp_spent_tokens (refresh_hash) {
        refresh_hash -> Text,
        grant_id -> DbUuid,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use crate::storage::diesel_store::types::*;

    mcp_writes (grant_id, ledger_id, request_key) {
        grant_id -> DbUuid,
        ledger_id -> DbUuid,
        request_key -> Text,
        payload_hash -> Text,
        receipt -> DbJson,
    }
}
