use super::*;
use crate::server::{auth, mcp};
use crate::{
    models::mcp::{Scope, Scopes},
    storage::mcp::ClientMetadata,
};
use axum::Extension;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::{Client, Response, Url};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower_cookies::CookieManagerLayer;

const ALL_SCOPES: &str = "ledgers:read accounts:read transactions:read bank_imports:read";
const WRITE_SCOPES: &str = "ledgers:read accounts:read transactions:read bank_imports:read accounts:write transactions:write bank_imports:write";
const CALLBACK: &str = "http://127.0.0.1:8001/callback";
const VERIFIER: &str = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

struct Server {
    origin: String,
    http: Client,
    cookie: String,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn field<'a>(page: &'a str, name: &str) -> &'a str {
    page.split_once(&format!("name=\"{name}\" value=\""))
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
}

impl Server {
    async fn start(db: &Storage, user: Uuid) -> Self {
        Self::listen(db, user, "127.0.0.1:0", true).await
    }

    async fn restart(mut self, db: &Storage, user: Uuid) -> Self {
        self.task.abort();
        let _ = (&mut self.task).await;
        Self::listen(db, user, self.origin.strip_prefix("http://").unwrap(), true).await
    }

    async fn listen(db: &Storage, user: Uuid, address: &str, enabled: bool) -> Self {
        let session = auth::create_session(db, user).await.unwrap();
        let listener = tokio::net::TcpListener::bind(address).await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        use dioxus_server::{DioxusRouterExt, ServeConfig};
        let app = axum::Router::new().serve_api_application(ServeConfig::new(), crate::App);
        let router = if enabled {
            mcp::mount(app, &origin)
        } else {
            app
        }
        .layer(CookieManagerLayer::new())
        .layer(Extension(db.clone()));
        let task = tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        Self {
            origin,
            http: Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap(),
            cookie: format!("{}={session}", auth::SESSION_COOKIE),
            task,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    async fn customize(&self, cookie: &str) -> String {
        self.http
            .get(self.url("/customize"))
            .header("Cookie", cookie)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap()
    }

    async fn register(&self, uri: &str) -> Response {
        self.http
            .post(self.url("/oauth/register"))
            .json(&json!({"redirect_uris":[uri],"token_endpoint_auth_method":"none"}))
            .send()
            .await
            .unwrap()
    }

    fn authorize(&self, client: &str) -> reqwest::RequestBuilder {
        self.authorize_scopes(client, ALL_SCOPES)
    }

    fn authorize_scopes(&self, client: &str, scopes: &str) -> reqwest::RequestBuilder {
        self.authorize_without_scope(client)
            .query(&[("scope", scopes)])
    }

    fn authorize_without_scope(&self, client: &str) -> reqwest::RequestBuilder {
        self.http.get(self.url("/oauth/authorize")).query(&[
            ("resource", self.url("/mcp").as_str()),
            ("client_id", client),
            ("redirect_uri", CALLBACK),
            ("response_type", "code"),
            ("state", "return"),
            ("code_challenge_method", "S256"),
            (
                "code_challenge",
                &URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER)),
            ),
        ])
    }

    async fn code(&self, client: &str, ledger: Uuid) -> String {
        let page = self
            .authorize(client)
            .header("Cookie", &self.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(page.headers()["referrer-policy"], "strict-origin");
        assert!(page.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("style-src 'self'"));
        let page = page.text().await.unwrap();
        assert!(page.contains("main.css") && page.contains("OxiLedger"));
        assert!(!page.contains("<script"));
        self.approve(&page, ledger).await
    }

    async fn approve(&self, page: &str, ledger: Uuid) -> String {
        self.approve_scopes(page, ledger, ALL_SCOPES).await
    }

    async fn approve_scopes(&self, page: &str, ledger: Uuid, scopes: &str) -> String {
        let ledger = ledger.to_string();
        let mut fields = vec![
            ("request", field(page, "request")),
            ("ledger", &ledger),
            ("decision", "allow"),
        ];
        let selected = Scopes::parse(scopes).unwrap();
        let choices = Scope::READ.map(|area| {
            let value = match area.write().filter(|scope| selected.contains(*scope)) {
                Some(write) => format!("{} {}", area.scope(), write.scope()),
                None if selected.contains(area) => area.scope().to_owned(),
                None => String::new(),
            };
            (area.scope(), value)
        });
        fields.extend(choices.iter().map(|(key, value)| (*key, value.as_str())));
        let consent = |origin: &str| {
            self.http
                .post(self.url("/oauth/authorize"))
                .header("Cookie", &self.cookie)
                .header("Origin", origin)
                .form(&fields)
        };
        assert_eq!(
            consent("https://other.invalid")
                .send()
                .await
                .unwrap()
                .status(),
            403
        );
        let response = consent(&self.origin).send().await.unwrap();
        assert_eq!(response.status(), 303);
        assert_eq!(consent(&self.origin).send().await.unwrap().status(), 400);
        let location = Url::parse(response.headers()["location"].to_str().unwrap()).unwrap();
        let pairs = location
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(pairs["iss"], self.origin);
        assert_eq!(pairs["state"], "return");
        pairs["code"].to_string()
    }

    async fn exchange(&self, client: &str, code: &str, verifier: &str, resource: &str) -> Response {
        self.http
            .post(self.url("/oauth/token"))
            .form(&[
                ("grant_type", "authorization_code"),
                ("client_id", client),
                ("code", code),
                ("redirect_uri", CALLBACK),
                ("code_verifier", verifier),
                ("resource", resource),
            ])
            .send()
            .await
            .unwrap()
    }

    fn refresh(&self, client: &str, token: &str) -> reqwest::RequestBuilder {
        self.http.post(self.url("/oauth/token")).form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client),
            ("refresh_token", token),
            ("resource", &self.url("/mcp")),
        ])
    }

    async fn connect(&self, ledger: Uuid) -> String {
        self.credentials(ledger).await.1["access_token"]
            .as_str()
            .unwrap()
            .into()
    }

    async fn credentials(&self, ledger: Uuid) -> (String, Value) {
        let registration = self.register(CALLBACK).await.json::<Value>().await.unwrap();
        let client = registration["client_id"].as_str().unwrap();
        let code = self.code(client, ledger).await;
        let response = self
            .exchange(client, &code, VERIFIER, &self.url("/mcp"))
            .await;
        assert_eq!(response.headers()["cache-control"], "no-store");
        let data = response.json::<Value>().await.unwrap();
        assert_eq!(data["scope"], ALL_SCOPES);
        assert_eq!(
            self.exchange(client, &code, VERIFIER, &self.url("/mcp"))
                .await
                .status(),
            400
        );
        assert_eq!(data["expires_in"], 3600);
        assert!(data["refresh_token"].is_string());
        (client.into(), data)
    }

    fn rpc(&self, token: &str, method: &str, params: Value) -> reqwest::RequestBuilder {
        self.http
            .post(self.url("/mcp"))
            .bearer_auth(token)
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", "2025-11-25")
            .json(&json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}))
    }

    async fn call(&self, token: &str, name: &str, args: Value) -> Value {
        let response = self
            .rpc(token, "tools/call", json!({"name":name,"arguments":args}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let body = response.json::<Value>().await.unwrap();
        if body["result"]["isError"] == true || body.get("error").is_some() {
            return Value::Null;
        }
        body["result"]["structuredContent"].clone()
    }
}

#[tokio::test]
async fn oauth_consent_denials_discovery_and_revocation() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (user, ledger) = user_ledger(&db, "alice").await;
    let s = Server::start(&db, user).await;
    let denied = s
        .http
        .get(s.url("/mcp"))
        .header("Cookie", &s.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status(), 401);
    assert!(denied.headers()["www-authenticate"]
        .to_str()
        .unwrap()
        .contains(&s.url("/.well-known/oauth-protected-resource/mcp")));
    let metadata = s
        .http
        .get(s.url("/.well-known/oauth-protected-resource/mcp"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(metadata["resource"], s.url("/mcp"));
    let supported = json!(WRITE_SCOPES.split(' ').collect::<Vec<_>>());
    assert_eq!(metadata["scopes_supported"], supported);
    let metadata = s
        .http
        .get(s.url("/.well-known/oauth-authorization-server"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(metadata["scopes_supported"], supported);
    assert_eq!(
        metadata["code_challenge_methods_supported"],
        json!(["S256"])
    );
    assert_eq!(
        metadata["grant_types_supported"],
        json!(["authorization_code", "refresh_token"])
    );
    assert_eq!(s.register("http://attacker.invalid").await.status(), 400);
    let registration = s.register(CALLBACK).await.json::<Value>().await.unwrap();
    let client = registration["client_id"].as_str().unwrap();
    let request = s.authorize(client).build().unwrap();
    let auth_url = request.url().as_str();
    assert!(s
        .http
        .get(auth_url)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap()
        .contains("/login"));
    for (old, new) in [
        ("S256", "plain"),
        ("accounts%3Aread", "accounts%3Awrite"),
        ("callback", "different"),
        ("mcp", "different"),
    ] {
        let response = s
            .http
            .get(auth_url.replace(old, new))
            .header("Cookie", &s.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400);
        let body = response.text().await.unwrap();
        if old == "callback" {
            assert!(!body.contains("href="));
        } else {
            assert!(body.contains("state=return") && body.contains("error="));
        }
    }
    let code = s.code(client, ledger).await;
    assert_eq!(
        s.exchange(client, &code, VERIFIER, "https://other.invalid/mcp")
            .await
            .status(),
        400
    );
    assert_eq!(
        s.exchange(client, &code, &"x".repeat(43), &s.url("/mcp"))
            .await
            .status(),
        400
    );
    let (client, tokens) = s.credentials(ledger).await;
    let token = tokens["access_token"].as_str().unwrap().to_string();
    let init=s.rpc(&token,"initialize",json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}})).send().await.unwrap().json::<Value>().await.unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
    let current = s
        .http
        .post(s.url("/mcp"))
        .bearer_auth(&token)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2026-07-28")
        .header("Mcp-Method", "tools/call")
        .header("Mcp-Name", "list_ledgers")
        .json(
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
                "name":"list_ledgers","arguments":{},"_meta":{
                    "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                    "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                    "io.modelcontextprotocol/clientCapabilities":{}
                }
            }}),
        )
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(
        current["result"]["structuredContent"]["ledgers"][0]["ledger_id"],
        json!(ledger)
    );
    let list = s
        .rpc(&token, "tools/list", json!({}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 5);
    assert!(tools
        .iter()
        .all(|t| t["annotations"]["readOnlyHint"] == true && t["outputSchema"].is_object()));
    assert_eq!(
        s.rpc(&token, "tools/list", json!({}))
            .header("Origin", "https://other.invalid")
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let page = s.customize(&s.cookie).await;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
    };
    let body = json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
        "params":{"name":"list_ledgers","arguments":{}}})
    .to_string();
    let host = s.origin.strip_prefix("http://").unwrap();
    let headers = format!(
        "POST /mcp HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\n\
         Accept: application/json, text/event-stream\r\nMCP-Protocol-Version: 2025-11-25\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\nExpect: 100-continue\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        let mut socket = TcpStream::connect(host).await.unwrap();
        socket.write_all(headers.as_bytes()).await.unwrap();
        let mut interim = [0; 25];
        socket.read_exact(&mut interim).await.unwrap();
        assert_eq!(&interim, b"HTTP/1.1 100 Continue\r\n\r\n");
        let response = s
            .http
            .post(s.url("/customize/mcp/revoke"))
            .header("Cookie", &s.cookie)
            .header("Origin", &s.origin)
            .form(&[("revoke", field(&page, "revoke"))])
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 303);
        assert_eq!(response.headers()["location"], "/customize#agents");
        socket.write_all(body.as_bytes()).await.unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        assert!(!response.contains(&ledger.to_string()));
        assert!(response.starts_with("HTTP/1.1 401 "));
    })
    .await
    .unwrap();

    assert_eq!(
        s.refresh(&client, tokens["refresh_token"].as_str().unwrap())
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    assert_eq!(
        s.rpc(&token, "tools/list", json!({}))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
}

#[tokio::test]
async fn read_tools_respect_grants_membership_ownership_and_journal_boundaries() {
    on_each_database(check_reads).await;
}

async fn check_reads(db: Storage) {
    let owner = user(&db, "owner").await;
    let (reader, private) = user_ledger(&db, "reader").await;
    let ledger = shared_ledger(&db, owner, "Shared", "EUR").await.id;
    let invitation = db
        .ledgers
        .invite(ledger, owner, reader, LedgerRole::Editor)
        .await
        .unwrap();
    db.ledgers
        .respond_invitation(reader, invitation, true)
        .await
        .unwrap();
    let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
    let expenses = account(&db, ledger, "Food", AccountType::Expense).await;
    let rent = account(&db, ledger, "Rent", AccountType::Expense).await;
    let mut ids = vec![];
    for (day, name) in [(1, "Opening"), (2, "Two lines"), (3, "100% exact")] {
        ids.push(
            db.transactions
                .create(
                    ledger,
                    owner,
                    draft(
                        super::day(day),
                        name,
                        vec![
                            entry(cash, EntryType::Credit, "12.34"),
                            entry(expenses, EntryType::Debit, "10.00"),
                            entry(rent, EntryType::Debit, "2.34"),
                        ],
                    ),
                )
                .await
                .unwrap(),
        );
    }
    db.accounts.toggle_active(ledger, rent).await.unwrap();
    pending_bank_transaction(&db, owner, Some(assign(ledger, cash)), "999").await;
    let (bank, _) = pending_bank_transaction(&db, reader, Some(assign(ledger, cash)), "-5").await;
    db.bank_transactions
        .create(reader, bank, bank_transaction("other", day(5), "10"))
        .await
        .unwrap();
    pending_bank_transaction(&db, reader, None, "888").await;
    db.ledgers
        .set_member_role(ledger, reader, LedgerRole::Viewer)
        .await
        .unwrap();
    let s = Server::start(&db, reader).await;
    let token = s.connect(ledger).await;
    let call = |name, args| s.call(&token, name, args);
    let ledgers = call("list_ledgers", json!({})).await;
    assert_eq!(ledgers["ledgers"].as_array().unwrap().len(), 1);
    assert_eq!(ledgers["ledgers"][0]["permission"], "read");
    let args = json!({"ledger_id":ledger});
    let accounts = call("list_accounts", args.clone()).await;
    assert_eq!(accounts["rows"][0]["balance"], "-37.02");
    assert_eq!(accounts["rows"][2]["active"], false);
    assert_eq!(accounts["rows"][2]["balance"], "7.02");
    let dashboard = db.accounts.balances(ledger).await.unwrap();
    assert_eq!(dashboard.len(), 2);
    for balance in dashboard {
        let row = accounts["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["account_id"] == json!(balance.account_id))
            .unwrap();
        assert_eq!(row["active"], true);
        assert_eq!(row["balance"], balance.balance.input_amount());
    }
    assert_eq!(db.accounts.balance(ledger, rent).await.unwrap(), 702);
    for interval in ["day", "week", "month", "quarter", "year", "total"] {
        let activity = call(
            "get_account_activity",
            json!({"ledger_id":ledger,"from":"2026-03-02","to":"2026-03-04",
                "interval":interval,"group_by":"account_type","account_types":["Expense"]}),
        )
        .await;
        let rows = activity["rows"].as_array().unwrap();
        assert_eq!(rows[0]["opening_balance"], "12.34");
        assert_eq!(rows.last().unwrap()["closing_balance"], "37.02");
        if interval == "day" {
            assert_eq!(rows[2]["transaction_count"], 0);
            assert_eq!(rows[1]["net_change"], "12.34");
        } else {
            assert_eq!(rows[0]["debits"], "24.68");
            assert_eq!(rows[0]["transaction_count"], 2);
        }
    }
    let total = call(
        "get_account_activity",
        json!({"ledger_id":ledger,"from":"2026-03-01","to":"2026-03-31","group_by":"total"}),
    )
    .await;
    assert_eq!(total["rows"][0]["transaction_count"], 3);
    assert_eq!(total["rows"][0]["net_change"], "0.00");
    let search = json!({"ledger_id":ledger,"account_ids":[rent],"account_types":["Expense"],"sort":"amount","order":"asc","min_amount":"12.34","max_amount":"12.34","limit":2});
    let page = call("search_transactions", search.clone()).await;
    assert_eq!(page["items"][0]["entries"].as_array().unwrap().len(), 3);
    let mut next = search;
    next["cursor"] = page["next_cursor"].clone();
    let more = call("search_transactions", next).await;
    assert_eq!(more["items"].as_array().unwrap().len(), 1);
    assert!(page["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["transaction_id"] != more["items"][0]["transaction_id"]));
    let result = call(
        "search_transactions",
        json!({"ledger_id":ledger,"text":"%","transaction_ids":ids}),
    )
    .await;
    assert_eq!(result["items"].as_array().unwrap().len(), 1);
    assert_eq!(result["items"][0]["transaction_id"], json!(ids[2]));
    let saved = db.transactions.find(ledger, ids[2]).await.unwrap().unwrap();
    let entries = result["items"][0]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), saved.entries.len());
    for (row, entry) in entries.iter().zip(saved.entries) {
        assert_eq!(row["entry_id"], json!(entry.id));
        assert_eq!(row["amount"], entry.amount.input_amount());
    }
    let first = call(
        "search_bank_transactions",
        json!({"ledger_id":ledger,"limit":1,"status":"pending"}),
    )
    .await;
    let last = call(
        "search_bank_transactions",
        json!({"ledger_id":ledger,"limit":1,"status":"pending","cursor":first["next_cursor"]}),
    )
    .await;
    assert!(last["next_cursor"].is_null());
    for page in [&first, &last] {
        assert_eq!(page["items"][0]["bank_account_id"], json!(bank));
    }
    assert_ne!(
        first["items"][0]["bank_transaction_id"],
        last["items"][0]["bank_transaction_id"]
    );
    assert!(call(
        "search_transactions",
        json!({"ledger_id":ledger,"limit":101})
    )
    .await
    .is_null());
    assert!(call(
        "search_bank_transactions",
        json!({"ledger_id":ledger,"cursor":"bogus"})
    )
    .await
    .is_null());
    db.ledgers
        .remove_member(ledger, reader, true)
        .await
        .unwrap();
    for denied in [private, ledger] {
        for name in [
            "list_accounts",
            "search_transactions",
            "search_bank_transactions",
        ] {
            assert!(call(name, json!({"ledger_id":denied})).await.is_null());
        }
        assert!(call(
            "get_account_activity",
            json!({"ledger_id":denied,"from":"2026-03-01","to":"2026-03-31"})
        )
        .await
        .is_null());
    }
    assert_eq!(call("list_ledgers", json!({})).await["ledgers"], json!([]));
}

#[tokio::test]
async fn reject_foreign_origin_before_the_bearer_challenge() {
    let db = Storage::connect(":memory:").await.unwrap();
    let user = user(&db, "reader").await;
    let s = Server::start(&db, user).await;
    let response = s
        .http
        .get(s.url("/mcp"))
        .header("Origin", "https://other.invalid")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
}

#[test]
fn insecure_public_origin_disables_mcp_without_panicking() {
    assert!(!mcp::mount(axum::Router::new(), "http://ledger.example.org").has_routes());
}

#[tokio::test]
async fn single_callback_is_optional_but_multiple_require_selection() {
    let db = Storage::connect(":memory:").await.unwrap();
    let user = user(&db, "reader").await;
    let s = Server::start(&db, user).await;
    for (callbacks, status) in [
        (vec![CALLBACK], 200),
        (vec![CALLBACK, "https://client.example.org/callback"], 400),
    ] {
        let registration = s
            .http
            .post(s.url("/oauth/register"))
            .json(&json!({"redirect_uris":callbacks}))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        let mut req = s
            .authorize(registration["client_id"].as_str().unwrap())
            .header("Cookie", &s.cookie)
            .build()
            .unwrap();
        let query = req
            .url()
            .query()
            .unwrap()
            .split('&')
            .filter(|v| !v.starts_with("redirect_uri="))
            .collect::<Vec<_>>()
            .join("&");
        req.url_mut().set_query(Some(&query));
        let res = s.http.execute(req).await.unwrap();
        assert_eq!(res.status(), status);
        if status == 200 {
            assert!(res.text().await.unwrap().contains(CALLBACK));
        }
    }
}

#[tokio::test]
async fn distinguish_duplicate_ledger_names_in_consent_and_revocation() {
    let db = Storage::connect(":memory:").await.unwrap();
    let user = user(&db, "owner").await;
    let a = shared_ledger(&db, user, "Home", "EUR").await.id;
    let b = shared_ledger(&db, user, "Home", "EUR").await.id;
    shared_ledger(&db, user, "Home (2)", "EUR").await;
    let s = Server::start(&db, user).await;
    let first = s.connect(a).await;
    let second = s.connect(b).await;
    let client = s.register(CALLBACK).await.json::<Value>().await.unwrap();
    let page = s
        .authorize(client["client_id"].as_str().unwrap())
        .header("Cookie", &s.cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let connections = s.customize(&s.cookie).await;
    for id in [a, b] {
        assert!(!page.contains(&format!(">{id}<")));
        assert!(!connections.contains(&format!(">{id}<")));
    }
    for label in ["Home (1)", "Home (3)"] {
        assert!(page.contains(label) && connections.contains(label));
    }
    let grant = connections
        .split("<form")
        .skip(1)
        .find(|s| s.contains("Home (1)"))
        .unwrap();
    s.http
        .post(s.url("/customize/mcp/revoke"))
        .header("Cookie", &s.cookie)
        .header("Origin", &s.origin)
        .form(&[("revoke", field(grant, "revoke"))])
        .send()
        .await
        .unwrap();
    assert_eq!(
        s.rpc(&first, "tools/list", json!({}))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        s.rpc(&second, "tools/list", json!({}))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
}

#[tokio::test]
async fn journal_limit_excludes_next_page_entries() {
    let db = Storage::connect(":memory:").await.unwrap();
    let user = user(&db, "owner").await;
    let ledger = shared_ledger(&db, user, "Home", "EUR").await.id;
    let a = account(&db, ledger, "Debit", AccountType::Asset).await;
    let b = account(&db, ledger, "Credit", AccountType::Equity).await;
    for d in 1..=2 {
        let mut entries = vec![entry(a, EntryType::Debit, "0.01"); 1001];
        entries.push(entry(b, EntryType::Credit, "10.01"));
        db.transactions
            .create(ledger, user, draft(day(d), "Split", entries))
            .await
            .unwrap();
    }
    let s = Server::start(&db, user).await;
    let token = s.connect(ledger).await;
    let mut args = json!({"ledger_id":ledger,"limit":1});
    for page in 1..=2 {
        let result = s.call(&token, "search_transactions", args.clone()).await;
        assert_eq!(
            result["items"][0]["entries"].as_array().map(Vec::len),
            Some(1002)
        );
        args["cursor"] = result["next_cursor"].clone();
        assert_eq!(args["cursor"].is_null(), page == 2);
    }
}

#[tokio::test]
async fn unicode_literal_search() {
    on_each_database(|db| async move {
        let user = user(&db, "owner").await;
        let ledger = shared_ledger(&db, user, "Home", "EUR").await.id;
        let a = account(&db, ledger, "Debit", AccountType::Asset).await;
        let b = account(&db, ledger, "Credit", AccountType::Equity).await;
        let mut t = draft(
            day(1),
            "Åhléns",
            vec![
                entry(a, EntryType::Debit, "1"),
                entry(b, EntryType::Credit, "1"),
            ],
        );
        t.reference = Some("Örebro".into());
        t.entries[0].memo = Some("Äpple".into());
        db.transactions.create(ledger, user, t).await.unwrap();
        let s = Server::start(&db, user).await;
        let token = s.connect(ledger).await;
        for text in ["Åhléns", "Örebro", "Äpple"] {
            let page = s
                .call(
                    &token,
                    "search_transactions",
                    json!({"ledger_id":ledger,"text":text}),
                )
                .await;
            assert_eq!(page["items"].as_array().unwrap().len(), 1);
        }
    })
    .await;
}

#[tokio::test]
async fn trace_logging_excludes_mcp_payloads() {
    if std::env::var_os("OXI_TEST_LOG_CHILD").is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["trace_logging_excludes_mcp_payloads", "--nocapture"])
            .env("OXI_TEST_LOG_CHILD", "1")
            .env("RUST_LOG", "rmcp=trace")
            .output()
            .unwrap();
        assert!(output.status.success());
        for logs in [output.stdout, output.stderr] {
            let logs = String::from_utf8_lossy(&logs);
            assert!(
                !logs.contains("private-search-marker") && !logs.contains("private-account-marker")
            );
        }
        return;
    }
    mcp::init_logging();
    dioxus::logger::initialize_default();
    let db = Storage::connect(":memory:").await.unwrap();
    let (user, ledger) = user_ledger(&db, "owner").await;
    account(&db, ledger, "private-account-marker", AccountType::Asset).await;
    let s = Server::start(&db, user).await;
    let token = s.connect(ledger).await;
    let accounts = s
        .call(&token, "list_accounts", json!({"ledger_id":ledger}))
        .await;
    assert_eq!(accounts["rows"][0]["name"], "private-account-marker");
    let page = s
        .call(
            &token,
            "search_transactions",
            json!({"ledger_id":ledger,"text":"private-search-marker"}),
        )
        .await;
    assert_eq!(page["items"], json!([]));
}

#[tokio::test]
async fn loopback_callback_allows_only_a_port_change() {
    let db = Storage::connect(":memory:").await.unwrap();
    let user = user(&db, "owner").await;
    let s = Server::start(&db, user).await;
    for (uri, status) in [
        ("http://127.0.0.1:8002/other", 400),
        ("http://localhost:8001/callback", 400),
        ("https://127.0.0.1:8001/callback", 400),
        ("http://127.0.0.1:8002/callback", 200),
    ] {
        let registration = s.register(uri).await.json::<Value>().await.unwrap();
        let response = s
            .authorize(registration["client_id"].as_str().unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), status);
    }
}

#[tokio::test]
async fn empty_consent_allows_retrying_the_same_form() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (user, ledger) = user_ledger(&db, "owner").await;
    let s = Server::start(&db, user).await;
    let registration = s.register(CALLBACK).await.json::<Value>().await.unwrap();
    let page = s
        .authorize(registration["client_id"].as_str().unwrap())
        .header("Cookie", &s.cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let nonce = field(&page, "request");
    let submit = |ledger: &str| {
        s.http
            .post(s.url("/oauth/authorize"))
            .header("Cookie", &s.cookie)
            .header("Origin", &s.origin)
            .form(
                &[
                    ("request", nonce),
                    ("name", "My assistant"),
                    ("decision", "allow"),
                    ("ledger", ledger),
                    ("ledgers:read", "ledgers:read"),
                ]
                .into_iter()
                .filter(|(_, v)| !v.is_empty())
                .collect::<Vec<_>>(),
            )
    };
    let first = submit("").send().await.unwrap();
    let retry = submit(&ledger.to_string()).send().await.unwrap();
    assert_eq!(retry.status(), 303);
    assert_eq!(first.status(), 400);
    let retry_form = first.text().await.unwrap();
    assert!(retry_form.contains("Select between 1 and 64 ledgers."));
    assert_eq!(field(&retry_form, "request"), nonce);
    assert!(retry_form.contains("value=\"My assistant\""));
    assert!(retry_form.contains("value=\"ledgers:read\" checked="));
}

#[tokio::test]
async fn oauth_refresh_survives_restart_and_replay_revokes_the_connection() {
    on_each_database(|db| async move {
        let (user, ledger) = user_ledger(&db, "durable").await;
        let s = Server::start(&db, user).await;
        let (client, tokens) = s.credentials(ledger).await;
        let client = client.as_str();
        let access = tokens["access_token"].as_str().unwrap();
        let s = s.restart(&db, user).await;
        assert_eq!(
            s.rpc(access, "tools/list", json!({}))
                .send()
                .await
                .unwrap()
                .status(),
            200
        );
        let refresh = tokens["refresh_token"].as_str().unwrap();
        assert_eq!(s.authorize(client).send().await.unwrap().status(), 200);
        assert_eq!(
            s.refresh(&Uuid::new_v4().to_string(), refresh)
                .send()
                .await
                .unwrap()
                .status(),
            400
        );
        let response = s.refresh(client, refresh).send().await.unwrap();
        assert_eq!(response.status(), 200);
        let renewed = response.json::<Value>().await.unwrap();
        let next = renewed["refresh_token"].as_str().unwrap();
        let new_access = renewed["access_token"].as_str().unwrap();
        assert_ne!(refresh, next);
        assert_ne!(access, new_access);
        assert_eq!(
            s.call(new_access, "list_ledgers", json!({})).await["ledgers"][0]["ledger_id"],
            json!(ledger)
        );
        assert_eq!(
            s.rpc(access, "tools/list", json!({}))
                .send()
                .await
                .unwrap()
                .status(),
            401
        );
        let s = s.restart(&db, user).await;
        assert_eq!(
            s.refresh(client, refresh).send().await.unwrap().status(),
            400
        );
        assert_eq!(s.refresh(client, next).send().await.unwrap().status(), 400);
        assert_eq!(
            s.rpc(new_access, "tools/list", json!({}))
                .send()
                .await
                .unwrap()
                .status(),
            401
        );
    })
    .await;
}

#[tokio::test]
async fn oauth_refresh_respects_expiry_and_only_one_exchange_can_win() {
    use crate::storage::mcp::{Grant, TokenHashes};

    on_each_database(|db| async move {
        let (user, ledger) = user_ledger(&db, "expiry").await;
        let s = Server::start(&db, user).await;
        let client = Uuid::new_v4();
        let metadata = ClientMetadata {
            callbacks: vec![CALLBACK.into()],
            scopes: Scopes::read_only(),
        };
        db.mcp
            .register(client, s.url("/mcp"), metadata.clone())
            .await
            .unwrap();
        let digest = |value: &str| URL_SAFE_NO_PAD.encode(Sha256::digest(value));
        for (access, refresh, days) in [("old", "expired", -1), ("recent", "usable", 1)] {
            db.mcp
                .issue(
                    Grant {
                        resource: s.url("/mcp"),
                        name: String::new(),
                        version: 0,
                        client,
                        id: Uuid::new_v4(),
                        user,
                        ledgers: [ledger].into(),
                        scopes: Scopes::read_only(),
                        redirect: CALLBACK.into(),
                    },
                    metadata.clone(),
                    Scopes::read_only(),
                    TokenHashes {
                        access: digest(access),
                        access_expires_at: Utc::now() - Duration::days(2),
                        refresh: digest(refresh),
                        refresh_expires_at: Utc::now() + Duration::days(days),
                    },
                )
                .await
                .unwrap();
            assert_eq!(
                s.rpc(access, "tools/list", json!({}))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                401
            );
            if days < 0 {
                assert_eq!(
                    s.refresh(&client.to_string(), refresh)
                        .send()
                        .await
                        .unwrap()
                        .status(),
                    400
                );
            }
        }
        let client = client.to_string();
        let renew = || s.refresh(&client, "usable").send();
        let (a, b) = tokio::join!(renew(), renew());
        let mut results = [a.unwrap(), b.unwrap()];
        results.sort_by_key(|r| r.status());
        let [success, replay] = results;
        assert_eq!(success.status(), 200);
        assert_eq!(replay.status(), 400);
        let tokens = success.json::<Value>().await.unwrap();
        assert_eq!(
            s.refresh(&client, tokens["refresh_token"].as_str().unwrap())
                .send()
                .await
                .unwrap()
                .status(),
            400
        );
    })
    .await;
}

#[tokio::test]
async fn oauth_registration_survives_restart_before_approval() {
    on_each_database(|db| async move {
        let user = user(&db, "register").await;
        let s = Server::start(&db, user).await;
        let registration = s.register(CALLBACK).await.json::<Value>().await.unwrap();
        let client = registration["client_id"].as_str().unwrap();
        let s = s.restart(&db, user).await;
        assert_eq!(s.authorize(client).send().await.unwrap().status(), 200);
    })
    .await;
}

#[tokio::test]
async fn oauth_incomplete_refresh_returns_json_error() {
    let db = Storage::connect(":memory:").await.unwrap();
    let user = user(&db, "renew").await;
    let s = Server::start(&db, user).await;
    let response = s
        .http
        .post(s.url("/oauth/token"))
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", &Uuid::new_v4().to_string()),
            ("resource", &s.url("/mcp")),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    assert_eq!(
        response.json::<Value>().await.unwrap()["error"],
        "invalid_request"
    );
}

#[tokio::test]
async fn each_area_controls_discovery_and_dispatch_after_refresh() {
    on_each_database(check_area_access).await;
}

async fn check_area_access(db: Storage) {
    let (user, ledger) = user_ledger(&db, "areas").await;
    let mut s = Server::start(&db, user).await;
    let registration = s.register(CALLBACK).await.json::<Value>().await.unwrap();
    assert_eq!(registration["scope"], ALL_SCOPES);
    let client = registration["client_id"].as_str().unwrap();
    let ledger_query = json!({"ledger_id":ledger});
    let activity_query =
        json!({"ledger_id":ledger,"from":"2026-03-01","to":"2026-03-31","group_by":"total"});
    let calls = [
        ("ledgers:read", "list_ledgers", json!({})),
        ("accounts:read", "list_accounts", ledger_query.clone()),
        ("accounts:read", "get_account_activity", activity_query),
        (
            "transactions:read",
            "search_transactions",
            ledger_query.clone(),
        ),
        (
            "bank_imports:read",
            "search_bank_transactions",
            ledger_query,
        ),
    ];
    for scope in ALL_SCOPES.split(' ') {
        let page = s
            .authorize(client)
            .header("Cookie", &s.cookie)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        let code = s.approve_scopes(&page, ledger, scope).await;
        let issued = s
            .exchange(client, &code, VERIFIER, &s.url("/mcp"))
            .await
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(issued["scope"], scope);
        s = s.restart(&db, user).await;
        let refresh = issued["refresh_token"].as_str().unwrap();
        let wider = s
            .http
            .post(s.url("/oauth/token"))
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", client),
                ("refresh_token", refresh),
                ("resource", &s.url("/mcp")),
                ("scope", WRITE_SCOPES),
            ])
            .send()
            .await
            .unwrap();
        assert_eq!(wider.status(), 400);
        assert_eq!(
            wider.json::<Value>().await.unwrap()["error"],
            "invalid_scope"
        );
        let renewed = s
            .refresh(client, refresh)
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(renewed["scope"], scope);
        let token = renewed["access_token"].as_str().unwrap();
        let list = s
            .rpc(token, "tools/list", json!({}))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(
            tools.len(),
            calls.iter().filter(|(area, _, _)| *area == scope).count()
        );
        for (area, tool, args) in &calls {
            let allowed = *area == scope;
            assert_eq!(
                tools.iter().any(|t| t["name"] == *tool),
                allowed,
                "{scope} / {tool}"
            );
            assert_eq!(
                s.call(token, tool, args.clone()).await.is_object(),
                allowed,
                "{scope} / {tool}"
            );
        }
        if scope == "ledgers:read" {
            let page = s.customize(&s.cookie).await;
            assert_eq!(page.matches(">Read<").count(), 1);
            assert_eq!(page.matches(">None<").count(), 3);
        }
    }
}

#[tokio::test]
async fn read_only_registrations_can_request_every_advertised_scope() {
    on_each_database(check_advertised_scopes).await;
}

async fn check_advertised_scopes(db: Storage) {
    let (user, ledger) = user_ledger(&db, "advertised").await;
    let s = Server::start(&db, user).await;
    let registration = s.register(CALLBACK).await.json::<Value>().await.unwrap();
    assert_eq!(registration["scope"], ALL_SCOPES);
    let client = registration["client_id"].as_str().unwrap();
    let metadata = s
        .http
        .get(s.url("/.well-known/oauth-protected-resource/mcp"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let advertised = metadata["scopes_supported"]
        .as_array()
        .unwrap()
        .iter()
        .map(|scope| scope.as_str().unwrap())
        .collect::<Vec<_>>()
        .join(" ");
    for granted in [ALL_SCOPES, "accounts:read accounts:write"] {
        let response = s
            .authorize_scopes(client, &advertised)
            .header("Cookie", &s.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let page = response.text().await.unwrap();
        assert_eq!(page.matches(">Write<").count(), 3);
        assert!(page.contains("value=\"ledgers:read\" checked="));
        for area in ["accounts", "transactions", "bank_imports"] {
            assert!(page.contains(&format!("value=\"{area}:read {area}:write\" checked=")));
        }
        assert_eq!(page.matches("checked=").count(), 4);
        let code = s.approve_scopes(&page, ledger, granted).await;
        let issued = s
            .exchange(client, &code, VERIFIER, &s.url("/mcp"))
            .await
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(issued["scope"], granted);
        let renewed = s
            .refresh(client, issued["refresh_token"].as_str().unwrap())
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(renewed["scope"], granted);
    }
}

#[tokio::test]
async fn unknown_scopes_are_ignored_beside_a_known_one() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (user, _) = user_ledger(&db, "unknown").await;
    let s = Server::start(&db, user).await;
    for (scope, registered) in [
        ("accounts:read offline_access", Some("accounts:read")),
        ("offline_access", None),
        ("accounts:write offline_access", None),
    ] {
        let response = s
            .http
            .post(s.url("/oauth/register"))
            .json(&json!({"redirect_uris":[CALLBACK], "scope":scope}))
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            if registered.is_some() { 201 } else { 400 }
        );
        assert_eq!(
            response.json::<Value>().await.unwrap()["scope"].as_str(),
            registered
        );
    }
    let registration = s.register(CALLBACK).await.json::<Value>().await.unwrap();
    let client = registration["client_id"].as_str().unwrap();
    for (scope, areas) in [
        ("accounts:read offline_access", 1),
        ("openid accounts:read transactions:read", 2),
        ("offline_access", 0),
        ("accounts:write offline_access", 0),
    ] {
        let response = s
            .authorize_scopes(client, scope)
            .header("Cookie", &s.cookie)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), if areas > 0 { 200 } else { 400 });
        let page = response.text().await.unwrap();
        if areas > 0 {
            assert_eq!(page.matches("role=\"radiogroup\"").count(), 4);
            assert_eq!(page.matches("value=\"\" checked=").count(), 4 - areas);
            assert!(page.contains("value=\"accounts:read\" checked="));
            assert_eq!(
                page.contains("value=\"transactions:read\" checked="),
                areas == 2
            );
        }
        assert_eq!(page.contains("invalid_scope"), areas == 0);
    }
}

#[tokio::test]
async fn owners_can_grant_any_area_and_must_choose_at_least_one() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (user, ledger) = user_ledger(&db, "limited").await;
    let s = Server::start(&db, user).await;
    let register = |scope: &str| {
        s.http
            .post(s.url("/oauth/register"))
            .json(&json!({"redirect_uris":[CALLBACK], "scope":scope}))
    };
    assert_eq!(
        register("accounts:write").send().await.unwrap().status(),
        400
    );
    let registration = register("accounts:read transactions:read")
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let client = registration["client_id"].as_str().unwrap();
    let page = s
        .authorize_scopes(client, "accounts:read")
        .header("Cookie", &s.cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(page.matches("role=\"radiogroup\"").count(), 4);
    assert!(page.contains("list_accounts") && page.contains("search_transactions"));
    assert!(page.contains("value=\"accounts:read\" checked="));
    assert_eq!(page.matches("value=\"\" checked=").count(), 3);
    assert_eq!(page.matches("checked=").count(), 4);
    let ledger_id = ledger.to_string();
    let nonce = field(&page, "request");
    for scope in [
        Some("transactions:read"),
        Some("accounts:write"),
        Some("unknown"),
        None,
    ] {
        let mut fields = vec![
            ("request", nonce),
            ("decision", "allow"),
            ("ledger", &ledger_id),
        ];
        if let Some(scope) = scope {
            fields.push(("accounts:read", scope));
        }
        let response = s
            .http
            .post(s.url("/oauth/authorize"))
            .header("Cookie", &s.cookie)
            .header("Origin", &s.origin)
            .form(&fields)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400);
        if scope.is_none() {
            let retry = response.text().await.unwrap();
            assert!(retry.contains("Select at least one area."));
            assert_eq!(field(&retry, "request"), nonce);
            assert_eq!(retry.matches("value=\"\" checked=").count(), 4);
            assert_eq!(retry.matches("checked=").count(), 5);
        }
    }
    let code = s.approve_scopes(&page, ledger, WRITE_SCOPES).await;
    let tokens = s
        .exchange(client, &code, VERIFIER, &s.url("/mcp"))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(tokens["scope"], WRITE_SCOPES);
}

#[tokio::test]
async fn permission_matrix_matches_discovery_in_consent_and_customize() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let s = Server::start(&db, owner).await;
    let (client, tokens) = s.credentials(ledger).await;
    let consent = s
        .authorize(&client)
        .header("Cookie", &s.cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let page = s.customize(&s.cookie).await;
    let response = s
        .rpc(
            tokens["access_token"].as_str().unwrap(),
            "tools/list",
            json!({}),
        )
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let tools = response["result"]["tools"].as_array().unwrap();
    for html in [&consent, &page] {
        let matrix = html
            .split_once("mcp-permissions")
            .unwrap()
            .1
            .split_once("</details>")
            .unwrap()
            .0;
        assert!(matrix.contains(">Read<"));
        assert!(matrix.contains(">View tools<"));
        for tool in tools {
            let name = tool["name"].as_str().unwrap();
            assert_eq!(matrix.matches(name).count(), 1, "{name}");
        }
        let accounts = matrix
            .split_once("<details")
            .unwrap()
            .1
            .split("<h4")
            .skip(1)
            .find(|section| {
                section
                    .split_once("</h4>")
                    .is_some_and(|(heading, _)| heading.contains("Accounts"))
            })
            .unwrap();
        assert!(accounts.contains("list_accounts") && accounts.contains("get_account_activity"));
    }
    assert_eq!(consent.matches(">None<").count(), 4);
    assert_eq!(consent.matches(">Write<").count(), 3);
    for scope in ALL_SCOPES.split(' ') {
        assert!(consent.contains(&format!("value=\"{scope}\" checked=")));
    }
    assert_eq!(consent.matches("checked=").count(), 4);
    assert!(consent.contains("without asking you again"));
    assert!(consent.contains("manage_accounts"));
    assert!(!page.contains(">Write<") && !page.contains("manage_accounts"));
    assert!(consent.contains(">All read<") && consent.contains(">All write<"));
    assert!(page.contains(">Edit access<"));
    assert_eq!(consent.matches("role=\"radiogroup\"").count(), 4);
    assert!(!page.contains("role=\"radiogroup\""));
}

#[tokio::test]
async fn customize_hides_connections_when_mcp_is_disabled() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, _) = user_ledger(&db, "owner").await;
    let s = Server::listen(&db, owner, "127.0.0.1:0", false).await;
    let page = s.customize(&s.cookie).await;
    assert!(page.contains("Navigation"));
    assert!(!page.contains("id=\"agents\""));
}

#[tokio::test]
async fn customize_only_manages_the_signed_in_users_connections() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let (other, _) = user_ledger(&db, "other").await;
    let s = Server::start(&db, owner).await;
    let (client, _) = s.credentials(ledger).await;
    let page = s.customize(&s.cookie).await;
    let grant = field(&page, "revoke");
    let session = auth::create_session(&db, other).await.unwrap();
    let other_cookie = format!("{}={session}", auth::SESSION_COOKIE);
    let other_page = s.customize(&other_cookie).await;
    assert!(other_page.contains("No agents connected"));
    assert!(!other_page.contains(&client));
    assert!(!other_page.contains(grant));
    for (cookie, origin, status) in [
        ("", s.origin.as_str(), 401),
        (&s.cookie, "https://other.invalid", 403),
        (&other_cookie, &s.origin, 303),
    ] {
        let response = s
            .http
            .post(s.url("/customize/mcp/revoke"))
            .header("Cookie", cookie)
            .header("Origin", origin)
            .form(&[("revoke", grant)])
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), status);
    }
    assert!(s.customize(&s.cookie).await.contains(grant));
}

#[tokio::test]
async fn customize_identifies_clients_with_the_same_callback_and_ledger() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (user, ledger) = user_ledger(&db, "owner").await;
    let s = Server::start(&db, user).await;
    let (first, _) = s.credentials(ledger).await;
    let (second, _) = s.credentials(ledger).await;
    let s = s.restart(&db, user).await;
    let page = s.customize(&s.cookie).await;
    let (_, agents) = page.split_once(">Navigation<").unwrap();
    assert!(agents.contains("id=\"agents\"") && agents.contains(">Agents<"));
    assert!(page.contains(&s.url("/mcp")));
    for client in [first, second] {
        assert!(!page.contains(&format!(">{client}<")));
    }
    assert!(page.contains("Local agent (1)") && page.contains("Local agent (2)"));
    assert!(!page.contains("Client ID") && !page.contains(CALLBACK));
}

#[tokio::test]
async fn transaction_text_matches_account_names_and_returns_both_sides() {
    on_each_database(|db| async move {
        let (owner, ledger) = user_ledger(&db, "owner").await;
        let checking = account(&db, ledger, "Checking", AccountType::Asset).await;
        let savings = account(&db, ledger, "Savings 5%", AccountType::Asset).await;
        let other = account(&db, ledger, "Savings 50", AccountType::Asset).await;
        for target in [savings, other] {
            db.transactions
                .create(
                    ledger,
                    owner,
                    draft(
                        day(6),
                        "Transfer to reserve",
                        vec![
                            entry(target, EntryType::Debit, "500"),
                            entry(checking, EntryType::Credit, "500"),
                        ],
                    ),
                )
                .await
                .unwrap();
        }
        db.accounts.toggle_active(ledger, savings).await.unwrap();
        let server = Server::start(&db, owner).await;
        let token = server.connect(ledger).await;
        let page = server
            .call(
                &token,
                "search_transactions",
                json!({
                    "ledger_id":ledger, "text":"savings 5%"
                }),
            )
            .await;
        let items = page["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        let entries = items[0]["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2);
        for id in [checking, savings] {
            assert!(entries.iter().any(|entry| entry["account_id"] == json!(id)));
        }
    })
    .await;
}

#[tokio::test]
async fn discovery_explains_account_selection_and_search_pagination() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let server = Server::start(&db, owner).await;
    let token = server.connect(ledger).await;
    let response = server
        .rpc(&token, "tools/list", json!({}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let tools = response["result"]["tools"].as_array().unwrap();
    let find = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap();
    let description = find("list_accounts")["description"].as_str().unwrap();
    assert!(description.contains("ask") && description.contains("code"));
    for name in ["search_transactions", "search_bank_transactions"] {
        let tool = find(name);
        assert!(
            tool["description"]
                .as_str()
                .unwrap()
                .contains("next_cursor"),
            "{name}"
        );
        assert!(
            tool["outputSchema"]["properties"]["next_cursor"]["description"].is_string(),
            "{name}"
        );
    }
}

#[tokio::test]
async fn registration_pressure_preserves_pending_consent_and_codes() {
    let path = std::env::temp_dir().join(format!("oxiledger-{}.db", Uuid::new_v4()));
    let _cleanup = test_support::Cleanup::SqliteFile(path.clone());
    let db = Storage::connect(path.to_str().unwrap()).await.unwrap();
    let (owner, ledger) = user_ledger(&db, "pending").await;
    let s = Server::start(&db, owner).await;
    let registration = s.register(CALLBACK).await.json::<Value>().await.unwrap();
    let client = registration["client_id"].as_str().unwrap();
    let page = s
        .authorize(client)
        .header("Cookie", &s.cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let second = s.register(CALLBACK).await.json::<Value>().await.unwrap();
    let approved = second["client_id"].as_str().unwrap();
    let code = s.code(approved, ledger).await;
    test_support::seed_mcp_clients(&path, 4094);
    for _ in 0..2 {
        assert_eq!(s.register(CALLBACK).await.status(), 201);
    }
    let pending = s.approve(&page, ledger).await;
    for (id, code) in [(client, pending), (approved, code)] {
        assert_eq!(
            s.exchange(id, &code, VERIFIER, &s.url("/mcp"))
                .await
                .status(),
            200
        );
    }
}

mod access;
mod banks;
mod first_import;
mod undo;
mod writes;
