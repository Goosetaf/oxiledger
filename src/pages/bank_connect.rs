use crate::components::bank_accounts::{
    bank_picker::BankPicker,
    manual_form::{ManualBankAccountFields, ManualBankAccountForm},
};
use crate::components::ui::{
    button, ButtonLink, Card, Field, Notice, Page, PageHeader, Select, Tone,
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
                Page {
                    Notice { tone: Tone::Error, "{err}" }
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
        match crate::pages::bank_account_new::create_manual_bank_account(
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

            if let Some(err) = form_error() {
                Notice { tone: Tone::Error, "{err}" }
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
