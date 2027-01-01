use super::*;

const UPDATE: &str = "update_transactions";
const IMPORTS: &str = "manage_bank_transactions";

impl Server {
    pub(super) async fn token(&self, ledger: Uuid, scopes: &str) -> String {
        self.scoped(ledger, scopes).await.1["access_token"]
            .as_str()
            .unwrap()
            .into()
    }

    pub(super) async fn refusal(&self, token: &str, name: &str, args: Value) -> String {
        let body = self
            .rpc(token, "tools/call", json!({"name":name,"arguments":args}))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert!(
            body["result"]["isError"] == true || body.get("error").is_some(),
            "{body}"
        );
        body.to_string()
    }

    async fn posted(&self, token: &str, ledger: Uuid) -> Vec<Value> {
        let found = self
            .call(token, "search_transactions", json!({"ledger_id":ledger}))
            .await;
        found["items"].as_array().unwrap().clone()
    }
}

fn batch(ledger: Uuid, key: &str, items: Value) -> Value {
    json!({"ledger_id":ledger, "dry_run":false, "idempotency_key":key, "items":items})
}

fn preview(mut args: Value) -> Value {
    args["dry_run"] = json!(true);
    args
}

fn lines(cash: Uuid, food: Uuid, import: Option<Uuid>) -> Value {
    json!([
        {"account_id":cash,"entry_type":"Credit","amount":"12.50","bank_transaction_id":import},
        {"account_id":food,"entry_type":"Debit","amount":"12.50"}
    ])
}

fn removal(transaction: &Value) -> Value {
    json!({"action":"delete","transaction_id":transaction["transaction_id"],"version":transaction["version"]})
}

struct Book {
    owner: Uuid,
    ledger: Uuid,
    cash: Uuid,
    food: Uuid,
    bank: Uuid,
    import: Uuid,
}

impl Book {
    async fn new(db: &Storage) -> Self {
        let (owner, ledger) = user_ledger(db, "owner").await;
        let cash = account(db, ledger, "Cash", AccountType::Asset).await;
        let food = account(db, ledger, "Food", AccountType::Expense).await;
        let (bank, import) =
            pending_bank_transaction(db, owner, Some(assign(ledger, cash)), "-12.5").await;
        Self {
            owner,
            ledger,
            cash,
            food,
            bank,
            import,
        }
    }

    async fn post(&self, db: &Storage, import: Option<Uuid>) -> Uuid {
        let credit = match import {
            Some(id) => linked_entry(self.cash, EntryType::Credit, "12.5", id),
            None => entry(self.cash, EntryType::Credit, "12.5"),
        };
        let entries = vec![credit, entry(self.food, EntryType::Debit, "12.5")];
        db.transactions
            .create(self.ledger, self.owner, draft(day(5), "Market", entries))
            .await
            .unwrap()
    }

    async fn import_status(&self, db: &Storage) -> String {
        status_of(db, self.owner, self.bank, self.import).await
    }
}

#[tokio::test]
async fn undo_needs_write_access_to_everything_it_changes() {
    on_each_database(|db| async move {
        let b = Book::new(&db).await;
        b.post(&db, Some(b.import)).await;
        let s = Server::start(&db, b.owner).await;
        let reader = s.token(b.ledger, ALL_SCOPES).await;
        let poster = s
            .token(b.ledger, &format!("{ALL_SCOPES} transactions:write"))
            .await;
        let posted = &s.posted(&poster, b.ledger).await[0];
        let delete = batch(b.ledger, "delete", json!([removal(posted)]));
        let unlink = batch(
            b.ledger,
            "unlink",
            json!([{"transaction_id":posted["transaction_id"],"version":posted["version"],
                "unlink_bank_transaction_ids":[b.import]}]),
        );
        let dismiss = batch(
            b.ledger,
            "dismiss",
            json!([{"action":"dismiss","bank_transaction_id":b.import}]),
        );
        for args in [delete, unlink] {
            for args in [preview(args.clone()), args] {
                s.refusal(&reader, UPDATE, args.clone()).await;
                let error = s.refusal(&poster, UPDATE, args).await;
                assert!(error.contains("bank_imports:write"), "{error}");
            }
        }
        for token in [&reader, &poster] {
            assert!(!s.tools(token).await.contains(&IMPORTS.to_string()));
            s.refusal(token, IMPORTS, dismiss.clone()).await;
        }
        assert_eq!(db.transactions.list(b.ledger).await.unwrap().len(), 1);
        assert_eq!(b.import_status(&db).await, "linked");

        let manual = b.post(&db, None).await;
        let posted = s.posted(&poster, b.ledger).await;
        let posted = posted
            .iter()
            .find(|t| t["transaction_id"] == json!(manual))
            .unwrap();
        let args = batch(b.ledger, "manual", json!([removal(posted)]));
        s.refusal(&reader, UPDATE, args.clone()).await;
        let receipt = s.call(&poster, UPDATE, args).await;
        assert_eq!(
            receipt["results"][0]["pending_bank_transaction_ids"],
            json!([])
        );
        assert_eq!(db.transactions.list(b.ledger).await.unwrap().len(), 1);
    })
    .await;
}

#[tokio::test]
async fn deleting_releases_the_import_exactly_once() {
    on_each_database(|db| async move {
        let b = Book::new(&db).await;
        b.post(&db, Some(b.import)).await;
        b.post(&db, None).await;
        let s = Server::start(&db, b.owner).await;
        let token = s.write_token(b.ledger).await;
        let posted = s.posted(&token, b.ledger).await;
        let items: Vec<_> = posted.iter().map(removal).collect();
        let args = batch(b.ledger, "delete", json!(items));

        let shown = s.call(&token, UPDATE, preview(args.clone())).await;
        assert_eq!(shown["dry_run"], true);
        assert_eq!(db.transactions.list(b.ledger).await.unwrap().len(), 2);
        assert_eq!(b.import_status(&db).await, "linked");

        let mut stale = args.clone();
        stale["items"][1]["version"] = json!("stale");
        let error = s.refusal(&token, UPDATE, stale).await;
        assert!(error.contains("Item 2: Version conflict"), "{error}");
        let mut mixed = args.clone();
        mixed["items"][1]["description"] = json!("Changed");
        s.refusal(&token, UPDATE, mixed).await;
        assert_eq!(db.transactions.list(b.ledger).await.unwrap().len(), 2);
        assert_eq!(b.import_status(&db).await, "linked");

        let (first, second) = tokio::join!(
            s.call(&token, UPDATE, args.clone()),
            s.call(&token, UPDATE, args.clone())
        );
        assert_eq!(first, second);
        let released: Vec<_> = first["results"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| r["pending_bank_transaction_ids"].as_array().unwrap())
            .collect();
        assert_eq!(released, [&json!(b.import)]);
        assert!(db.transactions.list(b.ledger).await.unwrap().is_empty());
        assert_eq!(b.import_status(&db).await, "pending");

        b.post(&db, Some(b.import)).await;
        assert_eq!(s.call(&token, UPDATE, args.clone()).await, first);
        assert_eq!(b.import_status(&db).await, "linked");
        let mut again = args;
        again["idempotency_key"] = json!("again");
        let error = s.refusal(&token, UPDATE, again).await;
        assert!(error.contains("Transaction unavailable"), "{error}");
    })
    .await;
}

#[tokio::test]
async fn a_concurrent_app_edit_blocks_deletion() {
    on_each_database(|db| async move {
        let b = Book::new(&db).await;
        let id = b.post(&db, None).await;
        let s = Server::start(&db, b.owner).await;
        let token = s.write_token(b.ledger).await;
        let delete = json!([removal(&s.posted(&token, b.ledger).await[0])]);
        let entries = vec![
            entry(b.cash, EntryType::Credit, "20"),
            entry(b.food, EntryType::Debit, "20"),
        ];
        db.transactions
            .update(b.ledger, id, draft(day(5), "Market", entries))
            .await
            .unwrap();
        let error = s
            .refusal(&token, UPDATE, batch(b.ledger, "delete", delete))
            .await;
        assert!(error.contains("Version conflict"), "{error}");
        assert_eq!(db.transactions.list(b.ledger).await.unwrap().len(), 1);
    })
    .await;
}

#[tokio::test]
async fn unlinking_keeps_the_transaction_and_its_archived_line() {
    on_each_database(|db| async move {
        let b = Book::new(&db).await;
        let id = b.post(&db, Some(b.import)).await;
        db.accounts.toggle_active(b.ledger, b.cash).await.unwrap();
        let s = Server::start(&db, b.owner).await;
        let token = s.write_token(b.ledger).await;
        let posted = &s.posted(&token, b.ledger).await[0];
        let edit = json!({"transaction_id":id,"version":posted["version"],
            "unlink_bank_transaction_ids":[b.import]});
        let mut kept = edit.clone();
        kept["entries"] = lines(b.cash, b.food, Some(b.import));
        s.refusal(&token, UPDATE, batch(b.ledger, "kept", json!([kept])))
            .await;
        let mut unknown = edit.clone();
        unknown["unlink_bank_transaction_ids"] = json!([Uuid::new_v4()]);
        s.refusal(&token, UPDATE, batch(b.ledger, "unknown", json!([unknown])))
            .await;

        let args = batch(b.ledger, "unlink", json!([edit]));
        s.call(&token, UPDATE, preview(args.clone())).await;
        assert_eq!(b.import_status(&db).await, "linked");
        let receipt = s.call(&token, UPDATE, args.clone()).await;
        assert_eq!(receipt["results"][0]["linked_imports"], 0);
        assert_eq!(
            receipt["results"][0]["pending_bank_transaction_ids"],
            json!([b.import])
        );
        assert_eq!(s.call(&token, UPDATE, args).await, receipt);
        assert_eq!(b.import_status(&db).await, "pending");
        let after = db.transactions.find(b.ledger, id).await.unwrap().unwrap();
        assert_eq!(after.description, "Market");
        assert_eq!(after.entries.len(), 2);
        assert!(after
            .entries
            .iter()
            .all(|e| e.bank_transaction_id.is_none()));
        assert_eq!(db.accounts.balance(b.ledger, b.cash).await.unwrap(), -1250);
    })
    .await;
}

#[tokio::test]
async fn one_batch_moves_an_import_to_the_right_transaction() {
    on_each_database(|db| async move {
        let b = Book::new(&db).await;
        let wrong = b.post(&db, Some(b.import)).await;
        let right = b.post(&db, None).await;
        let s = Server::start(&db, b.owner).await;
        let token = s.write_token(b.ledger).await;
        let posted = s.posted(&token, b.ledger).await;
        let version = |id: Uuid| {
            let found = posted.iter().find(|t| t["transaction_id"] == json!(id));
            found.unwrap()["version"].clone()
        };
        let link = json!({"transaction_id":right,"version":version(right),
            "entries":lines(b.cash, b.food, Some(b.import))});
        let remove = json!({"action":"delete","transaction_id":wrong,"version":version(wrong)});
        s.refusal(
            &token,
            UPDATE,
            batch(b.ledger, "order", json!([link, remove])),
        )
        .await;
        assert_eq!(db.transactions.list(b.ledger).await.unwrap().len(), 2);
        let receipt = s
            .call(
                &token,
                UPDATE,
                batch(b.ledger, "move", json!([remove, link])),
            )
            .await;
        assert_eq!(receipt["results"][1]["linked_imports"], 1);
        assert_eq!(b.import_status(&db).await, "linked");
        let left = s.posted(&token, b.ledger).await;
        assert_eq!(left.len(), 1);
        assert_eq!(left[0]["transaction_id"], json!(right));
    })
    .await;
}

#[tokio::test]
async fn another_members_import_is_hidden_and_stays_linked() {
    on_each_database(|db| async move {
        let owner = user(&db, "owner").await;
        let editor = user(&db, "editor").await;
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
        let food = account(&db, ledger, "Food", AccountType::Expense).await;
        let (bank, import) =
            pending_bank_transaction(&db, owner, Some(assign(ledger, cash)), "-12.5").await;
        let entries = vec![
            linked_entry(cash, EntryType::Credit, "12.5", import),
            entry(food, EntryType::Debit, "12.5"),
        ];
        db.transactions
            .create(ledger, owner, draft(day(5), "Market", entries))
            .await
            .unwrap();
        let s = Server::start(&db, editor).await;
        let token = s.write_token(ledger).await;
        let posted = &s.posted(&token, ledger).await[0];
        assert!(!posted.to_string().contains(&import.to_string()));
        let unlink = json!({"transaction_id":posted["transaction_id"],"version":posted["version"],
            "unlink_bank_transaction_ids":[import]});
        for (key, item) in [("delete", removal(posted)), ("unlink", unlink)] {
            let error = s
                .refusal(&token, UPDATE, batch(ledger, key, json!([item])))
                .await;
            assert!(error.contains("Another member"), "{error}");
        }
        let imports = s
            .call(
                &token,
                "search_bank_transactions",
                json!({"ledger_id":ledger}),
            )
            .await;
        assert_eq!(imports["bank_accounts"], json!([]));
        assert_eq!(imports["items"], json!([]));
        assert_eq!(status_of(&db, owner, bank, import).await, "linked");

        let (other_bank, pending) =
            pending_bank_transaction(&db, owner, Some(assign(ledger, cash)), "-3").await;
        let dismiss = json!([{"action":"dismiss","bank_transaction_id":pending}]);
        s.refusal(&token, IMPORTS, batch(ledger, "dismiss", dismiss))
            .await;
        assert_eq!(status_of(&db, owner, other_bank, pending).await, "pending");
    })
    .await;
}

#[tokio::test]
async fn imports_are_dismissed_and_restored_atomically() {
    on_each_database(|db| async move {
        let b = Book::new(&db).await;
        let (other_bank, linked) =
            pending_bank_transaction(&db, b.owner, Some(assign(b.ledger, b.cash)), "-12.5").await;
        b.post(&db, Some(linked)).await;
        let second = shared_ledger(&db, b.owner, "Second", "EUR").await.id;
        let elsewhere = account(&db, second, "Cash", AccountType::Asset).await;
        let (_, outside) =
            pending_bank_transaction(&db, b.owner, Some(assign(second, elsewhere)), "-1").await;
        let s = Server::start(&db, b.owner).await;
        let token = s.write_token(b.ledger).await;
        let change = |action: &str, id: Uuid| json!({"action":action,"bank_transaction_id":id});
        for bad in [linked, outside, Uuid::new_v4()] {
            let items = json!([change("dismiss", b.import), change("dismiss", bad)]);
            let error = s
                .refusal(&token, IMPORTS, batch(b.ledger, "bad", items))
                .await;
            assert!(error.contains("Item 2"), "{error}");
        }
        assert_eq!(b.import_status(&db).await, "pending");
        assert_eq!(status_of(&db, b.owner, other_bank, linked).await, "linked");
        let dismiss = batch(b.ledger, "dismiss", json!([change("dismiss", b.import)]));
        s.call(&token, IMPORTS, preview(dismiss.clone())).await;
        assert_eq!(b.import_status(&db).await, "pending");
        let receipt = s.call(&token, IMPORTS, dismiss.clone()).await;
        assert_eq!(receipt["results"][0], change("dismiss", b.import));
        assert_eq!(b.import_status(&db).await, "dismissed");
        let restore = batch(b.ledger, "restore", json!([change("restore", b.import)]));
        assert_eq!(
            s.call(&token, IMPORTS, restore.clone()).await["results"][0],
            change("restore", b.import)
        );
        assert_eq!(s.call(&token, IMPORTS, dismiss).await, receipt);
        assert_eq!(b.import_status(&db).await, "pending");
        let mut again = restore;
        again["idempotency_key"] = json!("again");
        s.refusal(&token, IMPORTS, again).await;
    })
    .await;
}
