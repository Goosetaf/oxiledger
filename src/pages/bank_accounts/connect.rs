use crate::{
    components::currency::input::CurrencyDatalist,
    models::{account::Account, bank_sync::AspspInfo, currency::DEFAULT_CURRENCY},
};
use dioxus::prelude::*;
use uuid::Uuid;

#[get("/api/bank-sync/providers")]
pub async fn list_bank_sync_providers() -> Result<Vec<String>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        let mut providers = Vec::new();
        if crate::bank_sync::EnableBankingProvider::is_configured() {
            providers.push("enable_banking".to_string());
        }
        if crate::bank_sync::GoCardlessProvider::is_configured() {
            providers.push("gocardless".to_string());
        }
        return Ok(providers);
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

/// Server function: list ASPSPs, optionally filtered by country.
#[post("/api/bank-sync/aspsps")]
pub async fn list_aspsps(
    provider_id: String,
    country: Option<String>,
) -> Result<Vec<AspspInfo>, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::server::auth::{extract_context, require_auth};

        let (storage, cookies) = extract_context().await?;
        require_auth(&storage, &cookies).await?;

        return crate::server::bank_sync_cache::list_aspsps_cached(
            &provider_id,
            country.as_deref(),
        )
        .await;
    }

    #[allow(unreachable_code)]
    Ok(vec![])
}

/// Server function: begin authorization for a chosen ASPSP.
/// Returns the redirect URL the browser should navigate to.
#[post("/api/bank-sync/start-auth")]
pub async fn start_bank_auth(
    provider_id: String,
    institution_id: String,
    institution_name: String,
    institution_country: String,
    source_bank_account_id: Option<Uuid>,
) -> Result<String, ServerFnError> {
    #[cfg(feature = "server")]
    {
        use crate::{
            server::auth::{extract_context, require_auth},
            storage::bank_accounts::BankAuthState,
        };

        let (storage, cookies) = extract_context().await?;
        let user_id = require_auth(&storage, &cookies).await?;

        if let Some(source_bank_account_id) = source_bank_account_id {
            let source = storage
                .bank_accounts
                .find(user_id, source_bank_account_id)
                .await?
                .ok_or_else(|| ServerFnError::new("Bank account not found"))?;

            if !source.is_manual {
                return Err(ServerFnError::new(
                    "Only manual bank accounts can be connected to a provider",
                ));
            }
        }

        let provider = crate::bank_sync::get_provider(&provider_id).await?;

        let base_url = std::env::var("BASE_URL").unwrap_or_else(|_| "http://localhost:8080".into());
        let redirect_url = format!("{base_url}/bank-sync/callback");
        let state = Uuid::new_v4().to_string();
        let expires_at = chrono::Utc::now() + chrono::Duration::minutes(15);

        let auth_url = provider
            .start_authorization(&redirect_url, &state, &institution_id, &institution_country)
            .await?;

        let (provider_reference, redirect_url) = if provider_id == "gocardless" {
            let mut parts = auth_url.splitn(2, '|');
            let provider_reference = parts
                .next()
                .map(str::to_string)
                .ok_or_else(|| ServerFnError::new("Missing GoCardless requisition ID"))?;
            let redirect_url = parts
                .next()
                .map(str::to_string)
                .ok_or_else(|| ServerFnError::new("Missing GoCardless redirect URL"))?;
            (Some(provider_reference), redirect_url)
        } else {
            (None, auth_url)
        };

        storage
            .bank_accounts
            .create_auth_state(BankAuthState {
                user_id,
                provider_id,
                state,
                aspsp_name: Some(institution_name),
                aspsp_country: Some(institution_country),
                provider_reference,
                source_bank_account_id,
                expires_at,
            })
            .await?;

        return Ok(redirect_url);
    }

    #[allow(unreachable_code)]
    Err(ServerFnError::new("Server only"))
}

// ── Axum callback handler (server-only) ───────────────────────────────────────

#[cfg(feature = "server")]
pub mod callback {
    use axum::response::{IntoResponse, Redirect, Response};

    use crate::storage::{bank_accounts::NewBankConnection, Storage};

    #[derive(serde::Deserialize)]
    pub struct BankCallbackParams {
        pub code: Option<String>,
        pub state: Option<String>,
        pub r#ref: Option<String>,
        pub error: Option<String>,
        pub error_description: Option<String>,
    }

    pub async fn handle_callback(
        axum::extract::Query(params): axum::extract::Query<BankCallbackParams>,
        axum::extract::Extension(storage): axum::extract::Extension<Storage>,
        axum::extract::Extension(cookies): axum::extract::Extension<tower_cookies::Cookies>,
    ) -> Response {
        if let Some(err) = params.error {
            let desc = params
                .error_description
                .unwrap_or_else(|| "Unknown error".into());
            eprintln!("[bank-sync] Provider error in callback: {err}: {desc}");
            return Redirect::temporary(&format!(
                "/bank-accounts?error={}",
                urlencoding::encode(&desc)
            ))
            .into_response();
        }

        let callback_state = params.state.or(params.r#ref);
        let state = match callback_state {
            Some(s) => s,
            None => {
                return Redirect::temporary("/bank-accounts?error=Missing+state+parameter")
                    .into_response()
            }
        };

        let user_id = {
            let token = cookies
                .get(crate::server::auth::SESSION_COOKIE)
                .map(|c| c.value().to_string());

            let token = match token {
                Some(t) => t,
                None => return Redirect::temporary("/login").into_response(),
            };

            match storage.sessions.find_active_user(&token).await {
                Ok(Some(user_id)) => user_id,
                _ => return Redirect::temporary("/login").into_response(),
            }
        };

        let auth_state = match storage
            .bank_accounts
            .consume_auth_state(user_id, &state)
            .await
        {
            Ok(Some(auth_state)) => auth_state,
            Ok(None) => {
                return Redirect::temporary(
                    "/bank-accounts?error=Invalid+or+expired+authorization+state",
                )
                .into_response()
            }
            Err(e) => {
                eprintln!("[bank-sync] DB error fetching state: {e}");
                return (
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "Database error",
                )
                    .into_response();
            }
        };

        let provider = match crate::bank_sync::get_provider(&auth_state.provider_id).await {
            Ok(provider) => provider,
            Err(e) => {
                eprintln!("[bank-sync] Provider config error: {e}");
                return (
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "Bank sync is not configured",
                )
                    .into_response();
            }
        };

        let completion_code = if auth_state.provider_id == "gocardless" {
            match auth_state.provider_reference {
                Some(reference) => reference,
                None => {
                    return Redirect::temporary(
                        "/bank-accounts?error=Missing+GoCardless+requisition+reference",
                    )
                    .into_response();
                }
            }
        } else {
            match params.code {
                Some(code) => code,
                None => {
                    return Redirect::temporary(
                        "/bank-accounts?error=No+authorization+code+received",
                    )
                    .into_response();
                }
            }
        };

        let (session_id, accounts) = match provider.complete_authorization(&completion_code).await {
            Ok(result) => result,
            Err(e) => {
                eprintln!("[bank-sync] Authorization completion failed: {e}");
                return Redirect::temporary(&format!(
                    "/bank-accounts?error={}",
                    urlencoding::encode(&e.to_string())
                ))
                .into_response();
            }
        };

        let connection = NewBankConnection {
            user_id,
            provider_id: auth_state.provider_id,
            provider_session_id: session_id,
            aspsp_name: auth_state.aspsp_name,
            aspsp_country: auth_state.aspsp_country,
            access_valid_until: chrono::Utc::now() + chrono::Duration::days(90),
            provider_accounts: accounts,
            source_bank_account_id: auth_state.source_bank_account_id,
        };

        let connection_id = match storage.bank_accounts.create_connection(connection).await {
            Ok(id) => id,
            Err(e) => {
                eprintln!("[bank-sync] Failed to insert bank_connection: {e}");
                return (
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to save bank connection",
                )
                    .into_response();
            }
        };

        Redirect::temporary(&format!(
            "/bank-accounts/connect/map?connection_id={connection_id}"
        ))
        .into_response()
    }
}

#[component]
pub fn BankConnect(source_id: Option<Uuid>) -> Element {
    let nav = use_navigator();
    let available_providers_resource = use_server_future(list_bank_sync_providers)?;
    let internal_accounts_resource =
        use_resource(crate::pages::transactions::list_accounts_for_txn);

    let mut selected_method = use_signal(|| {
        if source_id.is_some() {
            String::new()
        } else {
            "manual".to_string()
        }
    });
    let mut form_error = use_signal(|| None::<String>);
    let mut manual_submitting = use_signal(|| false);

    let provider_options = match available_providers_resource() {
        Some(Ok(list)) => list,
        Some(Err(err)) => {
            return rsx! {
                div { class: "app-container",
                    div { class: "message message-error", "{err}" }
                }
            };
        }
        None => vec![],
    };

    let internal_accounts = match internal_accounts_resource() {
        Some(Ok(list)) => list,
        Some(Err(_)) | None => vec![],
    };

    let handle_manual_submit = move |fields: ManualBankAccountFields| async move {
        form_error.set(None);
        manual_submitting.set(true);
        match super::new::create_manual_bank_account(
            fields.name,
            fields.iban,
            fields.currency,
            fields.internal_account_id,
        )
        .await
        {
            Ok(_) => {
                let _ = nav.push(crate::Route::BankAccounts {});
            }
            Err(err) => {
                form_error.set(Some(err.to_string()));
                manual_submitting.set(false);
            }
        }
    };

    rsx! {
        div { class: "app-container",
            div { class: "page-stack",
                div { class: "section-header",
                    div {
                        h1 { class: "section-title",
                            if source_id.is_some() {
                                "Connect bank account"
                            } else {
                                "Add a bank account"
                            }
                        }
                        p { class: "section-subtitle",
                            if source_id.is_some() {
                                "Connect this manual bank account to a provider."
                            } else {
                                "Choose how you want to add a bank account."
                            }
                        }
                    }
                    Link {
                        class: "btn btn-secondary",
                        to: crate::Route::BankAccounts {},
                        "Cancel"
                    }
                }

                if let Some(err) = form_error() {
                    div { class: "message message-error", "{err}" }
                }

                section { class: "glass-card editor-shell",
                    div { class: "stack-lg",
                        div { class: "field-block",
                            label { class: "field-label", r#for: "connect-method", "Provider" }
                            select {
                                id: "connect-method",
                                class: "select",
                                value: selected_method,
                                onchange: move |e| selected_method.set(e.value()),
                                option {
                                    value: "",
                                    disabled: true,
                                    selected: selected_method().is_empty(),
                                    "Choose a provider"
                                }
                                if source_id.is_none() {
                                    option { value: "manual", "Manual" }
                                }
                                for provider in provider_options.iter() {
                                    option { value: "{provider}",
                                        {if provider == "gocardless" { "GoCardless" } else { "Enable Banking" }}
                                    }
                                }
                            }
                        }
                    }

                    if selected_method() == "manual" && source_id.is_none() {
                        ManualBankAccountForm {
                            internal_accounts,
                            submitting: manual_submitting(),
                            onsubmit: handle_manual_submit,
                        }
                    } else if !selected_method().is_empty() {
                        BankPicker { provider_id: selected_method(), source_id }
                    }
                }
            }
        }
    }
}

#[derive(Clone, PartialEq)]
struct ManualBankAccountFields {
    name: String,
    iban: Option<String>,
    currency: String,
    internal_account_id: Option<Uuid>,
}

#[component]
fn ManualBankAccountForm(
    internal_accounts: Vec<Account>,
    submitting: bool,
    onsubmit: EventHandler<ManualBankAccountFields>,
) -> Element {
    let mut name = use_signal(String::new);
    let mut iban = use_signal(String::new);
    let mut currency = use_signal(|| DEFAULT_CURRENCY.to_string());
    let mut internal_account_id_str = use_signal(String::new);
    let mut local_error = use_signal(|| None::<String>);

    let handle_submit = move |e: Event<FormData>| {
        e.prevent_default();
        local_error.set(None);

        let internal_account_id = if internal_account_id_str().is_empty() {
            None
        } else {
            match Uuid::parse_str(&internal_account_id_str()) {
                Ok(id) => Some(id),
                Err(_) => {
                    local_error.set(Some("Invalid ledger account selection.".to_string()));
                    return;
                }
            }
        };

        onsubmit.call(ManualBankAccountFields {
            name: name(),
            iban: {
                let value = iban();
                if value.trim().is_empty() {
                    None
                } else {
                    Some(value)
                }
            },
            currency: currency(),
            internal_account_id,
        });
    };

    rsx! {
        if let Some(err) = local_error() {
            div { class: "message message-error", "{err}" }
        }

        form { class: "stack-lg", onsubmit: handle_submit,

            div { class: "form-grid two-up",
                div { class: "field-block",
                    label { class: "field-label", r#for: "ba-name", "Account name" }
                    input {
                        id: "ba-name",
                        class: "input",
                        r#type: "text",
                        placeholder: "e.g. Main Checking",
                        required: true,
                        value: name,
                        oninput: move |e| name.set(e.value()),
                    }
                }
                div { class: "field-block",
                    label { class: "field-label", r#for: "ba-currency", "Currency" }
                    input {
                        id: "ba-currency",
                        class: "input",
                        r#type: "text",
                        list: "ba-currency-options",
                        placeholder: "EUR",
                        maxlength: 3,
                        required: true,
                        value: currency,
                        oninput: move |e| currency.set(e.value().to_uppercase()),
                    }
                    CurrencyDatalist { id: "ba-currency-options" }
                }
                div { class: "field-block",
                    label { class: "field-label", r#for: "ba-iban", "IBAN (optional)" }
                    input {
                        id: "ba-iban",
                        class: "input",
                        r#type: "text",
                        placeholder: "e.g. FI21 1234 5600 0007 85",
                        value: iban,
                        oninput: move |e| iban.set(e.value()),
                    }
                }
                div { class: "field-block",
                    label { class: "field-label", r#for: "ba-account", "Ledger account (optional)" }
                    select {
                        id: "ba-account",
                        class: "select",
                        onchange: move |e| internal_account_id_str.set(e.value()),
                        option {
                            value: "",
                            selected: internal_account_id_str().is_empty(),
                            "No linked account"
                        }
                        for acc in internal_accounts.iter() {
                            option {
                                value: "{acc.id}",
                                selected: internal_account_id_str() == acc.id.to_string(),
                                {
                                    match acc.code.as_deref() {
                                        Some(code) => format!("{} - {}", code, acc.name),
                                        None => acc.name.clone(),
                                    }
                                }
                            }
                        }
                    }
                }
            }

            div { class: "actions-row justify-end",
                button {
                    class: "btn btn-primary",
                    r#type: "submit",
                    disabled: submitting,
                    if submitting {
                        "Saving..."
                    } else {
                        "Save manual account"
                    }
                }
            }
        }
    }
}

#[component]
fn BankPicker(provider_id: String, source_id: Option<Uuid>) -> Element {
    let provider_id_for_fetch = provider_id.clone();
    let mut country_filter = use_signal(String::new);
    let mut search_text = use_signal(String::new);
    let selecting = use_signal(|| false);
    let select_error = use_signal(|| None::<String>);

    let aspsps_resource = use_resource(move || {
        let provider_id = provider_id_for_fetch.clone();
        let country = country_filter();
        let country_opt = if country.trim().is_empty() {
            None
        } else {
            Some(country.trim().to_uppercase())
        };

        async move {
            if provider_id == "gocardless" && country_opt.is_none() {
                Ok::<Vec<AspspInfo>, ServerFnError>(vec![])
            } else {
                list_aspsps(provider_id, country_opt).await
            }
        }
    });

    let aspsps = match aspsps_resource() {
        Some(Ok(list)) => list,
        Some(Err(err)) => {
            return rsx! {
                div { class: "message message-error", "Failed to load banks: {err}" }
            };
        }
        None => vec![],
    };

    let search = search_text().to_lowercase();
    let filtered: Vec<_> = aspsps
        .iter()
        .filter(|a| {
            search.is_empty()
                || a.name.to_lowercase().contains(&search)
                || a.country.to_lowercase().contains(&search)
        })
        .collect();

    rsx! {
        if let Some(err) = select_error() {
            div { class: "message message-error", "{err}" }
        }
        if selecting() {
            div { class: "message message-info", "Redirecting to bank authorization..." }
        }

        div { class: "form-grid three-up",
            div { class: "field-block",
                label { class: "field-label", r#for: "country-filter", "Country" }
                select {
                    id: "country-filter",
                    class: "select",
                    value: country_filter,
                    onchange: move |e| country_filter.set(e.value()),
                    option { value: "", "All countries" }
                    option { value: "AT", "Austria (AT)" }
                    option { value: "BE", "Belgium (BE)" }
                    option { value: "BG", "Bulgaria (BG)" }
                    option { value: "HR", "Croatia (HR)" }
                    option { value: "CZ", "Czech Republic (CZ)" }
                    option { value: "DK", "Denmark (DK)" }
                    option { value: "EE", "Estonia (EE)" }
                    option { value: "FI", "Finland (FI)" }
                    option { value: "FR", "France (FR)" }
                    option { value: "DE", "Germany (DE)" }
                    option { value: "GR", "Greece (GR)" }
                    option { value: "HU", "Hungary (HU)" }
                    option { value: "IS", "Iceland (IS)" }
                    option { value: "IE", "Ireland (IE)" }
                    option { value: "IT", "Italy (IT)" }
                    option { value: "LV", "Latvia (LV)" }
                    option { value: "LI", "Liechtenstein (LI)" }
                    option { value: "LT", "Lithuania (LT)" }
                    option { value: "LU", "Luxembourg (LU)" }
                    option { value: "MT", "Malta (MT)" }
                    option { value: "NL", "Netherlands (NL)" }
                    option { value: "NO", "Norway (NO)" }
                    option { value: "PL", "Poland (PL)" }
                    option { value: "PT", "Portugal (PT)" }
                    option { value: "RO", "Romania (RO)" }
                    option { value: "SK", "Slovakia (SK)" }
                    option { value: "SI", "Slovenia (SI)" }
                    option { value: "ES", "Spain (ES)" }
                    option { value: "SE", "Sweden (SE)" }
                    option { value: "GB", "United Kingdom (GB)" }
                }
            }
            div { class: "field-block",
                label { class: "field-label", r#for: "bank-search", "Search" }
                input {
                    id: "bank-search",
                    class: "input",
                    r#type: "text",
                    placeholder: "Search by bank name...",
                    value: search_text,
                    oninput: move |e| search_text.set(e.value()),
                }
            }
        }

        if provider_id == "gocardless" && country_filter().trim().is_empty() {
            div { class: "message message-info", "Select a country to load GoCardless institutions." }
        } else if aspsps_resource().is_none() {
            div { class: "message message-info", "Loading banks..." }
        } else if filtered.is_empty() {
            div { class: "empty-state",
                p { class: "supporting-text", "No banks found matching your filter." }
            }
        } else {
            table { class: "data-table",
                thead {
                    tr {
                        th { "Bank" }
                        th { "Country" }
                        th { class: "col-right", "Action" }
                    }
                }
                tbody {
                    for aspsp in filtered {
                        tr {
                            td {
                                div { class: "stack-sm",
                                    span { class: "label-strong", "{aspsp.name}" }
                                }
                            }
                            td { class: "mono muted", "{aspsp.country}" }
                            td { class: "col-right",
                                button {
                                    class: "btn btn-primary btn-sm",
                                    r#type: "button",
                                    disabled: selecting(),
                                    onclick: {
                                        let institution_id = aspsp
                                            .institution_id
                                            .clone()
                                            .unwrap_or_else(|| aspsp.name.clone());
                                        let institution_name = aspsp.name.clone();
                                        let institution_country = aspsp.country.clone();
                                        let provider_id = provider_id.clone();
                                        let mut select_error = select_error;
                                        let mut selecting = selecting;
                                        let source_id = source_id;
                                        move |_| {
                                            let provider_id = provider_id.clone();
                                            let institution_id = institution_id.clone();
                                            let institution_name = institution_name.clone();
                                            let institution_country = institution_country.clone();
                                            async move {
                                                select_error.set(None);
                                                selecting.set(true);

                                                match start_bank_auth(
                                                        provider_id.clone(),
                                                        institution_id,
                                                        institution_name,
                                                        institution_country,
                                                        source_id,
                                                    )
                                                    .await
                                                {
                                                    Ok(redirect_url) => {
                                                        #[cfg(feature = "web")]
                                                        {
                                                            use web_sys::window;
                                                            if let Some(win) = window() {
                                                                let _ = win.location().set_href(&redirect_url);
                                                            }
                                                        }
                                                        let _ = redirect_url;
                                                    }
                                                    Err(e) => {
                                                        select_error.set(Some(e.to_string()));
                                                        selecting.set(false);
                                                    }
                                                }
                                            }
                                        }
                                    },
                                    "Connect"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
