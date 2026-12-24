use dioxus::prelude::*;
use uuid::Uuid;

#[cfg(feature = "server")]
mod bank_sync;
mod components;
mod layouts;
mod models;
mod navigation;
mod pages;
mod preferences;
#[cfg(feature = "server")]
mod server;
#[cfg(feature = "server")]
mod storage;

use layouts::{app::AppFrame, signed_in::SignedInLayout};
use pages::{
    accounts::{edit::EditAccount, list::Accounts, new::NewAccount},
    auth::{
        login::Login, oidc_callback::OidcCallback, oidc_login::OidcLogin, register::Register,
        setup::Setup,
    },
    bank_accounts::{
        connect::BankConnect, detail::BankAccountDetail, edit::BankAccountEdit, list::BankAccounts,
        map::BankAccountMap, new::NewBankAccount,
    },
    customize::Customize,
    dashboard::Dashboard,
    errors::not_found::NotFound,
    transactions::{
        edit::EditTransaction, from_bank::NewTransactionFromBank, list::Transactions,
        new::NewTransaction,
    },
};

const FAVICON: Asset = asset!("/assets/favicon.ico");
const MAIN_CSS: Asset = asset!("/assets/styling/main.css");

/// All application routes. Auth routes are full-page; authenticated routes use the SignedInLayout layout.
#[derive(Debug, Clone, Routable, PartialEq)]
#[rustfmt::skip]
enum Route {
    #[layout(AppFrame)]
        // Auth routes — no layout
        #[route("/login")]
        Login {},
        #[route("/register")]
        Register {},
        #[route("/setup")]
        Setup {},
        // OIDC routes — OidcLogin lists configured providers.
        // /auth/oidc/:id/start and /auth/oidc/callback are native axum handlers
        // registered in server_main; they redirect the browser and never reach here.
        #[route("/auth/oidc/login")]
        OidcLogin {},
        #[route("/auth/oidc/callback")]
        OidcCallback {},
        // Authenticated routes — wrapped in SignedInLayout layout
        #[layout(SignedInLayout)]
            #[route("/")]
            Dashboard {},
            #[route("/accounts")]
            Accounts {},
            #[route("/accounts/new")]
            NewAccount {},
            #[route("/accounts/:id/edit")]
            EditAccount { id: Uuid },
            #[route("/transactions")]
            Transactions {},
            #[route("/transactions/new")]
            NewTransaction {},
            #[route("/transactions/new/from-bank/:bank_txn_id")]
            NewTransactionFromBank { bank_txn_id: Uuid },
            #[route("/transactions/:id/edit")]
            EditTransaction { id: Uuid },
            // Bank sync routes
            #[route("/bank-accounts")]
            BankAccounts {},
            #[route("/bank-accounts/new")]
            NewBankAccount {},
            #[route("/bank-accounts/:id")]
            BankAccountDetail { id: Uuid },
            #[route("/bank-accounts/:id/edit")]
            BankAccountEdit { id: Uuid },
            #[route("/bank-accounts/connect?:source_id")]
            BankConnect { source_id: Option<Uuid> },
            #[route("/bank-accounts/connect/map?:connection_id")]
            BankAccountMap { connection_id: Uuid },
            #[route("/customize")]
            Customize {},
        #[route("/:..segments")]
        NotFound { segments: Vec<String> },
}

impl Route {
    pub fn title(&self) -> &'static str {
        match self {
            Route::Login {} => "Sign In",
            Route::Register {} => "Create Account",
            Route::Setup {} => "Set Up",
            Route::OidcLogin {} => "Sign In",
            Route::OidcCallback {} => "Signing In",
            Route::Dashboard {} => "Dashboard Overview",
            Route::Accounts {} => "Accounts",
            Route::NewAccount {} => "Accounts",
            Route::EditAccount { .. } => "Accounts",
            Route::Transactions {} => "Transactions",
            Route::NewTransaction {} => "Transactions",
            Route::NewTransactionFromBank { .. } => "Transactions",
            Route::EditTransaction { .. } => "Transactions",
            Route::BankAccounts {} => "Bank Accounts",
            Route::NewBankAccount {} => "Connect a Bank",
            Route::BankAccountDetail { .. } => "Bank Account",
            Route::BankAccountEdit { .. } => "Bank Account",
            Route::BankConnect { .. } => "Connect a Bank",
            Route::BankAccountMap { .. } => "Map Bank Accounts",
            Route::Customize {} => "Customize",
            Route::NotFound { .. } => "Page Not Found",
        }
    }
}

#[component]
fn App() -> Element {
    rsx! {
        document::Link { rel: "icon", href: FAVICON }
        document::Link { rel: "stylesheet", href: MAIN_CSS }
        // Lets the bottom bar keep clear of the iPhone home indicator
        document::Meta {
            name: "viewport",
            content: "width=device-width, initial-scale=1, viewport-fit=cover",
        }
        // Colours the phone browser's toolbar to match the app
        document::Meta { name: "theme-color", content: "#090b0e" }
        Router::<Route> {}
    }
}

fn main() {
    #[cfg(not(feature = "server"))]
    dioxus::launch(App);

    #[cfg(feature = "server")]
    server_main();
}

#[cfg(feature = "server")]
fn server_main() {
    use axum::Extension;
    use std::sync::Arc;
    use tower_cookies::CookieManagerLayer;

    dotenvy::dotenv().ok();

    dioxus::serve(|| async move {
        let database_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| storage::DEFAULT_DATABASE_URL.to_string());
        let storage = storage::Storage::connect(&database_url)
            .await
            .expect("Failed to open the database");
        server::bank_sync_cache::start_background_scheduler(storage.clone()).await;

        let oidc_config = Arc::new(server::oidc::load_config().await);

        Ok(dioxus::server::router(App)
            .route(
                "/auth/oidc/{provider_id}/start",
                axum::routing::get(server::oidc::handle_start),
            )
            .route(
                "/auth/oidc/callback",
                axum::routing::get(server::oidc::handle_callback),
            )
            .route(
                "/bank-sync/callback",
                axum::routing::get(pages::bank_accounts::connect::callback::handle_callback),
            )
            .layer(CookieManagerLayer::new())
            .layer(Extension(oidc_config))
            .layer(Extension(storage)))
    });
}
