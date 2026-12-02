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
            let mut disabled_forwards = false;

            for d in deltas {
                if d.up_bytes == 0 && d.down_bytes == 0 {
                    continue;
                }
                if let Some(fwd_id) = d.inbound_id.strip_prefix("fwd:") {
                    tx.execute(
                        "UPDATE forward_rules SET up_bytes = up_bytes + ?2, down_bytes = down_bytes + ?3 WHERE id = ?1",
                        params![fwd_id, d.up_bytes, d.down_bytes],
                    )?;
                    if let Ok(Some(owner_id)) = tx.query_row(
                        "SELECT owner_user_id FROM forward_rules WHERE id = ?1",
                        params![fwd_id],
                        |r| r.get::<_, Option<String>>(0),
                    ) {
                        tx.execute(
                            "UPDATE users SET forward_used_up = forward_used_up + ?2, forward_used_down = forward_used_down + ?3 WHERE id = ?1",
                            params![owner_id, d.up_bytes, d.down_bytes],
                        )?;
                        if let Ok((f_up, f_down, f_lim)) = tx.query_row(
                            "SELECT forward_used_up, forward_used_down, forward_limit_bytes FROM users WHERE id = ?1",
                            params![owner_id],
                            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<i64>>(2)?)),
                        ) {
                            if let Some(lim) = f_lim.filter(|v| *v > 0) {
                                if f_up + f_down >= lim {
                                    let changed = tx.execute(
                                        "UPDATE forward_rules SET enabled = 0 WHERE owner_user_id = ?1 AND enabled = 1",
                                        params![owner_id],
                                    )?;
                                    if changed > 0 {
                                        disabled_forwards = true;
                                    }
                                }
                            }
                        }
                    }
                    continue;
                }
                let mult = mult_map.get(&d.inbound_id).copied().unwrap_or(1.0);
                let billed_up = ((d.up_bytes as f64) * mult).round() as i64;
                let billed_down = ((d.down_bytes as f64) * mult).round() as i64;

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
                    let entry = user_totals.entry(uid_key).or_insert((0, 0));
                    entry.0 += billed_up;
                    entry.1 += billed_down;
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

            Ok((changed, reset_users))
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
}
