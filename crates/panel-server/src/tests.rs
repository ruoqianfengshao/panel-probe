#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{header, Request, StatusCode};
    use std::sync::Arc;
    use std::time::Duration;
    use tower::ServiceExt;

    use crate::agent_hub::AgentHub;
    use crate::auth::IpRateLimiter;
    use crate::compiler::{compile_node_sync_config, merge_safe_override};
    use crate::config::AppConfig;
    use crate::crypto::{random_token, sha256_hex, MasterCipher};
    use crate::db::Db;
    use crate::notify::Notifier;
    use crate::routes::build_main_router;
    use crate::subscription::{generate_user_subscription, SubCache};
    use crate::AppState;

    fn test_state() -> AppState {
        let db = Db::open_in_memory().unwrap();
        let data_dir = std::env::temp_dir().join(format!("pp-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(data_dir.join("rules")).unwrap();
        let cfg = AppConfig {
            listen: "127.0.0.1:0".into(),
            admin_listen: None,
            admin_prefix: "/admin".into(),
            db_path: data_dir.join("panel.db"),
            data_dir: data_dir.clone(),
            web_dir: data_dir.join("web"),
            monitor_url: None,
            master_key: [7u8; 32],
            bootstrap_admin_user: "admin".into(),
            bootstrap_admin_pass: Some("AdminPass123!".into()),
        };
        let notifier = Notifier::spawn(db.clone());
        let (ex_tx, _ex_rx) = tokio::sync::mpsc::channel(4);
        let hub = AgentHub::spawn(db.clone(), notifier.clone(), ex_tx);
        AppState {
            config: cfg,
            db,
            cipher: MasterCipher::new([7u8; 32]),
            hub,
            notifier,
            sub_cache: Arc::new(SubCache::default()),
            http: reqwest::Client::new(),
            login_limiter: Arc::new(IpRateLimiter::new(50, Duration::from_secs(60))),
            sub_limiter: Arc::new(IpRateLimiter::new(50, Duration::from_secs(60))),
        }
    }

    #[test]
    fn safe_override_strips_exec_keys() {
        let mut base = serde_json::json!({ "listen_port": 443 });
        let over = serde_json::json!({
            "listen_port": 8443,
            "exec": "/bin/sh",
            "nested": { "command": "rm -rf /", "mtu": 1400 }
        });
        merge_safe_override(&mut base, &over);
        assert_eq!(base["listen_port"], 8443);
        assert!(base.get("exec").is_none());
        assert!(base["nested"].get("command").is_none());
        assert_eq!(base["nested"]["mtu"], 1400);
    }

    #[tokio::test]
    async fn end_to_end_compile_and_subscription_flow() {
        let state = test_state();
        state
            .db
            .ensure_bootstrap_admin("admin", Some("AdminPass123!"))
            .await
            .unwrap();

        // 1. Create a node and an inbound
        let node = state
            .db
            .create_node(
                "node-hk".into(),
                "HK-01".into(),
                "HK".into(),
                "🇭🇰".into(),
                "hk.example.com".into(),
                sha256_hex("agent-secret"),
                None,
                vec!["hk".into()],
                "monthly".into(),
                500,
                "USD".into(),
                None,
                Some(1),
            )
            .await
            .unwrap();

        let kp = crate::acme::generate_reality_keypair();
        state
            .db
            .create_inbound(
                "inb-1".into(),
                node.id.clone(),
                None,
                "vless-443".into(),
                "sing-box".into(),
                "vless-reality".into(),
                443,
                None,
                None,
                serde_json::json!({
                    "server_name": "www.microsoft.com",
                    "private_key": kp.private_key,
                    "public_key": kp.public_key,
                    "short_id": kp.short_id,
                    "flow": "xtls-rprx-vision"
                }),
                serde_json::json!({}),
                "per_user".into(),
                1.0,
                true,
            )
            .await
            .unwrap();

        // 2. Create a member user
        let sub_tok = random_token(24);
        state
            .db
            .create_member(
                "user-1".into(),
                "zhangsan".into(),
                Some("plan-friends-default".into()),
                uuid::Uuid::new_v4().to_string(),
                "pw-12345".into(),
                sub_tok.clone(),
                true,
                None,
                None,
                Some(3),
                String::new(),
            )
            .await
            .unwrap();

        // 3. Compile node config and confirm user is synced into sing-box inbound
        let sync = compile_node_sync_config(
            &state.db,
            &state.cipher,
            "https://ctrl.example.com",
            &node.id,
            "x86_64",
        )
        .await
        .unwrap();
        assert!(sync.configs.contains_key("sing-box"));
        let sb_users = sync.configs["sing-box"]["inbounds"][0]["users"]
            .as_array()
            .unwrap();
        assert!(sb_users.iter().any(|u| u["name"] == "u_user1"));

        // 4. Render Mihomo & sing-box subscriptions
        let user = state.db.get_user("user-1").await.unwrap().unwrap();
        let (yaml, _etag, ct) = generate_user_subscription(
            &state.db,
            &state.sub_cache,
            &user,
            "mihomo",
            "https://sub.example.com",
        )
        .await
        .unwrap();
        assert_eq!(ct, "text/yaml; charset=utf-8");
        assert!(yaml.contains("hk.example.com"));
        assert!(yaml.contains(&kp.public_key));

        // 5. Verify HTTP /s/:token returns Mihomo config with subscription-userinfo header
        let app = build_main_router(state.clone(), true);
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/s/{sub_tok}"))
                    .header(header::USER_AGENT, "Clash-Verge/2.0")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(resp.headers().contains_key("subscription-userinfo"));

        // 6. Verify locking subscription blocks client pull with 403
        state
            .db
            .update_member(
                &user.id,
                user.plan_id,
                false,
                None,
                user.traffic_limit_bytes,
                user.expires_at,
                user.max_concurrent_ips,
                "active",
                "",
            )
            .await
            .unwrap();
        let locked_resp = app
            .oneshot(
                Request::builder()
                    .uri(format!("/s/{sub_tok}"))
                    .header(header::USER_AGENT, "mihomo/1.19")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(locked_resp.status(), StatusCode::FORBIDDEN);
    }
}
