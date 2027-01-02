use super::*;

const SEARCH: &str = "search_bank_transactions";

impl Server {
    async fn banks(&self, token: &str, ledger: Uuid) -> Value {
        self.call(token, SEARCH, json!({"ledger_id":ledger})).await
    }
}

async fn sync(db: &Storage, user: Uuid, bank: Uuid, balance: Option<&str>, complete: bool) {
    let balance = balance.map(eur);
    db.bank_transactions
        .import(
            user,
            bank,
            "EUR",
            bank_statement(Vec::new()),
            balance,
            complete,
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn bank_balances_show_their_age_or_that_they_are_missing() {
    on_each_database(|db| async move {
        let (owner, ledger) = user_ledger(&db, "owner").await;
        let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
        let (bank, _) =
            pending_bank_transaction(&db, owner, Some(assign(ledger, cash)), "-12.5").await;
        let s = Server::start(&db, owner).await;
        let token = s.write_token(ledger).await;
        let found = s.banks(&token, ledger).await;
        assert_eq!(
            found["bank_accounts"],
            json!([{"bank_account_id":bank,"name":"Checking","mapped_account_id":cash,
                "currency":"EUR","manual":true,"last_synced_at":null,
                "balance":{"status":"missing"}}])
        );

        sync(&db, owner, bank, Some("100.5"), true).await;
        let found = s.banks(&token, ledger).await;
        let record = &found["bank_accounts"][0];
        let synced = record["last_synced_at"].clone();
        assert!(synced.is_string());
        assert_eq!(
            record["balance"],
            json!({"status":"reported","amount":"100.50","fetched_at":synced,"age_minutes":0})
        );

        sync(&db, owner, bank, Some("90"), false).await;
        let found = s.banks(&token, ledger).await;
        let record = &found["bank_accounts"][0];
        assert_eq!(record["last_synced_at"], synced);
        assert_eq!(record["balance"]["amount"], "90.00");
        assert_ne!(record["balance"]["fetched_at"], synced);

        sync(&db, owner, bank, None, true).await;
        let found = s.banks(&token, ledger).await;
        let record = &found["bank_accounts"][0];
        assert_eq!(record["balance"], json!({"status":"missing"}));
        assert_ne!(record["last_synced_at"], synced);

        let filtered = s
            .call(
                &token,
                SEARCH,
                json!({"ledger_id":ledger,"bank_account_id":Uuid::new_v4()}),
            )
            .await;
        assert_eq!(filtered["bank_accounts"], json!([]));
    })
    .await;
}

#[tokio::test]
async fn an_old_balance_reports_its_real_age() {
    let path = std::env::temp_dir().join(format!("oxiledger-{}.db", Uuid::new_v4()));
    let _cleanup = test_support::Cleanup::SqliteFile(path.clone());
    let db = Storage::connect(path.to_str().unwrap()).await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
    let (bank, _) = pending_bank_transaction(&db, owner, Some(assign(ledger, cash)), "-12.5").await;
    sync(&db, owner, bank, Some("-40"), true).await;
    let s = Server::start(&db, owner).await;
    let token = s.write_token(ledger).await;
    for (fetched_at, age) in [
        (Some(Utc::now() - Duration::days(3)), Some(3 * 24 * 60)),
        (None, None),
    ] {
        test_support::set_balance_time(&path, fetched_at);
        let found = s.banks(&token, ledger).await;
        let balance = &found["bank_accounts"][0]["balance"];
        assert_eq!(balance["amount"], "-40.00");
        assert_eq!(balance["age_minutes"], json!(age));
        assert_eq!(balance["fetched_at"].is_null(), fetched_at.is_none());
    }
}

#[tokio::test]
async fn a_reassigned_bank_account_leaves_the_old_ledger() {
    on_each_database(|db| async move {
        let (owner, first) = user_ledger(&db, "owner").await;
        let second = shared_ledger(&db, owner, "Second", "EUR").await.id;
        let cash = account(&db, first, "Cash", AccountType::Asset).await;
        let moved = account(&db, second, "Moved", AccountType::Asset).await;
        let (bank, _) =
            pending_bank_transaction(&db, owner, Some(assign(first, cash)), "-12.5").await;
        db.bank_accounts
            .set_assignment(owner, bank, Some(assign(second, moved)))
            .await
            .unwrap();
        sync(&db, owner, bank, Some("77"), true).await;
        let s = Server::start(&db, owner).await;
        let old = s.banks(&s.write_token(first).await, first).await;
        assert_eq!(old["bank_accounts"], json!([]));
        assert!(!old.to_string().contains(&moved.to_string()));
        let new = s.banks(&s.write_token(second).await, second).await;
        assert_eq!(new["bank_accounts"][0]["mapped_account_id"], json!(moved));
        assert_eq!(new["bank_accounts"][0]["balance"]["amount"], "77.00");
    })
    .await;
}

#[tokio::test]
async fn bank_accounts_come_with_the_first_page_only() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
    for amount in ["-1", "-2"] {
        pending_bank_transaction(&db, owner, Some(assign(ledger, cash)), amount).await;
    }
    let s = Server::start(&db, owner).await;
    let token = s.connect(ledger).await;
    let mut query = json!({"ledger_id":ledger,"limit":1});
    let first = s.call(&token, SEARCH, query.clone()).await;
    assert_eq!(first["bank_accounts"].as_array().unwrap().len(), 2);
    query["cursor"] = first["next_cursor"].clone();
    let next = s.call(&token, SEARCH, query).await;
    assert_eq!(next["items"].as_array().unwrap().len(), 1);
    assert!(next.get("bank_accounts").is_none());
}

#[tokio::test]
async fn posted_lines_show_links_only_with_bank_access() {
    on_each_database(|db| async move {
        let (owner, ledger) = user_ledger(&db, "owner").await;
        let cash = account(&db, ledger, "Cash", AccountType::Asset).await;
        let food = account(&db, ledger, "Food", AccountType::Expense).await;
        let (_, import) =
            pending_bank_transaction(&db, owner, Some(assign(ledger, cash)), "-12.5").await;
        let entries = vec![
            linked_entry(cash, EntryType::Credit, "12.5", import),
            entry(food, EntryType::Debit, "12.5"),
        ];
        db.transactions
            .create(ledger, owner, draft(day(5), "Market", entries))
            .await
            .unwrap();
        let s = Server::start(&db, owner).await;
        let query = json!({"ledger_id":ledger});
        let found = s
            .call(
                &s.connect(ledger).await,
                "search_transactions",
                query.clone(),
            )
            .await;
        for line in found["items"][0]["entries"].as_array().unwrap() {
            let expected = (line["account_id"] == json!(cash)).then_some(import);
            assert_eq!(line["bank_transaction_id"], json!(expected));
        }
        let without = "accounts:read transactions:read transactions:write";
        let token = s.token(ledger, without).await;
        let found = s.call(&token, "search_transactions", query.clone()).await;
        assert_eq!(found["items"].as_array().unwrap().len(), 1);
        assert!(!found.to_string().contains(&import.to_string()));
        s.refusal(&token, SEARCH, query.clone()).await;

        let token = s.token(ledger, "bank_imports:read").await;
        let found = s.call(&token, SEARCH, query).await;
        assert!(found["bank_accounts"][0]["mapped_account_id"].is_null());
        assert!(!found.to_string().contains(&cash.to_string()));
    })
    .await;
}

#[tokio::test]
async fn pending_imports_suggest_the_other_side_of_a_transfer() {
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
        let savings = account(&db, ledger, "Savings", AccountType::Asset).await;
        let (from, outgoing) =
            pending_bank_transaction(&db, owner, Some(assign(ledger, cash)), "-50").await;
        let (to, incoming) =
            pending_bank_transaction(&db, owner, Some(assign(ledger, savings)), "50").await;
        pending_bank_transaction(&db, owner, Some(assign(ledger, savings)), "49").await;
        let (_, foreign) =
            pending_bank_transaction(&db, editor, Some(assign(ledger, savings)), "50").await;
        let s = Server::start(&db, owner).await;
        let token = s.connect(ledger).await;
        let found = s.banks(&token, ledger).await;
        assert!(!found.to_string().contains(&foreign.to_string()));
        let matches = |found: &Value, id: Uuid| {
            let rows = found["items"].as_array().unwrap();
            let row = rows.iter().find(|r| r["bank_transaction_id"] == json!(id));
            row.unwrap().get("transfer_matches").cloned()
        };
        assert_eq!(
            matches(&found, outgoing),
            Some(json!([{"bank_transaction_id":incoming,"bank_account_id":to,"mapped_account_id":savings}]))
        );
        assert_eq!(
            matches(&found, incoming),
            Some(json!([{"bank_transaction_id":outgoing,"bank_account_id":from,"mapped_account_id":cash}]))
        );
        assert!(db
            .bank_transactions
            .dismiss(owner, incoming)
            .await
            .unwrap());
        let found = s.banks(&token, ledger).await;
        assert_eq!(matches(&found, outgoing), None);
        assert_eq!(matches(&found, incoming), None);
    })
    .await;
}
