use crate::components::ui::{
    button, Button, Column, EmptyState, Field, Input, Notice, Select, Tone,
};
use crate::models::bank_sync::AspspInfo;
use dioxus::prelude::*;
use uuid::Uuid;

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

#[component]
pub fn BankPicker(provider_id: String, source_id: Option<Uuid>) -> Element {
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
