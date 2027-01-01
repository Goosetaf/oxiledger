use super::*;

const CREATE: &str = "create_transactions";
const UPDATE: &str = "update_transactions";
const MANAGE: &str = "manage_accounts";

impl Server {
    pub(super) async fn scoped(&self, ledger: Uuid, scopes: &str) -> (String, Value) {
        let registration = self
            .http
            .post(self.url("/oauth/register"))
            .json(&json!({"redirect_uris":[CALLBACK], "scope":WRITE_SCOPES}))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        let client = registration["client_id"].as_str().unwrap();
        let page = self
            .authorize_scopes(client, WRITE_SCOPES)
            .header("Cookie", &self.cookie)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert_eq!(page.matches("role=\"radiogroup\"").count(), 4);
        assert_eq!(page.matches("checked=").count(), 4);
        assert!(!page.contains("<select") && !page.contains("<script"));
        assert_eq!(page.matches(">Write<").count(), 3);
        assert!(page.contains(">All read<") && page.contains(">All write<"));
        assert!(page.contains("without asking you again"));
        let code = self.approve_scopes(&page, ledger, scopes).await;
        let tokens = self
            .exchange(client, &code, VERIFIER, &self.url("/mcp"))
            .await
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(tokens["scope"], scopes);
        (client.into(), tokens)
    }

    pub(super) async fn write_token(&self, ledger: Uuid) -> String {
        self.scoped(ledger, WRITE_SCOPES).await.1["access_token"]
            .as_str()
            .unwrap()
            .into()
    }
}

fn batch(ledger: Uuid, key: &str, items: Value) -> Value {
    json!({"ledger_id":ledger, "dry_run":false, "idempotency_key":key, "items":items})
}

fn posting(cash: Uuid, food: Uuid) -> Value {
    json!({"date":day(5), "description":"Market", "currency":"EUR", "entries":[
        {"account_id":cash,"entry_type":"Credit","amount":"12.50"},
        {"account_id":food,"entry_type":"Debit","amount":"12.50"}
    ]})
}

#[tokio::test]
async fn consent_shortcuts_fill_all_areas_and_require_explicit_approval() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let s = Server::start(&db, owner).await;
    let registration = s.register(CALLBACK).await.json::<Value>().await.unwrap();
    let client = registration["client_id"].as_str().unwrap();
    let unselected = s
        .authorize_without_scope(client)
        .header("Cookie", &s.cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(unselected.matches("value=\"\" checked=").count(), 4);
    let requested = "accounts:read";
    let page = s
        .authorize_scopes(client, requested)
        .header("Cookie", &s.cookie)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(page.matches("role=\"radiogroup\"").count(), 4);
    assert_eq!(page.matches(">Write<").count(), 3);
    let nonce = field(&page, "request");
    let submit = |decision: &str, values: &[&str], share: bool| {
        let id = ledger.to_string();
        let mut fields = vec![("request", nonce), ("decision", decision)];
        if share {
            fields.push(("ledger", &id));
        }
        fields.extend(
            ["accounts:read", "transactions:read"]
                .into_iter()
                .zip(values.iter().copied()),
        );
        s.http
            .post(s.url("/oauth/authorize"))
            .header("Cookie", &s.cookie)
            .header("Origin", &s.origin)
            .form(&fields)
    };
    let write = "accounts:read accounts:write";
    let all = submit("all_write", &["", ""], false).send().await.unwrap();
    assert_eq!(all.status(), 200);
    let all = all.text().await.unwrap();
    assert_eq!(field(&all, "request"), nonce);
    assert!(all.contains(&format!("value=\"{write}\" checked=")));
    assert!(all.contains("value=\"transactions:read transactions:write\" checked="));
    assert!(all.contains("value=\"bank_imports:read bank_imports:write\" checked="));
    assert!(all.contains("value=\"ledgers:read\" checked="));
    assert_eq!(all.matches("checked=").count(), 4);
    assert!(!all.contains("Select between 1 and 64 ledgers."));
    let read = submit("all_read", &[write, "transactions:read"], true)
        .send()
        .await
        .unwrap();
    assert_eq!(read.status(), 200);
    let read = read.text().await.unwrap();
    assert!(read.contains("value=\"accounts:read\" checked="));
    assert!(read.contains("value=\"transactions:read\" checked="));
    assert!(read.contains("value=\"ledgers:read\" checked="));
    assert!(read.contains("value=\"bank_imports:read\" checked="));
    assert_eq!(read.matches("checked=").count(), 5);
    assert!(read.contains(&format!("value=\"{ledger}\" checked=")));
    assert!(db.mcp.connections(owner).await.unwrap().is_empty());
    let allowed = submit("allow", &[write, ""], true).send().await.unwrap();
    assert_eq!(allowed.status(), 303);
    let redirect = Url::parse(allowed.headers()["location"].to_str().unwrap()).unwrap();
    let code = redirect.query_pairs().find(|(k, _)| k == "code").unwrap().1;
    let tokens = s
        .exchange(client, &code, VERIFIER, &s.url("/mcp"))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(tokens["scope"], write);
}

#[tokio::test]
async fn oauth_writes_are_explicit_and_never_added_at_refresh() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let s = Server::start(&db, owner).await;
    let (client, tokens) = s.credentials(ledger).await;
    let response = s
        .http
        .post(s.url("/oauth/token"))
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", &client),
            ("refresh_token", tokens["refresh_token"].as_str().unwrap()),
            ("resource", &s.url("/mcp")),
            ("scope", WRITE_SCOPES),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    let args = batch(
        ledger,
        "add",
        json!([{"action":"create","account":{"name":"Gym","account_type":"Expense"}}]),
    );
    assert!(s
        .call(
            tokens["access_token"].as_str().unwrap(),
            MANAGE,
            args.clone()
        )
        .await
        .is_null());
    let (_, limited) = s.scoped(ledger, "accounts:read accounts:write").await;
    let token = limited["access_token"].as_str().unwrap();
    let list = s
        .rpc(token, "tools/list", json!({}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 3);
    assert!(s
        .call(
            token,
            CREATE,
            batch(
                ledger,
                "x",
                json!([posting(Uuid::new_v4(), Uuid::new_v4())])
            )
        )
        .await
        .is_null());
    assert_eq!(
        s.call(token, MANAGE, args).await["results"][0]["name"],
        "Gym"
    );
    let page = s.customize(&s.cookie).await;
    assert!(page.contains(">Write<") && page.contains(MANAGE));
    let token = s.write_token(ledger).await;
    let list = s
        .rpc(&token, "tools/list", json!({}))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 9);
    for name in [CREATE, UPDATE, MANAGE] {
        let tool = tools.iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], false);
        assert!(tool["inputSchema"]["properties"]["items"].is_object());
        assert!(tool["outputSchema"].is_object());
    }
}

#[tokio::test]
async fn atomic_posts_edits_previews_and_retries() {
    on_each_database(check_posting_retries).await;
}

async fn check_posting_retries(db: Storage) {
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
    let food = account(&db, ledger, "Food", AccountType::Expense).await;
    let s = Server::start(&db, owner).await;
    let (client, tokens) = s.scoped(ledger, WRITE_SCOPES).await;
    let token = tokens["access_token"].as_str().unwrap();
    let post = posting(cash, food);
    let mut args = batch(ledger, "retry", json!([post, post]));
    args["dry_run"] = json!(true);
    let preview = s.call(token, CREATE, args.clone()).await;
    assert_eq!(preview["results"][0]["total"], "12.50");
    assert!(preview["results"][0]["transaction_id"].is_null());
    assert!(db.transactions.list(ledger).await.unwrap().is_empty());
    args["dry_run"] = json!(false);
    let mut invalid = args.clone();
    invalid["items"][1]["entries"][1]["amount"] = json!("12");
    assert!(s.call(token, CREATE, invalid).await.is_null());
    assert!(db.transactions.list(ledger).await.unwrap().is_empty());
    let (first, second) = tokio::join!(
        s.call(token, CREATE, args.clone()),
        s.call(token, CREATE, args.clone())
    );
    assert_eq!(first, second);
    assert!(first["results"][0]["transaction_id"].is_string());
    assert_eq!(db.transactions.list(ledger).await.unwrap().len(), 2);
    let mut changed = args.clone();
    changed["items"][1]["description"] = json!("Changed");
    assert!(s.call(token, CREATE, changed).await.is_null());
    let refreshed = s
        .refresh(&client, tokens["refresh_token"].as_str().unwrap())
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    let token = refreshed["access_token"].as_str().unwrap();
    assert_eq!(s.call(token, CREATE, args.clone()).await, first);
    let found = s
        .call(token, "search_transactions", json!({"ledger_id":ledger}))
        .await;
    let edits: Vec<_> = found["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            json!({"transaction_id":t["transaction_id"],"version":t["version"],
                "description":"Corrected","entries":post["entries"]})
        })
        .collect();
    let mut edit = batch(ledger, "edit", json!(edits));
    edit["items"][1]["version"] = json!("stale");
    assert!(s.call(token, UPDATE, edit).await.is_null());
    assert!(db
        .transactions
        .list(ledger)
        .await
        .unwrap()
        .iter()
        .all(|t| t.description == "Market"));
    let edit = batch(ledger, "edit", json!(edits));
    let competing = batch(ledger, "race", json!(edits));
    let (one, two) = tokio::join!(
        s.call(token, UPDATE, edit.clone()),
        s.call(token, UPDATE, competing.clone())
    );
    assert_ne!(one.is_null(), two.is_null());
    let (winning, receipt) = if one.is_null() {
        (competing, two)
    } else {
        (edit, one)
    };
    assert_eq!(s.call(token, UPDATE, winning).await, receipt);
    assert!(db
        .transactions
        .list(ledger)
        .await
        .unwrap()
        .iter()
        .all(|t| t.description == "Corrected"));
    let other = s.write_token(ledger).await;
    assert_ne!(s.call(&other, CREATE, args).await, first);
    assert_eq!(db.transactions.list(ledger).await.unwrap().len(), 4);
}

#[tokio::test]
async fn scoped_bank_transfers_and_live_authorization() {
    on_each_database(check_bank_authority).await;
}

async fn check_bank_authority(db: Storage) {
    let owner = user(&db, "owner").await;
    let (editor, private) = user_ledger(&db, "editor").await;
    let ledger = shared_ledger(&db, owner, "Shared", "EUR").await.id;
    let invitation = db
        .ledgers
        .invite(ledger, owner, editor, LedgerRole::Editor)
        .await
        .unwrap();
    db.ledgers
        .respond_invitation(editor, invitation, true)
        .await
        .unwrap();
    let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
    let savings = account(&db, ledger, "Savings", AccountType::Asset).await;
    let foreign = account(&db, private, "Outside", AccountType::Asset).await;
    let (bank, outgoing) =
        pending_bank_transaction(&db, editor, Some(assign(ledger, cash)), "-12.5").await;
    let (other, incoming) =
        pending_bank_transaction(&db, editor, Some(assign(ledger, savings)), "12.5").await;
    let (_, hidden) =
        pending_bank_transaction(&db, owner, Some(assign(ledger, cash)), "-12.5").await;
    let s = Server::start(&db, editor).await;
    let token = s.write_token(ledger).await;
    let (_, limited) = s
        .scoped(
            ledger,
            "transactions:read bank_imports:read transactions:write",
        )
        .await;
    let limited = limited["access_token"].as_str().unwrap();
    let mut transfer = posting(cash, savings);
    transfer["entries"][0]["bank_transaction_id"] = json!(outgoing);
    transfer["entries"][1]["bank_transaction_id"] = json!(incoming);
    let mut args = batch(ledger, "transfer", json!([transfer]));
    assert!(s.call(limited, CREATE, args.clone()).await.is_null());
    let ordinary = batch(ledger, "outside", json!([posting(foreign, savings)]));
    assert!(s.call(&token, CREATE, ordinary).await.is_null());
    assert!(s
        .call(
            &token,
            CREATE,
            batch(private, "x", json!([posting(foreign, foreign)]))
        )
        .await
        .is_null());
    for (path, value) in [
        ("/date", json!(day(6))),
        ("/currency", json!("USD")),
        ("/entries/0/account_id", json!(savings)),
        ("/entries/0/bank_transaction_id", json!(hidden)),
        ("/entries/0/bank_transaction_id", json!(incoming)),
    ] {
        let mut bad = transfer.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(s
            .call(&token, CREATE, batch(ledger, "transfer", json!([bad])))
            .await
            .is_null());
    }
    args["dry_run"] = json!(true);
    assert_eq!(
        s.call(&token, CREATE, args.clone()).await["results"][0]["linked_imports"],
        2
    );
    assert!(s
        .call(
            &token,
            CREATE,
            batch(ledger, "dup", json!([transfer, transfer]))
        )
        .await
        .is_null());
    assert_eq!(status_of(&db, editor, bank, outgoing).await, "pending");
    assert_eq!(status_of(&db, editor, other, incoming).await, "pending");
    args["dry_run"] = json!(false);
    let receipt = s.call(&token, CREATE, args.clone()).await;
    assert_eq!(receipt["results"][0]["linked_imports"], 2);
    assert_eq!(s.call(&token, CREATE, args.clone()).await, receipt);
    let query = json!({"ledger_id":ledger});
    let imports = s
        .call(&token, "search_bank_transactions", query.clone())
        .await;
    assert_eq!(imports["items"].as_array().unwrap().len(), 2);
    for row in imports["items"].as_array().unwrap() {
        assert_eq!(row["status"], "linked");
        assert!(row["linked_entry_id"].is_string() && row["mapped_account_id"].is_string());
    }
    let found = s.call(&token, "search_transactions", query).await;
    let t = &found["items"][0];
    let mut edit = json!({"transaction_id":t["transaction_id"],"version":t["version"],"description":"Move funds"});
    assert!(s
        .call(limited, UPDATE, batch(ledger, "edit", json!([edit])))
        .await
        .is_null());
    edit["entries"] = posting(cash, savings)["entries"].clone();
    assert!(s
        .call(&token, UPDATE, batch(ledger, "edit", json!([edit])))
        .await
        .is_null());
    edit["entries"] = transfer["entries"].clone();
    assert_eq!(
        s.call(&token, UPDATE, batch(ledger, "edit", json!([edit])))
            .await["results"][0]["linked_imports"],
        2
    );
    assert_eq!(status_of(&db, editor, bank, outgoing).await, "linked");
    db.ledgers
        .set_member_role(ledger, editor, LedgerRole::Viewer)
        .await
        .unwrap();
    assert!(s.call(&token, CREATE, args.clone()).await.is_null());
    let list = s.call(&token, "list_ledgers", json!({})).await;
    assert_eq!(list["ledgers"][0]["permission"], "read");
    assert_eq!(list["ledgers"][0]["write_scopes"], json!([]));
    db.ledgers
        .set_member_role(ledger, editor, LedgerRole::Editor)
        .await
        .unwrap();
    db.ledgers.set_archived(owner, ledger, true).await.unwrap();
    assert!(s.call(&token, CREATE, args).await.is_null());
    assert_eq!(db.transactions.list(ledger).await.unwrap().len(), 1);
}

#[tokio::test]
async fn account_batches_keep_history_and_respect_versions() {
    on_each_database(check_account_history).await;
}

async fn check_account_history(db: Storage) {
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let s = Server::start(&db, owner).await;
    let token = s.write_token(ledger).await;
    let add = json!({"action":"create","account":{"name":"Wallet","code":"1000","account_type":"Asset","description":"Personal cash"}});
    let mut args = batch(ledger, "create", json!([add, add]));
    assert!(s.call(&token, MANAGE, args.clone()).await.is_null());
    args["items"][1]["account"] = json!({"name":"Food","account_type":"Expense"});
    args["dry_run"] = json!(true);
    assert_eq!(
        s.call(&token, MANAGE, args.clone()).await["results"][0]["name"],
        "Wallet"
    );
    assert!(db.accounts.list(ledger).await.unwrap().is_empty());
    args["dry_run"] = json!(false);
    let receipt = s.call(&token, MANAGE, args.clone()).await;
    assert_eq!(s.call(&token, MANAGE, args).await, receipt);
    let accounts = s
        .call(&token, "list_accounts", json!({"ledger_id":ledger}))
        .await;
    let food = &accounts["rows"][0];
    let cash = &accounts["rows"][1];
    assert_eq!(cash["description"], "Personal cash");
    let cash_id = serde_json::from_value(cash["account_id"].clone()).unwrap();
    let food_id = serde_json::from_value(food["account_id"].clone()).unwrap();
    let post = batch(ledger, "lunch", json!([posting(cash_id, food_id)]));
    assert!(s.call(&token, CREATE, post).await["results"][0]["transaction_id"].is_string());
    let actions = json!([
        {"action":"update","account_id":cash_id,"version":cash["version"],"account":{"name":"Cash","account_type":"Asset"}},
        {"action":"archive","account_id":food_id,"version":food["version"]}
    ]);
    let request = batch(ledger, "edit", actions.clone());
    let result = s.call(&token, MANAGE, request.clone()).await;
    assert_eq!(result["results"][1]["action"], "archive");
    assert_eq!(s.call(&token, MANAGE, request).await, result);
    assert!(s
        .call(&token, MANAGE, batch(ledger, "stale", actions))
        .await
        .is_null());
    assert!(
        !db.accounts
            .find(ledger, food_id)
            .await
            .unwrap()
            .unwrap()
            .is_active
    );
    assert_eq!(db.accounts.balance(ledger, food_id).await.unwrap(), 1250);
    assert!(s
        .call(
            &token,
            CREATE,
            batch(ledger, "again", json!([posting(cash_id, food_id)]))
        )
        .await
        .is_null());
}

#[tokio::test]
async fn validation_rejects_invalid_batches_before_commit() {
    on_each_database(check_invalid_inputs).await;
}

async fn check_invalid_inputs(db: Storage) {
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let s = Server::start(&db, owner).await;
    let token = s.write_token(ledger).await;
    let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
    let food = account(&db, ledger, "Food", AccountType::Expense).await;
    let post = posting(cash, food);
    let mut args = batch(ledger, "check", json!([post]));
    args["items"][0]["entries"][1]["original"] = Value::Null;
    for (path, value) in [
        ("/dry_run", Value::Null),
        ("/idempotency_key", json!("  ")),
        ("/items", json!([])),
        ("/items", json!(vec![post.clone(); 1001])),
        ("/items/0/date", json!("0000-02-01")),
        ("/items/0/description", json!(" ")),
        ("/items/0/entries/0/amount", json!("12.501")),
        (
            "/items/0/entries/1/original",
            json!({"amount":"10","currency":"EUR"}),
        ),
        (
            "/items/0/entries/1/original",
            json!({"amount":"10","currency":"QQQ"}),
        ),
        (
            "/items/0/entries/1/original",
            json!({"amount":"1.01","currency":"JPY"}),
        ),
        (
            "/items/0/entries/1/original",
            json!({"amount":"-1","currency":"JPY"}),
        ),
    ] {
        let mut bad = args.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(s.call(&token, CREATE, bad).await.is_null(), "{path}");
    }
    assert!(db.transactions.list(ledger).await.unwrap().is_empty());
    let mut valid = args;
    valid["items"][0]["entries"][1]["original"] = json!({"amount":"2000","currency":"jpy"});
    assert_eq!(
        s.call(&token, CREATE, valid).await["results"][0]["total"],
        "12.50"
    );
    let records = db.transactions.list(ledger).await.unwrap();
    assert_eq!(
        records[0].entries[0].original,
        Some(Money::new(2000, "JPY"))
    );
}

async fn edit_description(s: &Server, token: &str, ledger: Uuid) -> Value {
    let found = s
        .call(token, "search_transactions", json!({"ledger_id":ledger}))
        .await;
    let t = &found["items"][0];
    assert!(t["version"].is_string());
    let edit = json!({"transaction_id":t["transaction_id"],"version":t["version"],"description":"Corrected"});
    s.call(token, UPDATE, batch(ledger, "fix", json!([edit])))
        .await
}

#[tokio::test]
async fn historical_edits_retain_inactive_lines() {
    on_each_database(|db| async move {
        let (owner, ledger) = user_ledger(&db, "owner").await;
        let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
        let food = account(&db, ledger, "Food", AccountType::Expense).await;
        let s = Server::start(&db, owner).await;
        let token = s.write_token(ledger).await;
        s.call(
            &token,
            CREATE,
            batch(ledger, "create", json!([posting(cash, food)])),
        )
        .await;
        let before = db.transactions.list(ledger).await.unwrap().pop().unwrap();
        db.accounts.toggle_active(ledger, food).await.unwrap();
        let result = edit_description(&s, &token, ledger).await;
        assert_eq!(result["results"][0]["transaction_id"], json!(before.id));
        let after = db.transactions.list(ledger).await.unwrap().pop().unwrap();
        assert_eq!(after.entries, before.entries);
        assert_eq!(after.description, "Corrected");
    })
    .await;
}

#[tokio::test]
async fn migrated_owned_import_without_assignment_keeps_its_link() {
    migrated_link(false).await;
}

#[tokio::test]
async fn migrated_link_keeps_its_original_line_after_remapping() {
    migrated_link(true).await;
}

async fn migrated_link(remapped: bool) {
    let path = std::env::temp_dir().join(format!("oxiledger-{}.db", Uuid::new_v4()));
    let _cleanup = test_support::Cleanup::SqliteFile(path.clone());
    let db = Storage::connect(path.to_str().unwrap()).await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
    let food = account(&db, ledger, "Food", AccountType::Expense).await;
    let (bank, id) =
        pending_bank_transaction(&db, owner, Some(assign(ledger, cash)), "-12.5").await;
    let entries = vec![
        linked_entry(cash, EntryType::Credit, "12.5", id),
        entry(food, EntryType::Debit, "12.5"),
    ];
    let transaction = db
        .transactions
        .create(ledger, owner, draft(day(5), "Market", entries))
        .await
        .unwrap();
    if remapped {
        let savings = account(&db, ledger, "Savings", AccountType::Asset).await;
        test_support::remap_bank_accounts(&path, savings);
    } else {
        test_support::clear_bank_transaction_assignments(&path);
    }
    let s = Server::start(&db, owner).await;
    let token = s.write_token(ledger).await;
    let result = edit_description(&s, &token, ledger).await;
    assert_eq!(result["results"][0]["transaction_id"], json!(transaction));
    assert_eq!(status_of(&db, owner, bank, id).await, "linked");
}

#[tokio::test]
async fn sqlite_legacy_reference_survives_web_and_agent_edits() {
    use crate::{
        models::transaction::CreateTransactionRequest, pages::transactions::new::transaction_draft,
    };
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
    let food = account(&db, ledger, "Food", AccountType::Expense).await;
    let mut old = draft(
        day(1),
        "Market",
        vec![
            entry(cash, EntryType::Credit, "1"),
            entry(food, EntryType::Debit, "1"),
        ],
    );
    old.reference = Some("R".repeat(101));
    let id = db
        .transactions
        .create(ledger, owner, old.clone())
        .await
        .unwrap();
    let access = LedgerAccess::test_access(owner, ledger, LedgerRole::Owner, "EUR");
    let request = CreateTransactionRequest {
        date: old.date,
        description: "Updated".into(),
        reference: old.reference.clone(),
        entries: old.entries,
    };
    let updated = transaction_draft(&db, request, &access, Some(id))
        .await
        .unwrap();
    db.transactions.update(ledger, id, updated).await.unwrap();
    let s = Server::start(&db, owner).await;
    let result = edit_description(&s, &s.write_token(ledger).await, ledger).await;
    assert_eq!(result["results"][0]["transaction_id"], json!(id));
    assert_eq!(
        db.transactions
            .find(ledger, id)
            .await
            .unwrap()
            .unwrap()
            .reference,
        old.reference
    );
}

#[tokio::test]
async fn account_balance_overflow_rolls_back() {
    on_each_database(|db| async move {
        let (owner, ledger) = user_ledger(&db, "owner").await;
        let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
        let food = account(&db, ledger, "Food", AccountType::Expense).await;
        let s = Server::start(&db, owner).await;
        let token = s.write_token(ledger).await;
        let items: Vec<_> = ["92233720368547758.07", "0.01"]
            .into_iter()
            .map(|amount| {
                let mut item = posting(cash, food);
                for line in item["entries"].as_array_mut().unwrap() {
                    line["amount"] = json!(amount);
                }
                item
            })
            .collect();
        let mut args = batch(ledger, "overflow", json!(items));
        args["dry_run"] = json!(true);
        let preview = s.call(&token, CREATE, args.clone()).await;
        args["dry_run"] = json!(false);
        let saved = s.call(&token, CREATE, args).await;
        let accounts = s
            .call(&token, "list_accounts", json!({"ledger_id":ledger}))
            .await;
        assert!(
            preview.is_null() && saved.is_null() && accounts["rows"].is_array(),
            "{preview} {saved} {accounts}"
        );
        assert!(db.transactions.list(ledger).await.unwrap().is_empty());
    })
    .await;
}

#[tokio::test]
async fn account_versions_are_available_past_the_first_thousand() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    for _ in 0..1000 {
        account(&db, ledger, "Account", AccountType::Expense).await;
    }
    let s = Server::start(&db, owner).await;
    let token = s.write_token(ledger).await;
    let create = json!({"action":"create","account":{"name":"Zebra","account_type":"Expense"}});
    let saved = s
        .call(&token, MANAGE, batch(ledger, "create", json!([create])))
        .await;
    let id = &saved["results"][0]["account_id"];
    assert!(id.is_string());
    let page = s
        .call(&token, "list_accounts", json!({"ledger_id":ledger}))
        .await;
    assert!(page["next_cursor"].is_string());
    let next = s
        .call(
            &token,
            "list_accounts",
            json!({"ledger_id":ledger,"cursor":page["next_cursor"]}),
        )
        .await;
    assert_eq!(&next["rows"][0]["account_id"], id);
    assert!(next["rows"][0]["version"].is_string());
}

#[tokio::test]
async fn metadata_edits_do_not_repost_large_journals() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
    let food = account(&db, ledger, "Food", AccountType::Expense).await;
    let mut lines = vec![entry(food, EntryType::Debit, "0.01"); 100];
    lines.push(entry(cash, EntryType::Credit, "1"));
    let id = db
        .transactions
        .create(ledger, owner, draft(day(1), "Split", lines))
        .await
        .unwrap();
    let before = db.transactions.find(ledger, id).await.unwrap().unwrap();
    let s = Server::start(&db, owner).await;
    let result = edit_description(&s, &s.write_token(ledger).await, ledger).await;
    assert_eq!(result["results"][0]["transaction_id"], json!(id));
    let after = db.transactions.find(ledger, id).await.unwrap().unwrap();
    assert_eq!(after.description, "Corrected");
    assert!(before
        .entries
        .iter()
        .map(|e| e.id)
        .eq(after.entries.iter().map(|e| e.id)));
}

#[tokio::test]
async fn reclassify_without_changing_the_archived_line() {
    on_each_database(reclassify_archived).await;
}

async fn reclassify_archived(db: Storage) {
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let cash = account(&db, ledger, "Closed", AccountType::Asset).await;
    let food = account(&db, ledger, "Food", AccountType::Expense).await;
    let books = account(&db, ledger, "Books", AccountType::Expense).await;
    let s = Server::start(&db, owner).await;
    let token = s.write_token(ledger).await;
    s.call(
        &token,
        CREATE,
        batch(ledger, "add", json!([posting(cash, food)])),
    )
    .await;
    db.accounts.toggle_active(ledger, cash).await.unwrap();
    let data = s
        .call(&token, "search_transactions", json!({"ledger_id":ledger}))
        .await;
    let t = &data["items"][0];
    let fix = json!({"transaction_id":t["transaction_id"],"version":t["version"],"entries":posting(cash,books)["entries"]});
    let mut invalid = fix.clone();
    for line in invalid["entries"].as_array_mut().unwrap() {
        line["amount"] = json!("13");
    }
    assert!(s
        .call(&token, UPDATE, batch(ledger, "invalid", json!([invalid])))
        .await
        .is_null());
    let saved = s
        .call(&token, UPDATE, batch(ledger, "replace", json!([fix])))
        .await;
    assert_eq!(saved["results"][0]["action"], "edit");
    assert_eq!(db.accounts.balance(ledger, books).await.unwrap(), 1250);
}

#[tokio::test]
async fn long_legacy_account_fields_survive_description_changes() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let code = "x".repeat(21);
    let account = db
        .accounts
        .create(
            ledger,
            account_draft("Wallet", Some(&code), AccountType::Asset),
        )
        .await
        .unwrap();
    let s = Server::start(&db, owner).await;
    let token = s.write_token(ledger).await;
    let result = s
        .call(&token, "list_accounts", json!({"ledger_id":ledger}))
        .await;
    let change = json!({"action":"update","account_id":account.id,"version":result["rows"][0]["version"],
        "account":{"name":"Wallet","code":code,"account_type":"Asset","description":"Personal cash"}});
    let edited = s
        .call(&token, MANAGE, batch(ledger, "edit", json!([change])))
        .await;
    assert_eq!(edited["results"][0]["action"], "update");
    let after = db.accounts.find(ledger, account.id).await.unwrap().unwrap();
    assert_eq!(after.code, Some(code));
    assert_eq!(after.description.as_deref(), Some("Personal cash"));
}

#[tokio::test]
async fn oversized_new_references_return_a_field_error() {
    on_each_database(|db| async move {
        let (owner, ledger) = user_ledger(&db, "owner").await;
        let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
        let food = account(&db, ledger, "Food", AccountType::Expense).await;
        let s = Server::start(&db, owner).await;
        let token = s.write_token(ledger).await;
        let mut item = posting(cash, food);
        item["reference"] = json!("R".repeat(101));
        let mut args = batch(ledger, "long", json!([item]));
        for preview in [true, false] {
            args["dry_run"] = json!(preview);
            let response = s
                .rpc(
                    &token,
                    "tools/call",
                    json!({"name":CREATE,"arguments":args}),
                )
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap();
            assert!(
                response.contains("reference") && response.contains("100"),
                "{response}"
            );
        }
    })
    .await;
}

#[tokio::test]
async fn oversized_transactions_return_an_explicit_limit_instead_of_a_partial_version() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
    let food = account(&db, ledger, "Food", AccountType::Expense).await;
    let mut entries = vec![entry(food, EntryType::Debit, "0.01"); 2000];
    entries.push(entry(cash, EntryType::Credit, "20"));
    db.transactions
        .create(ledger, owner, draft(day(1), "Many", entries))
        .await
        .unwrap();
    let s = Server::start(&db, owner).await;
    let token = s.write_token(ledger).await;
    let response = s
        .rpc(
            &token,
            "tools/call",
            json!({"name":"search_transactions","arguments":{"ledger_id":ledger,"limit":1}}),
        )
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(response["result"]["isError"], true);
    assert!(response["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("2,000"));
}

#[tokio::test]
async fn initial_write_needs_edit_access_on_every_selected_ledger() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (reader, personal) = user_ledger(&db, "reader").await;
    let owner = user(&db, "owner").await;
    let shared = shared_ledger(&db, owner, "Shared", "EUR").await.id;
    let invitation = db
        .ledgers
        .invite(shared, owner, reader, LedgerRole::Viewer)
        .await
        .unwrap();
    db.ledgers
        .respond_invitation(reader, invitation, true)
        .await
        .unwrap();
    let s = Server::start(&db, reader).await;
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
    let submit = |accounts: &str| {
        s.http
            .post(s.url("/oauth/authorize"))
            .header("Cookie", &s.cookie)
            .header("Origin", &s.origin)
            .form(&[
                ("request", field(&page, "request")),
                ("decision", "allow"),
                ("ledger", &personal.to_string()),
                ("ledger", &shared.to_string()),
                ("accounts:read", accounts),
            ])
    };
    let denied = submit("accounts:read accounts:write").send().await.unwrap();
    assert_eq!(denied.status(), 400);
    let retry = denied.text().await.unwrap();
    assert!(retry.contains("select only ledgers you can edit"));
    assert_eq!(field(&retry, "request"), field(&page, "request"));
    assert_eq!(submit("accounts:read").send().await.unwrap().status(), 303);
}
