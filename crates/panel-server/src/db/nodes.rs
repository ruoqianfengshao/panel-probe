use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, OptionalExtension, Row};

use super::models::{NodeKernelRow, NodeRow};
use super::Db;

fn map_node(r: &Row) -> rusqlite::Result<NodeRow> {
    let tags_str: String = r.get(6)?;
    let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
    Ok(NodeRow {
        id: r.get(0)?,
        name: r.get(1)?,
        region_code: r.get(2)?,
        flag_emoji: r.get(3)?,
        public_host: r.get(4)?,
        probe_node_id: r.get(5)?,
        tags,
        billing_cycle: r.get(7)?,
        price_cents: r.get(8)?,
        currency: r.get(9)?,
        expires_at: r.get(10)?,
        traffic_reset_day: r.get(11)?,
        traffic_limit_bytes: r.get(12)?,
        traffic_used_up: r.get(13)?,
        traffic_used_down: r.get(14)?,
        traffic_reset_at: r.get(15)?,
        status: r.get(16)?,
        agent_version: r.get(17)?,
        applied_revision: r.get(18)?,
        last_error: r.get(19)?,
        last_seen_at: r.get(20)?,
        created_at: r.get(21)?,
    })
}

const NODE_SELECT: &str = "SELECT id, name, region_code, flag_emoji, public_host, probe_node_id, tags_json,
    billing_cycle, price_cents, currency, expires_at, traffic_reset_day,
    traffic_limit_bytes, traffic_used_up, traffic_used_down, traffic_reset_at,
    status, agent_version, applied_revision, last_error, last_seen_at, created_at FROM nodes";

impl Db {
    pub async fn list_nodes(&self) -> Result<Vec<NodeRow>> {
        self.read(|conn| {
            let sql = format!("{NODE_SELECT} ORDER BY created_at ASC");
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map([], map_node)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn get_node(&self, id: &str) -> Result<Option<NodeRow>> {
        let id = id.to_string();
        self.read(move |conn| {
            let sql = format!("{NODE_SELECT} WHERE id = ?1");
            conn.query_row(&sql, params![id], map_node)
                .optional()
                .map_err(Into::into)
        })
        .await
    }

    pub async fn find_node_by_token_hash(&self, token_hash: &str) -> Result<Option<NodeRow>> {
        let token_hash = token_hash.to_string();
        self.read(move |conn| {
            let sql = format!("{NODE_SELECT} WHERE agent_token_hash = ?1");
            conn.query_row(&sql, params![token_hash], map_node)
                .optional()
                .map_err(Into::into)
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_node(
        &self,
        id: String,
        name: String,
        region_code: String,
        flag_emoji: String,
        public_host: String,
        agent_token_hash: String,
        probe_node_id: Option<String>,
        tags: Vec<String>,
        billing_cycle: String,
        price_cents: i64,
        currency: String,
        expires_at: Option<i64>,
        traffic_reset_day: Option<i64>,
    ) -> Result<NodeRow> {
        let now = Utc::now().timestamp();
        let tags_json = serde_json::to_string(&tags)?;
        let id_clone = id.clone();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO nodes (id, name, region_code, flag_emoji, public_host, agent_token_hash, probe_node_id, tags_json, billing_cycle, price_cents, currency, expires_at, traffic_reset_day, status, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'pending', ?14)",
                params![
                    id, name, region_code, flag_emoji, public_host, agent_token_hash,
                    probe_node_id, tags_json, billing_cycle, price_cents, currency,
                    expires_at, traffic_reset_day, now
                ],
            )?;
            // Pre-populate default desired kernel specs (disabled until an inbound references them, or user enables)
            for (k, ver) in [("sing-box", "1.11.4"), ("xray", "26.3.27"), ("snell", "4.1.1"), ("mieru", "3.12.0")] {
                conn.execute(
                    "INSERT INTO node_kernels (node_id, kernel_type, desired_version, enabled) VALUES (?1, ?2, ?3, 0)",
                    params![id, k, ver],
                )?;
            }
            Ok(())
        })
        .await?;
        self.get_node(&id_clone)
            .await?
            .ok_or_else(|| anyhow::anyhow!("node disappeared after insert"))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn update_node(
        &self,
        id: &str,
        name: &str,
        region_code: &str,
        flag_emoji: &str,
        public_host: &str,
        probe_node_id: Option<String>,
        tags: Vec<String>,
        billing_cycle: &str,
        price_cents: i64,
        currency: &str,
        expires_at: Option<i64>,
        traffic_reset_day: Option<i64>,
    ) -> Result<()> {
        let id = id.to_string();
        let name = name.to_string();
        let region_code = region_code.to_string();
        let flag_emoji = flag_emoji.to_string();
        let public_host = public_host.to_string();
        let tags_json = serde_json::to_string(&tags)?;
        let billing_cycle = billing_cycle.to_string();
        let currency = currency.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE nodes SET name=?2, region_code=?3, flag_emoji=?4, public_host=?5, probe_node_id=?6,
                 tags_json=?7, billing_cycle=?8, price_cents=?9, currency=?10, expires_at=?11, traffic_reset_day=?12
                 WHERE id=?1",
                params![
                    id, name, region_code, flag_emoji, public_host, probe_node_id,
                    tags_json, billing_cycle, price_cents, currency, expires_at, traffic_reset_day
                ],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn update_node_traffic_limit(&self, id: &str, traffic_limit_bytes: i64) -> Result<()> {
        let id = id.to_string();
        let lim = traffic_limit_bytes.max(0);
        self.write(move |conn| {
            conn.execute(
                "UPDATE nodes SET traffic_limit_bytes = ?2 WHERE id = ?1",
                params![id, lim],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn reset_node_traffic(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "UPDATE nodes SET traffic_used_up = 0, traffic_used_down = 0, traffic_reset_at = ?2 WHERE id = ?1",
                params![id, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn rotate_node_token(&self, id: &str, new_token_hash: &str) -> Result<()> {
        let id = id.to_string();
        let new_token_hash = new_token_hash.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE nodes SET agent_token_hash = ?2 WHERE id = ?1",
                params![id, new_token_hash],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn delete_node(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM nodes WHERE id = ?1", params![id])?;
            Ok(())
        })
        .await
    }

    pub async fn update_node_agent_state(
        &self,
        node_id: &str,
        status: &str,
        agent_version: Option<&str>,
        applied_revision: Option<&str>,
        last_error: Option<&str>,
        running_kernels: Option<&std::collections::BTreeMap<String, String>>,
        installed_kernels: Option<&std::collections::BTreeMap<String, String>>,
    ) -> Result<()> {
        let node_id = node_id.to_string();
        let status = status.to_string();
        let agent_version = agent_version.map(ToOwned::to_owned);
        let applied_revision = applied_revision.map(ToOwned::to_owned);
        let last_error = last_error.map(ToOwned::to_owned);
        let running_kernels = running_kernels.cloned();
        let installed_kernels = installed_kernels.cloned();
        let now = Utc::now().timestamp();

        self.write(move |conn| {
            conn.execute(
                "UPDATE nodes SET status = ?2, last_seen_at = ?3,
                 agent_version = COALESCE(?4, agent_version),
                 applied_revision = COALESCE(?5, applied_revision),
                 last_error = COALESCE(?6, last_error)
                 WHERE id = ?1",
                params![node_id, status, now, agent_version, applied_revision, last_error],
            )?;
            if let Some(installed) = installed_kernels {
                for (k, ver) in installed {
                    conn.execute(
                        "UPDATE node_kernels SET active_version = ?3 WHERE node_id = ?1 AND kernel_type = ?2",
                        params![node_id, k, ver],
                    )?;
                }
            }
            if let Some(running) = running_kernels {
                for (k, st) in running {
                    conn.execute(
                        "UPDATE node_kernels SET running_status = ?3 WHERE node_id = ?1 AND kernel_type = ?2",
                        params![node_id, k, st],
                    )?;
                }
            }
            Ok(())
        })
        .await
    }

    pub async fn mark_stale_nodes_offline(&self, offline_threshold_secs: i64) -> Result<Vec<NodeRow>> {
        let cutoff = Utc::now().timestamp() - offline_threshold_secs;
        self.write(move |conn| {
            let sql = format!(
                "{NODE_SELECT} WHERE status = 'online' AND (last_seen_at IS NULL OR last_seen_at < ?1)"
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params![cutoff], map_node)?;
            let mut stale = Vec::new();
            for r in rows {
                stale.push(r?);
            }
            if !stale.is_empty() {
                conn.execute(
                    "UPDATE nodes SET status = 'offline' WHERE status = 'online' AND (last_seen_at IS NULL OR last_seen_at < ?1)",
                    params![cutoff],
                )?;
            }
            Ok(stale)
        })
        .await
    }

    pub async fn list_node_kernels(&self, node_id: &str) -> Result<Vec<NodeKernelRow>> {
        let node_id = node_id.to_string();
        self.read(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT node_id, kernel_type, desired_version, active_version, running_status, last_error, enabled
                 FROM node_kernels WHERE node_id = ?1 ORDER BY kernel_type",
            )?;
            let rows = stmt.query_map(params![node_id], |r| {
                Ok(NodeKernelRow {
                    node_id: r.get(0)?,
                    kernel_type: r.get(1)?,
                    desired_version: r.get(2)?,
                    active_version: r.get(3)?,
                    running_status: r.get(4)?,
                    last_error: r.get(5)?,
                    enabled: r.get::<_, i64>(6)? != 0,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn upsert_node_kernel(
        &self,
        node_id: &str,
        kernel_type: &str,
        desired_version: &str,
        enabled: bool,
    ) -> Result<()> {
        let node_id = node_id.to_string();
        let kernel_type = kernel_type.to_string();
        let desired_version = desired_version.to_string();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO node_kernels (node_id, kernel_type, desired_version, enabled)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(node_id, kernel_type) DO UPDATE SET
                 desired_version = excluded.desired_version, enabled = excluded.enabled",
                params![node_id, kernel_type, desired_version, enabled as i64],
            )?;
            Ok(())
        })
        .await
    }
}
