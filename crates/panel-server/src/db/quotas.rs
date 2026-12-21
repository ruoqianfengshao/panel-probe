use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, Connection};
use std::collections::HashMap;

use super::models::{PlanRow, QuotaPoolInput, QuotaPoolRow, UserRow};
use super::Db;

pub(crate) fn hydrate_plan_quota_pools(
    conn: &Connection,
    plans: &mut [PlanRow],
) -> rusqlite::Result<()> {
    if plans.is_empty() {
        return Ok(());
    }
    let mut node_map: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT qpn.pool_id, qpn.node_id
             FROM quota_pool_nodes qpn
             JOIN quota_pools qp ON qp.id = qpn.pool_id
             WHERE qp.plan_id IS NOT NULL
             ORDER BY qpn.node_id ASC",
        )?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (pool_id, node_id) = row?;
            node_map.entry(pool_id).or_default().push(node_id);
        }
    }
    let mut pool_map: HashMap<String, Vec<QuotaPoolRow>> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, plan_id, name, traffic_limit_bytes
             FROM quota_pools
             WHERE plan_id IS NOT NULL
             ORDER BY sort_order ASC, created_at ASC",
        )?;
        for row in stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })? {
            let (id, plan_id, name, traffic_limit_bytes) = row?;
            let node_ids = node_map.remove(&id).unwrap_or_default();
            pool_map.entry(plan_id).or_default().push(QuotaPoolRow {
                id,
                name,
                node_ids,
                traffic_limit_bytes,
            });
        }
    }
    for p in plans.iter_mut() {
        p.quota_pools = pool_map.remove(&p.id).unwrap_or_default();
    }
    Ok(())
}

pub(crate) fn hydrate_user_quota_pools(
    conn: &Connection,
    users: &mut [UserRow],
) -> rusqlite::Result<()> {
    if users.is_empty() {
        return Ok(());
    }
    let mut node_map: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT qpn.pool_id, qpn.node_id
             FROM quota_pool_nodes qpn
             JOIN quota_pools qp ON qp.id = qpn.pool_id
             WHERE qp.user_id IS NOT NULL
             ORDER BY qpn.node_id ASC",
        )?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (pool_id, node_id) = row?;
            node_map.entry(pool_id).or_default().push(node_id);
        }
    }
    let mut pool_map: HashMap<String, Vec<QuotaPoolRow>> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, user_id, name, traffic_limit_bytes
             FROM quota_pools
             WHERE user_id IS NOT NULL
             ORDER BY sort_order ASC, created_at ASC",
        )?;
        for row in stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })? {
            let (id, user_id, name, traffic_limit_bytes) = row?;
            let node_ids = node_map.remove(&id).unwrap_or_default();
            pool_map.entry(user_id).or_default().push(QuotaPoolRow {
                id,
                name,
                node_ids,
                traffic_limit_bytes,
            });
        }
    }
    for u in users.iter_mut() {
        u.quota_pools = pool_map.remove(&u.id).unwrap_or_default();
    }
    Ok(())
}

impl Db {
    pub async fn replace_plan_quota_pools(
        &self,
        plan_id: &str,
        pools: Vec<QuotaPoolInput>,
    ) -> Result<()> {
        let plan_id = plan_id.to_string();
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM quota_pools WHERE plan_id = ?1", params![plan_id])?;
            for (idx, pool) in pools.into_iter().enumerate() {
                if pool.node_ids.is_empty() || pool.traffic_limit_bytes <= 0 {
                    continue;
                }
                let pid = pool
                    .id
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                tx.execute(
                    "INSERT INTO quota_pools (id, plan_id, user_id, name, traffic_limit_bytes, sort_order, created_at)
                     VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6)",
                    params![pid, plan_id, pool.name.trim(), pool.traffic_limit_bytes, idx as i64, now],
                )?;
                for nid in pool.node_ids {
                    tx.execute(
                        "INSERT OR IGNORE INTO quota_pool_nodes (pool_id, node_id)
                         SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM nodes WHERE id = ?2)",
                        params![pid, nid],
                    )?;
                }
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn replace_user_quota_pools(
        &self,
        user_id: &str,
        pools: Vec<QuotaPoolInput>,
    ) -> Result<()> {
        let user_id = user_id.to_string();
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM quota_pools WHERE user_id = ?1", params![user_id])?;
            for (idx, pool) in pools.into_iter().enumerate() {
                if pool.node_ids.is_empty() || pool.traffic_limit_bytes <= 0 {
                    continue;
                }
                let pid = pool
                    .id
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                tx.execute(
                    "INSERT INTO quota_pools (id, plan_id, user_id, name, traffic_limit_bytes, sort_order, created_at)
                     VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6)",
                    params![pid, user_id, pool.name.trim(), pool.traffic_limit_bytes, idx as i64, now],
                )?;
                for nid in pool.node_ids {
                    tx.execute(
                        "INSERT OR IGNORE INTO quota_pool_nodes (pool_id, node_id)
                         SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM nodes WHERE id = ?2)",
                        params![pid, nid],
                    )?;
                }
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    /// Returns map of `(user_id, node_id) -> (used_up, used_down)` for the current billing period.
    pub async fn list_all_user_node_usage(&self) -> Result<HashMap<(String, String), (i64, i64)>> {
        self.read(|conn| {
            let mut stmt =
                conn.prepare("SELECT user_id, node_id, used_up, used_down FROM user_node_usage")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })?;
            let mut out = HashMap::new();
            for row in rows {
                let (uid, nid, up, down) = row?;
                out.insert((uid, nid), (up, down));
            }
            Ok(out)
        })
        .await
    }

    /// Returns map of `node_id -> (used_up, used_down)` for a single user.
    pub async fn get_user_node_usage(&self, user_id: &str) -> Result<HashMap<String, (i64, i64)>> {
        let user_id = user_id.to_string();
        self.read(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT node_id, used_up, used_down FROM user_node_usage WHERE user_id = ?1",
            )?;
            let rows = stmt.query_map(params![user_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
            })?;
            let mut out = HashMap::new();
            for row in rows {
                let (nid, up, down) = row?;
                out.insert(nid, (up, down));
            }
            Ok(out)
        })
        .await
    }
}
