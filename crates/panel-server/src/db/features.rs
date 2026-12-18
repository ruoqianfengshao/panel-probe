use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, OptionalExtension};

use super::models::{
    FederationShareRow, ForwardRuleRow, ProbeLatencyLogRow, SniMuxRuleRow, SubPullLogRow,
    UserPasskeyRow, UserRow,
};
use super::users::{map_user, USER_COLS, USER_SELECT};
use super::Db;

impl Db {
    // ── SNI Multiplexing (443 Port Mux) ──

    pub async fn list_sni_mux_rules(&self, node_id: Option<&str>) -> Result<Vec<SniMuxRuleRow>> {
        let node_id = node_id.map(ToOwned::to_owned);
        self.read(move |conn| {
            let mut out = Vec::new();
            let map_row = |r: &rusqlite::Row| {
                Ok(SniMuxRuleRow {
                    id: r.get(0)?,
                    node_id: r.get(1)?,
                    listen_port: r.get(2)?,
                    sni_pattern: r.get(3)?,
                    target_host: r.get(4)?,
                    target_port: r.get(5)?,
                    is_default: r.get::<_, i64>(6)? != 0,
                    enabled: r.get::<_, i64>(7)? != 0,
                    created_at: r.get(8)?,
                })
            };
            if let Some(nid) = node_id {
                let mut stmt = conn.prepare(
                    "SELECT id, node_id, listen_port, sni_pattern, target_host, target_port, is_default, enabled, created_at
                     FROM sni_mux_rules WHERE node_id = ?1 ORDER BY is_default ASC, created_at ASC",
                )?;
                for r in stmt.query_map(params![nid], map_row)? {
                    out.push(r?);
                }
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, node_id, listen_port, sni_pattern, target_host, target_port, is_default, enabled, created_at
                     FROM sni_mux_rules ORDER BY created_at ASC",
                )?;
                for r in stmt.query_map([], map_row)? {
                    out.push(r?);
                }
            }
            Ok(out)
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_sni_mux_rule(
        &self,
        id: String,
        node_id: String,
        listen_port: i64,
        sni_pattern: String,
        target_host: String,
        target_port: i64,
        is_default: bool,
        enabled: bool,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO sni_mux_rules (id, node_id, listen_port, sni_pattern, target_host, target_port, is_default, enabled, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET
                   node_id=excluded.node_id, listen_port=excluded.listen_port,
                   sni_pattern=excluded.sni_pattern, target_host=excluded.target_host,
                   target_port=excluded.target_port, is_default=excluded.is_default,
                   enabled=excluded.enabled",
                params![
                    id, node_id, listen_port, sni_pattern, target_host, target_port,
                    is_default as i64, enabled as i64, now
                ],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn delete_sni_mux_rule(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM sni_mux_rules WHERE id = ?1", params![id])?;
            Ok(())
        })
        .await
    }

    // ── Subscription Pull Audit Logs & IP Cap ──

    pub async fn record_sub_pull(
        &self,
        user_id: String,
        client: String,
        ip: String,
        user_agent: String,
        allowed: bool,
        reason: String,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO sub_pull_logs (user_id, client, ip, user_agent, allowed, reason, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![user_id, client, ip, user_agent, allowed as i64, reason, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn count_recent_pull_ips(&self, user_id: &str, since_ts: i64) -> Result<i64> {
        let user_id = user_id.to_string();
        self.read(move |conn| {
            conn.query_row(
                "SELECT COUNT(DISTINCT ip) FROM sub_pull_logs
                 WHERE user_id = ?1 AND allowed = 1 AND created_at >= ?2 AND ip != ''",
                params![user_id, since_ts],
                |r| r.get(0),
            )
            .map_err(Into::into)
        })
        .await
    }

    pub async fn is_recent_pull_ip(&self, user_id: &str, ip: &str, since_ts: i64) -> Result<bool> {
        let user_id = user_id.to_string();
        let ip = ip.to_string();
        self.read(move |conn| {
            let count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM sub_pull_logs
                 WHERE user_id = ?1 AND ip = ?2 AND allowed = 1 AND created_at >= ?3",
                params![user_id, ip, since_ts],
                |r| r.get(0),
            )?;
            Ok(count > 0)
        })
        .await
    }

    pub async fn list_sub_pull_logs(&self, user_id: Option<&str>, limit: i64) -> Result<Vec<SubPullLogRow>> {
        let user_id = user_id.map(ToOwned::to_owned);
        let limit = limit.clamp(1, 500);
        let since = Utc::now().timestamp() - 86400;
        self.read(move |conn| {
            let map_row = |r: &rusqlite::Row| {
                Ok(SubPullLogRow {
                    id: r.get(0)?,
                    user_id: r.get(1)?,
                    client: r.get(2)?,
                    ip: r.get(3)?,
                    user_agent: r.get(4)?,
                    allowed: r.get::<_, i64>(5)? != 0,
                    reason: r.get(6)?,
                    created_at: r.get(7)?,
                })
            };
            let mut out = Vec::new();
            if let Some(uid) = user_id {
                let mut stmt = conn.prepare(
                    "SELECT id, user_id, client, ip, user_agent, allowed, reason, created_at
                     FROM sub_pull_logs WHERE user_id = ?1 AND created_at >= ?2 ORDER BY created_at DESC LIMIT ?3",
                )?;
                for r in stmt.query_map(params![uid, since, limit], map_row)? {
                    out.push(r?);
                }
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, user_id, client, ip, user_agent, allowed, reason, created_at
                     FROM sub_pull_logs WHERE created_at >= ?1 ORDER BY created_at DESC LIMIT ?2",
                )?;
                for r in stmt.query_map(params![since, limit], map_row)? {
                    out.push(r?);
                }
            }
            Ok(out)
        })
        .await
    }

    pub async fn query_sub_pull_logs(
        &self,
        user_ids: Vec<String>,
        q: String,
        page: usize,
        page_size: usize,
    ) -> Result<(Vec<SubPullLogRow>, usize, Vec<String>)> {
        let page = page.max(1);
        let page_size = page_size.clamp(1, 200);
        let offset = (page - 1).saturating_mul(page_size) as i64;
        let limit = page_size as i64;
        let since = Utc::now().timestamp() - 86400;
        self.read(move |conn| {
            let mut conds = vec!["created_at >= ?".to_string()];
            let mut bind_vals: Vec<rusqlite::types::Value> =
                vec![rusqlite::types::Value::Integer(since)];

            if !user_ids.is_empty() {
                let placeholders: Vec<String> = user_ids.iter().map(|_| "?".to_string()).collect();
                conds.push(format!("user_id IN ({})", placeholders.join(", ")));
                for uid in user_ids {
                    bind_vals.push(rusqlite::types::Value::Text(uid));
                }
            }
            let kw = q.trim().to_lowercase();
            if !kw.is_empty() {
                let pattern = format!("%{kw}%");
                conds.push(
                    "(LOWER(user_id) LIKE ? OR LOWER(client) LIKE ? OR LOWER(ip) LIKE ? OR LOWER(reason) LIKE ? OR LOWER(user_agent) LIKE ?)".to_string(),
                );
                for _ in 0..5 {
                    bind_vals.push(rusqlite::types::Value::Text(pattern.clone()));
                }
            }

            let where_sql = format!("WHERE {}", conds.join(" AND "));
            let count_sql = format!("SELECT COUNT(*) FROM sub_pull_logs {where_sql}");
            let total: i64 = conn.query_row(
                &count_sql,
                rusqlite::params_from_iter(bind_vals.iter()),
                |r| r.get(0),
            )?;

            let mut page_vals = bind_vals;
            page_vals.push(rusqlite::types::Value::Integer(limit));
            page_vals.push(rusqlite::types::Value::Integer(offset));
            let query_sql = format!(
                "SELECT id, user_id, client, ip, user_agent, allowed, reason, created_at
                 FROM sub_pull_logs {where_sql} ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
            );
            let mut stmt = conn.prepare(&query_sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(page_vals.iter()), |r| {
                Ok(SubPullLogRow {
                    id: r.get(0)?,
                    user_id: r.get(1)?,
                    client: r.get(2)?,
                    ip: r.get(3)?,
                    user_agent: r.get(4)?,
                    allowed: r.get::<_, i64>(5)? != 0,
                    reason: r.get(6)?,
                    created_at: r.get(7)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }

            let mut avail_users = Vec::new();
            let mut u_stmt = conn.prepare(
                "SELECT DISTINCT user_id FROM sub_pull_logs WHERE created_at >= ?1 ORDER BY user_id ASC",
            )?;
            for r in u_stmt.query_map(params![since], |r| r.get::<_, String>(0))? {
                avail_users.push(r?);
            }

            Ok((out, total.max(0) as usize, avail_users))
        })
        .await
    }

    // ── Subscription Batch / Group / Metadata & Temp Pause ──

    pub async fn set_temp_paused_until(&self, user_id: &str, paused_until: i64) -> Result<()> {
        let user_id = user_id.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE users SET status = 'temp_paused', temp_paused_until = ?2 WHERE id = ?1",
                params![user_id, paused_until],
            )?;
            Ok(())
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn update_member_extended(
        &self,
        id: &str,
        sub_group: Option<String>,
        sub_tags: Option<Vec<String>>,
        sub_pinned: Option<bool>,
        sub_sort_order: Option<i64>,
        max_pull_ips: Option<i64>,
        forward_limit_bytes: Option<Option<i64>>,
        max_forward_rules: Option<i64>,
        temp_paused_until: Option<Option<i64>>,
    ) -> Result<()> {
        let id = id.to_string();
        let tags_json = sub_tags.map(|t| serde_json::to_string(&t).unwrap_or_else(|_| "[]".into()));
        self.write(move |conn| {
            if let Some(g) = sub_group {
                conn.execute("UPDATE users SET sub_group=?2 WHERE id=?1", params![id, g])?;
            }
            if let Some(t) = tags_json {
                conn.execute("UPDATE users SET sub_tags_json=?2 WHERE id=?1", params![id, t])?;
            }
            if let Some(p) = sub_pinned {
                conn.execute("UPDATE users SET sub_pinned=?2 WHERE id=?1", params![id, p as i64])?;
            }
            if let Some(o) = sub_sort_order {
                conn.execute("UPDATE users SET sub_sort_order=?2 WHERE id=?1", params![id, o])?;
            }
            if let Some(m) = max_pull_ips {
                conn.execute("UPDATE users SET max_pull_ips=?2 WHERE id=?1", params![id, m])?;
            }
            if let Some(fl) = forward_limit_bytes {
                conn.execute("UPDATE users SET forward_limit_bytes=?2 WHERE id=?1", params![id, fl])?;
            }
            if let Some(mf) = max_forward_rules {
                conn.execute("UPDATE users SET max_forward_rules=?2 WHERE id=?1", params![id, mf])?;
            }
            if let Some(tp) = temp_paused_until {
                conn.execute("UPDATE users SET temp_paused_until=?2 WHERE id=?1", params![id, tp])?;
            }
            Ok(())
        })
        .await
    }

    pub async fn batch_update_users(
        &self,
        user_ids: Vec<String>,
        action: String,
        value: serde_json::Value,
    ) -> Result<usize> {
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            let mut count = 0usize;
            for uid in user_ids {
                match action.as_str() {
                    "enable" => {
                        count += conn.execute(
                            "UPDATE users SET status='active', temp_paused_until=NULL WHERE id=?1",
                            params![uid],
                        )?;
                    }
                    "disable" => {
                        count += conn.execute(
                            "UPDATE users SET status='disabled' WHERE id=?1 AND role != 'admin'",
                            params![uid],
                        )?;
                    }
                    "renew_days" => {
                        let days = value.as_i64().unwrap_or(30).max(1);
                        let cur_exp: Option<i64> = conn
                            .query_row("SELECT expires_at FROM users WHERE id=?1", params![uid], |r| r.get(0))
                            .unwrap_or(None);
                        let base = cur_exp.filter(|e| *e > now).unwrap_or(now);
                        let new_exp = base + days * 86400;
                        count += conn.execute(
                            "UPDATE users SET expires_at=?2, status=CASE WHEN status='expired' THEN 'active' ELSE status END WHERE id=?1",
                            params![uid, new_exp],
                        )?;
                    }
                    "reset_traffic" => {
                        count += conn.execute(
                            "UPDATE users SET traffic_used_up=0, traffic_used_down=0, traffic_reset_at=?2,
                             status=CASE WHEN status='exhausted' THEN 'active' ELSE status END WHERE id=?1",
                            params![uid, now],
                        )?;
                    }
                    "set_group" => {
                        let g = value.as_str().unwrap_or("").to_string();
                        count += conn.execute("UPDATE users SET sub_group=?2 WHERE id=?1", params![uid, g])?;
                    }
                    "set_tags" => {
                        let t = serde_json::to_string(&value).unwrap_or_else(|_| "[]".into());
                        count += conn.execute("UPDATE users SET sub_tags_json=?2 WHERE id=?1", params![uid, t])?;
                    }
                    _ => {}
                }
            }
            Ok(count)
        })
        .await
    }

    // ── Multi-user Portal Auth (Password, Passkey, GitHub OAuth) ──

    pub async fn find_user_for_login(&self, username: &str) -> Result<Option<(UserRow, String)>> {
        let username = username.to_string();
        self.read(move |conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {}, COALESCE(password_hash, '') FROM users WHERE username = ?1 AND status != 'disabled'",
                USER_COLS
            ))?;
            stmt.query_row(params![username], |r| {
                let u = map_user(r)?;
                let hash: String = r.get(34)?;
                Ok((u, hash))
            })
            .optional()
            .map_err(Into::into)
        })
        .await
    }

    pub async fn verify_any_session(&self, token_hash: &str) -> Result<Option<UserRow>> {
        let token_hash = token_hash.to_string();
        let now = Utc::now().timestamp();
        let u_cols = USER_COLS
            .split(',')
            .map(|c| format!("u.{}", c.trim()))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT {u_cols}
             FROM sessions s JOIN users u ON s.user_id = u.id
             WHERE s.token_hash = ?1 AND s.expires_at > ?2 AND u.status != 'disabled'"
        );
        self.read(move |conn| {
            conn.query_row(&sql, params![token_hash, now], map_user)
                .optional()
                .map_err(Into::into)
        })
        .await
    }

    pub async fn find_user_by_github_id(&self, github_id: &str) -> Result<Option<UserRow>> {
        let github_id = github_id.to_string();
        self.read(move |conn| {
            let sql = format!("{USER_SELECT} WHERE github_id = ?1 AND status != 'disabled'");
            conn.query_row(&sql, params![github_id], map_user)
                .optional()
                .map_err(Into::into)
        })
        .await
    }

    pub async fn link_github_id(&self, user_id: &str, github_id: Option<String>) -> Result<()> {
        let user_id = user_id.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE users SET github_id = ?2 WHERE id = ?1",
                params![user_id, github_id],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn create_passkey(
        &self,
        id: String,
        user_id: String,
        credential_id: String,
        public_key_x: String,
        public_key_y: String,
        label: String,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO user_passkeys (id, user_id, credential_id, public_key_x, public_key_y, sign_count, label, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7)",
                params![id, user_id, credential_id, public_key_x, public_key_y, label, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn list_passkeys(&self, user_id: &str) -> Result<Vec<UserPasskeyRow>> {
        let user_id = user_id.to_string();
        self.read(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, user_id, credential_id, public_key_x, public_key_y, sign_count, label, created_at
                 FROM user_passkeys WHERE user_id = ?1 ORDER BY created_at DESC",
            )?;
            let mut out = Vec::new();
            for r in stmt.query_map(params![user_id], |r| {
                Ok(UserPasskeyRow {
                    id: r.get(0)?,
                    user_id: r.get(1)?,
                    credential_id: r.get(2)?,
                    public_key_x: r.get(3)?,
                    public_key_y: r.get(4)?,
                    sign_count: r.get(5)?,
                    label: r.get(6)?,
                    created_at: r.get(7)?,
                })
            })? {
                out.push(r?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn get_passkey_by_credential_id(
        &self,
        credential_id: &str,
    ) -> Result<Option<(UserPasskeyRow, UserRow)>> {
        let credential_id = credential_id.to_string();
        self.read(move |conn| {
            let pk = conn
                .query_row(
                    "SELECT id, user_id, credential_id, public_key_x, public_key_y, sign_count, label, created_at
                     FROM user_passkeys WHERE credential_id = ?1",
                    params![credential_id],
                    |r| {
                        Ok(UserPasskeyRow {
                            id: r.get(0)?,
                            user_id: r.get(1)?,
                            credential_id: r.get(2)?,
                            public_key_x: r.get(3)?,
                            public_key_y: r.get(4)?,
                            sign_count: r.get(5)?,
                            label: r.get(6)?,
                            created_at: r.get(7)?,
                        })
                    },
                )
                .optional()?;
            if let Some(pk_row) = pk {
                let u = conn
                    .query_row(
                        &format!("{USER_SELECT} WHERE id = ?1 AND status != 'disabled'"),
                        params![pk_row.user_id],
                        map_user,
                    )
                    .optional()?;
                Ok(u.map(|usr| (pk_row, usr)))
            } else {
                Ok(None)
            }
        })
        .await
    }

    pub async fn update_passkey_sign_count(&self, id: &str, sign_count: i64) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE user_passkeys SET sign_count = ?2 WHERE id = ?1",
                params![id, sign_count],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn delete_passkey(&self, id: &str, user_id: &str) -> Result<()> {
        let id = id.to_string();
        let user_id = user_id.to_string();
        self.write(move |conn| {
            conn.execute(
                "DELETE FROM user_passkeys WHERE id = ?1 AND user_id = ?2",
                params![id, user_id],
            )?;
            Ok(())
        })
        .await
    }

    // ── Member Owned Forward Rules ──

    pub async fn list_member_forwards(&self, user_id: &str) -> Result<Vec<ForwardRuleRow>> {
        let user_id = user_id.to_string();
        self.read(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, node_id, owner_user_id, engine, protocol, listen_port, target_host, target_port,
                        target_inbound_id, tunnel_mode, tunnel_opts_json, sort_order, up_bytes, down_bytes, enabled, created_at,
                        tunnel_id, exit_port
                 FROM forward_rules WHERE owner_user_id = ?1 ORDER BY sort_order ASC, created_at ASC",
            )?;
            let rows = stmt.query_map(params![user_id], |r| {
                let opts_str: String = r.get(11)?;
                Ok(ForwardRuleRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    node_id: r.get(2)?,
                    owner_user_id: r.get(3)?,
                    tunnel_id: r.get(17)?,
                    exit_port: r.get(18)?,
                    engine: r.get(4)?,
                    protocol: r.get(5)?,
                    listen_port: r.get(6)?,
                    target_host: r.get(7)?,
                    target_port: r.get(8)?,
                    target_inbound_id: r.get(9)?,
                    tunnel_mode: r.get(10)?,
                    tunnel_opts: serde_json::from_str(&opts_str).unwrap_or_else(|_| serde_json::json!({})),
                    sort_order: r.get(12)?,
                    up_bytes: r.get(13)?,
                    down_bytes: r.get(14)?,
                    enabled: r.get::<_, i64>(15)? != 0,
                    created_at: r.get(16)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn reorder_forward_rules(&self, ordered_ids: Vec<String>) -> Result<()> {
        self.write(move |conn| {
            for (idx, fid) in ordered_ids.iter().enumerate() {
                conn.execute(
                    "UPDATE forward_rules SET sort_order = ?2 WHERE id = ?1",
                    params![fid, idx as i64],
                )?;
            }
            Ok(())
        })
        .await
    }

    pub async fn reset_user_forward_traffic(&self, user_id: &str) -> Result<()> {
        let user_id = user_id.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE users SET forward_used_up = 0, forward_used_down = 0 WHERE id = ?1",
                params![user_id],
            )?;
            Ok(())
        })
        .await
    }

    // ── Cross-Panel Federation Sharing ──

    fn hydrate_federation_nodes(
        conn: &rusqlite::Connection,
        shares: &mut [FederationShareRow],
    ) -> rusqlite::Result<()> {
        if shares.is_empty() {
            return Ok(());
        }
        let mut stmt =
            conn.prepare("SELECT share_id, node_id FROM federation_nodes ORDER BY node_id ASC")?;
        let mut map: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (sid, nid) = row?;
            map.entry(sid).or_default().push(nid);
        }
        for s in shares.iter_mut() {
            s.allowed_node_ids = map.remove(&s.id).unwrap_or_default();
        }
        Ok(())
    }

    pub async fn list_federation_shares(&self) -> Result<Vec<FederationShareRow>> {
        self.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, direction, peer_url, quota_bytes, used_bytes, enabled, notes, created_at
                 FROM federation_shares ORDER BY created_at DESC",
            )?;
            let mut out = Vec::new();
            for r in stmt.query_map([], |r| {
                Ok(FederationShareRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    direction: r.get(2)?,
                    peer_url: r.get(3)?,
                    allowed_node_ids: Vec::new(),
                    quota_bytes: r.get(4)?,
                    used_bytes: r.get(5)?,
                    enabled: r.get::<_, i64>(6)? != 0,
                    notes: r.get(7)?,
                    created_at: r.get(8)?,
                })
            })? {
                out.push(r?);
            }
            Self::hydrate_federation_nodes(conn, &mut out)?;
            Ok(out)
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_federation_share(
        &self,
        id: String,
        name: String,
        direction: String,
        peer_url: String,
        token_hash: String,
        secret_token: String,
        allowed_node_ids: Vec<String>,
        quota_bytes: i64,
        enabled: bool,
        notes: String,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO federation_shares (id, name, direction, peer_url, token_hash, secret_token, allowed_node_ids, quota_bytes, used_bytes, enabled, notes, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, '[]', ?7, 0, ?8, ?9, ?10)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name, direction=excluded.direction, peer_url=excluded.peer_url,
                   token_hash=CASE WHEN excluded.token_hash != '' THEN excluded.token_hash ELSE federation_shares.token_hash END,
                   secret_token=CASE WHEN excluded.secret_token != '' THEN excluded.secret_token ELSE federation_shares.secret_token END,
                   allowed_node_ids='[]', quota_bytes=excluded.quota_bytes,
                   enabled=excluded.enabled, notes=excluded.notes",
                params![id, name, direction, peer_url, token_hash, secret_token, quota_bytes, enabled as i64, notes, now],
            )?;
            tx.execute("DELETE FROM federation_nodes WHERE share_id = ?1", params![id])?;
            for nid in &allowed_node_ids {
                tx.execute(
                    "INSERT OR IGNORE INTO federation_nodes (share_id, node_id)
                     SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM nodes WHERE id = ?2)",
                    params![id, nid],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn get_federation_share_by_token_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<FederationShareRow>> {
        let token_hash = token_hash.to_string();
        self.read(move |conn| {
            let Some(row) = conn
                .query_row(
                    "SELECT id, name, direction, peer_url, quota_bytes, used_bytes, enabled, notes, created_at
                     FROM federation_shares WHERE token_hash = ?1 AND direction = 'outbound' AND enabled = 1",
                    params![token_hash],
                    |r| {
                        Ok(FederationShareRow {
                            id: r.get(0)?,
                            name: r.get(1)?,
                            direction: r.get(2)?,
                            peer_url: r.get(3)?,
                            allowed_node_ids: Vec::new(),
                            quota_bytes: r.get(4)?,
                            used_bytes: r.get(5)?,
                            enabled: r.get::<_, i64>(6)? != 0,
                            notes: r.get(7)?,
                            created_at: r.get(8)?,
                        })
                    },
                )
                .optional()?
            else {
                return Ok(None);
            };
            let mut vec = vec![row];
            Self::hydrate_federation_nodes(conn, &mut vec)?;
            Ok(vec.into_iter().next())
        })
        .await
    }

    pub async fn get_federation_secret_token(&self, id: &str) -> Result<Option<(FederationShareRow, String)>> {
        let id = id.to_string();
        self.read(move |conn| {
            let Some((row, token)) = conn
                .query_row(
                    "SELECT id, name, direction, peer_url, quota_bytes, used_bytes, enabled, notes, created_at, secret_token
                     FROM federation_shares WHERE id = ?1",
                    params![id],
                    |r| {
                        Ok((
                            FederationShareRow {
                                id: r.get(0)?,
                                name: r.get(1)?,
                                direction: r.get(2)?,
                                peer_url: r.get(3)?,
                                allowed_node_ids: Vec::new(),
                                quota_bytes: r.get(4)?,
                                used_bytes: r.get(5)?,
                                enabled: r.get::<_, i64>(6)? != 0,
                                notes: r.get(7)?,
                                created_at: r.get(8)?,
                            },
                            r.get::<_, String>(9)?,
                        ))
                    },
                )
                .optional()?
            else {
                return Ok(None);
            };
            let mut vec = vec![row];
            Self::hydrate_federation_nodes(conn, &mut vec)?;
            Ok(vec.into_iter().next().map(|r| (r, token)))
        })
        .await
    }

    pub async fn delete_federation_share(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM federation_shares WHERE id = ?1", params![id])?;
            Ok(())
        })
        .await
    }

    // ── TOTP 2FA, Alias/Speed Limit, Blocked IPs & Probe Latency Logs ──

    pub async fn get_user_totp_secret(&self, user_id: &str) -> Result<Option<(bool, String)>> {
        let user_id = user_id.to_string();
        self.read(move |conn| {
            conn.query_row(
                "SELECT totp_enabled, COALESCE(totp_secret_enc, '') FROM users WHERE id = ?1",
                params![user_id],
                |r| Ok((r.get::<_, i64>(0)? != 0, r.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(Into::into)
        })
        .await
    }

    pub async fn set_user_totp(
        &self,
        user_id: &str,
        enabled: bool,
        secret_enc: String,
    ) -> Result<()> {
        let user_id = user_id.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE users SET totp_enabled = ?2, totp_secret_enc = ?3 WHERE id = ?1",
                params![user_id, enabled as i64, secret_enc],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn update_user_alias_and_speed(
        &self,
        user_id: &str,
        sub_alias: String,
        speed_limit_mbps: i64,
    ) -> Result<()> {
        let user_id = user_id.to_string();
        let alias = sub_alias.trim().to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE users SET sub_alias = ?2, speed_limit_mbps = ?3 WHERE id = ?1",
                params![user_id, alias, speed_limit_mbps.max(0)],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn toggle_blocked_user_ip(
        &self,
        user_id: &str,
        ip: String,
        block: bool,
    ) -> Result<Vec<String>> {
        let user_id = user_id.to_string();
        self.write(move |conn| {
            let cur_str: String = conn
                .query_row(
                    "SELECT blocked_ips_json FROM users WHERE id = ?1",
                    params![user_id],
                    |r| r.get(0),
                )
                .unwrap_or_else(|_| "[]".into());
            let mut list: Vec<String> = serde_json::from_str(&cur_str).unwrap_or_default();
            if block {
                if !list.iter().any(|x| x == &ip) {
                    list.push(ip);
                }
            } else {
                list.retain(|x| x != &ip);
            }
            let next_str = serde_json::to_string(&list)?;
            conn.execute(
                "UPDATE users SET blocked_ips_json = ?2 WHERE id = ?1",
                params![user_id, next_str],
            )?;
            Ok(list)
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn insert_probe_latency_log(
        &self,
        scope: String,
        ref_id: String,
        node_id: String,
        target: String,
        ok: bool,
        rtt_ms: i64,
        error: String,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO probe_latency_logs (scope, ref_id, node_id, target, ok, rtt_ms, error, checked_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![scope, ref_id, node_id, target, ok as i64, rtt_ms, error, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn list_probe_latency_logs(
        &self,
        node_id: Option<&str>,
        scope: Option<&str>,
        limit: i64,
    ) -> Result<Vec<ProbeLatencyLogRow>> {
        let node_id = node_id.map(ToOwned::to_owned);
        let scope = scope.map(ToOwned::to_owned);
        let limit = limit.clamp(1, 500);
        self.read(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, scope, ref_id, node_id, target, ok, rtt_ms, error, checked_at
                 FROM probe_latency_logs
                 WHERE (?1 IS NULL OR node_id = ?1) AND (?2 IS NULL OR scope = ?2)
                 ORDER BY id DESC LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![node_id, scope, limit], |r| {
                Ok(ProbeLatencyLogRow {
                    id: r.get(0)?,
                    scope: r.get(1)?,
                    ref_id: r.get(2)?,
                    node_id: r.get(3)?,
                    target: r.get(4)?,
                    ok: r.get::<_, i64>(5)? != 0,
                    rtt_ms: r.get(6)?,
                    error: r.get(7)?,
                    checked_at: r.get(8)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn get_latest_probe_map(
        &self,
        scope: &str,
    ) -> Result<std::collections::HashMap<String, ProbeLatencyLogRow>> {
        let scope = scope.to_string();
        self.read(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, scope, ref_id, node_id, target, ok, rtt_ms, error, checked_at
                 FROM probe_latency_logs
                 WHERE scope = ?1
                 ORDER BY id DESC
                 LIMIT 1000",
            )?;
            let rows = stmt.query_map(params![scope], |r| {
                Ok(ProbeLatencyLogRow {
                    id: r.get(0)?,
                    scope: r.get(1)?,
                    ref_id: r.get(2)?,
                    node_id: r.get(3)?,
                    target: r.get(4)?,
                    ok: r.get::<_, i64>(5)? != 0,
                    rtt_ms: r.get(6)?,
                    error: r.get(7)?,
                    checked_at: r.get(8)?,
                })
            })?;
            let mut map = std::collections::HashMap::new();
            for r in rows {
                let row = r?;
                map.entry(row.ref_id.clone()).or_insert(row);
            }
            Ok(map)
        })
        .await
    }
}
