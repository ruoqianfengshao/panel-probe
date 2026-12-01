pub mod models;
pub mod nodes;
pub mod proxies;
pub mod stats;
pub mod subscriptions;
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
        let db = Self {
            db_path: PathBuf::new(),
            writer: Arc::new(Mutex::new(conn)),
        };
        db.seed_defaults_sync()?;
        Ok(db)
    }

    fn configure_conn(conn: Connection) -> Result<Connection> {
        conn.busy_timeout(std::time::Duration::from_millis(5000))?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;",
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
            ("sub_base_url", serde_json::json!("")),
            ("agent_ws_url", serde_json::json!("")),
            ("admin_path_prefix", serde_json::json!("/admin")),
            ("gh_proxy_url", serde_json::json!("https://ghfast.top")),
            ("kernel_mirror_mode", serde_json::json!("panel_proxy")),
            ("telegram_bot_token", serde_json::json!("")),
            ("telegram_chat_id", serde_json::json!("")),
            ("webhook_url", serde_json::json!("")),
            ("alert_offline_sec", serde_json::json!(120)),
            ("ip_limit_action", serde_json::json!("suspend")),
            ("monitor_admin_password", serde_json::json!("")),
        ];
        for (k, v) in defaults {
            conn.execute(
                "INSERT OR IGNORE INTO system_settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)",
                params![k, v.to_string(), now],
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
                        "server_name": "www.microsoft.com",
                        "handshake_server": "www.microsoft.com",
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
                        "server_name": "www.apple.com",
                        "dest": "www.apple.com:443",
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

        // Seed default plan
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

        // Seed default Mihomo & sing-box subscription templates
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
