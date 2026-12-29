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
#[cfg(test)]
mod testing;

use layouts::{
    app::AppFrame,
    auth::AuthLayout,
    signed_in::{Home, SignedInLayout},
};
use pages::{
    accounts::{edit::EditAccount, list::Accounts, new::NewAccount},
    auth::{
        login::Login, oidc_callback::OidcCallback, oidc_login::OidcLogin, register::Register,
        setup::Setup,
    },
    bank_accounts::{
        connect::BankConnect, detail::BankAccountDetail, edit::BankAccountEdit,
        layout::BankAccountsLayout, list::BankAccounts, map::BankAccountMap, new::NewBankAccount,
    },
    customize::Customize,
    dashboard::Dashboard,
    errors::not_found::NotFound,
    ledgers::Ledgers,
    transactions::{
        edit::EditTransaction, from_bank::NewTransactionFromBank, list::Transactions,
        new::NewTransaction,
    },
};

const FAVICON: Asset = asset!("/assets/favicon.ico");
const STYLING: Asset = asset!("/assets/styling", AssetOptions::folder());

#[derive(Debug, Clone, Routable, PartialEq)]
#[rustfmt::skip]
enum Route {
    #[layout(AppFrame)]
        #[layout(AuthLayout)]
            #[route("/login")]
            Login {},
            #[route("/register")]
            Register {},
            #[route("/setup")]
            Setup {},
            #[route("/auth/oidc/login")]
            OidcLogin {},
            #[route("/auth/oidc/callback")]
            OidcCallback {},
        #[end_layout]
        #[layout(SignedInLayout)]
            #[route("/")]
            Home {},
            #[route("/ledgers?:create")]
            Ledgers { create: Option<bool> },
            #[route("/ledgers/:ledger_id")]
            Dashboard { ledger_id: Uuid },
            #[route("/ledgers/:ledger_id/accounts")]
            Accounts { ledger_id: Uuid },
            #[route("/ledgers/:ledger_id/accounts/new")]
            NewAccount { ledger_id: Uuid },
            #[route("/ledgers/:ledger_id/accounts/:id/edit")]
            EditAccount { ledger_id: Uuid, id: Uuid },
            #[route("/ledgers/:ledger_id/transactions")]
            Transactions { ledger_id: Uuid },
            #[route("/ledgers/:ledger_id/transactions/new")]
            NewTransaction { ledger_id: Uuid },
            #[route("/ledgers/:ledger_id/transactions/new/from-bank/:bank_txn_id")]
            NewTransactionFromBank { ledger_id: Uuid, bank_txn_id: Uuid },
            #[route("/ledgers/:ledger_id/transactions/:id/edit")]
            EditTransaction { ledger_id: Uuid, id: Uuid },
            #[layout(BankAccountsLayout)]
                #[route("/bank-accounts")]
                BankAccounts {},
                #[route("/bank-accounts/:id")]
                BankAccountDetail { id: Uuid },
            #[end_layout]
            #[route("/bank-accounts/new")]
            NewBankAccount {},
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
    pub fn ledger_id(&self) -> Option<Uuid> {
        match self {
            Route::Dashboard { ledger_id }
            | Route::Accounts { ledger_id }
            | Route::NewAccount { ledger_id }
            | Route::EditAccount { ledger_id, .. }
            | Route::Transactions { ledger_id }
            | Route::NewTransaction { ledger_id }
            | Route::NewTransactionFromBank { ledger_id, .. }
            | Route::EditTransaction { ledger_id, .. } => Some(*ledger_id),
            Route::Login {}
            | Route::Register {}
            | Route::Setup {}
            | Route::OidcLogin {}
            | Route::OidcCallback {}
            | Route::Home {}
            | Route::Ledgers { .. }
            | Route::BankAccounts {}
            | Route::NewBankAccount {}
            | Route::BankAccountDetail { .. }
            | Route::BankAccountEdit { .. }
            | Route::BankConnect { .. }
            | Route::BankAccountMap { .. }
            | Route::Customize {}
            | Route::NotFound { .. } => None,
        }
    }

    pub fn for_ledger(&self, ledger_id: Uuid) -> Option<Route> {
        match self {
            Route::Dashboard { .. } => Some(Route::Dashboard { ledger_id }),
            Route::Accounts { .. } | Route::NewAccount { .. } | Route::EditAccount { .. } => {
                Some(Route::Accounts { ledger_id })
            }
            Route::Transactions { .. }
            | Route::NewTransaction { .. }
            | Route::NewTransactionFromBank { .. }
            | Route::EditTransaction { .. } => Some(Route::Transactions { ledger_id }),
            Route::Login {}
            | Route::Register {}
            | Route::Setup {}
            | Route::OidcLogin {}
            | Route::OidcCallback {}
            | Route::Home {}
            | Route::Ledgers { .. }
            | Route::BankAccounts {}
            | Route::NewBankAccount {}
            | Route::BankAccountDetail { .. }
            | Route::BankAccountEdit { .. }
            | Route::BankConnect { .. }
            | Route::BankAccountMap { .. }
            | Route::Customize {}
            | Route::NotFound { .. } => None,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Route::Login {} => "Sign In",
            Route::Register {} => "Create Account",
            Route::Setup {} => "Set Up",
            Route::OidcLogin {} => "Sign In",
            Route::OidcCallback {} => "Signing In",
            Route::Home {} | Route::Dashboard { .. } => "Dashboard Overview",
            Route::Ledgers { .. } => "Ledgers",
            Route::Accounts { .. } | Route::NewAccount { .. } | Route::EditAccount { .. } => {
                "Accounts"
            }
            Route::Transactions { .. }
            | Route::NewTransaction { .. }
            | Route::NewTransactionFromBank { .. }
            | Route::EditTransaction { .. } => "Transactions",
            Route::BankAccounts {} => "Bank Accounts",
            Route::NewBankAccount {} | Route::BankConnect { .. } => "Connect a Bank",
            Route::BankAccountDetail { .. } | Route::BankAccountEdit { .. } => "Bank Account",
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
        document::Link { rel: "stylesheet", href: "{STYLING}/main.css" }
        document::Meta {
            name: "viewport",
            content: "width=device-width, initial-scale=1, viewport-fit=cover",
        }
        document::Meta { name: "theme-color", content: "#1A1125" }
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

    if std::env::var_os("MCP_ORIGIN").is_some() {
        server::mcp::init_logging();
    }

    dioxus::serve(|| async move {
        let database_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| storage::DEFAULT_DATABASE_URL.to_string());
        let storage = storage::Storage::connect(&database_url)
            .await
            .expect("Failed to open the database");
        server::bank_sync_cache::start_background_scheduler(storage.clone()).await;

        let oidc_config = Arc::new(server::oidc::load_config().await);

        let app = dioxus::server::router(App);
        let app = match std::env::var("MCP_ORIGIN") {
            Ok(origin) => server::mcp::mount(app, &origin),
            Err(_) => app,
        };
        Ok(app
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

#[cfg(test)]
mod tests {
    use super::Route;
    use std::str::FromStr;
    use uuid::Uuid;

    #[test]
    fn ledgers_routes_parse_without_colliding_with_dashboard() {
        let ledger_id = Uuid::new_v4();

        assert_eq!(
            Route::from_str("/ledgers").ok(),
            Some(Route::Ledgers { create: None })
        );
        assert_eq!(
            Route::from_str("/ledgers?create=true").ok(),
            Some(Route::Ledgers { create: Some(true) })
        );
        assert_eq!(
            Route::from_str(&format!("/ledgers/{ledger_id}")).ok(),
            Some(Route::Dashboard { ledger_id })
        );
        assert_eq!(
            Route::Ledgers { create: None }.for_ledger(ledger_id),
            None
        );
    }
}
