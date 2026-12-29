use super::*;
use crate::models::mcp::AccessChange;

impl Server {
    fn edit_access(&self, change: &AccessChange) -> reqwest::RequestBuilder {
        self.http
            .post(self.url("/api/mcp/access"))
            .json(&json!({"change": change}))
    }

    async fn save(&self, change: &AccessChange) -> u16 {
        self.edit_access(change)
            .header("Cookie", &self.cookie)
            .header("Origin", &self.origin)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16()
    }

    async fn tools(&self, token: &str) -> Vec<String> {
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
            id: field(&page, "revoke").parse().unwrap(),
            version: 0,
            scopes: Scopes::all(),
            ledgers: [first, second].into(),
        };
        let other = s.connect(first).await;
        assert_eq!(s.tools(token).await.len(), 5);
        assert_eq!(s.save(&change).await, 200);
        let updated = s.customize(&s.cookie).await;
        assert!(updated.contains("Writes enabled") && updated.contains("manage_accounts"));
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
        change.scopes = Scopes::all();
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
            id: db.mcp.connections(owner).await.unwrap()[0].id,
            version: 0,
            scopes: Scopes::all(),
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
