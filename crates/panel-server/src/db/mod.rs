pub mod features;
pub mod models;
pub mod nodes;
pub mod proxies;
pub mod quotas;
pub mod stats;
pub mod subscriptions;
pub mod tags;
pub mod users;

use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::crypto::{hash_password, random_token};

#[derive(Clone)]
pub struct Db {
    db_path: PathBuf,
    writer: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Self::configure_conn(Connection::open(path)?)?;
        conn.execute_batch(include_str!("schema.sql"))?;
        Self::migrate_existing_schema(&conn)?;
        let db = Self {
            db_path: path.to_path_buf(),
            writer: Arc::new(Mutex::new(conn)),
        };
        db.seed_defaults_sync()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Self::configure_conn(Connection::open_in_memory()?)?;
        conn.execute_batch(include_str!("schema.sql"))?;
        Self::migrate_existing_schema(&conn)?;
        let db = Self {
            db_path: PathBuf::new(),
            writer: Arc::new(Mutex::new(conn)),
        };
        db.seed_defaults_sync()?;
        Ok(db)
    }

    fn migrate_existing_schema(conn: &Connection) -> Result<()> {
        let alter_stmts = [
            "ALTER TABLE forward_rules ADD COLUMN owner_user_id TEXT REFERENCES users(id) ON DELETE SET NULL",
            "ALTER TABLE forward_rules ADD COLUMN tunnel_mode TEXT NOT NULL DEFAULT 'direct'",
            "ALTER TABLE forward_rules ADD COLUMN tunnel_opts_json TEXT NOT NULL DEFAULT '{}'",
            "ALTER TABLE forward_rules ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE users ADD COLUMN github_id TEXT",
            "ALTER TABLE users ADD COLUMN temp_paused_until INTEGER",
            "ALTER TABLE users ADD COLUMN forward_limit_bytes INTEGER",
            "ALTER TABLE users ADD COLUMN forward_used_up INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE users ADD COLUMN forward_used_down INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE users ADD COLUMN max_forward_rules INTEGER NOT NULL DEFAULT 5",
            "ALTER TABLE users ADD COLUMN max_pull_ips INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE users ADD COLUMN sub_group TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE users ADD COLUMN sub_tags_json TEXT NOT NULL DEFAULT '[]'",
            "ALTER TABLE users ADD COLUMN sub_pinned INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE users ADD COLUMN sub_sort_order INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE users ADD COLUMN sub_alias TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE users ADD COLUMN totp_secret_enc TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE users ADD COLUMN totp_enabled INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE users ADD COLUMN speed_limit_mbps INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE users ADD COLUMN blocked_ips_json TEXT NOT NULL DEFAULT '[]'",
            "ALTER TABLE plans ADD COLUMN sub_title TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE plans ADD COLUMN sub_show_userinfo INTEGER",
            "ALTER TABLE plans ADD COLUMN sub_expire_notice INTEGER",
            "ALTER TABLE user_sub_configs ADD COLUMN sub_title TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE user_sub_configs ADD COLUMN sub_show_userinfo INTEGER",
            "ALTER TABLE user_sub_configs ADD COLUMN sub_expire_notice INTEGER",
            "ALTER TABLE users ADD COLUMN tg_chat_id TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE users ADD COLUMN last_expiry_notified_at INTEGER",
            "ALTER TABLE inbounds ADD COLUMN hide_direct_in_sub INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE forward_rules ADD COLUMN tunnel_id TEXT REFERENCES tunnels(id) ON DELETE SET NULL",
            "ALTER TABLE forward_rules ADD COLUMN exit_port INTEGER",
            "ALTER TABLE tunnels ADD COLUMN is_public INTEGER NOT NULL DEFAULT 1",
            "ALTER TABLE nodes ADD COLUMN traffic_limit_bytes INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE nodes ADD COLUMN traffic_used_up INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE nodes ADD COLUMN traffic_used_down INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE nodes ADD COLUMN traffic_reset_at INTEGER",
        ];
        for sql in alter_stmts {
            // Ignore duplicate column error on already-migrated DBs
            let _ = conn.execute(sql, []);
        }
        // Create indexes on columns added via ALTER TABLE after migrations run
        let _ = conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_forwards_tunnel ON forward_rules(tunnel_id)",
            [],
        );
        let _ = conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_forwards_owner ON forward_rules(owner_user_id)",
            [],
        );
        Self::migrate_json_fks_to_join_tables(conn)?;
        Ok(())
    }

    /// One-time idempotent backfill of legacy JSON foreign-key arrays into normalized join tables.
    fn migrate_json_fks_to_join_tables(conn: &Connection) -> Result<()> {
        let already: bool = conn
            .query_row(
                "SELECT 1 FROM system_settings WHERE key = 'schema_migrated_rel_v1'",
                [],
                |_| Ok(true),
            )
            .optional()?
            .unwrap_or(false);
        if already {
            return Ok(());
        }

        // 1. plans.allowed_inbound_ids -> plan_inbounds
        if let Ok(mut stmt) = conn.prepare("SELECT id, allowed_inbound_ids FROM plans") {
            let pairs: Vec<(String, String)> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .into_iter()
                .flatten()
                .flatten()
                .collect();
            for (pid, raw) in pairs {
                if let Ok(ids) = serde_json::from_str::<Vec<String>>(&raw) {
                    for iid in ids {
                        let _ = conn.execute(
                            "INSERT OR IGNORE INTO plan_inbounds (plan_id, inbound_id)
                             SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM inbounds WHERE id = ?2)",
                            params![pid, iid],
                        );
                    }
                }
            }
        }

        // 2. user_sub_configs.external_source_ids / hidden_inbound_ids -> join tables
        if let Ok(mut stmt) = conn.prepare(
            "SELECT user_id, external_source_ids, hidden_inbound_ids FROM user_sub_configs",
        ) {
            let rows: Vec<(String, String, String)> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .into_iter()
                .flatten()
                .flatten()
                .collect();
            for (uid, ext_raw, hid_raw) in rows {
                if let Ok(ids) = serde_json::from_str::<Vec<String>>(&ext_raw) {
                    for sid in ids {
                        let _ = conn.execute(
                            "INSERT OR IGNORE INTO user_external_sources (user_id, source_id)
                             SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM external_sources WHERE id = ?2)",
                            params![uid, sid],
                        );
                    }
                }
                if let Ok(ids) = serde_json::from_str::<Vec<String>>(&hid_raw) {
                    for iid in ids {
                        let _ = conn.execute(
                            "INSERT OR IGNORE INTO user_hidden_inbounds (user_id, inbound_id)
                             SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM inbounds WHERE id = ?2)",
                            params![uid, iid],
                        );
                    }
                }
            }
        }

        // 3. federation_shares.allowed_node_ids -> federation_nodes
        if let Ok(mut stmt) = conn.prepare("SELECT id, allowed_node_ids FROM federation_shares") {
            let pairs: Vec<(String, String)> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .into_iter()
                .flatten()
                .flatten()
                .collect();
            for (sid, raw) in pairs {
                if let Ok(ids) = serde_json::from_str::<Vec<String>>(&raw) {
                    for nid in ids {
                        let _ = conn.execute(
                            "INSERT OR IGNORE INTO federation_nodes (share_id, node_id)
                             SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM nodes WHERE id = ?2)",
                            params![sid, nid],
                        );
                    }
                }
            }
        }

        let now = Utc::now().timestamp();
        let _ = conn.execute(
            "INSERT OR REPLACE INTO system_settings (key, value_json, updated_at) VALUES ('schema_migrated_rel_v1', 'true', ?1)",
            params![now],
        );
        Ok(())
    }

    fn configure_conn(conn: Connection) -> Result<Connection> {
        conn.busy_timeout(std::time::Duration::from_millis(5000))?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA cache_size = -2000;
             PRAGMA temp_store = MEMORY;
             PRAGMA wal_autocheckpoint = 200;",
        )?;
        Ok(conn)
    }

    /// Runs a write transaction on the dedicated single-writer mutex inside `spawn_blocking`.
    pub async fn write<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&mut Connection) -> Result<R> + Send + 'static,
        R: Send + 'static,
    {
        let writer = self.writer.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = writer.lock().expect("sqlite writer mutex");
            f(&mut guard)
        })
        .await?
    }

    /// Runs a read query. For file-backed SQLite in WAL mode, opens a lightweight
    /// concurrent read connection so readers never block behind writers; for
    /// in-memory test DBs, shares the writer connection.
    pub async fn read<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&Connection) -> Result<R> + Send + 'static,
        R: Send + 'static,
    {
        if self.db_path.as_os_str().is_empty() {
            let writer = self.writer.clone();
            tokio::task::spawn_blocking(move || {
                let guard = writer.lock().expect("sqlite reader mutex");
                f(&guard)
            })
            .await?
        } else {
            let path = self.db_path.clone();
            tokio::task::spawn_blocking(move || {
                let conn = Connection::open_with_flags(
                    &path,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                        | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
                )?;
                conn.busy_timeout(std::time::Duration::from_millis(5000))?;
                conn.execute_batch("PRAGMA foreign_keys = ON;")?;
                f(&conn)
            })
            .await?
        }
    }

    fn seed_defaults_sync(&self) -> Result<()> {
        let conn = self.writer.lock().expect("sqlite init");
        let now = Utc::now().timestamp();

        let defaults = [
            ("app_name", serde_json::json!("Panel-Probe")),
            ("app_subtitle", serde_json::json!("multi-core admin")),
            ("app_favicon", serde_json::json!("")),
            ("hide_footer_brand", serde_json::json!(false)),
            ("sub_base_url", serde_json::json!("")),
            ("agent_ws_url", serde_json::json!("")),
            ("admin_path_prefix", serde_json::json!("/admin")),
            ("gh_proxy_url", serde_json::json!("https://ghfast.top")),
            ("kernel_mirror_mode", serde_json::json!("panel_proxy")),
            ("notify_enabled", serde_json::json!(true)),
            ("notify_events", serde_json::json!("")),
            ("telegram_bot_token", serde_json::json!("")),
            ("telegram_chat_id", serde_json::json!("")),
            ("webhook_url", serde_json::json!("")),
            ("alert_offline_sec", serde_json::json!(120)),
            ("ip_limit_action", serde_json::json!("suspend")),
            ("ip_temp_pause_minutes", serde_json::json!(15)),
            ("monitor_retention_days", serde_json::json!(30)),
            ("sub_filter_offline", serde_json::json!(false)),
            ("sub_title", serde_json::json!("")),
            ("sub_show_userinfo", serde_json::json!(true)),
            ("sub_expire_notice", serde_json::json!(true)),
            ("sub_notice_days", serde_json::json!(15)),
            ("fetch_allow_local", serde_json::json!(false)),
            ("monitor_admin_password", serde_json::json!("")),
            ("probe_sync_url", serde_json::json!("")),
            ("probe_sync_password", serde_json::json!("")),
            ("probe_sync_auto", serde_json::json!(false)),
            ("github_login_enabled", serde_json::json!(true)),
            ("disable_password_login", serde_json::json!(false)),
            ("github_client_id", serde_json::json!("")),
            ("github_client_secret", serde_json::json!("")),
            ("captcha_enabled", serde_json::json!(false)),
            ("turnstile_site_key", serde_json::json!("")),
            ("turnstile_secret_key", serde_json::json!("")),
            ("panel_public_url", serde_json::json!("")),
            ("gist_token", serde_json::json!("")),
            ("gist_id", serde_json::json!("")),
            ("gist_passphrase", serde_json::json!("")),
            ("latency_targets", serde_json::json!([
                { "id": "cf", "name": "Cloudflare 443", "host": "1.1.1.1", "port": 443 },
                { "id": "google", "name": "Google 204", "host": "www.gstatic.com", "port": 443 },
                { "id": "github", "name": "GitHub 443", "host": "github.com", "port": 443 }
            ])),
        ];
        for (k, v) in defaults {
            conn.execute(
                "INSERT OR IGNORE INTO system_settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)",
                params![k, v.to_string(), now],
            )?;
        }

        // Seed a practical starter tag catalog once. The marker prevents deleted
        // defaults from reappearing on every restart.
        let tags_seeded = conn
            .query_row(
                "SELECT 1 FROM system_settings WHERE key='tags_defaults_seeded'",
                [],
                |_| Ok(true),
            )
            .optional()?
            .is_some();
        if !tags_seeded {
            for name in tags::DEFAULT_TAG_NAMES {
                conn.execute(
                    "INSERT OR IGNORE INTO tags (id, name, created_at) VALUES (?1, ?2, ?3)",
                    params![uuid::Uuid::new_v4().to_string(), *name, now],
                )?;
            }
            conn.execute(
                "INSERT OR REPLACE INTO system_settings (key, value_json, updated_at) VALUES ('tags_defaults_seeded', 'true', ?1)",
                params![now],
            )?;
        }

        // Seed starter inbound blueprints if empty
        let tpl_count: i64 = conn.query_row("SELECT COUNT(*) FROM inbound_templates", [], |r| r.get(0))?;
        if tpl_count == 0 {
            let templates = [
                (
                    "tpl-vless-reality",
                    "VLESS Reality (sing-box)",
                    "sing-box",
                    "vless-reality",
                    443,
                    serde_json::json!({
                        "server_name": "www.tesla.com",
                        "handshake_server": "www.tesla.com",
                        "handshake_port": 443,
                        "flow": "xtls-rprx-vision",
                        "auto_generate_keys": true
                    }),
                ),
                (
                    "tpl-hy2",
                    "Hysteria 2 (sing-box)",
                    "sing-box",
                    "hy2",
                    8443,
                    serde_json::json!({
                        "up_mbps": 200,
                        "down_mbps": 500,
                        "obfs_type": "",
                        "obfs_password": "",
                        "masquerade": "https://www.bing.com"
                    }),
                ),
                (
                    "tpl-xray-reality",
                    "VLESS Vision Reality (Xray)",
                    "xray",
                    "vless-reality",
                    443,
                    serde_json::json!({
                        "server_name": "www.tesla.com",
                        "dest": "www.tesla.com:443",
                        "flow": "xtls-rprx-vision",
                        "auto_generate_keys": true
                    }),
                ),
                (
                    "tpl-tuic",
                    "TUIC v5 (sing-box)",
                    "sing-box",
                    "tuic",
                    9443,
                    serde_json::json!({
                        "congestion_control": "bbr",
                        "zero_rtt_handshake": true
                    }),
                ),
                (
                    "tpl-ss2022",
                    "Shadowsocks 2022 (sing-box)",
                    "sing-box",
                    "ss2022",
                    10443,
                    serde_json::json!({
                        "method": "2022-blake3-aes-128-gcm",
                        "auto_generate_server_key": true
                    }),
                ),
            ];
            for (id, name, kernel, proto, port, settings) in templates {
                conn.execute(
                    "INSERT INTO inbound_templates (id, name, kernel_type, protocol, default_port, settings_json, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![id, name, kernel, proto, port, settings.to_string(), now],
                )?;
            }
        }

        // Ensure extended templates (xHTTP, Hy2 Hopping/Salamander, ShadowTLS, Naive, Mieru) exist on upgrades too
        let ext_templates = [
            (
                "tpl-vless-xhttp",
                "VLESS xHTTP (Xray)",
                "xray",
                "vless-xhttp",
                8444,
                serde_json::json!({
                    "server_name": "cdn.example.com",
                    "path": "/xhttp",
                    "mode": "auto",
                    "tls": true
                }),
            ),
            (
                "tpl-hy2-hop",
                "Hysteria 2 + 端口跳跃 + Salamander (sing-box)",
                "sing-box",
                "hy2",
                8443,
                serde_json::json!({
                    "up_mbps": 200,
                    "down_mbps": 500,
                    "port_range": "20000-25000",
                    "hop_interval": 30,
                    "obfs_type": "salamander",
                    "obfs_password": "change-me-salamander",
                    "masquerade": "https://www.bing.com"
                }),
            ),
            (
                "tpl-shadowtls-ss2022",
                "ShadowTLS v3 + SS2022 (sing-box)",
                "sing-box",
                "shadowtls",
                443,
                serde_json::json!({
                    "handshake_server": "www.icloud.com",
                    "handshake_port": 443,
                    "shadowtls_password": "stls-password-1",
                    "ss_method": "2022-blake3-aes-128-gcm"
                }),
            ),
            (
                "tpl-naive",
                "NaïveProxy (sing-box)",
                "sing-box",
                "naive",
                443,
                serde_json::json!({
                    "network": "tcp",
                    "insecure_concurrency": 0
                }),
            ),
            (
                "tpl-mieru",
                "Mieru TCP/UDP (mieru)",
                "mieru",
                "mieru",
                12443,
                serde_json::json!({
                    "transport": "TCP",
                    "mtu": 1400,
                    "multiplexing": "MULTIPLEXING_LOW"
                }),
            ),
        ];
        for (id, name, kernel, proto, port, settings) in ext_templates {
            conn.execute(
                "INSERT OR IGNORE INTO inbound_templates (id, name, kernel_type, protocol, default_port, settings_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, name, kernel, proto, port, settings.to_string(), now],
            )?;
        }

        // Seed default Mihomo & sing-box subscription templates (before plans, which reference default_template_id)
        let sub_tpl_count: i64 = conn.query_row("SELECT COUNT(*) FROM sub_templates", [], |r| r.get(0))?;
        if sub_tpl_count == 0 {
            let mihomo_body = r#"mixed-port: 7890
allow-lan: false
mode: rule
log-level: info
ipv6: true
unified-delay: true
tcp-concurrent: true
find-process-mode: strict
dns:
  enable: true
  ipv6: true
  enhanced-mode: fake-ip
  fake-ip-range: 198.18.0.1/16
  nameserver:
    - https://223.5.5.5/dns-query
    - https://119.29.29.29/dns-query
  fallback:
    - https://1.1.1.1/dns-query
    - https://8.8.8.8/dns-query
rules:
  - DOMAIN-SUFFIX,local,DIRECT
  - IP-CIDR,127.0.0.0/8,DIRECT,no-resolve
  - IP-CIDR,192.168.0.0/16,DIRECT,no-resolve
  - IP-CIDR,10.0.0.0/8,DIRECT,no-resolve
  - GEOIP,CN,DIRECT
  - MATCH,🚀 节点选择
"#;
            let groups = serde_json::json!([
                { "name": "🚀 节点选择", "type": "select", "include_all": true, "extra_proxies": ["♻️ 自动选择", "DIRECT"] },
                { "name": "♻️ 自动选择", "type": "url-test", "include_all": true, "url": "https://www.gstatic.com/generate_204", "interval": 300 },
                { "name": "🤖 AI 服务", "type": "select", "include_all": true, "extra_proxies": ["🚀 节点选择"] }
            ]);
            conn.execute(
                "INSERT INTO sub_templates (id, name, target_client, template_body, proxy_groups_json, rename_rules_json, is_default, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7)",
                params![
                    "sub-tpl-mihomo-default",
                    "Mihomo 通用开箱模板",
                    "mihomo",
                    mihomo_body,
                    groups.to_string(),
                    "[]",
                    now
                ],
            )?;

            let singbox_body = serde_json::json!({
                "log": { "level": "info" },
                "dns": {
                    "servers": [
                        { "tag": "dns_proxy", "address": "https://1.1.1.1/dns-query", "detour": "🚀 节点选择" },
                        { "tag": "dns_direct", "address": "https://223.5.5.5/dns-query", "detour": "DIRECT" }
                    ],
                    "rules": [
                        { "outbound": "any", "server": "dns_direct" },
                        { "rule_set": "geosite-cn", "server": "dns_direct" }
                    ],
                    "final": "dns_proxy"
                },
                "inbounds": [
                    { "type": "tun", "tag": "tun-in", "interface_name": "tun0", "address": ["172.19.0.1/30"], "auto_route": true, "strict_route": true }
                ],
                "route": {
                    "auto_detect_interface": true,
                    "final": "🚀 节点选择"
                }
            });
            conn.execute(
                "INSERT INTO sub_templates (id, name, target_client, template_body, proxy_groups_json, rename_rules_json, is_default, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)",
                params![
                    "sub-tpl-singbox-default",
                    "sing-box 1.11 通用模板",
                    "sing-box",
                    serde_json::to_string_pretty(&singbox_body)?,
                    groups.to_string(),
                    "[]",
                    now
                ],
            )?;
        }

        // Seed default plan (after sub_templates so FK default_template_id is satisfied)
        let plan_count: i64 = conn.query_row("SELECT COUNT(*) FROM plans", [], |r| r.get(0))?;
        if plan_count == 0 {
            conn.execute(
                "INSERT INTO plans (id, name, traffic_limit_bytes, reset_day, max_concurrent_ips, allowed_tags_json, allowed_inbound_ids, default_template_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    "plan-friends-default",
                    "Friends Standard (200GB/月)",
                    200_i64 * 1024 * 1024 * 1024,
                    1,
                    5,
                    "[]",
                    "[]",
                    Some("sub-tpl-mihomo-default"),
                    now
                ],
            )?;
        }

        Ok(())
    }

    /// Ensures an admin account exists on startup and logs generated credentials if first boot.
    pub async fn ensure_bootstrap_admin(&self, username: &str, password: Option<&str>) -> Result<()> {
        let username = username.to_string();
        let supplied = password.map(ToOwned::to_owned);
        let generated_if_needed = random_token(12);
        let pw_to_use = supplied.clone().unwrap_or(generated_if_needed);
        let pw_hash = hash_password(&pw_to_use)?;
        let uid = uuid::Uuid::new_v4().to_string();
        let proxy_uuid = uuid::Uuid::new_v4().to_string();
        let proxy_pw = random_token(18);
        let sub_token = random_token(24);
        let now = Utc::now().timestamp();

        let uname_log = username.clone();
        let created = self
            .write(move |conn| {
                let count: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM users WHERE role = 'admin'",
                    [],
                    |r| r.get(0),
                )?;
                if count > 0 {
                    return Ok(false);
                }
                conn.execute(
                    "INSERT INTO users (id, username, role, password_hash, proxy_uuid, proxy_password, sub_token, sub_enabled, status, created_at)
                     VALUES (?1, ?2, 'admin', ?3, ?4, ?5, ?6, 1, 'active', ?7)",
                    params![uid, username, pw_hash, proxy_uuid, proxy_pw, sub_token, now],
                )?;
                Ok(true)
            })
            .await?;

        if created {
            if supplied.is_some() {
                tracing::info!("Initialized bootstrap admin user '{}'", uname_log);
            } else {
                tracing::warn!(
                    "========================================================\n\
                     BOOTSTRAP ADMIN CREATED (change password after login!)\n\
                     Username: {}\n\
                     Password: {}\n\
                     ========================================================",
                    uname_log,
                    pw_to_use
                );
            }
        }
        Ok(())
    }

    pub async fn get_setting(&self, key: &str) -> Result<Option<serde_json::Value>> {
        let key = key.to_string();
        self.read(move |conn| {
            let raw: Option<String> = conn
                .query_row(
                    "SELECT value_json FROM system_settings WHERE key = ?1",
                    params![key],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
        })
        .await
    }

    pub async fn get_all_settings(&self) -> Result<serde_json::Map<String, serde_json::Value>> {
        self.read(|conn| {
            let mut stmt = conn.prepare("SELECT key, value_json FROM system_settings")?;
            let rows = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            let mut map = serde_json::Map::new();
            for row in rows {
                let (k, v) = row?;
                if let Ok(parsed) = serde_json::from_str(&v) {
                    map.insert(k, parsed);
                }
            }
            Ok(map)
        })
        .await
    }

    pub async fn set_setting(&self, key: &str, value: serde_json::Value) -> Result<()> {
        let key = key.to_string();
        let val_str = value.to_string();
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO system_settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
                params![key, val_str, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn append_audit_log(
        &self,
        actor_id: &str,
        action: &str,
        target: &str,
        detail: serde_json::Value,
        ip: &str,
    ) -> Result<()> {
        let actor_id = actor_id.to_string();
        let action = action.to_string();
        let target = target.to_string();
        let detail_str = detail.to_string();
        let ip = ip.to_string();
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO audit_logs (actor_id, action, target, detail_json, ip, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![actor_id, action, target, detail_str, ip, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn disable_user(&self, user_id: &str) -> Result<()> {
        let user_id = user_id.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE users SET status = 'disabled' WHERE id = ?1 AND role != 'admin'",
                params![user_id],
            )?;
            Ok(())
        })
        .await
    }

    /// Creates an online consistent SQLite hot backup into `dest_path`.
    pub async fn create_hot_backup(&self, dest_path: PathBuf) -> Result<()> {
        self.read(move |src_conn| {
            let mut dst_conn = Connection::open(&dest_path)?;
            let backup = rusqlite::backup::Backup::new(src_conn, &mut dst_conn)?;
            backup.run_to_completion(128, std::time::Duration::from_millis(10), None)?;
            Ok(())
        })
        .await
    }
}
