use super::*;
use crate::models::mcp::AccessChange;

impl Server {
    fn edit_access(&self, change: &AccessChange) -> reqwest::RequestBuilder {
        self.http
            .post(self.url("/api/mcp/access"))
            .json(&json!({"change": change}))
    }

    pub(super) async fn save(&self, change: &AccessChange) -> u16 {
        self.edit_access(change)
            .header("Cookie", &self.cookie)
            .header("Origin", &self.origin)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16()
    }

    pub(super) async fn tools(&self, token: &str) -> Vec<String> {
        let mut tools: Vec<_> = self
            .rpc(token, "tools/list", json!({}))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_string())
            .collect();
        tools.sort();
        tools
    }
}

#[tokio::test]
async fn customize_changes_live_access_without_reconnecting() {
    on_each_database(|db| async move {
        let (owner, first) = user_ledger(&db, "owner").await;
        let second = shared_ledger(&db, owner, "Second", "EUR").await.id;
        let s = Server::start(&db, owner).await;
        let (client, tokens) = s.credentials(first).await;
        let token = tokens["access_token"].as_str().unwrap();
        let page = s.customize(&s.cookie).await;
        let mut change = AccessChange {
            name: String::new(),
            id: field(&page, "revoke").parse().unwrap(),
            version: 0,
            scopes: Scopes::all_write(),
            ledgers: [first, second].into(),
        };
        let other = s.connect(first).await;
        assert_eq!(s.tools(token).await.len(), 5);
        assert_eq!(s.save(&change).await, 200);
        let updated = s.customize(&s.cookie).await;
        assert!(updated.contains("manage_accounts"));
        let rows: Vec<_> = updated
            .split("aria-label=\"Shared ledgers\"")
            .skip(1)
            .map(|list| list.split_once("</ul>").unwrap().0)
            .collect();
        assert_eq!(rows.len(), 2);
        let expanded = rows.iter().find(|row| row.contains(">Second<")).unwrap();
        assert_eq!(expanded.matches("<li ").count(), 2);
        assert!(expanded.contains(">EUR<"));
        let unchanged = rows.iter().find(|row| !row.contains(">Second<")).unwrap();
        assert_eq!(unchanged.matches("<li ").count(), 1);
        for list in rows {
            assert!(!list.contains("Writes enabled") && !list.contains("Read only"));
        }
        assert_eq!(s.tools(token).await.len(), 8);
        assert_eq!(s.tools(&other).await.len(), 5);
        assert_eq!(
            s.call(token, "list_ledgers", json!({})).await["ledgers"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        let create = |key| {
            json!({"ledger_id":second,"dry_run":false,"idempotency_key":key,
            "items":[{"action":"create","account":{"name":"Gym","account_type":"Expense"}}]})
        };
        assert_eq!(
            s.call(token, "manage_accounts", create("first")).await["results"][0]["name"],
            "Gym"
        );
        let stale = change.clone();
        change.version += 1;
        change.ledgers.remove(&first);
        change.scopes = Scopes::parse("accounts:read").unwrap();
        assert_eq!(s.save(&change).await, 200);
        assert_eq!(s.save(&stale).await, 409);
        let s = s.restart(&db, owner).await;
        assert_eq!(
            s.tools(token).await,
            ["get_account_activity", "list_accounts"]
        );
        assert!(s
            .call(token, "manage_accounts", create("again"))
            .await
            .is_null());
        assert!(s
            .call(token, "list_accounts", json!({"ledger_id":first}))
            .await
            .is_null());
        assert!(!s
            .call(token, "list_accounts", json!({"ledger_id":second}))
            .await
            .is_null());

        let refresh = tokens["refresh_token"].as_str().unwrap();
        let response = s
            .http
            .post(s.url("/oauth/token"))
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", &client),
                ("resource", &s.url("/mcp")),
                ("refresh_token", refresh),
                ("scope", ALL_SCOPES),
            ])
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(response["scope"], "accounts:read");
        let renewed = response["access_token"].as_str().unwrap();
        assert_eq!(s.tools(renewed).await.len(), 2);
        change.version += 1;
        change.scopes = Scopes::all_write();
        assert_eq!(s.save(&change).await, 200);
        assert_eq!(s.tools(renewed).await.len(), 8);
        let next = s
            .refresh(&client, response["refresh_token"].as_str().unwrap())
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(next["scope"], WRITE_SCOPES);
        assert_eq!(
            s.call(
                next["access_token"].as_str().unwrap(),
                "manage_accounts",
                create("first")
            )
            .await["results"][0]["name"],
            "Gym"
        );
    })
    .await;
}

#[tokio::test]
async fn edit_requires_current_owner_session_and_valid_permissions() {
    on_each_database(|db| async move {
        let (owner, first) = user_ledger(&db, "owner").await;
        let (other, private) = user_ledger(&db, "other").await;
        let shared = shared_ledger(&db, other, "Viewer", "EUR").await.id;
        let archived = shared_ledger(&db, owner, "Archived", "EUR").await.id;
        db.ledgers
            .set_archived(owner, archived, true)
            .await
            .unwrap();
        let invitation = db
            .ledgers
            .invite(shared, other, owner, LedgerRole::Viewer)
            .await
            .unwrap();
        db.ledgers
            .respond_invitation(owner, invitation, true)
            .await
            .unwrap();
        let s = Server::start(&db, owner).await;
        let token = s.connect(first).await;
        let mut change = AccessChange {
            name: String::new(),
            id: db.mcp.connections(owner).await.unwrap()[0].id,
            version: 0,
            scopes: Scopes::all_write(),
            ledgers: [first].into(),
        };
        let other_session = auth::create_session(&db, other).await.unwrap();
        let other_cookie = format!("{}={other_session}", auth::SESSION_COOKIE);
        for (cookie, origin, ledger, status) in [
            ("", s.origin.as_str(), first, 401),
            (&s.cookie, "https://other.invalid", first, 403),
            (&other_cookie, &s.origin, private, 409),
        ] {
            change.ledgers = [ledger].into();
            let response = s
                .edit_access(&change)
                .header("Cookie", cookie)
                .header("Origin", origin)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), status);
        }
        for ledgers in [
            vec![],
            vec![first, private],
            vec![shared],
            vec![archived],
            vec![Uuid::new_v4()],
        ] {
            change.ledgers = ledgers.into_iter().collect();
            assert_eq!(s.save(&change).await, 409);
        }
        change.ledgers = (0..65).map(|_| Uuid::new_v4()).collect();
        assert_eq!(s.save(&change).await, 409);
        change.ledgers = [first].into();
        for scopes in [
            json!([]),
            json!(["WriteAccounts"]),
            json!(["BankImports", "LinkImports"]),
        ] {
            change.scopes = serde_json::from_value(scopes).unwrap();
            assert_eq!(s.save(&change).await, 409);
        }
        assert_eq!(s.tools(&token).await.len(), 5);
        let grant = &db.mcp.connections(owner).await.unwrap()[0];
        assert_eq!(grant.version, 0);
        assert_eq!(grant.ledgers, [first].into());
        change.ledgers = [shared].into();
        change.scopes = Scopes::read_only();
        assert_eq!(s.save(&change).await, 200);
        db.mcp.revoke(owner, change.id).await.unwrap();
        change.version += 1;
        assert_eq!(s.save(&change).await, 409);
        assert!(db.mcp.connections(owner).await.unwrap().is_empty());
    })
    .await;
}

#[tokio::test]
async fn agent_names_belong_to_connections_and_preserve_access() {
    on_each_database(|db| async move {
        let (owner, ledger) = user_ledger(&db, "owner").await;
        let s = Server::start(&db, owner).await;
        let (client, other) = s.credentials(ledger).await;
        let consent = s
            .authorize(&client)
            .header("Cookie", &s.cookie)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(consent.contains("Agent name") && consent.contains(CALLBACK));
        let submit = |name: &str, decision: &str| {
            s.http
                .post(s.url("/oauth/authorize"))
                .header("Cookie", &s.cookie)
                .header("Origin", &s.origin)
                .form(&[
                    ("request", field(&consent, "request")),
                    ("name", name),
                    ("decision", decision),
                    ("ledger", &ledger.to_string()),
                    ("accounts:read", "accounts:read"),
                ])
        };
        assert_eq!(
            submit(&"x".repeat(65), "allow")
                .send()
                .await
                .unwrap()
                .status(),
            400
        );
        let preset = submit("Personal assistant", "all_read")
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(preset.contains("value=\"Personal assistant\""));
        let approved = submit("  Budget helper  ", "allow").send().await.unwrap();
        let location = Url::parse(approved.headers()["location"].to_str().unwrap()).unwrap();
        let code = location.query_pairs().find(|(k, _)| k == "code").unwrap().1;
        let tokens = s
            .exchange(&client, &code, VERIFIER, &s.url("/mcp"))
            .await
            .json::<Value>()
            .await
            .unwrap();
        let token = tokens["access_token"].as_str().unwrap();
        let page = s.customize(&s.cookie).await;
        assert!(page.contains(">Budget helper<") && page.contains(">Local agent<"));
        assert!(!page.contains(&format!(">{ledger}<")) && !page.contains(&client));
        let grant = db
            .mcp
            .connections(owner)
            .await
            .unwrap()
            .into_iter()
            .find(|g| g.name == "Budget helper")
            .unwrap();
        let mut change = AccessChange {
            id: grant.id,
            version: grant.version,
            name: "bad\nname".into(),
            ledgers: [ledger].into(),
            scopes: grant.scopes,
        };
        assert_eq!(s.save(&change).await, 409);
        change.name = "  Savings 📊  ".into();
        assert_eq!(s.save(&change).await, 200);
        let s = s.restart(&db, owner).await;
        let page = s.customize(&s.cookie).await;
        assert!(
            page.contains(">Savings 📊<")
                && page.contains(">Local agent<")
                && !page.contains("Budget helper")
        );
        assert_eq!(s.tools(token).await.len(), 2);
        assert_eq!(
            s.tools(other["access_token"].as_str().unwrap()).await.len(),
            5
        );
    })
    .await;
}

#[tokio::test]
async fn customize_rejects_framing_and_only_offers_edits_for_current_origin() {
    let db = Storage::connect(":memory:").await.unwrap();
    let (owner, ledger) = user_ledger(&db, "owner").await;
    let s = Server::start(&db, owner).await;
    let _ = s.connect(ledger).await;
    let other = Server::start(&db, owner).await;
    let response = other
        .http
        .get(other.url("/customize"))
        .header("Cookie", &other.cookie)
        .send()
        .await
        .unwrap();
    assert!(response
        .headers()
        .get("content-security-policy")
        .is_some_and(|c| c.to_str().unwrap().contains("frame-ancestors 'none'")));
    let page = response.text().await.unwrap();
    assert!(!page.contains(">Edit access<") && page.contains(">Revoke access<"));
}

#[tokio::test]
async fn repeated_refresh_with_requested_or_initial_scopes_preserves_downgrade() {
    on_each_database(|db| async move {
        let (owner, ledger) = user_ledger(&db, "owner").await;
        let s = Server::start(&db, owner).await;
        let registration = s.register(CALLBACK).await.json::<Value>().await.unwrap();
        let client = registration["client_id"].as_str().unwrap();
        let requested = "accounts:read offline_access";
        let page = s
            .authorize_scopes(client, requested)
            .header("Cookie", &s.cookie)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        let code = s.approve_scopes(&page, ledger, WRITE_SCOPES).await;
        let mut tokens = s
            .http
            .post(s.url("/oauth/token"))
            .form(&[
                ("grant_type", "authorization_code"),
                ("client_id", client),
                ("code", &code),
                ("redirect_uri", CALLBACK),
                ("code_verifier", VERIFIER),
                ("resource", &s.url("/mcp")),
                ("scope", requested),
            ])
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert_eq!(tokens["scope"], WRITE_SCOPES);
        assert_eq!(
            s.tools(tokens["access_token"].as_str().unwrap())
                .await
                .len(),
            8
        );
        let s = s.restart(&db, owner).await;
        let change = AccessChange {
            name: String::new(),
            id: db.mcp.connections(owner).await.unwrap()[0].id,
            version: 0,
            scopes: Scopes::parse("transactions:read").unwrap(),
            ledgers: [ledger].into(),
        };
        assert_eq!(s.save(&change).await, 200);
        for scope in [requested, WRITE_SCOPES, requested, WRITE_SCOPES] {
            tokens = s
                .http
                .post(s.url("/oauth/token"))
                .form(&[
                    ("grant_type", "refresh_token"),
                    ("client_id", client),
                    ("resource", &s.url("/mcp")),
                    ("refresh_token", tokens["refresh_token"].as_str().unwrap()),
                    ("scope", scope),
                ])
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json::<Value>()
                .await
                .unwrap();
            assert_eq!(tokens["scope"], "transactions:read");
            assert_eq!(
                s.tools(tokens["access_token"].as_str().unwrap()).await,
                ["search_transactions"]
            );
        }
    })
    .await;
}

#[tokio::test]
async fn archived_ledgers_can_stay_shared_after_renaming() {
    on_each_database(|db| async move {
        let owner = user(&db, "owner").await;
        let ledger = shared_ledger(&db, owner, "History", "EUR").await.id;
        let s = Server::start(&db, owner).await;
        let token = s.connect(ledger).await;
        db.ledgers.set_archived(owner, ledger, true).await.unwrap();
        assert!(!s
            .call(&token, "list_accounts", json!({"ledger_id":ledger}))
            .await
            .is_null());
        let change = AccessChange {
            name: "My agent".into(),
            id: field(&s.customize(&s.cookie).await, "revoke")
                .parse()
                .unwrap(),
            version: 0,
            scopes: Scopes::read_only(),
            ledgers: [ledger].into(),
        };
        assert_eq!(s.save(&change).await, 200);
        let page = s.customize(&s.cookie).await;
        assert!(page.contains(">History<") && !page.contains("Read only"));
        assert!(!s
            .call(&token, "list_accounts", json!({"ledger_id":ledger}))
            .await
            .is_null());
    })
    .await;
}

#[tokio::test]
async fn concurrent_access_and_role_changes_finish() {
    let Some(pg) = test_support::postgres().await else {
        return;
    };
    let db = &pg.storage;
    let owner = user(db, "owner").await;
    let member = user(db, "member").await;
    let ledger = shared_ledger(db, owner, "Household", "EUR").await.id;
    let invite = db
        .ledgers
        .invite(ledger, owner, member, LedgerRole::Editor)
        .await
        .unwrap();
    db.ledgers
        .respond_invitation(member, invite, true)
        .await
        .unwrap();
    let s = Server::start(db, member).await;
    let _ = s.connect(ledger).await;
    let id = field(&s.customize(&s.cookie).await, "revoke")
        .parse()
        .unwrap();
    for version in 0..50 {
        let role = if version % 2 == 0 {
            LedgerRole::Viewer
        } else {
            LedgerRole::Editor
        };
        let change = AccessChange {
            id,
            version,
            name: "Agent".into(),
            scopes: Scopes::read_only(),
            ledgers: [ledger].into(),
        };
        let (a, b) = tokio::join!(
            db.mcp.update_access(member, s.url("/mcp"), change),
            db.ledgers.set_member_role(ledger, member, role)
        );
        a.unwrap();
        b.unwrap();
    }
}
