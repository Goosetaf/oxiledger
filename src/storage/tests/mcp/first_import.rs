use super::*;
use crate::storage::mcp::writes::{fingerprint, Batch, Changes, Edit, PostingBatch, Receipt};

const CREATE: &str = "create_transactions";
const ACCOUNTS: usize = 30;
const TRANSACTIONS: usize = 600;

fn new_account(key: &str, name: &str, kind: &str) -> Value {
    json!({"key":key,"account":{"name":name,"account_type":kind}})
}

fn purchase(from: &str, to: &str) -> Value {
    json!({"date":day(5),"description":"Market","currency":"EUR","entries":[
        {"account_id":from,"entry_type":"Credit","amount":"12.50"},
        {"account_id":to,"entry_type":"Debit","amount":"12.50"}
    ]})
}

fn request(ledger: Uuid, accounts: Value, items: Value) -> Value {
    json!({"ledger_id":ledger,"dry_run":false,"idempotency_key":"import","accounts":accounts,"items":items})
}

async fn is_empty(db: &Storage, ledger: Uuid) -> bool {
    db.accounts.list(ledger).await.unwrap().is_empty()
        && db.transactions.list(ledger).await.unwrap().is_empty()
}

#[tokio::test]
async fn a_whole_first_import_is_previewed_then_saved_once() {
    on_each_database(|db| async move {
        let (owner, ledger) = user_ledger(&db, "owner").await;
        let s = Server::start(&db, owner).await;
        let token = s.write_token(ledger).await;
        let accounts: Vec<_> = (0..ACCOUNTS)
            .map(|n| {
                let kind = if n == 0 { "Asset" } else { "Expense" };
                new_account(&format!("a{n}"), &format!("Account {n}"), kind)
            })
            .collect();
        let items: Vec<_> = (0..TRANSACTIONS)
            .map(|n| {
                let mut item = purchase("a0", &format!("a{}", 1 + n % (ACCOUNTS - 1)));
                item["description"] = json!(format!("Made-up purchase number {n}"));
                item["reference"] = json!(format!("row-{n}"));
                item
            })
            .collect();
        let mut args = request(ledger, json!(accounts), json!(items));

        let mut unbalanced = args.clone();
        unbalanced["dry_run"] = json!(true);
        unbalanced["items"][TRANSACTIONS - 1]["entries"][1]["amount"] = json!("12");
        let error = s.refusal(&token, CREATE, unbalanced).await;
        assert!(error.contains("Item 600"), "{error}");

        args["dry_run"] = json!(true);
        let preview = s.call(&token, CREATE, args.clone()).await;
        assert_eq!(preview["results"].as_array().unwrap().len(), TRANSACTIONS);
        assert_eq!(preview["accounts"].as_array().unwrap().len(), ACCOUNTS);
        assert!(preview["accounts"][0]["account_id"].is_null());
        assert!(is_empty(&db, ledger).await);

        args["dry_run"] = json!(false);
        let saved = s.call(&token, CREATE, args.clone()).await;
        assert_eq!(s.call(&token, CREATE, args).await, saved);
        assert_eq!(db.accounts.list(ledger).await.unwrap().len(), ACCOUNTS);
        assert_eq!(
            db.transactions.list(ledger).await.unwrap().len(),
            TRANSACTIONS
        );
        assert_eq!(saved["accounts"][0]["key"], "a0");
        let cash = serde_json::from_value(saved["accounts"][0]["account_id"].clone()).unwrap();
        assert_eq!(
            db.accounts.balance(ledger, cash).await.unwrap(),
            -1250 * TRANSACTIONS as i64
        );
    })
    .await;
}

#[tokio::test]
async fn invalid_new_accounts_save_nothing() {
    on_each_database(|db| async move {
        let (owner, ledger) = user_ledger(&db, "owner").await;
        let s = Server::start(&db, owner).await;
        let token = s.write_token(ledger).await;
        let cash = new_account("cash", "Cash", "Asset");
        let food = new_account("food", "Food", "Expense");
        let mut coded = [cash.clone(), food.clone()];
        for account in &mut coded {
            account["account"]["code"] = json!("1000");
        }
        let bought = json!([purchase("cash", "food")]);
        for (accounts, items, message) in [
            (json!([cash]), bought.clone(), "Unknown account"),
            (json!([cash, food, food]), bought.clone(), "only once"),
            (
                json!(coded),
                bought.clone(),
                "Account 2: Duplicate account code",
            ),
            (
                json!([cash, food, new_account(" ", "Blank", "Asset")]),
                bought.clone(),
                "as key",
            ),
            (
                json!([
                    cash,
                    food,
                    new_account(&Uuid::new_v4().to_string(), "Id", "Asset")
                ]),
                bought.clone(),
                "as key",
            ),
            (
                json!([cash, food]),
                json!([purchase("cash", "food"), purchase("cash", "foods")]),
                "Item 2: Unknown account",
            ),
            (
                json!(vec![cash.clone(); 101]),
                bought.clone(),
                "100 accounts",
            ),
        ] {
            for dry_run in [true, false] {
                let mut args = request(ledger, accounts.clone(), items.clone());
                args["dry_run"] = json!(dry_run);
                let error = s.refusal(&token, CREATE, args).await;
                assert!(error.contains(message), "{error}");
            }
        }
        assert!(is_empty(&db, ledger).await);

        let limited = "transactions:read transactions:write";
        let token = s.token(ledger, limited).await;
        let args = request(ledger, json!([cash, food]), bought);
        let error = s.refusal(&token, CREATE, args).await;
        assert!(error.contains("accounts:write"), "{error}");
        assert!(is_empty(&db, ledger).await);
    })
    .await;
}

#[tokio::test]
async fn an_import_used_twice_is_caught_across_the_whole_preview() {
    on_each_database(|db| async move {
        let (owner, ledger) = user_ledger(&db, "owner").await;
        let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
        let (bank, import) =
            pending_bank_transaction(&db, owner, Some(assign(ledger, cash)), "-12.5").await;
        let s = Server::start(&db, owner).await;
        let token = s.write_token(ledger).await;
        let mut linked = purchase(&cash.to_string(), "food");
        linked["entries"][0]["bank_transaction_id"] = json!(import);
        let mut items = vec![purchase(&cash.to_string(), "food"); 40];
        items[0] = linked.clone();
        items[39] = linked;
        let accounts = json!([new_account("food", "Food", "Expense")]);
        let mut args = request(ledger, accounts, json!(items));
        args["dry_run"] = json!(true);
        let error = s.refusal(&token, CREATE, args.clone()).await;
        assert!(error.contains("Item 40"), "{error}");
        args["items"].as_array_mut().unwrap().pop();
        let preview = s.call(&token, CREATE, args.clone()).await;
        assert_eq!(preview["results"][0]["linked_imports"], 1);
        assert_eq!(status_of(&db, owner, bank, import).await, "pending");
        args["dry_run"] = json!(false);
        assert!(!s.call(&token, CREATE, args).await.is_null());
        assert_eq!(status_of(&db, owner, bank, import).await, "linked");
    })
    .await;
}

#[test]
fn payloads_and_receipts_from_before_still_match() {
    let id = Uuid::nil();
    let line = json!({"account_id":id,"entry_type":"Debit","amount":"1"});
    let posting: PostingBatch = serde_json::from_value(json!({"ledger_id":id,"dry_run":true,
        "items":[{"date":day(5),"description":"Market","currency":"EUR","entries":[line]}]}))
    .unwrap();
    let edit: Batch<Edit> = serde_json::from_value(json!({"ledger_id":id,"dry_run":true,
        "items":[{"transaction_id":id,"version":"v","entries":[line]}]}))
    .unwrap();
    let saved_line = format!(
        r#"{{"account_id":"{id}","entry_type":"Debit","amount":"1","original":null,"memo":null,"bank_transaction_id":null}}"#
    );
    let created = format!(
        r#"{{"Create":[{{"date":"2026-03-05","description":"Market","reference":null,"currency":"EUR","entries":[{saved_line}]}}]}}"#
    );
    let updated = format!(
        r#"{{"Update":[{{"transaction_id":"{id}","version":"v","date":null,"description":null,"reference":null,"entries":[{saved_line}]}}]}}"#
    );
    for (changes, stored) in [
        (posting.write().unwrap().changes, created),
        (edit.write(Changes::Update).unwrap().changes, updated),
    ] {
        assert_eq!(
            fingerprint(&changes).unwrap(),
            format!("{:x}", Sha256::digest(stored))
        );
    }
    let receipt = json!({"ledger_id":id,"dry_run":false,"results":[
        {"action":"edit","transaction_id":id,"total":"1.00","currency":"EUR","linked_imports":0}]});
    let decoded: Receipt = serde_json::from_value(receipt.clone()).unwrap();
    assert_eq!(json!(decoded), receipt);
}
