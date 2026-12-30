use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use axum::{
    extract::{Query, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};

type Params = BTreeMap<String, String>;

#[derive(Default)]
struct Statement {
    booked: Vec<Value>,
    page_size: Option<usize>,
    empty_pages: usize,
    failing_request: Option<usize>,
    requests: Vec<Params>,
}

type Shared = Arc<Mutex<Statement>>;

pub struct StubBank {
    pub base_url: String,
    statement: Shared,
}

impl StubBank {
    pub async fn open() -> Self {
        let statement = Shared::default();
        let router = Router::new()
            .route("/accounts/{uid}/transactions", get(enable_banking))
            .route("/accounts/{uid}/balances", get(no_balances))
            .route("/gocardless/accounts/{uid}/transactions/", get(gocardless))
            .route("/gocardless/accounts/{uid}/balances/", get(no_balances))
            .route("/gocardless/token/new/", post(token))
            .route("/gocardless/token/refresh/", post(token))
            .with_state(statement.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self {
            base_url,
            statement,
        }
    }

    pub fn booked(&self, transactions: Vec<Value>) {
        self.statement.lock().unwrap().booked = transactions;
    }

    pub fn page_size(&self, size: usize) {
        self.statement.lock().unwrap().page_size = Some(size);
    }

    pub fn empty_pages_first(&self, count: usize) {
        self.statement.lock().unwrap().empty_pages = count;
    }

    pub fn fail_request(&self, number: usize) {
        self.statement.lock().unwrap().failing_request = Some(number);
    }

    pub fn requests(&self) -> Vec<Params> {
        self.statement.lock().unwrap().requests.clone()
    }
}

impl Statement {
    fn since(&self, date_field: &str, params: &Params) -> Vec<Value> {
        let from = params.get("date_from").map_or("", String::as_str);
        self.booked
            .iter()
            .filter(|transaction| transaction[date_field].as_str().unwrap() >= from)
            .cloned()
            .collect()
    }
}

async fn enable_banking(
    State(statement): State<Shared>,
    Query(params): Query<Params>,
) -> Result<Json<Value>, StatusCode> {
    let mut statement = statement.lock().unwrap();
    statement.requests.push(params.clone());
    if statement.failing_request == Some(statement.requests.len()) {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }

    let offset = params.get("continuation_key").map_or(0, |key| {
        key.strip_prefix("next=&+")
            .and_then(|offset| offset.parse().ok())
            .unwrap()
    });
    if statement.empty_pages > 0 {
        statement.empty_pages -= 1;
        return Ok(Json(json!({
            "transactions": [],
            "continuation_key": format!("next=&+{offset}"),
        })));
    }

    let available = statement.since("booking_date", &params);
    let end = statement
        .page_size
        .map_or(available.len(), |size| (offset + size).min(available.len()));
    Ok(Json(json!({
        "transactions": available[offset..end],
        "continuation_key": (end < available.len()).then(|| format!("next=&+{end}")),
    })))
}

async fn gocardless(
    State(statement): State<Shared>,
    Query(params): Query<Params>,
) -> Json<Value> {
    let mut statement = statement.lock().unwrap();
    statement.requests.push(params.clone());
    let booked = statement.since("bookingDate", &params);
    Json(json!({ "transactions": { "booked": booked } }))
}

async fn no_balances() -> Json<Value> {
    Json(json!({ "balances": [] }))
}

async fn token() -> Json<Value> {
    Json(json!({ "refresh": "refresh", "access": "access", "access_expires": 3600 }))
}
