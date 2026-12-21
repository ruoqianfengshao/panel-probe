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
            monitor_db_path: data_dir.join("monitor.db"),
            monitor_themes_dir: data_dir.join("monitor-themes"),
            monitor_site: String::new(),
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
            webauthn: Arc::new(crate::webauthn::WebAuthnState::default()),
            http01_challenges: Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::new())),
            embedded_monitor: None,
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
        assert!(sb_users
            .iter()
            .any(|u| u["name"].as_str().is_some_and(|s| s.starts_with("u_user1@"))));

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
        assert!(resp.headers().contains_key(header::CONTENT_DISPOSITION));
        assert!(resp.headers().contains_key("profile-title"));

        // 5b. Verify sub_title supports {username} and sub_show_userinfo=false omits subscription-userinfo
        state
            .db
            .set_setting("sub_title", serde_json::json!("MySub-{username}"))
            .await
            .unwrap();
        state
            .db
            .set_setting("sub_show_userinfo", serde_json::json!(false))
            .await
            .unwrap();
        let resp_hidden = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/s/{sub_tok}"))
                    .header(header::USER_AGENT, "Shadowrocket/2100")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_hidden.status(), StatusCode::OK);
        assert!(!resp_hidden.headers().contains_key("subscription-userinfo"));
        let cd = resp_hidden
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .unwrap()
            .to_str()
            .unwrap();
        assert_eq!(
            cd,
            "attachment; filename=\"MySub-zhangsan\"; filename*=UTF-8''MySub-zhangsan"
        );

        // 5c. Verify Plan-level overrides System, and User-level overrides Plan
        state
            .db
            .upsert_plan(
                "plan-friends-default".into(),
                "Default".into(),
                10 * 1024 * 1024 * 1024,
                Some(1),
                5,
                vec![],
                vec![],
                None,
                "PlanSub-{username}".into(),
                Some(true),
                None,
            )
            .await
            .unwrap();
        let resp_plan = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/s/{sub_tok}"))
                    .header(header::USER_AGENT, "Shadowrocket/2100")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_plan.status(), StatusCode::OK);
        assert!(resp_plan.headers().contains_key("subscription-userinfo"));
        assert_eq!(
            resp_plan
                .headers()
                .get(header::CONTENT_DISPOSITION)
                .unwrap()
                .to_str()
                .unwrap(),
            "attachment; filename=\"PlanSub-zhangsan\"; filename*=UTF-8''PlanSub-zhangsan"
        );

        state
            .db
            .upsert_user_sub_config(crate::db::models::UserSubConfigRow {
                user_id: user.id.clone(),
                external_source_ids: vec![],
                hidden_inbound_ids: vec![],
                sub_template_id: None,
                sub_title: "UserVIP".into(),
                sub_show_userinfo: Some(false),
                sub_expire_notice: None,
            })
            .await
            .unwrap();
        let resp_user = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/s/{sub_tok}"))
                    .header(header::USER_AGENT, "Shadowrocket/2100")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_user.status(), StatusCode::OK);
        assert!(!resp_user.headers().contains_key("subscription-userinfo"));
        assert_eq!(
            resp_user
                .headers()
                .get(header::CONTENT_DISPOSITION)
                .unwrap()
                .to_str()
                .unwrap(),
            "attachment; filename=\"UserVIP\"; filename*=UTF-8''UserVIP"
        );

        // Restore defaults for subsequent assertions
        state
            .db
            .upsert_user_sub_config(crate::db::models::UserSubConfigRow {
                user_id: user.id.clone(),
                external_source_ids: vec![],
                hidden_inbound_ids: vec![],
                sub_template_id: None,
                sub_title: String::new(),
                sub_show_userinfo: None,
                sub_expire_notice: None,
            })
            .await
            .unwrap();
        state
            .db
            .upsert_plan(
                "plan-friends-default".into(),
                "Default".into(),
                10 * 1024 * 1024 * 1024,
                Some(1),
                5,
                vec![],
                vec![],
                None,
                String::new(),
                None,
                None,
            )
            .await
            .unwrap();

        // 5d. Verify near-expiry (within default 15 days) prepends notice node & exhausted user returns notice-only when enabled
        let near_exp = chrono::Utc::now().timestamp() + 5 * 86400;
        state
            .db
            .update_member(
                &user.id,
                user.plan_id.clone(),
                true,
                None,
                user.traffic_limit_bytes,
                Some(near_exp),
                user.max_concurrent_ips,
                "active",
                "",
            )
            .await
            .unwrap();
        let resp_exp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/s/{sub_tok}"))
                    .header(header::USER_AGENT, "Shadowrocket/2100")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_exp.status(), StatusCode::OK);
        let exp_b64 = axum::body::to_bytes(resp_exp.into_body(), 1024 * 1024).await.unwrap();
        let exp_plain = String::from_utf8(
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &exp_b64).unwrap(),
        )
        .unwrap();
        assert!(exp_plain.contains("%E5%A5%97%E9%A4%90%E5%B0%86%E4%BA%8E")); // "套餐将于"
        assert!(exp_plain.contains("hk.example.com"));

        // Claim expiring users for notice should return zhangsan once, and not twice
        let claimed = state.db.claim_expiring_users_for_notice(15).await.unwrap();
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].0, "zhangsan");
        let claimed_again = state.db.claim_expiring_users_for_notice(15).await.unwrap();
        assert!(claimed_again.is_empty());

        // Mark user exhausted: with sub_expire_notice=true returns 200 notice-only; with false returns 403
        state
            .db
            .update_member(
                &user.id,
                user.plan_id.clone(),
                true,
                None,
                user.traffic_limit_bytes,
                Some(near_exp),
                user.max_concurrent_ips,
                "exhausted",
                "",
            )
            .await
            .unwrap();
        let resp_exh = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/s/{sub_tok}"))
                    .header(header::USER_AGENT, "Shadowrocket/2100")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_exh.status(), StatusCode::OK);
        let exh_b64 = axum::body::to_bytes(resp_exh.into_body(), 1024 * 1024).await.unwrap();
        let exh_plain = String::from_utf8(
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &exh_b64).unwrap(),
        )
        .unwrap();
        assert!(exh_plain.contains("127.0.0.1:65535"));
        assert!(!exh_plain.contains("hk.example.com"));

        state
            .db
            .set_setting("sub_expire_notice", serde_json::json!(false))
            .await
            .unwrap();
        let resp_exh_off = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/s/{sub_tok}"))
                    .header(header::USER_AGENT, "Shadowrocket/2100")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_exh_off.status(), StatusCode::FORBIDDEN);

        // Restore active state and default sub_expire_notice
        state
            .db
            .set_setting("sub_expire_notice", serde_json::json!(true))
            .await
            .unwrap();
        state
            .db
            .update_member(
                &user.id,
                user.plan_id.clone(),
                true,
                None,
                user.traffic_limit_bytes,
                user.expires_at,
                user.max_concurrent_ips,
                "active",
                "",
            )
            .await
            .unwrap();
        // Restore defaults for subsequent assertions
        state
            .db
            .set_setting("sub_title", serde_json::json!(""))
            .await
            .unwrap();
        state
            .db
            .set_setting("sub_show_userinfo", serde_json::json!(true))
            .await
            .unwrap();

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

    #[tokio::test]
    async fn extended_protocols_subscriptions_ip_audit_and_federation_flow() {
        let state = test_state();
        state
            .db
            .ensure_bootstrap_admin("admin", Some("AdminPass123!"))
            .await
            .unwrap();

        let node = state
            .db
            .create_node(
                "node-jp".into(),
                "JP-Edge".into(),
                "JP".into(),
                "🇯🇵".into(),
                "jp.example.com".into(),
                sha256_hex("jp-secret"),
                None,
                vec!["jp".into()],
                "monthly".into(),
                800,
                "USD".into(),
                None,
                Some(1),
            )
            .await
            .unwrap();

        // Inbounds across sing-box (shadowtls, naive, hy2 port-hop), xray (vless-xhttp), and mieru
        state
            .db
            .create_inbound(
                "inb-stls".into(),
                node.id.clone(),
                None,
                "stls-8443".into(),
                "sing-box".into(),
                "shadowtls".into(),
                8443,
                None,
                None,
                serde_json::json!({ "handshake_server": "www.icloud.com", "handshake_port": 443 }),
                serde_json::json!({}),
                "per_user".into(),
                1.0,
                true,
            )
            .await
            .unwrap();
        state
            .db
            .create_inbound(
                "inb-naive".into(),
                node.id.clone(),
                None,
                "naive-444".into(),
                "sing-box".into(),
                "naive".into(),
                444,
                None,
                None,
                serde_json::json!({ "server_name": "jp.example.com" }),
                serde_json::json!({}),
                "per_user".into(),
                1.0,
                true,
            )
            .await
            .unwrap();
        state
            .db
            .create_inbound(
                "inb-hy2".into(),
                node.id.clone(),
                None,
                "hy2-20000".into(),
                "sing-box".into(),
                "hy2".into(),
                20000,
                None,
                None,
                serde_json::json!({ "port_range": "20001-20500", "obfs_password": "obfs-secret" }),
                serde_json::json!({}),
                "per_user".into(),
                1.0,
                true,
            )
            .await
            .unwrap();
        state
            .db
            .create_inbound(
                "inb-xhttp".into(),
                node.id.clone(),
                None,
                "xhttp-9443".into(),
                "xray".into(),
                "vless-xhttp".into(),
                9443,
                None,
                None,
                serde_json::json!({ "xhttp_path": "/api-v2", "xhttp_mode": "auto", "server_name": "jp.example.com" }),
                serde_json::json!({}),
                "per_user".into(),
                1.0,
                true,
            )
            .await
            .unwrap();
        state
            .db
            .create_inbound(
                "inb-mieru".into(),
                node.id.clone(),
                None,
                "mieru-6000".into(),
                "mieru".into(),
                "mieru".into(),
                6000,
                None,
                None,
                serde_json::json!({ "transport": "TCP", "mtu": 1400, "multiplexing": "MULTIPLEXING_LOW" }),
                serde_json::json!({}),
                "per_user".into(),
                1.0,
                true,
            )
            .await
            .unwrap();
        state
            .db
            .upsert_sni_mux_rule(
                "mux-1".into(),
                node.id.clone(),
                443,
                "*.example.com".into(),
                "127.0.0.1".into(),
                8443,
                false,
                true,
            )
            .await
            .unwrap();

        let sub_tok = random_token(24);
        state
            .db
            .create_member(
                "user-ext".into(),
                "lisi".into(),
                Some("plan-friends-default".into()),
                uuid::Uuid::new_v4().to_string(),
                "pw-ext".into(),
                sub_tok.clone(),
                true,
                None,
                None,
                Some(3),
                String::new(),
            )
            .await
            .unwrap();
        // Limit 24h subscription pull IPs to 1
        state
            .db
            .update_member_extended("user-ext", Some("VIP".into()), None, Some(true), None, Some(1), None, None, None)
            .await
            .unwrap();

        // 1. Verify kernel configs & SNI mux rules compile cleanly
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
        assert!(sync.configs.contains_key("xray"));
        assert!(sync.configs.contains_key("mieru"));
        assert_eq!(sync.sni_mux_rules.len(), 1);
        assert_eq!(sync.sni_mux_rules[0].sni_pattern, "*.example.com");

        // 2. Verify Loon / Quantumult X / Stash subscription outputs
        let user = state.db.get_user("user-ext").await.unwrap().unwrap();
        let (loon, _, loon_ct) = generate_user_subscription(&state.db, &state.sub_cache, &user, "loon", "https://sub.example.com").await.unwrap();
        assert!(loon_ct.contains("text/plain"));
        assert!(loon.contains("[Proxy]"));
        assert!(loon.contains("Hysteria2"));

        let (quanx, _, quanx_ct) = generate_user_subscription(&state.db, &state.sub_cache, &user, "quanx", "https://sub.example.com").await.unwrap();
        assert!(quanx_ct.contains("text/plain"));
        assert!(quanx.contains("[server_local]"));

        let (stash, _, stash_ct) = generate_user_subscription(&state.db, &state.sub_cache, &user, "stash", "https://sub.example.com").await.unwrap();
        assert!(stash_ct.contains("text/yaml"));
        assert!(stash.contains("proxies:"));

        // 3. Verify 24h pull IP cap on /s/:token
        let app = build_main_router(state.clone(), true);
        let first_pull = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/s/{sub_tok}?client=loon"))
                    .header("x-forwarded-for", "1.2.3.4")
                    .header(header::USER_AGENT, "Loon/3.2")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(first_pull.status(), StatusCode::OK);

        let second_ip_blocked = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/s/{sub_tok}?client=loon"))
                    .header("x-forwarded-for", "5.6.7.8")
                    .header(header::USER_AGENT, "Loon/3.2")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(second_ip_blocked.status(), StatusCode::FORBIDDEN);
        let logs = state.db.list_sub_pull_logs(Some("user-ext"), 10).await.unwrap();
        assert!(!logs.is_empty());

        // 4. Verify temp_pause auto-resumes via lifecycle sweep
        state.db.set_temp_paused_until("user-ext", chrono::Utc::now().timestamp() - 5).await.unwrap();
        assert_eq!(state.db.get_user("user-ext").await.unwrap().unwrap().status, "temp_paused");
        state.db.run_user_lifecycle_sweep().await.unwrap();
        assert_eq!(state.db.get_user("user-ext").await.unwrap().unwrap().status, "active");

        // 5. Verify federation outbound share auth + node exposure
        let fed_token = "fed-secret-token";
        state
            .db
            .upsert_federation_share(
                "fed-1".into(),
                "Partner".into(),
                "outbound".into(),
                String::new(),
                sha256_hex(fed_token),
                String::new(),
                vec![node.id.clone()],
                0,
                true,
                String::new(),
            )
            .await
            .unwrap();
        let unauth_fed = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/federation/v1/nodes")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth_fed.status(), StatusCode::UNAUTHORIZED);

        let auth_fed = app
            .oneshot(
                Request::builder()
                    .uri("/api/federation/v1/nodes")
                    .header(header::AUTHORIZATION, format!("Bearer {fed_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(auth_fed.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn backup_encrypt_sub_alias_egern_surfboard_and_prober_flow() {
        let state = test_state();
        state
            .db
            .ensure_bootstrap_admin("admin", Some("AdminPass123!"))
            .await
            .unwrap();

        let sub_tok = random_token(24);
        state
            .db
            .create_member(
                "user-alias".into(),
                "alice".into(),
                Some("plan-friends-default".into()),
                uuid::Uuid::new_v4().to_string(),
                "pw-alice".into(),
                sub_tok.clone(),
                true,
                None,
                None,
                Some(3),
                String::new(),
            )
            .await
            .unwrap();
        state
            .db
            .update_user_alias_and_speed("user-alias", "alice-vip".into(), 100)
            .await
            .unwrap();

        // External source with 1 alive node and 1 dead node
        state
            .db
            .upsert_external_source(
                "ext-1".into(),
                "ExtSource".into(),
                "manual_links".into(),
                String::new(),
                String::new(),
                60,
                String::new(),
                String::new(),
                String::new(),
                true,
            )
            .await
            .unwrap();
        state
            .db
            .update_external_source_cache(
                "ext-1",
                serde_json::json!([
                    {
                        "name": "Ext-Alive",
                        "protocol": "trojan",
                        "server": "1.1.1.1",
                        "port": 443,
                        "password": "pw1",
                        "extra": { "alive": true, "latency_ms": 20 }
                    },
                    {
                        "name": "Ext-Dead",
                        "protocol": "trojan",
                        "server": "2.2.2.2",
                        "port": 443,
                        "password": "pw2",
                        "extra": { "alive": false, "latency_ms": 0 }
                    }
                ]),
                "",
            )
            .await
            .unwrap();

        // Enable sub_filter_offline and ensure dead external node is excluded
        state
            .db
            .set_setting("sub_filter_offline", serde_json::json!(true))
            .await
            .unwrap();

        let user = state.db.get_user_by_sub_token("alice-vip").await.unwrap().unwrap();
        assert_eq!(user.id, "user-alias");
        assert_eq!(user.speed_limit_mbps, 100);

        let (egern, _, egern_ct) = generate_user_subscription(
            &state.db,
            &state.sub_cache,
            &user,
            "egern",
            "https://sub.example.com",
        )
        .await
        .unwrap();
        assert!(egern_ct.contains("text/yaml"));
        assert!(egern.contains("Ext-Alive"));
        assert!(!egern.contains("Ext-Dead"));

        let (surfboard, _, sb_ct) = generate_user_subscription(
            &state.db,
            &state.sub_cache,
            &user,
            "surfboard",
            "https://sub.example.com",
        )
        .await
        .unwrap();
        assert!(sb_ct.contains("text/plain"));
        assert!(surfboard.contains("[Proxy]"));
        assert!(surfboard.contains("Ext-Alive"));

        // Verify short alias /s/alice-vip returns 200 OK
        let app = build_main_router(state.clone(), true);
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/s/alice-vip?client=egern")
                    .header(header::USER_AGENT, "Egern/1.0")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // Verify JSON backup export/import + ChaCha20-Poly1305 passphrase roundtrip
        let exported = crate::backup::export_json_backup(&state.db, &[]).await.unwrap();
        let encrypted = crate::backup::encrypt_json_with_passphrase("super-secret", &exported).unwrap();
        assert!(crate::backup::decrypt_json_with_passphrase("wrong-key", &encrypted).is_err());
        let decrypted = crate::backup::decrypt_json_with_passphrase("super-secret", &encrypted).unwrap();
        let sum = crate::backup::import_json_backup(&state.db, &decrypted, &["users".into(), "plans".into()])
            .await
            .unwrap();
        assert_eq!(sum.users_imported, 1);

        // Verify probe latency logs & blocked IPs persistence
        state
            .db
            .insert_probe_latency_log(
                "custom".into(),
                "cf".into(),
                "node-1".into(),
                "1.1.1.1:443".into(),
                true,
                18,
                String::new(),
            )
            .await
            .unwrap();
        let logs = state.db.list_probe_latency_logs(Some("node-1"), None, 10).await.unwrap();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].rtt_ms, 18);

        let blocked = state.db.toggle_blocked_user_ip("user-alias", "9.9.9.9".into(), true).await.unwrap();
        assert_eq!(blocked, vec!["9.9.9.9".to_string()]);

        // Verify bootstrap admin login + session verification end-to-end
        let login_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/admin/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "username": "admin", "password": "AdminPass123!" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(login_resp.status(), StatusCode::OK);
        let set_cookie = login_resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let me_resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/admin/auth/me")
                    .header(header::COOKIE, set_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(me_resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn closed_loop_security_billing_blocking_and_rendering() {
        let state = test_state();
        state
            .db
            .ensure_bootstrap_admin("admin", Some("AdminPass123!"))
            .await
            .unwrap();

        // 1. Create active user + bind GitHub + Passkey, then disable and verify lookup rejects
        let tok = random_token(24);
        state
            .db
            .create_member(
                "u-sec".into(),
                "secuser".into(),
                Some("plan-friends-default".into()),
                uuid::Uuid::new_v4().to_string(),
                "pw-sec".into(),
                tok.clone(),
                true,
                None,
                None,
                Some(2),
                String::new(),
            )
            .await
            .unwrap();
        state.db.link_github_id("u-sec", Some("gh-999".into())).await.unwrap();
        state
            .db
            .create_passkey(
                "pk-1".into(),
                "u-sec".into(),
                "cred-1".into(),
                "x".into(),
                "y".into(),
                "Mac".into(),
            )
            .await
            .unwrap();
        assert!(state.db.find_user_by_github_id("gh-999").await.unwrap().is_some());
        assert!(state.db.get_passkey_by_credential_id("cred-1").await.unwrap().is_some());

        // Block an IP and test /s/:token rejection
        state.db.toggle_blocked_user_ip("u-sec", "8.8.8.8".into(), true).await.unwrap();
        let app = build_main_router(state.clone(), true);
        let blocked_sub = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/s/{tok}?client=clash"))
                    .header("x-forwarded-for", "8.8.8.8")
                    .header(header::USER_AGENT, "ClashMetaForAndroid/2.9")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(blocked_sub.status(), StatusCode::FORBIDDEN);

        // 2. Multiplier + Blocked IP sync payload verification
        let node_id = "node-loop".to_string();
        state
            .db
            .create_node(
                node_id.clone(),
                "LoopNode".into(),
                "JP".into(),
                "🇯🇵".into(),
                "jp.example.com".into(),
                "hash-loop".into(),
                None,
                vec![],
                "monthly".into(),
                0,
                "USD".into(),
                None,
                None,
            )
            .await
            .unwrap();
        state
            .db
            .create_inbound(
                "inb-mult".into(),
                node_id.clone(),
                None,
                "vless-25x".into(),
                "sing-box".into(),
                "vless-ws".into(),
                8443,
                None,
                None,
                serde_json::json!({ "path": "/ws" }),
                serde_json::json!({}),
                "kernel".into(),
                2.5,
                true,
            )
            .await
            .unwrap();

        let sync = crate::compiler::compile_node_sync_config(
            &state.db,
            &state.cipher,
            "wss://panel.example.com/",
            &node_id,
            "amd64",
        )
        .await
        .unwrap();
        let utag = shared_proto::kernel_user_tag("u-sec");
        assert_eq!(sync.blocked_user_ips.get(&utag).unwrap(), &vec!["8.8.8.8".to_string()]);
        let sb_cfg = sync.configs.get("sing-box").unwrap();
        let rules = sb_cfg["route"]["rules"].as_array().unwrap();
        assert!(rules.iter().any(|r| r["outbound"] == "block" && r["source_ip_cidr"] == serde_json::json!(["8.8.8.8"])));
        assert!(sync.kernels.iter().all(|k| k.download_url.starts_with("https://panel.example.com/assets/kernels/")));

        let outcome = state
            .db
            .apply_traffic_batch(vec![crate::db::stats::TrafficDelta {
                node_id: node_id.clone(),
                inbound_id: "inb-mult".into(),
                user_tag: utag,
                up_bytes: 100,
                down_bytes: 100,
            }])
            .await
            .unwrap();
        assert!(!outcome.disabled_forwards);
        let u_after = state.db.get_user("u-sec").await.unwrap().unwrap();
        assert_eq!(u_after.traffic_used_up, 250);
        assert_eq!(u_after.traffic_used_down, 250);

        // 3. Unsupported protocol rendering guard (mieru must not emit {} in Clash or fake vmess in sing-box)
        state
            .db
            .create_inbound(
                "inb-mieru".into(),
                node_id,
                None,
                "mieru-1".into(),
                "mieru".into(),
                "mieru".into(),
                9443,
                None,
                None,
                serde_json::json!({}),
                serde_json::json!({}),
                "kernel".into(),
                1.0,
                true,
            )
            .await
            .unwrap();
        let (clash_body, _, _) = generate_user_subscription(
            &state.db,
            &state.sub_cache,
            &u_after,
            "clash",
            "https://sub.example.com",
        )
        .await
        .unwrap();
        assert!(!clash_body.contains("mieru-1"));
        assert!(clash_body.contains("vless-25x"));
        let (sb_body, _, _) = generate_user_subscription(
            &state.db,
            &state.sub_cache,
            &u_after,
            "singbox",
            "https://sub.example.com",
        )
        .await
        .unwrap();
        let sb_val: serde_json::Value = serde_json::from_str(&sb_body).unwrap();
        let ob_tags: Vec<&str> = sb_val["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|o| o["tag"].as_str())
            .collect();
        assert!(!ob_tags.iter().any(|t| t.contains("mieru-1")));

        // 4. Disabled user rejected across GitHub, Passkey, and Subscription pull
        state.db.disable_user("u-sec").await.unwrap();
        assert!(state.db.find_user_by_github_id("gh-999").await.unwrap().is_none());
        assert!(state.db.get_passkey_by_credential_id("cred-1").await.unwrap().is_none());
        let dis_sub = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/s/{tok}?client=clash"))
                    .header(header::USER_AGENT, "ClashMetaForAndroid/2.9")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dis_sub.status(), StatusCode::FORBIDDEN);

        // 5. Secret settings masking & stripping from JSON backup
        state
            .db
            .set_setting("gist_token", serde_json::json!("ghp_secret123"))
            .await
            .unwrap();
        state
            .db
            .set_setting("gist_passphrase", serde_json::json!("my-secret-pass"))
            .await
            .unwrap();
        let exported = crate::backup::export_json_backup(&state.db, &["settings".into()])
            .await
            .unwrap();
        assert!(exported["settings"].get("gist_token").is_none());
        assert!(exported["settings"].get("gist_passphrase").is_none());

        let login_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/admin/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "username": "admin", "password": "AdminPass123!" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let cookie = login_resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let settings_resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/admin/settings")
                    .header(header::COOKIE, cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(settings_resp.status(), StatusCode::OK);
        let body_bytes = axum::body::to_bytes(settings_resp.into_body(), 1024 * 1024).await.unwrap();
        let s_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
        assert_eq!(s_json["gist_token"], crate::backup::SECRET_MASK);
        assert!(s_json.get("gist_passphrase").is_none());
    }

    #[tokio::test]
    async fn monitor_probe_node_sync_creates_and_updates_idempotently() {
        let state = test_state();
        state
            .db
            .ensure_bootstrap_admin("admin", Some("AdminPass123!"))
            .await
            .unwrap();
        state
            .db
            .set_setting("fetch_allow_local", serde_json::json!(true))
            .await
            .unwrap();

        // Spawn mock Monitor-Probe server
        let mock_app = axum::Router::new()
            .route(
                "/api/auth/login",
                axum::routing::post(|| async {
                    (
                        [(
                            axum::http::header::SET_COOKIE,
                            "mon_session=ok; Path=/; HttpOnly",
                        )],
                        axum::Json(serde_json::json!({ "ok": true })),
                    )
                }),
            )
            .route(
                "/api/nodes",
                axum::routing::get(|| async {
                    axum::Json(serde_json::json!({
                        "admin": true,
                        "nodes": [
                            {
                                "id": 11,
                                "name": "Tokyo-Light",
                                "country": "JP",
                                "ipv4": "43.130.250.184",
                                "group": "JP-Nodes",
                                "billing_cycle": "monthly",
                                "price": 5.5,
                                "currency": "USD",
                                "expires_at": "2027-01-15",
                                "traffic_reset_day": 15,
                                "online": true
                            }
                        ]
                    }))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, mock_app).await;
        });

        let app = build_main_router(state.clone(), true);
        let login_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/admin/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "username": "admin", "password": "AdminPass123!" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let cookie = login_resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();

        // 1st sync -> creates 1 node with JP flag, ipv4 host, price 550 cents, probe_node_id "11"
        let sync_url = format!("http://{addr}");
        let res1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/admin/nodes/sync-probe")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "probe_url": sync_url,
                            "password": "probe-pass",
                            "auto_sync": true,
                            "save_settings": true
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res1.status(), StatusCode::OK);
        let body1: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(res1.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(body1["created_count"], 1);
        assert_eq!(body1["updated_count"], 0);

        let nodes = state.db.list_nodes().await.unwrap();
        assert_eq!(nodes.len(), 1);
        let n = &nodes[0];
        assert_eq!(n.name, "Tokyo-Light");
        assert_eq!(n.region_code, "JP");
        assert_eq!(n.flag_emoji, "🇯🇵");
        assert_eq!(n.public_host, "43.130.250.184");
        assert_eq!(n.probe_node_id.as_deref(), Some("11"));
        assert_eq!(n.price_cents, 550);
        assert_eq!(n.traffic_reset_day, Some(15));

        // Simulate admin customizing public_host to domain; 2nd sync must update idempotently & preserve domain
        state
            .db
            .update_node(
                &n.id,
                &n.name,
                &n.region_code,
                &n.flag_emoji,
                "jp.example.com",
                n.probe_node_id.clone(),
                n.tags.clone(),
                &n.billing_cycle,
                n.price_cents,
                &n.currency,
                n.expires_at,
                n.traffic_reset_day,
            )
            .await
            .unwrap();

        let res2 = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/admin/nodes/sync-probe")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::json!({ "save_settings": false }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res2.status(), StatusCode::OK);
        let body2: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(res2.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(body2["created_count"], 0);
        assert_eq!(body2["updated_count"], 1);

        let after = state.db.get_node(&n.id).await.unwrap().unwrap();
        assert_eq!(after.public_host, "jp.example.com");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn embedded_monitor_initializes_fresh_and_handles_themes_and_nodes() {
        let mut state = test_state();
        state
            .db
            .ensure_bootstrap_admin("admin", Some("AdminPass123!"))
            .await
            .unwrap();
        let em = monitor_embed::EmbeddedMonitor::start(
            &state.config.monitor_db_path,
            &state.config.monitor_themes_dir,
            "",
        )
        .unwrap();
        state.embedded_monitor = Some(Arc::new(em));

        let app = build_main_router(state.clone(), true);
        let login_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/admin/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "username": "admin", "password": "AdminPass123!" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let cookie = login_resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();

        // 1. Fresh embedded monitor starts with public_page enabled and theme list populated
        let ps_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/admin/probe/settings")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ps_resp.status(), StatusCode::OK);
        let ps_json: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(ps_resp.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(ps_json["embedded"], true);
        assert_eq!(ps_json["public_page"], true);

        let th_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/admin/probe/themes")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(th_resp.status(), StatusCode::OK);
        let th_json: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(th_resp.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        let themes = th_json["themes"].as_array().unwrap();
        assert!(!themes.is_empty());
        let first_short = themes[0]["short"].as_str().unwrap().to_string();

        // Save theme config overrides in monitor.db without touching panel.db
        let cfg_put = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/api/admin/probe/themes/{first_short}/config"))
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::json!({ "custom_accent": "#10b981" }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cfg_put.status(), StatusCode::NO_CONTENT);

        let cfg_get = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/admin/probe/themes/{first_short}/config"))
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let cfg_json: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(cfg_get.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(cfg_json["custom_accent"], "#10b981");

        // 2. Creating a node in panel-probe auto-provisions monitor.db node and emits --probe-token
        let create_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/admin/nodes")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "name": "Fresh-Node-1",
                            "public_host": "1.2.3.4"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_resp.status(), StatusCode::OK);
        let created_json: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(create_resp.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert!(created_json["probe_token"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(created_json["install_command"]
            .as_str()
            .unwrap()
            .contains("--probe-token"));
        assert!(created_json["node"]["probe_node_id"].as_str().is_some());

        // 3. /status and /status/ both respond 200 with rewritten /status/ paths & history shim
        for uri in ["/status", "/status/"] {
            let st = app
                .clone()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(st.status(), StatusCode::OK, "uri {uri} failed");
            let html = String::from_utf8(
                axum::body::to_bytes(st.into_body(), 1024 * 1024)
                    .await
                    .unwrap()
                    .to_vec(),
            )
            .unwrap();
            assert!(html.contains("var P='/status'"), "missing history shim on {uri}");
        }

        // 4. Setting public_page = off blocks anonymous /status/api/nodes, but Panel-Probe admin session bridges automatically!
        let off_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/admin/probe/settings")
                    .header(header::COOKIE, &cookie)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::json!({ "public_page": false }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(off_resp.status(), StatusCode::OK);

        let anon_nodes = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/status/api/nodes")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(anon_nodes.status(), StatusCode::UNAUTHORIZED);

        let bridged_me = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/status/api/me")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bridged_me.status(), StatusCode::OK);
        let me_json: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(bridged_me.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(me_json["authed"], true);
        assert_eq!(me_json["public_page"], false);

        let bridged_nodes = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/status/api/nodes")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bridged_nodes.status(), StatusCode::OK);

        // 5. /status/admin requires Panel-Probe session and serves /status/admin/* without status-page history shim
        let anon_admin = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/status/admin")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(anon_admin.status().is_redirection());
        assert_eq!(anon_admin.headers().get(header::LOCATION).unwrap(), "/");

        let authed_admin = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/status/admin/nodes")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(!authed_admin.status().is_redirection());
        // `vendor/monitor-server/web-admin/dist` is built in release CI (`build-linux`) and may
        // be absent in test-only environments (`check-and-test`); validate HTML when present.
        if authed_admin.status() == StatusCode::OK {
            let admin_html = String::from_utf8(
                axum::body::to_bytes(authed_admin.into_body(), 1024 * 1024)
                    .await
                    .unwrap()
                    .to_vec(),
            )
            .unwrap();
            assert!(admin_html.contains("/status/r2/admin/assets/"));
            assert!(!admin_html.contains("var P='/status'"));
        } else {
            assert_eq!(authed_admin.status(), StatusCode::NOT_FOUND);
        }

        // 6. Embedded hub reports upstream monitor-server version ("1.6.0") rather than workspace "0.1.0",
        //    and normalizes `1.3.0+node-agent-*` reported versions to `"1.3.0"`.
        let hub = state.embedded_monitor.as_ref().unwrap();
        {
            let mut rel = hub.app.releases.lock().unwrap();
            rel.read_at = chrono::Utc::now().timestamp();
            rel.hub = "1.6.0".to_string();
            rel.agent = "1.3.0".to_string();
        }
        let probe_nid: i64 = created_json["node"]["probe_node_id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        hub.app
            .db
            .save_facts(
                probe_nid,
                &serde_json::json!({ "agent_version": "1.3.0+node-agent-0.1.0" }),
                "1.2.3.4",
                "1.2.3.4",
            )
            .unwrap();
        monitor_embed::api::invalidate_snapshot(&hub.app);

        let ver_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/status/api/version")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ver_resp.status(), StatusCode::OK);
        let ver_json: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(ver_resp.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(ver_json["hub"], "1.6.0");

        let nodes_after = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/status/api/nodes")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(nodes_after.status(), StatusCode::OK);
        let nodes_after_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(nodes_after.into_body(), 1024 * 1024).await.unwrap(),
        )
        .unwrap();
        assert_eq!(nodes_after_json["nodes"][0]["agent_version"], "1.3.0");
    }

    #[test]
    fn http_https_and_authenticated_socks_outbound_compile() {
        fn outbound(tag: &str, kind: &str, port: u64) -> crate::db::models::NodeOutboundRow {
            crate::db::models::NodeOutboundRow {
                id: format!("ob-{tag}"),
                node_id: "node-1".into(),
                tag: tag.into(),
                outbound_type: kind.into(),
                settings: serde_json::json!({
                    "server": "proxy.example.com",
                    "port": port,
                    "username": "user",
                    "password": "pass",
                    "sni": "proxy.example.com",
                    "skip_cert_verify": true,
                    "pinned_peer_cert_sha256": "0000000000000000000000000000000000000000000000000000000000000000"
                }),
                routing_rules: serde_json::json!([]),
                enabled: true,
                created_at: 0,
            }
        }

        let http = outbound("home-http", "http", 8080);
        let https = outbound("home-https", "https", 443);
        let socks = outbound("home-socks", "socks", 1080);
        let outbounds = [&http, &https, &socks];

        let sb = crate::compiler::singbox::compile_singbox_config(
            &[],
            &outbounds,
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
            &std::collections::BTreeMap::new(),
            10085,
        );
        let sb_http = sb["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["tag"] == "home-http")
            .unwrap();
        assert_eq!(sb_http["type"], "http");
        assert_eq!(sb_http["server"], "proxy.example.com");
        assert_eq!(sb_http["username"], "user");
        assert_eq!(sb_http["password"], "pass");
        assert!(sb_http.get("tls").is_none());

        let sb_https = sb["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["tag"] == "home-https")
            .unwrap();
        assert_eq!(sb_https["type"], "http");
        assert_eq!(sb_https["tls"]["enabled"], true);
        assert_eq!(sb_https["tls"]["server_name"], "proxy.example.com");
        assert_eq!(sb_https["tls"]["insecure"], true);

        let xray = crate::compiler::xray::compile_xray_config(
            &[],
            &outbounds,
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
            10086,
        );
        let xray_http = xray["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["tag"] == "home-http")
            .unwrap();
        assert_eq!(xray_http["protocol"], "http");
        assert_eq!(
            xray_http["settings"]["servers"][0]["address"],
            "proxy.example.com"
        );
        assert_eq!(xray_http["settings"]["servers"][0]["users"][0]["user"], "user");
        assert_eq!(xray_http["settings"]["servers"][0]["users"][0]["pass"], "pass");
        assert!(xray_http.get("streamSettings").is_none());

        let xray_https = xray["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["tag"] == "home-https")
            .unwrap();
        assert_eq!(xray_https["protocol"], "http");
        assert_eq!(xray_https["streamSettings"]["security"], "tls");
        assert_eq!(
            xray_https["streamSettings"]["tlsSettings"]["serverName"],
            "proxy.example.com"
        );
        assert_eq!(
            xray_https["streamSettings"]["tlsSettings"]["pinnedPeerCertSha256"],
            "0000000000000000000000000000000000000000000000000000000000000000"
        );

        let xray_socks = xray["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["tag"] == "home-socks")
            .unwrap();
        assert_eq!(xray_socks["protocol"], "socks");
        assert_eq!(xray_socks["settings"]["servers"][0]["users"][0]["user"], "user");
        assert_eq!(xray_socks["settings"]["servers"][0]["users"][0]["pass"], "pass");
    }

    #[test]
    fn wireguard_outbound_and_xray_rule_translation_compile() {
        let wg = crate::db::models::NodeOutboundRow {
            id: "ob-wg".into(),
            node_id: "node-1".into(),
            tag: "ur-wg".into(),
            outbound_type: "wireguard".into(),
            settings: serde_json::json!({
                "server": "wg.ur.network",
                "port": 51820,
                "private_key": "PRIVKEY=",
                "peer_public_key": "PUBKEY=",
                "preshared_key": "PSK=",
                "local_address": ["10.0.0.2/32"],
                "mtu": 1280
            }),
            routing_rules: serde_json::json!([
                { "domain_suffix": ["openai.com"], "geosite": ["netflix"] },
                { "ip_cidr": ["0.0.0.0/0"] }
            ]),
            enabled: true,
            created_at: 0,
        };
        let outbounds = [&wg];

        let sb = crate::compiler::singbox::compile_singbox_config(
            &[],
            &outbounds,
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
            &std::collections::BTreeMap::new(),
            10085,
        );
        let sb_wg = sb["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["tag"] == "ur-wg")
            .unwrap();
        assert_eq!(sb_wg["type"], "wireguard");
        assert_eq!(sb_wg["server"], "wg.ur.network");
        assert_eq!(sb_wg["server_port"], 51820);
        assert_eq!(sb_wg["peer_public_key"], "PUBKEY=");
        assert_eq!(sb_wg["pre_shared_key"], "PSK=");
        assert_eq!(sb_wg["mtu"], 1280);

        let xray = crate::compiler::xray::compile_xray_config(
            &[],
            &outbounds,
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
            10086,
        );
        let xray_wg = xray["outbounds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["tag"] == "ur-wg")
            .unwrap();
        assert_eq!(xray_wg["protocol"], "wireguard");
        assert_eq!(xray_wg["settings"]["secretKey"], "PRIVKEY=");
        assert_eq!(xray_wg["settings"]["peers"][0]["publicKey"], "PUBKEY=");
        assert_eq!(xray_wg["settings"]["peers"][0]["endpoint"], "wg.ur.network:51820");
        assert_eq!(xray_wg["settings"]["peers"][0]["preSharedKey"], "PSK=");
        assert_eq!(xray_wg["settings"]["mtu"], 1280);

        let rules = xray["routing"]["rules"].as_array().unwrap();
        let domain_rule = rules.iter().find(|r| r["outboundTag"] == "ur-wg" && r.get("domain").is_some()).unwrap();
        assert_eq!(domain_rule["domain"], serde_json::json!(["domain:openai.com", "geosite:netflix"]));
        let ip_rule = rules.iter().find(|r| r["outboundTag"] == "ur-wg" && r.get("ip").is_some()).unwrap();
        assert_eq!(ip_rule["ip"], serde_json::json!(["0.0.0.0/0"]));
    }

    #[test]
    fn renders_http_https_socks5_and_wireguard_subscriptions() {
        let nodes = crate::subscription::parser::parse_external_content(
            "https://u1:p1@proxy.ur.network:443?sni=proxy.ur.network#UR-HTTPS\n\
             socks5://u2:p2@socks.ur.network:1080#UR-SOCKS5",
        );
        assert_eq!(nodes.len(), 2);

        let (mihomo, _) = crate::subscription::render::render_subscription("mihomo", &nodes, None, &[], "");
        assert!(mihomo.contains("type: http"));
        assert!(mihomo.contains("tls: true"));
        assert!(mihomo.contains("username: u1"));
        assert!(mihomo.contains("type: socks5"));
        assert!(mihomo.contains("username: u2"));

        let (sb_str, _) = crate::subscription::render::render_subscription("sing-box", &nodes, None, &[], "");
        let sb: serde_json::Value = serde_json::from_str(&sb_str).unwrap();
        let outbounds = sb["outbounds"].as_array().unwrap();
        assert!(outbounds.iter().any(|o| o["tag"] == "UR-HTTPS" && o["type"] == "http" && o["tls"]["enabled"] == true));
        assert!(outbounds.iter().any(|o| o["tag"] == "UR-SOCKS5" && o["type"] == "socks" && o["username"] == "u2"));

        let (surge, _) = crate::subscription::render::render_subscription("surge", &nodes, None, &[], "");
        assert!(surge.contains("UR-HTTPS = https, proxy.ur.network, 443, u1, p1"));
        assert!(surge.contains("UR-SOCKS5 = socks5, socks.ur.network, 1080, u2, p2"));

        let (b64, _) = crate::subscription::render::render_subscription("base64", &nodes, None, &[], "");
        assert!(!b64.trim().is_empty());
    }

    #[tokio::test]
    async fn multi_inbound_on_same_node_disambiguates_display_names() {
        let state = test_state();
        let node_id = "node-ppf".to_string();
        state
            .db
            .create_node(
                node_id.clone(),
                "ppflight-lax-lift-s1".into(),
                "US".into(),
                "🇺🇸".into(),
                "68.164.13.244".into(),
                sha256_hex("tokhash"),
                None,
                vec![],
                "monthly".into(),
                0,
                "USD".into(),
                None,
                None,
            )
            .await
            .unwrap();

        for (id, tag, port) in [
            ("inb-1", "ppf-proxycheap", 10443),
            ("inb-2", "ppf-urnetwork", 10444),
            ("inb-3", "ppf-直连", 10445),
        ] {
            state
                .db
                .create_inbound(
                    id.into(),
                    node_id.clone(),
                    None,
                    tag.into(),
                    "sing-box".into(),
                    "vless-reality".into(),
                    port,
                    None,
                    None,
                    serde_json::json!({ "server_name": "www.microsoft.com", "private_key": "k", "public_key": "p", "short_id": "abcd" }),
                    serde_json::json!({}),
                    "per_user".into(),
                    1.0,
                    true,
                )
                .await
                .unwrap();
        }

        state
            .db
            .create_member(
                "u-multi".into(),
                "u_multi".into(),
                None,
                uuid::Uuid::new_v4().to_string(),
                "pw-123".into(),
                random_token(24),
                true,
                None,
                None,
                None,
                String::new(),
            )
            .await
            .unwrap();

        let user = state.db.get_user("u-multi").await.unwrap().unwrap();
        let (nodes, _) = crate::subscription::build_user_nodes(&state.db, &user).await.unwrap();
        assert_eq!(nodes.len(), 3);
        let names: Vec<String> = nodes.into_iter().map(|n| n.name).collect();
        assert!(names.iter().any(|n| n.contains("ppf-proxycheap")));
        assert!(names.iter().any(|n| n.contains("ppf-urnetwork")));
        assert!(names.iter().any(|n| n.contains("ppf-直连")));
    }

    #[tokio::test]
    async fn hide_direct_in_sub_omits_direct_node_but_keeps_forward_node() {
        let state = test_state();
        let entry_id = "node-shanghai".to_string();
        let exit_id = "node-cdt".to_string();
        for (id, name, ip) in [
            (&entry_id, "aliyun-shanghai", "1.1.1.1"),
            (&exit_id, "aliyun-cdt", "2.2.2.2"),
        ] {
            state
                .db
                .create_node(
                    id.clone(),
                    name.into(),
                    "CN".into(),
                    "🇭🇰".into(),
                    ip.into(),
                    sha256_hex(&format!("tok-{id}")),
                    None,
                    vec![],
                    "monthly".into(),
                    0,
                    "CNY".into(),
                    None,
                    None,
                )
                .await
                .unwrap();
        }

        state
            .db
            .create_inbound(
                "inb-cdt".into(),
                exit_id.clone(),
                None,
                "ss-cdt".into(),
                "sing-box".into(),
                "ss2022".into(),
                8000,
                None,
                None,
                serde_json::json!({ "method": "2022-blake3-aes-128-gcm", "server_password": "AAAAAAAAAAAAAAAAAAAAAA==" }),
                serde_json::json!({}),
                "per_user".into(),
                1.0,
                true,
            )
            .await
            .unwrap();
        state.db.set_inbound_hide_direct("inb-cdt", true).await.unwrap();

        state
            .db
            .upsert_forward_rule(
                "fwd-1".into(),
                "沪港".into(),
                entry_id.clone(),
                "userspace".into(),
                "tcp+udp".into(),
                20001,
                "10.10.0.2".into(),
                8000,
                Some("inb-cdt".into()),
                true,
            )
            .await
            .unwrap();

        state
            .db
            .create_member(
                "u-fwd".into(),
                "u_fwd".into(),
                None,
                uuid::Uuid::new_v4().to_string(),
                "pw-123".into(),
                random_token(24),
                true,
                None,
                None,
                None,
                String::new(),
            )
            .await
            .unwrap();

        let user = state.db.get_user("u-fwd").await.unwrap().unwrap();
        let (nodes, _) = crate::subscription::build_user_nodes(&state.db, &user).await.unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].name, "沪港");
        assert_eq!(nodes[0].server, "1.1.1.1");
        assert_eq!(nodes[0].port, 20001);
    }

    #[tokio::test]
    async fn per_node_quota_pools_and_node_monthly_cap_enforcement() {
        let state = test_state();
        let gb: i64 = 1024 * 1024 * 1024;

        for (nid, name, host) in [
            ("node-a", "Node-A", "10.0.0.1"),
            ("node-b", "Node-B", "10.0.0.2"),
            ("node-c", "Node-C", "10.0.0.3"),
        ] {
            state
                .db
                .create_node(
                    nid.into(),
                    name.into(),
                    "HK".into(),
                    "🇭🇰".into(),
                    host.into(),
                    sha256_hex(nid),
                    None,
                    vec![],
                    "monthly".into(),
                    0,
                    "USD".into(),
                    None,
                    Some(1),
                )
                .await
                .unwrap();
            state
                .db
                .create_inbound(
                    format!("inb-{nid}"),
                    nid.into(),
                    None,
                    format!("vless-{nid}"),
                    "sing-box".into(),
                    "vless-reality".into(),
                    443,
                    None,
                    None,
                    serde_json::json!({
                        "server_name": "www.tesla.com",
                        "handshake_server": "www.tesla.com",
                        "handshake_port": 443,
                        "private_key": "test-priv",
                        "public_key": "test-pub",
                        "short_id": "abcd1234"
                    }),
                    serde_json::json!({}),
                    "per_user".into(),
                    1.0,
                    true,
                )
                .await
                .unwrap();
        }

        // Plan: 200GB total, Pool A [node-a] = 50GB, Pool B [node-b, node-c] = 150GB
        state
            .db
            .upsert_plan(
                "plan-split".into(),
                "Split 200GB".into(),
                200 * gb,
                Some(1),
                0,
                vec![],
                vec![],
                None,
                String::new(),
                None,
                None,
            )
            .await
            .unwrap();
        state
            .db
            .replace_plan_quota_pools(
                "plan-split",
                vec![
                    crate::db::models::QuotaPoolInput {
                        id: Some("pool-a".into()),
                        name: "Node A 50G".into(),
                        node_ids: vec!["node-a".into()],
                        traffic_limit_bytes: 50 * gb,
                    },
                    crate::db::models::QuotaPoolInput {
                        id: Some("pool-bc".into()),
                        name: "Node B+C 150G".into(),
                        node_ids: vec!["node-b".into(), "node-c".into()],
                        traffic_limit_bytes: 150 * gb,
                    },
                ],
            )
            .await
            .unwrap();

        let uid = "u-split";
        let proxy_uuid = uuid::Uuid::new_v4().to_string();
        state
            .db
            .create_member(
                uid.into(),
                "alice_split".into(),
                Some("plan-split".into()),
                proxy_uuid.clone(),
                "pw-split".into(),
                random_token(24),
                true,
                None,
                None,
                None,
                String::new(),
            )
            .await
            .unwrap();

        let has_user_on_node = |cfg: &shared_proto::SyncConfigPayload, uuid_str: &str| -> bool {
            cfg.configs
                .get("sing-box")
                .map(|s| s.to_string().contains(uuid_str))
                .unwrap_or(false)
        };

        // Initially allowed on node-a and node-b
        let cfg_a0 = crate::compiler::compile_node_sync_config(&state.db, &state.cipher, "", "node-a", "amd64")
            .await
            .unwrap();
        let cfg_b0 = crate::compiler::compile_node_sync_config(&state.db, &state.cipher, "", "node-b", "amd64")
            .await
            .unwrap();
        assert!(has_user_on_node(&cfg_a0, &proxy_uuid));
        assert!(has_user_on_node(&cfg_b0, &proxy_uuid));

        // Consume 50GB on node-a -> exhausts pool-a, NOT total (200GB) and NOT pool-bc
        let outcome = state
            .db
            .apply_traffic_batch(vec![crate::db::stats::TrafficDelta {
                node_id: "node-a".into(),
                inbound_id: "inb-node-a".into(),
                user_tag: shared_proto::kernel_user_tag(uid),
                up_bytes: 10 * gb,
                down_bytes: 40 * gb,
            }])
            .await
            .unwrap();
        assert!(outcome.exhausted_users.is_empty());
        assert!(outcome.exhausted_pool_nodes.contains(&"node-a".to_string()));

        // Compiling node-a drops user, while node-b keeps user active!
        let cfg_a1 = crate::compiler::compile_node_sync_config(&state.db, &state.cipher, "", "node-a", "amd64")
            .await
            .unwrap();
        let cfg_b1 = crate::compiler::compile_node_sync_config(&state.db, &state.cipher, "", "node-b", "amd64")
            .await
            .unwrap();
        assert!(!has_user_on_node(&cfg_a1, &proxy_uuid));
        assert!(has_user_on_node(&cfg_b1, &proxy_uuid));

        // Reset user traffic clears user_node_usage and restores node-a
        state.db.reset_user_traffic(uid).await.unwrap();
        let cfg_a2 = crate::compiler::compile_node_sync_config(&state.db, &state.cipher, "", "node-a", "amd64")
            .await
            .unwrap();
        assert!(has_user_on_node(&cfg_a2, &proxy_uuid));

        // Layer 2: Node monthly cap on node-b (100GB)
        state
            .db
            .update_node_traffic_limit("node-b", 100 * gb)
            .await
            .unwrap();
        let out_b = state
            .db
            .apply_traffic_batch(vec![crate::db::stats::TrafficDelta {
                node_id: "node-b".into(),
                inbound_id: "inb-node-b".into(),
                user_tag: shared_proto::kernel_user_tag(uid),
                up_bytes: 20 * gb,
                down_bytes: 80 * gb,
            }])
            .await
            .unwrap();
        assert!(out_b.exhausted_nodes.contains(&"node-b".to_string()));
        let cfg_b2 = crate::compiler::compile_node_sync_config(&state.db, &state.cipher, "", "node-b", "amd64")
            .await
            .unwrap();
        assert!(!has_user_on_node(&cfg_b2, &proxy_uuid));

        // Resetting node-b traffic restores member access
        state.db.reset_node_traffic("node-b").await.unwrap();
        let cfg_b3 = crate::compiler::compile_node_sync_config(&state.db, &state.cipher, "", "node-b", "amd64")
            .await
            .unwrap();
        assert!(has_user_on_node(&cfg_b3, &proxy_uuid));

        // Deleting node-c cascades quota_pool_nodes
        state.db.delete_node("node-c").await.unwrap();
        let plan_after = state.db.get_plan("plan-split").await.unwrap().unwrap();
        let pool_bc = plan_after
            .quota_pools
            .iter()
            .find(|p| p.id == "pool-bc")
            .unwrap();
        assert_eq!(pool_bc.node_ids, vec!["node-b".to_string()]);

        // Compact backup export/import roundtrip preserves quota_pools & node cap, strips counters
        let exported = crate::backup::export_json_backup(&state.db, &[]).await.unwrap();
        let exported_node_b = exported["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == "node-b")
            .unwrap();
        assert_eq!(exported_node_b["traffic_limit_bytes"], 100 * gb);
        assert!(exported_node_b.get("traffic_used_up").is_none());

        let fresh = test_state();
        crate::backup::import_json_backup(&fresh.db, &exported, &[])
            .await
            .unwrap();
        let imported_plan = fresh.db.get_plan("plan-split").await.unwrap().unwrap();
        assert_eq!(imported_plan.quota_pools.len(), 2);
        let imported_node_b = fresh.db.get_node("node-b").await.unwrap().unwrap();
        assert_eq!(imported_node_b.traffic_limit_bytes, 100 * gb);
    }
}
