use anyhow::Result;
use chrono::{Datelike, Utc};
use rusqlite::params;
use std::collections::HashMap;

use super::models::{AuditLogRow, TrafficDailyRow};
use super::Db;

#[derive(Debug, Clone)]
pub struct TrafficDelta {
    pub node_id: String,
    pub inbound_id: String,
    pub user_tag: String,
    pub up_bytes: i64,
    pub down_bytes: i64,
}

#[derive(Debug, Default)]
pub struct TrafficBatchOutcome {
    pub exhausted_users: Vec<String>,
    pub exhausted_pool_nodes: Vec<String>,
    pub exhausted_nodes: Vec<String>,
    pub disabled_forwards: bool,
}

impl Db {
    /// Applies a batched slice of traffic deltas inside a single SQLite transaction.
    pub async fn apply_traffic_batch(&self, deltas: Vec<TrafficDelta>) -> Result<TrafficBatchOutcome> {
        if deltas.is_empty() {
            return Ok(TrafficBatchOutcome::default());
        }
        let today = Utc::now().format("%Y-%m-%d").to_string();
        self.write(move |conn| {
            let tx = conn.transaction()?;

            // Cache inbound multipliers and user mapping
            let mut mult_map: HashMap<String, f64> = HashMap::new();
            {
                let mut stmt = tx.prepare("SELECT id, traffic_multiplier FROM inbounds")?;
                let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))?;
                for r in rows {
                    let (id, mult) = r?;
                    mult_map.insert(id, mult);
                }
            }

            let mut tag_to_user: HashMap<String, String> = HashMap::new();
            {
                let mut stmt = tx.prepare("SELECT id FROM users")?;
                let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
                for r in rows {
                    let uid = r?;
                    tag_to_user.insert(shared_proto::kernel_user_tag(&uid), uid);
                }
            }

            let mut user_totals: HashMap<String, (i64, i64)> = HashMap::new();
            let mut user_node_totals: HashMap<(String, String), (i64, i64)> = HashMap::new();
            let mut node_totals: HashMap<String, (i64, i64)> = HashMap::new();
            let mut disabled_forwards = false;

            for d in deltas {
                if d.up_bytes == 0 && d.down_bytes == 0 {
                    continue;
                }
                if let Some(fwd_id) = d.inbound_id.strip_prefix("fwd:") {
                    if fwd_id.starts_with("exit:") {
                        // Exit-side paired tunnel rule: entry side is the billing source of truth (prevents double counting)
                        continue;
                    }
                    let (mult, billing_mode) = tx
                        .query_row(
                            "SELECT COALESCE(t.traffic_multiplier, 1.0), COALESCE(t.billing_mode, 'both')
                             FROM forward_rules f
                             LEFT JOIN tunnels t ON t.id = f.tunnel_id
                             WHERE f.id = ?1",
                            params![fwd_id],
                            |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?)),
                        )
                        .unwrap_or_else(|_| (1.0, "both".to_string()));
                    let mult = if mult.is_finite() && mult >= 0.0 { mult } else { 1.0 };
                    let billed_up = match billing_mode.as_str() {
                        "down_only" => 0,
                        _ => ((d.up_bytes as f64) * mult).round() as i64,
                    };
                    let billed_down = match billing_mode.as_str() {
                        "up_only" => 0,
                        _ => ((d.down_bytes as f64) * mult).round() as i64,
                    };
                    let nt = node_totals.entry(d.node_id.clone()).or_insert((0, 0));
                    nt.0 += billed_up;
                    nt.1 += billed_down;
                    tx.execute(
                        "UPDATE forward_rules SET up_bytes = up_bytes + ?2, down_bytes = down_bytes + ?3 WHERE id = ?1",
                        params![fwd_id, billed_up, billed_down],
                    )?;
                    if let Ok(Some(owner_id)) = tx.query_row(
                        "SELECT owner_user_id FROM forward_rules WHERE id = ?1",
                        params![fwd_id],
                        |r| r.get::<_, Option<String>>(0),
                    ) {
                        tx.execute(
                            "UPDATE users SET forward_used_up = forward_used_up + ?2, forward_used_down = forward_used_down + ?3 WHERE id = ?1",
                            params![owner_id, billed_up, billed_down],
                        )?;
                        if let Ok((f_up, f_down, f_lim)) = tx.query_row(
                            "SELECT forward_used_up, forward_used_down, forward_limit_bytes FROM users WHERE id = ?1",
                            params![owner_id],
                            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<i64>>(2)?)),
                        ) {
                            if let Some(lim) = f_lim.filter(|v| *v > 0) {
                                let curr = f_up + f_down;
                                let prev = curr - billed_up - billed_down;
                                if prev < lim && curr >= lim {
                                    // Edge-triggered sync when crossing quota threshold
                                    disabled_forwards = true;
                                }
                            }
                        }
                    }
                    continue;
                }
                let mult = mult_map.get(&d.inbound_id).copied().unwrap_or(1.0);
                let billed_up = ((d.up_bytes as f64) * mult).round() as i64;
                let billed_down = ((d.down_bytes as f64) * mult).round() as i64;

                let nt = node_totals.entry(d.node_id.clone()).or_insert((0, 0));
                nt.0 += billed_up;
                nt.1 += billed_down;

                let uid_key = tag_to_user
                    .get(&d.user_tag)
                    .cloned()
                    .unwrap_or_else(|| d.user_tag.clone());

                tx.execute(
                    "INSERT INTO traffic_daily_stats (stat_date, user_id, node_id, inbound_id, uplink_bytes, downlink_bytes)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT(stat_date, user_id, node_id, inbound_id) DO UPDATE SET
                       uplink_bytes = uplink_bytes + excluded.uplink_bytes,
                       downlink_bytes = downlink_bytes + excluded.downlink_bytes",
                    params![today, uid_key, d.node_id, d.inbound_id, billed_up, billed_down],
                )?;

                if tag_to_user.contains_key(&d.user_tag) {
                    let entry = user_totals.entry(uid_key.clone()).or_insert((0, 0));
                    entry.0 += billed_up;
                    entry.1 += billed_down;
                    let un = user_node_totals.entry((uid_key, d.node_id)).or_insert((0, 0));
                    un.0 += billed_up;
                    un.1 += billed_down;
                }
            }

            // Update per-user per-node periodic usage
            let mut per_user_batch_nodes: HashMap<String, HashMap<String, i64>> = HashMap::new();
            for ((uid, nid), (up, down)) in &user_node_totals {
                tx.execute(
                    "INSERT INTO user_node_usage (user_id, node_id, used_up, used_down)
                     SELECT ?1, ?2, ?3, ?4 WHERE EXISTS (SELECT 1 FROM nodes WHERE id = ?2)
                     ON CONFLICT(user_id, node_id) DO UPDATE SET
                       used_up = used_up + excluded.used_up,
                       used_down = used_down + excluded.used_down",
                    params![uid, nid, up, down],
                )?;
                *per_user_batch_nodes
                    .entry(uid.clone())
                    .or_default()
                    .entry(nid.clone())
                    .or_insert(0) += up + down;
            }

            // Edge-detect crossing any per-node quota pool for affected users
            let mut exhausted_pool_nodes_set: std::collections::HashSet<String> =
                std::collections::HashSet::new();
            for (uid, node_deltas) in &per_user_batch_nodes {
                let user_plan_id: Option<String> = tx
                    .query_row("SELECT plan_id FROM users WHERE id = ?1", params![uid], |r| {
                        r.get(0)
                    })
                    .ok()
                    .flatten();
                // Effective pools: user-level pools if any, else plan-level pools
                let mut pools: Vec<(String, i64)> = {
                    let mut stmt = tx.prepare(
                        "SELECT id, traffic_limit_bytes FROM quota_pools WHERE user_id = ?1 AND traffic_limit_bytes > 0",
                    )?;
                    let rows = stmt
                        .query_map(params![uid], |r| Ok((r.get(0)?, r.get(1)?)))?
                        .filter_map(Result::ok)
                        .collect();
                    rows
                };
                if pools.is_empty() {
                    if let Some(ref pid) = user_plan_id {
                        let mut stmt = tx.prepare(
                            "SELECT id, traffic_limit_bytes FROM quota_pools WHERE plan_id = ?1 AND traffic_limit_bytes > 0",
                        )?;
                        let rows = stmt
                            .query_map(params![pid], |r| Ok((r.get(0)?, r.get(1)?)))?
                            .filter_map(Result::ok)
                            .collect();
                        pools = rows;
                    }
                }
                for (pool_id, limit) in pools {
                    let pool_nids: Vec<String> = {
                        let mut stmt = tx.prepare(
                            "SELECT node_id FROM quota_pool_nodes WHERE pool_id = ?1",
                        )?;
                        let rows = stmt
                            .query_map(params![pool_id], |r| r.get(0))?
                            .filter_map(Result::ok)
                            .collect();
                        rows
                    };
                    let batch_delta: i64 = pool_nids
                        .iter()
                        .filter_map(|nid| node_deltas.get(nid))
                        .sum();
                    if batch_delta <= 0 {
                        continue;
                    }
                    let curr_used: i64 = tx
                        .query_row(
                            "SELECT COALESCE(SUM(u.used_up + u.used_down), 0)
                             FROM user_node_usage u
                             JOIN quota_pool_nodes qpn ON qpn.node_id = u.node_id
                             WHERE u.user_id = ?1 AND qpn.pool_id = ?2",
                            params![uid, pool_id],
                            |r| r.get(0),
                        )
                        .unwrap_or(0);
                    let prev_used = curr_used - batch_delta;
                    if prev_used < limit && curr_used >= limit {
                        for nid in pool_nids {
                            exhausted_pool_nodes_set.insert(nid);
                        }
                    }
                }
            }

            // Update node monthly traffic counters and edge-detect crossing node cap
            let mut exhausted_nodes = Vec::new();
            for (nid, (up, down)) in node_totals {
                tx.execute(
                    "UPDATE nodes SET traffic_used_up = traffic_used_up + ?2, traffic_used_down = traffic_used_down + ?3 WHERE id = ?1",
                    params![nid, up, down],
                )?;
                if let Ok((n_up, n_down, n_lim)) = tx.query_row(
                    "SELECT traffic_used_up, traffic_used_down, traffic_limit_bytes FROM nodes WHERE id = ?1",
                    params![nid],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)),
                ) {
                    if n_lim > 0 {
                        let curr = n_up + n_down;
                        let prev = curr - up - down;
                        if prev < n_lim && curr >= n_lim {
                            exhausted_nodes.push(nid);
                        }
                    }
                }
            }

            let mut newly_exhausted = Vec::new();
            for (uid, (up, down)) in user_totals {
                tx.execute(
                    "UPDATE users SET traffic_used_up = traffic_used_up + ?2, traffic_used_down = traffic_used_down + ?3 WHERE id = ?1",
                    params![uid, up, down],
                )?;
                let row: Option<(i64, i64, Option<i64>, Option<i64>, String)> = tx
                    .query_row(
                        "SELECT u.traffic_used_up, u.traffic_used_down, u.traffic_limit_bytes, p.traffic_limit_bytes, u.status
                         FROM users u LEFT JOIN plans p ON u.plan_id = p.id WHERE u.id = ?1",
                        params![uid],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )
                    .ok();
                if let Some((u_up, u_down, u_lim, p_lim, status)) = row {
                    let effective_limit = u_lim.or(p_lim).unwrap_or(0);
                    if effective_limit > 0 && (u_up + u_down) >= effective_limit && status == "active" {
                        tx.execute(
                            "UPDATE users SET status = 'exhausted' WHERE id = ?1",
                            params![uid],
                        )?;
                        newly_exhausted.push(uid);
                    }
                }
            }

            tx.commit()?;
            Ok(TrafficBatchOutcome {
                exhausted_users: newly_exhausted,
                exhausted_pool_nodes: exhausted_pool_nodes_set.into_iter().collect(),
                exhausted_nodes,
                disabled_forwards,
            })
        })
        .await
    }

    /// Runs periodic maintenance: marks expired users, resets monthly quota users on their reset_day.
    pub async fn run_user_lifecycle_sweep(&self) -> Result<(Vec<String>, Vec<String>)> {
        let now_dt = Utc::now();
        let now = now_dt.timestamp();
        let day_of_month = now_dt.day() as i64;
        let today_start = now - (now % 86400);

        self.write(move |conn| {
            let mut changed = Vec::new();
            // 1. Mark newly expired active users
            {
                let mut stmt = conn.prepare(
                    "SELECT id FROM users WHERE role = 'member' AND status = 'active' AND expires_at IS NOT NULL AND expires_at <= ?1",
                )?;
                let rows = stmt.query_map(params![now], |r| r.get::<_, String>(0))?;
                for r in rows {
                    changed.push(r?);
                }
            }
            if !changed.is_empty() {
                conn.execute(
                    "UPDATE users SET status = 'expired' WHERE role = 'member' AND status = 'active' AND expires_at IS NOT NULL AND expires_at <= ?1",
                    params![now],
                )?;
            }

            // 2. Monthly traffic reset for plans with reset_day == today
            let mut reset_users = Vec::new();
            {
                let mut stmt = conn.prepare(
                    "SELECT u.id FROM users u JOIN plans p ON u.plan_id = p.id
                     WHERE p.reset_day = ?1
                       AND (u.traffic_reset_at IS NULL OR u.traffic_reset_at < ?2)
                       AND (u.traffic_used_up > 0 OR u.traffic_used_down > 0 OR u.status = 'exhausted')",
                )?;
                let rows = stmt.query_map(params![day_of_month, today_start], |r| r.get::<_, String>(0))?;
                for r in rows {
                    reset_users.push(r?);
                }
            }
            if !reset_users.is_empty() {
                conn.execute(
                    "UPDATE users SET traffic_used_up = 0, traffic_used_down = 0, traffic_reset_at = ?2,
                     status = CASE WHEN status = 'exhausted' AND (expires_at IS NULL OR expires_at > ?3) THEN 'active' ELSE status END
                     WHERE id IN (
                       SELECT u.id FROM users u JOIN plans p ON u.plan_id = p.id
                       WHERE p.reset_day = ?1 AND (u.traffic_reset_at IS NULL OR u.traffic_reset_at < ?2)
                     )",
                    params![day_of_month, now, now],
                )?;
                for uid in &reset_users {
                    conn.execute(
                        "DELETE FROM user_node_usage WHERE user_id = ?1",
                        params![uid],
                    )?;
                }
            }

            // 2b. Monthly traffic reset for nodes with traffic_reset_day == today
            let mut reset_nodes = Vec::new();
            {
                let mut stmt = conn.prepare(
                    "SELECT id FROM nodes
                     WHERE traffic_reset_day = ?1
                       AND (traffic_reset_at IS NULL OR traffic_reset_at < ?2)
                       AND (traffic_used_up > 0 OR traffic_used_down > 0)",
                )?;
                let rows = stmt.query_map(params![day_of_month, today_start], |r| r.get::<_, String>(0))?;
                for r in rows {
                    reset_nodes.push(r?);
                }
            }
            if !reset_nodes.is_empty() {
                conn.execute(
                    "UPDATE nodes SET traffic_used_up = 0, traffic_used_down = 0, traffic_reset_at = ?2
                     WHERE traffic_reset_day = ?1
                       AND (traffic_reset_at IS NULL OR traffic_reset_at < ?3)",
                    params![day_of_month, now, today_start],
                )?;
                for nid in reset_nodes {
                    reset_users.push(format!("node:{nid}"));
                }
            }

            // 3. Auto-resume temporary IP-over-limit paused users once cooldown elapses
            {
                let mut stmt = conn.prepare(
                    "SELECT id FROM users WHERE status = 'temp_paused' AND temp_paused_until IS NOT NULL AND temp_paused_until <= ?1",
                )?;
                let rows = stmt.query_map(params![now], |r| r.get::<_, String>(0))?;
                for r in rows {
                    reset_users.push(r?);
                }
            }
            conn.execute(
                "UPDATE users SET status = 'active', temp_paused_until = NULL
                 WHERE status = 'temp_paused' AND temp_paused_until IS NOT NULL AND temp_paused_until <= ?1",
                params![now],
            )?;

            // 4. Cleanup expired sessions & old pull logs according to monitor_retention_days
            conn.execute("DELETE FROM sessions WHERE expires_at <= ?1", params![now])?;
            let retention_days: i64 = conn
                .query_row(
                    "SELECT value_json FROM system_settings WHERE key = 'monitor_retention_days'",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|v| v.as_i64())
                .unwrap_or(30)
                .clamp(1, 365);
            conn.execute(
                "DELETE FROM sub_pull_logs WHERE created_at < ?1",
                params![now - retention_days * 86400],
            )?;
            conn.execute(
                "DELETE FROM probe_latency_logs WHERE checked_at < ?1",
                params![now - retention_days * 86400],
            )?;
            conn.execute(
                "DELETE FROM audit_logs WHERE created_at < ?1",
                params![now - retention_days * 86400],
            )?;

            Ok((changed, reset_users))
        })
        .await
    }

    /// Finds active users expiring within `notice_days` who haven't been notified in this window yet,
    /// marks `last_expiry_notified_at`, and returns `(username, tg_chat_id, expires_at)`.
    pub async fn claim_expiring_users_for_notice(
        &self,
        notice_days: i64,
    ) -> Result<Vec<(String, String, i64)>> {
        let now = Utc::now().timestamp();
        let window_secs = notice_days.max(1) * 86400;
        let deadline = now + window_secs;
        let cooldown = now - window_secs;

        self.write(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, username, tg_chat_id, expires_at
                 FROM users
                 WHERE status = 'active'
                   AND expires_at IS NOT NULL
                   AND expires_at > ?1
                   AND expires_at <= ?2
                   AND (last_expiry_notified_at IS NULL OR last_expiry_notified_at < ?3)",
            )?;
            let rows = stmt.query_map(params![now, deadline, cooldown], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })?;
            let mut out = Vec::new();
            let mut ids = Vec::new();
            for r in rows {
                let (id, username, tg_chat_id, exp) = r?;
                ids.push(id);
                out.push((username, tg_chat_id, exp));
            }
            for id in ids {
                conn.execute(
                    "UPDATE users SET last_expiry_notified_at = ?2 WHERE id = ?1",
                    params![id, now],
                )?;
            }
            Ok(out)
        })
        .await
    }

    pub async fn get_daily_traffic(&self, days: i64) -> Result<Vec<TrafficDailyRow>> {
        let cutoff = (Utc::now() - chrono::Duration::days(days.clamp(1, 90)))
            .format("%Y-%m-%d")
            .to_string();
        self.read(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT stat_date, user_id, node_id, inbound_id, uplink_bytes, downlink_bytes
                 FROM traffic_daily_stats WHERE stat_date >= ?1 ORDER BY stat_date ASC",
            )?;
            let rows = stmt.query_map(params![cutoff], |r| {
                Ok(TrafficDailyRow {
                    stat_date: r.get(0)?,
                    user_id: r.get(1)?,
                    node_id: r.get(2)?,
                    inbound_id: r.get(3)?,
                    uplink_bytes: r.get(4)?,
                    downlink_bytes: r.get(5)?,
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

    pub async fn list_audit_logs(&self, limit: i64) -> Result<Vec<AuditLogRow>> {
        let limit = limit.clamp(1, 500);
        self.read(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, actor_id, action, target, detail_json, ip, created_at
                 FROM audit_logs ORDER BY id DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit], |r| {
                let d: String = r.get(4)?;
                Ok(AuditLogRow {
                    id: r.get(0)?,
                    actor_id: r.get(1)?,
                    action: r.get(2)?,
                    target: r.get(3)?,
                    detail: serde_json::from_str(&d).unwrap_or_else(|_| serde_json::json!({})),
                    ip: r.get(5)?,
                    created_at: r.get(6)?,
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

    pub async fn query_audit_logs(
        &self,
        actions: Vec<String>,
        actors: Vec<String>,
        q: String,
        page: usize,
        page_size: usize,
    ) -> Result<(Vec<AuditLogRow>, usize, Vec<String>, Vec<String>)> {
        let page = page.max(1);
        let page_size = page_size.clamp(1, 200);
        let offset = (page - 1).saturating_mul(page_size) as i64;
        let limit = page_size as i64;
        self.read(move |conn| {
            let mut conds: Vec<String> = Vec::new();
            let mut bind_vals: Vec<rusqlite::types::Value> = Vec::new();

            if !actions.is_empty() {
                let placeholders: Vec<String> = actions.iter().map(|_| "?".to_string()).collect();
                conds.push(format!("action IN ({})", placeholders.join(", ")));
                for a in actions {
                    bind_vals.push(rusqlite::types::Value::Text(a));
                }
            }
            if !actors.is_empty() {
                let placeholders: Vec<String> = actors.iter().map(|_| "?".to_string()).collect();
                conds.push(format!("actor_id IN ({})", placeholders.join(", ")));
                for a in actors {
                    bind_vals.push(rusqlite::types::Value::Text(a));
                }
            }
            let kw = q.trim().to_lowercase();
            if !kw.is_empty() {
                let pattern = format!("%{kw}%");
                conds.push(
                    "(LOWER(action) LIKE ? OR LOWER(actor_id) LIKE ? OR LOWER(target) LIKE ? OR LOWER(detail_json) LIKE ? OR LOWER(ip) LIKE ?)".to_string(),
                );
                for _ in 0..5 {
                    bind_vals.push(rusqlite::types::Value::Text(pattern.clone()));
                }
            }

            let where_sql = if conds.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", conds.join(" AND "))
            };

            let count_sql = format!("SELECT COUNT(*) FROM audit_logs {where_sql}");
            let total: i64 = conn.query_row(
                &count_sql,
                rusqlite::params_from_iter(bind_vals.iter()),
                |r| r.get(0),
            )?;

            let mut page_vals = bind_vals;
            page_vals.push(rusqlite::types::Value::Integer(limit));
            page_vals.push(rusqlite::types::Value::Integer(offset));
            let query_sql = format!(
                "SELECT id, actor_id, action, target, detail_json, ip, created_at
                 FROM audit_logs {where_sql} ORDER BY id DESC LIMIT ? OFFSET ?"
            );
            let mut stmt = conn.prepare(&query_sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(page_vals.iter()), |r| {
                let d: String = r.get(4)?;
                Ok(AuditLogRow {
                    id: r.get(0)?,
                    actor_id: r.get(1)?,
                    action: r.get(2)?,
                    target: r.get(3)?,
                    detail: serde_json::from_str(&d).unwrap_or_else(|_| serde_json::json!({})),
                    ip: r.get(5)?,
                    created_at: r.get(6)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }

            let mut avail_actions = Vec::new();
            let mut a_stmt = conn.prepare("SELECT DISTINCT action FROM audit_logs ORDER BY action ASC")?;
            for r in a_stmt.query_map([], |r| r.get::<_, String>(0))? {
                avail_actions.push(r?);
            }

            let mut avail_actors = Vec::new();
            let mut u_stmt = conn.prepare("SELECT DISTINCT actor_id FROM audit_logs ORDER BY actor_id ASC")?;
            for r in u_stmt.query_map([], |r| r.get::<_, String>(0))? {
                avail_actors.push(r?);
            }

            Ok((out, total.max(0) as usize, avail_actions, avail_actors))
        })
        .await
    }

    pub async fn get_detailed_statistics(
        &self,
        days: i64,
        node_id: Option<String>,
        user_id: Option<String>,
    ) -> Result<serde_json::Value> {
        let days = days.clamp(1, 90);
        let cutoff = (Utc::now() - chrono::Duration::days(days - 1))
            .format("%Y-%m-%d")
            .to_string();
        let node_filter = node_id.filter(|s| !s.trim().is_empty());
        let user_filter = user_id.filter(|s| !s.trim().is_empty());

        self.read(move |conn| {
            // 1. Daily trend (filtered by node_id and/or user_id if specified)
            let mut daily_conds = vec!["stat_date >= ?".to_string()];
            let mut daily_params: Vec<rusqlite::types::Value> =
                vec![rusqlite::types::Value::Text(cutoff.clone())];
            if let Some(ref nid) = node_filter {
                daily_conds.push("node_id = ?".to_string());
                daily_params.push(rusqlite::types::Value::Text(nid.clone()));
            }
            if let Some(ref uid) = user_filter {
                daily_conds.push("user_id = ?".to_string());
                daily_params.push(rusqlite::types::Value::Text(uid.clone()));
            }
            let daily_sql = format!(
                "SELECT stat_date, COALESCE(SUM(uplink_bytes), 0), COALESCE(SUM(downlink_bytes), 0)
                 FROM traffic_daily_stats
                 WHERE {}
                 GROUP BY stat_date
                 ORDER BY stat_date ASC",
                daily_conds.join(" AND ")
            );
            let mut d_stmt = conn.prepare(&daily_sql)?;
            let daily_rows = d_stmt.query_map(rusqlite::params_from_iter(daily_params.iter()), |r| {
                let up: i64 = r.get(1)?;
                let down: i64 = r.get(2)?;
                Ok(serde_json::json!({
                    "date": r.get::<_, String>(0)?,
                    "up": up,
                    "down": down,
                    "total": up + down,
                }))
            })?;
            let mut daily = Vec::new();
            let mut total_up: i64 = 0;
            let mut total_down: i64 = 0;
            let mut peak_date = String::new();
            let mut peak_bytes: i64 = 0;
            for r in daily_rows {
                let v = r?;
                let u = v["up"].as_i64().unwrap_or(0);
                let d = v["down"].as_i64().unwrap_or(0);
                total_up += u;
                total_down += d;
                if u + d > peak_bytes {
                    peak_bytes = u + d;
                    peak_date = v["date"].as_str().unwrap_or("").to_string();
                }
                daily.push(v);
            }

            // 2. Per-node stats in window (optionally filtered by user_id)
            let mut node_join_cond = "t.node_id = n.id AND t.stat_date >= ?".to_string();
            let mut node_params: Vec<rusqlite::types::Value> =
                vec![rusqlite::types::Value::Text(cutoff.clone())];
            if let Some(ref uid) = user_filter {
                node_join_cond.push_str(" AND t.user_id = ?");
                node_params.push(rusqlite::types::Value::Text(uid.clone()));
            }
            let mut node_where = String::new();
            if let Some(ref nid) = node_filter {
                node_where = "WHERE n.id = ?".to_string();
                node_params.push(rusqlite::types::Value::Text(nid.clone()));
            }
            let node_sql = format!(
                "SELECT n.id, n.name, n.flag_emoji, n.region_code, n.status,
                        COALESCE(SUM(t.uplink_bytes), 0) AS up_bytes,
                        COALESCE(SUM(t.downlink_bytes), 0) AS down_bytes,
                        COUNT(DISTINCT CASE WHEN (t.uplink_bytes + t.downlink_bytes) > 0 THEN t.user_id END) AS active_users,
                        COUNT(DISTINCT CASE WHEN (t.uplink_bytes + t.downlink_bytes) > 0 THEN t.inbound_id END) AS active_inbounds,
                        COALESCE((SELECT SUM(f.up_bytes) FROM forward_rules f WHERE f.node_id = n.id), 0) AS fwd_up,
                        COALESCE((SELECT SUM(f.down_bytes) FROM forward_rules f WHERE f.node_id = n.id), 0) AS fwd_down
                 FROM nodes n
                 LEFT JOIN traffic_daily_stats t ON {node_join_cond}
                 {node_where}
                 GROUP BY n.id
                 ORDER BY (up_bytes + down_bytes) DESC, n.name ASC"
            );
            let mut n_stmt = conn.prepare(&node_sql)?;
            let node_rows = n_stmt.query_map(rusqlite::params_from_iter(node_params.iter()), |r| {
                let up: i64 = r.get(5)?;
                let down: i64 = r.get(6)?;
                let fwd_up: i64 = r.get(9)?;
                let fwd_down: i64 = r.get(10)?;
                Ok(serde_json::json!({
                    "node_id": r.get::<_, String>(0)?,
                    "node_name": r.get::<_, String>(1)?,
                    "flag_emoji": r.get::<_, String>(2)?,
                    "region_code": r.get::<_, String>(3)?,
                    "status": r.get::<_, String>(4)?,
                    "uplink_bytes": up,
                    "downlink_bytes": down,
                    "total_bytes": up + down,
                    "active_users": r.get::<_, i64>(7)?,
                    "active_inbounds": r.get::<_, i64>(8)?,
                    "forward_up_bytes": fwd_up,
                    "forward_down_bytes": fwd_down,
                    "forward_total_bytes": fwd_up + fwd_down,
                }))
            })?;
            let mut by_node = Vec::new();
            for r in node_rows {
                by_node.push(r?);
            }

            // 3. Per-user stats in window (optionally filtered by node_id)
            let mut user_join_cond = "t.user_id = u.id AND t.stat_date >= ?".to_string();
            let mut user_params: Vec<rusqlite::types::Value> =
                vec![rusqlite::types::Value::Text(cutoff.clone())];
            if let Some(ref nid) = node_filter {
                user_join_cond.push_str(" AND t.node_id = ?");
                user_params.push(rusqlite::types::Value::Text(nid.clone()));
            }
            let mut user_where = String::new();
            if let Some(ref uid) = user_filter {
                user_where = "WHERE u.id = ?".to_string();
                user_params.push(rusqlite::types::Value::Text(uid.clone()));
            }
            let user_sql = format!(
                "SELECT u.id, u.username, COALESCE(p.name, '') AS plan_name, u.status,
                        COALESCE(SUM(t.uplink_bytes), 0) AS period_up,
                        COALESCE(SUM(t.downlink_bytes), 0) AS period_down,
                        u.traffic_used_up, u.traffic_used_down,
                        COALESCE(u.traffic_limit_bytes, p.traffic_limit_bytes, 0) AS eff_limit,
                        u.forward_used_up, u.forward_used_down,
                        COUNT(DISTINCT CASE WHEN (t.uplink_bytes + t.downlink_bytes) > 0 THEN t.node_id END) AS active_nodes
                 FROM users u
                 LEFT JOIN plans p ON u.plan_id = p.id
                 LEFT JOIN traffic_daily_stats t ON {user_join_cond}
                 {user_where}
                 GROUP BY u.id
                 ORDER BY (period_up + period_down) DESC, (u.traffic_used_up + u.traffic_used_down) DESC, u.username ASC"
            );
            let mut u_stmt = conn.prepare(&user_sql)?;
            let user_rows = u_stmt.query_map(rusqlite::params_from_iter(user_params.iter()), |r| {
                let p_up: i64 = r.get(4)?;
                let p_down: i64 = r.get(5)?;
                let l_up: i64 = r.get(6)?;
                let l_down: i64 = r.get(7)?;
                let f_up: i64 = r.get(9)?;
                let f_down: i64 = r.get(10)?;
                Ok(serde_json::json!({
                    "user_id": r.get::<_, String>(0)?,
                    "username": r.get::<_, String>(1)?,
                    "plan_name": r.get::<_, String>(2)?,
                    "status": r.get::<_, String>(3)?,
                    "period_up": p_up,
                    "period_down": p_down,
                    "period_total": p_up + p_down,
                    "lifetime_up": l_up,
                    "lifetime_down": l_down,
                    "lifetime_total": l_up + l_down,
                    "traffic_limit_bytes": r.get::<_, i64>(8)?,
                    "forward_used_up": f_up,
                    "forward_used_down": f_down,
                    "forward_used_total": f_up + f_down,
                    "active_nodes": r.get::<_, i64>(11)?,
                }))
            })?;
            let mut by_user = Vec::new();
            for r in user_rows {
                by_user.push(r?);
            }

            // 4. Per-inbound / protocol stats in window
            let mut inb_conds = vec!["t.stat_date >= ?".to_string()];
            let mut inb_params: Vec<rusqlite::types::Value> =
                vec![rusqlite::types::Value::Text(cutoff.clone())];
            if let Some(ref nid) = node_filter {
                inb_conds.push("t.node_id = ?".to_string());
                inb_params.push(rusqlite::types::Value::Text(nid.clone()));
            }
            if let Some(ref uid) = user_filter {
                inb_conds.push("t.user_id = ?".to_string());
                inb_params.push(rusqlite::types::Value::Text(uid.clone()));
            }
            let inb_sql = format!(
                "SELECT t.inbound_id,
                        COALESCE(i.tag, t.inbound_id) AS tag,
                        COALESCE(i.protocol, 'unknown') AS protocol,
                        t.node_id,
                        COALESCE(n.name, t.node_id) AS node_name,
                        COALESCE(SUM(t.uplink_bytes), 0) AS up_bytes,
                        COALESCE(SUM(t.downlink_bytes), 0) AS down_bytes,
                        COUNT(DISTINCT CASE WHEN (t.uplink_bytes + t.downlink_bytes) > 0 THEN t.user_id END) AS active_users
                 FROM traffic_daily_stats t
                 LEFT JOIN inbounds i ON t.inbound_id = i.id
                 LEFT JOIN nodes n ON t.node_id = n.id
                 WHERE {}
                 GROUP BY t.inbound_id, t.node_id
                 ORDER BY (up_bytes + down_bytes) DESC",
                inb_conds.join(" AND ")
            );
            let mut i_stmt = conn.prepare(&inb_sql)?;
            let inb_rows = i_stmt.query_map(rusqlite::params_from_iter(inb_params.iter()), |r| {
                let up: i64 = r.get(5)?;
                let down: i64 = r.get(6)?;
                Ok(serde_json::json!({
                    "inbound_id": r.get::<_, String>(0)?,
                    "tag": r.get::<_, String>(1)?,
                    "protocol": r.get::<_, String>(2)?,
                    "node_id": r.get::<_, String>(3)?,
                    "node_name": r.get::<_, String>(4)?,
                    "uplink_bytes": up,
                    "downlink_bytes": down,
                    "total_bytes": up + down,
                    "active_users": r.get::<_, i64>(7)?,
                }))
            })?;
            let mut by_inbound = Vec::new();
            for r in inb_rows {
                by_inbound.push(r?);
            }

            let active_nodes_count = by_node
                .iter()
                .filter(|v| v["total_bytes"].as_i64().unwrap_or(0) > 0)
                .count();
            let active_users_count = by_user
                .iter()
                .filter(|v| v["period_total"].as_i64().unwrap_or(0) > 0)
                .count();

            Ok(serde_json::json!({
                "days": days,
                "cutoff": cutoff,
                "summary": {
                    "total_up": total_up,
                    "total_down": total_down,
                    "total_bytes": total_up + total_down,
                    "avg_daily_bytes": (total_up + total_down) / days.max(1),
                    "peak_date": peak_date,
                    "peak_bytes": peak_bytes,
                    "active_nodes": active_nodes_count,
                    "active_users": active_users_count,
                },
                "daily": daily,
                "by_node": by_node,
                "by_user": by_user,
                "by_inbound": by_inbound,
            }))
        })
        .await
    }
}
