mod acme;
mod agent_hub;
mod auth;
mod backup;
mod compiler;
mod config;
mod crypto;
mod db;
mod notify;
mod prober;
mod regions;
mod routes;
mod ssrf;
mod subscription;
mod tests;
mod totp;
mod webauthn;

use anyhow::Result;
use chrono::Utc;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tower_http::compression::CompressionLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

use agent_hub::AgentHub;
use auth::IpRateLimiter;
use config::AppConfig;
use crypto::MasterCipher;
use db::Db;
use notify::Notifier;
use subscription::SubCache;

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub db: Db,
    pub cipher: MasterCipher,
    pub hub: AgentHub,
    pub notifier: Notifier,
    pub sub_cache: Arc<SubCache>,
    pub http: reqwest::Client,
    pub login_limiter: Arc<IpRateLimiter>,
    pub sub_limiter: Arc<IpRateLimiter>,
    pub webauthn: Arc<webauthn::WebAuthnState>,
    pub http01_challenges: Arc<tokio::sync::RwLock<std::collections::HashMap<String, String>>>,
    pub embedded_monitor: Option<Arc<monitor_embed::EmbeddedMonitor>>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cfg = AppConfig::from_env_and_args()?;
    let db = Db::open(&cfg.db_path)?;
    db.ensure_bootstrap_admin(
        &cfg.bootstrap_admin_user,
        cfg.bootstrap_admin_pass.as_deref(),
    )
    .await?;

    let embedded_monitor = if cfg.monitor_url.is_none() {
        let site = if !cfg.monitor_site.is_empty() {
            cfg.monitor_site.clone()
        } else {
            db.get_setting("sub_base_url")
                .await
                .ok()
                .flatten()
                .and_then(|v| v.as_str().map(ToOwned::to_owned))
                .unwrap_or_default()
        };
        let mon = monitor_embed::EmbeddedMonitor::start(
            &cfg.monitor_db_path,
            &cfg.monitor_themes_dir,
            &site,
        )?;
        tracing::info!(
            "embedded monitor-hub engine started (db={}, themes={})",
            cfg.monitor_db_path.display(),
            cfg.monitor_themes_dir.display()
        );
        Some(Arc::new(mon))
    } else {
        None
    };

    let cipher = MasterCipher::new(cfg.master_key);
    let notifier = Notifier::spawn(db.clone());
    let (exhausted_tx, mut exhausted_rx) = tokio::sync::mpsc::channel::<()>(16);
    let hub = AgentHub::spawn(db.clone(), notifier.clone(), exhausted_tx);
    let sub_cache = Arc::new(SubCache::default());
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .pool_idle_timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(2)
        .build()?;

    let state = AppState {
        config: cfg.clone(),
        db,
        cipher,
        hub,
        notifier,
        sub_cache,
        http,
        login_limiter: Arc::new(IpRateLimiter::new(15, Duration::from_secs(60))),
        sub_limiter: Arc::new(IpRateLimiter::new(30, Duration::from_secs(60))),
        webauthn: Arc::new(webauthn::WebAuthnState::default()),
        http01_challenges: Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::new())),
        embedded_monitor,
    };

    // Immediately revoke exhausted users across all online nodes
    let revoke_state = state.clone();
    tokio::spawn(async move {
        while exhausted_rx.recv().await.is_some() {
            revoke_state.sub_cache.invalidate();
            revoke_state.hub.sync_all_online(&revoke_state).await;
        }
    });

    notify::spawn_telegram_bot(
        state.db.clone(),
        state.hub.clone(),
        state.config.data_dir.clone(),
    );

    spawn_background_maintenance(state.clone());

    let separate_admin = cfg.admin_listen.is_some();
    let main_router = routes::build_main_router(state.clone(), !separate_admin)
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http());

    let main_listener = tokio::net::TcpListener::bind(&cfg.listen).await?;
    tracing::info!("panel-server main listener bound on {}", cfg.listen);

    if let Some(admin_addr) = &cfg.admin_listen {
        let admin_router = routes::build_admin_only_router(state.clone())
            .layer(CompressionLayer::new())
            .layer(TraceLayer::new_for_http());
        let admin_listener = tokio::net::TcpListener::bind(admin_addr).await?;
        tracing::info!("panel-server isolated admin listener bound on {admin_addr}");

        tokio::try_join!(
            axum::serve(
                main_listener,
                main_router.into_make_service_with_connect_info::<SocketAddr>(),
            ),
            axum::serve(
                admin_listener,
                admin_router.into_make_service_with_connect_info::<SocketAddr>(),
            )
        )?;
    } else {
        axum::serve(
            main_listener,
            main_router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await?;
    }

    Ok(())
}

fn spawn_background_maintenance(state: AppState) {
    // 1. User lifecycle, node offline detection & alert sweep (every 60s)
    let s1 = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        loop {
            tick.tick().await;
            let offline_sec = s1
                .db
                .get_setting("alert_offline_sec")
                .await
                .ok()
                .flatten()
                .and_then(|v| v.as_i64())
                .unwrap_or(120);
            if let Ok(stale) = s1.db.mark_stale_nodes_offline(offline_sec).await {
                for node in stale {
                    s1.notifier.send_event(
                        "node_offline",
                        "critical",
                        "Node Offline",
                        format!("Node '{}' ({}) stopped reporting.", node.name, node.public_host),
                    );
                }
            }
            if let Ok((expired, reset)) = s1.db.run_user_lifecycle_sweep().await {
                if !expired.is_empty() || !reset.is_empty() {
                    s1.sub_cache.invalidate();
                    s1.hub.sync_all_online(&s1).await;
                }
            }
            let notice_days = s1
                .db
                .get_setting("sub_notice_days")
                .await
                .ok()
                .flatten()
                .and_then(|v| v.as_i64())
                .unwrap_or(15)
                .max(1);
            if let Ok(expiring) = s1.db.claim_expiring_users_for_notice(notice_days).await {
                let now_ts = chrono::Utc::now().timestamp();
                for (username, tg_chat_id, exp) in expiring {
                    let days_left = ((exp - now_ts + 86399) / 86400).max(1);
                    let date_str = chrono::DateTime::from_timestamp(exp, 0)
                        .map(|dt| dt.format("%Y-%m-%d").to_string())
                        .unwrap_or_default();
                    s1.notifier.send_event(
                        "plan_expiring",
                        "warn",
                        "User Plan Expiring Soon",
                        format!("User '{username}' expires in {days_left} day(s) ({date_str})."),
                    );
                    if !tg_chat_id.trim().is_empty() {
                        s1.notifier.send_direct_tg(
                            tg_chat_id,
                            "⏳ 套餐即将到期提醒",
                            format!("你好 {username}，你的节点套餐将于 {days_left} 天后（{date_str}）到期，请及时续费。"),
                        );
                    }
                }
            }
        }
    });

    // 2. External sources, rule providers, periodic service probe & ACME auto-renewal (every 30 mins)
    let s2 = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(1800));
        loop {
            tick.tick().await;
            let now = Utc::now().timestamp();
            let allow_local = s2
                .db
                .get_setting("fetch_allow_local")
                .await
                .ok()
                .flatten()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if let Ok(sources) = s2.db.list_external_sources().await {
                for src in sources.into_iter().filter(|s| s.enabled && s.source_type == "sub_url") {
                    let due = src
                        .last_synced_at
                        .map(|ts| now - ts >= src.update_interval_min * 60)
                        .unwrap_or(true);
                    if due {
                        if let Ok((bytes, _)) = ssrf::fetch_url_bounded_opts(
                            &src.source_url,
                            5 * 1024 * 1024,
                            20,
                            "clash-verge/v2.0.0",
                            allow_local,
                        )
                        .await
                        {
                            let parsed = subscription::parser::parse_external_content(
                                &String::from_utf8_lossy(&bytes),
                            );
                            let _ = s2
                                .db
                                .update_external_source_cache(
                                    &src.id,
                                    serde_json::json!(parsed),
                                    "",
                                )
                                .await;
                            s2.sub_cache.invalidate();
                        }
                    }
                }
            }

            if let Ok(rps) = s2.db.list_rule_providers().await {
                for rp in rps {
                    let due = rp
                        .last_fetched_at
                        .map(|ts| now - ts >= 12 * 3600)
                        .unwrap_or(true);
                    if due {
                        let _ = subscription::rules::sync_rule_provider(
                            &s2.db,
                            &s2.config.data_dir,
                            &rp,
                        )
                        .await;
                    }
                }
            }

            let renew_before = now + 21 * 86400;
            if let Ok(certs) = s2.db.list_due_acme_certificates(renew_before).await {
                for cert in certs {
                    let res = if cert.provider == "http01" || cert.provider == "http-01" {
                        acme::issue_acme_http01(&s2.db, &s2.cipher, &cert, &s2.http01_challenges).await
                    } else {
                        acme::issue_acme_dns01(&s2.db, &s2.cipher, &cert).await
                    };
                    if let Err(e) = res {
                        let _ = s2
                            .db
                            .set_certificate_error(&cert.id, &format!("{e:#}"))
                            .await;
                    } else {
                        s2.hub.sync_all_online(&s2).await;
                    }
                }
            }
        }
    });

    // 3. Periodic probe-to-panel node sync (every 5 mins when enabled) & service probe (every 10 mins)
    let s3 = state;
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        let mut tick = tokio::time::interval(Duration::from_secs(300));
        let mut round = 0u64;
        loop {
            tick.tick().await;
            let auto_sync = s3
                .db
                .get_setting("probe_sync_auto")
                .await
                .ok()
                .flatten()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if auto_sync {
                if let Err(e) = prober::sync_nodes_from_probe(&s3, None, None).await {
                    tracing::warn!("auto probe node sync failed: {e:#}");
                }
            }
            if round % 2 == 0 {
                prober::run_periodic_probes(&s3).await;
            }
            if round % 3 == 0 {
                prober::probe_all_enabled_outbounds(&s3).await;
            }
            round = round.wrapping_add(1);
        }
    });
}
