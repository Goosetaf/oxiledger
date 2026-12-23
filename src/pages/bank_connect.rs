use crate::{
    components::{
        currency::input::CurrencyInput,
        ui::{
            button, Button, ButtonLink, Card, Column, EmptyState, Field, Input, Notice, Page,
            PageHeader, Select, Tone,
        },
    },
    models::{bank_sync::AspspInfo, currency::DEFAULT_CURRENCY},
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
    let available_providers_resource = use_server_future(list_bank_sync_providers)?;

    let mut selected_method = use_signal(|| {
        if source_id.is_some() {
            String::new()
        } else {
            "manual".to_string()
        }
    });

    let provider_options = match available_providers_resource() {
        Some(Ok(list)) => list,
        Some(Err(err)) => {
            return rsx! {
                Page {
                    Notice { tone: Tone::Error, "{err}" }
                }
            };
        }
        None => vec![],
    };

    rsx! {
        Page {
            PageHeader {
                title: if source_id.is_some() { "Connect bank account" } else { "Add a bank account" },
                subtitle: if source_id.is_some() {
                    "Connect this manual bank account to a provider."
                } else {
                    "Choose how you want to add a bank account."
                },
                ButtonLink {
                    kind: button::Kind::Secondary,
                    to: crate::Route::BankAccounts {},
                    "Cancel"
                }
            }

            Card {
                Field { label: "Provider", r#for: "connect-method",
                    Select {
                        id: "connect-method",
                        value: selected_method,
                        onchange: move |value| selected_method.set(value),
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
                ManualBankAccountForm {}
            } else if !selected_method().is_empty() {
                BankPicker { provider_id: selected_method(), source_id }
            }
        }
    }
}

#[component]
fn ManualBankAccountForm() -> Element {
    let nav = use_navigator();
    let accounts = use_resource(crate::pages::transactions::list_accounts_for_txn);
    let internal_accounts = accounts().and_then(Result::ok).unwrap_or_default();
    let mut submitting = use_signal(|| false);
    let mut name = use_signal(String::new);
    let mut iban = use_signal(String::new);
    let currency = use_signal(|| DEFAULT_CURRENCY.to_string());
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

        submitting.set(true);
        let iban = iban();
        let iban = (!iban.trim().is_empty()).then_some(iban);
        let name = name();
        let currency = currency();
        spawn(async move {
            match crate::pages::bank_account_new::create_manual_bank_account(
                name,
                iban,
                currency,
                internal_account_id,
            )
            .await
            {
                Ok(_) => {
                    let _ = nav.push(crate::Route::BankAccounts {});
                }
                Err(err) => {
                    local_error.set(Some(err.to_string()));
                    submitting.set(false);
                }
            }
        });
    };

    rsx! {
        if let Some(err) = local_error() {
            Notice { tone: Tone::Error, "{err}" }
        }

        form { class: "flex flex-col gap-4", onsubmit: handle_submit,

            div { class: "grid gap-4 tablet:grid-cols-2",
                Field { label: "Account name", r#for: "ba-name",
                    Input {
                        id: "ba-name",
                        placeholder: "e.g. Main Checking",
                        required: true,
                        value: name,
                        oninput: move |value| name.set(value),
                    }
                }
                Field { label: "Currency", r#for: "ba-currency",
                    CurrencyInput { id: "ba-currency", value: currency }
                }
                Field { label: "IBAN (optional)", r#for: "ba-iban",
                    Input {
                        id: "ba-iban",
                        placeholder: "e.g. FI21 1234 5600 0007 85",
                        value: iban,
                        oninput: move |value| iban.set(value),
                    }
                }
                Field { label: "Ledger account (optional)", r#for: "ba-account",
                    Select {
                        id: "ba-account",
                        onchange: move |value| internal_account_id_str.set(value),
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

            div { class: "flex flex-wrap items-center justify-end gap-3",
                Button {
                    r#type: "submit",
                    disabled: submitting(),
                    if submitting() {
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
                Notice { tone: Tone::Error, "Failed to load banks: {err}" }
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
            Notice { tone: Tone::Error, "{err}" }
        }
        if selecting() {
            Notice { "Redirecting to bank authorization..." }
        }

        div { class: "grid gap-4 wide:grid-cols-3",
            Field { label: "Country", r#for: "country-filter",
                Select {
                    id: "country-filter",
                    value: country_filter,
                    onchange: move |value| country_filter.set(value),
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
            Field { label: "Search", r#for: "bank-search",
                Input {
                    id: "bank-search",
                    placeholder: "Search by bank name...",
                    value: search_text,
                    oninput: move |value| search_text.set(value),
                }
            }
        }

        if provider_id == "gocardless" && country_filter().trim().is_empty() {
            Notice { "Select a country to load GoCardless institutions." }
        } else if aspsps_resource().is_none() {
            Notice { "Loading banks..." }
        } else if filtered.is_empty() {
            EmptyState { description: "No banks found matching your filter." }
        } else {
            table { class: "w-full border-separate border-spacing-0",
                thead {
                    tr {
                        Column { "Bank" }
                        Column { "Country" }
                        Column { right: true, "Action" }
                    }
                }
                tbody {
                    for aspsp in filtered {
                        tr {
                            td { class: "border-t border-line p-3",
                                div { class: "flex flex-col gap-2",
                                    span { class: "font-medium text-t1 wrap-anywhere", "{aspsp.name}" }
                                }
                            }
                            td { class: "border-t border-line p-3 font-figures text-t2", "{aspsp.country}" }
                            td { class: "border-t border-line p-3 text-right",
                                Button {
                                    size: button::Size::Small,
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
