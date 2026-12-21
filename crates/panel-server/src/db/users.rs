use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, OptionalExtension, Row};

use super::models::{PlanRow, UserRow};
use super::Db;

fn map_plan(r: &Row) -> rusqlite::Result<PlanRow> {
    let tags_str: String = r.get(5)?;
    let inb_str: String = r.get(6)?;
    let show_ui_int: Option<i64> = r.get(9)?;
    let exp_notice_int: Option<i64> = r.get(10)?;
    Ok(PlanRow {
        id: r.get(0)?,
        name: r.get(1)?,
        traffic_limit_bytes: r.get(2)?,
        reset_day: r.get(3)?,
        max_concurrent_ips: r.get(4)?,
        allowed_tags: serde_json::from_str(&tags_str).unwrap_or_default(),
        allowed_inbound_ids: serde_json::from_str(&inb_str).unwrap_or_default(),
        default_template_id: r.get(7)?,
        sub_title: r.get(8)?,
        sub_show_userinfo: show_ui_int.map(|v| v != 0),
        sub_expire_notice: exp_notice_int.map(|v| v != 0),
        quota_pools: Vec::new(),
        created_at: r.get(11)?,
    })
}

pub(crate) fn map_user(r: &Row) -> rusqlite::Result<UserRow> {
    let tags_str: String = r.get(23)?;
    let blocked_str: String = r.get(32)?;
    Ok(UserRow {
        id: r.get(0)?,
        username: r.get(1)?,
        role: r.get(2)?,
        github_id: r.get(3)?,
        plan_id: r.get(4)?,
        proxy_uuid: r.get(5)?,
        proxy_password: r.get(6)?,
        sub_token: r.get(7)?,
        sub_enabled: r.get::<_, i64>(8)? != 0,
        sub_open_until: r.get(9)?,
        temp_paused_until: r.get(10)?,
        traffic_limit_bytes: r.get(11)?,
        traffic_used_up: r.get(12)?,
        traffic_used_down: r.get(13)?,
        forward_limit_bytes: r.get(14)?,
        forward_used_up: r.get(15)?,
        forward_used_down: r.get(16)?,
        max_forward_rules: r.get(17)?,
        traffic_reset_at: r.get(18)?,
        expires_at: r.get(19)?,
        max_concurrent_ips: r.get(20)?,
        max_pull_ips: r.get(21)?,
        sub_group: r.get(22)?,
        sub_tags: serde_json::from_str(&tags_str).unwrap_or_default(),
        sub_pinned: r.get::<_, i64>(24)? != 0,
        sub_sort_order: r.get(25)?,
        status: r.get(26)?,
        notes: r.get(27)?,
        created_at: r.get(28)?,
        sub_alias: r.get(29)?,
        totp_enabled: r.get::<_, i64>(30)? != 0,
        speed_limit_mbps: r.get(31)?,
        blocked_ips: serde_json::from_str(&blocked_str).unwrap_or_default(),
        tg_chat_id: r.get(33)?,
        quota_pools: Vec::new(),
    })
}

pub(crate) const USER_COLS: &str = "id, username, role, github_id, plan_id, proxy_uuid, proxy_password, sub_token,
    sub_enabled, sub_open_until, temp_paused_until, traffic_limit_bytes, traffic_used_up, traffic_used_down,
    forward_limit_bytes, forward_used_up, forward_used_down, max_forward_rules,
    traffic_reset_at, expires_at, max_concurrent_ips, max_pull_ips, sub_group, sub_tags_json,
    sub_pinned, sub_sort_order, status, notes, created_at,
    sub_alias, totp_enabled, speed_limit_mbps, blocked_ips_json, tg_chat_id";

pub(crate) const USER_SELECT: &str = "SELECT id, username, role, github_id, plan_id, proxy_uuid, proxy_password, sub_token,
    sub_enabled, sub_open_until, temp_paused_until, traffic_limit_bytes, traffic_used_up, traffic_used_down,
    forward_limit_bytes, forward_used_up, forward_used_down, max_forward_rules,
    traffic_reset_at, expires_at, max_concurrent_ips, max_pull_ips, sub_group, sub_tags_json,
    sub_pinned, sub_sort_order, status, notes, created_at,
    sub_alias, totp_enabled, speed_limit_mbps, blocked_ips_json, tg_chat_id FROM users";

fn hydrate_plan_inbounds(conn: &rusqlite::Connection, plans: &mut [PlanRow]) -> rusqlite::Result<()> {
    if plans.is_empty() {
        return Ok(());
    }
    let mut stmt = conn.prepare("SELECT plan_id, inbound_id FROM plan_inbounds ORDER BY inbound_id ASC")?;
    let mut map: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (pid, iid) = row?;
        map.entry(pid).or_default().push(iid);
    }
    for p in plans.iter_mut() {
        p.allowed_inbound_ids = map.remove(&p.id).unwrap_or_default();
    }
    Ok(())
}

impl Db {
    pub async fn list_plans(&self) -> Result<Vec<PlanRow>> {
        self.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, traffic_limit_bytes, reset_day, max_concurrent_ips,
                        allowed_tags_json, allowed_inbound_ids, default_template_id,
                        sub_title, sub_show_userinfo, sub_expire_notice, created_at
                 FROM plans ORDER BY created_at ASC",
            )?;
            let rows = stmt.query_map([], map_plan)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            hydrate_plan_inbounds(conn, &mut out)?;
            super::quotas::hydrate_plan_quota_pools(conn, &mut out)?;
            Ok(out)
        })
        .await
    }

    pub async fn get_plan(&self, id: &str) -> Result<Option<PlanRow>> {
        let id = id.to_string();
        self.read(move |conn| {
            let Some(plan) = conn
                .query_row(
                    "SELECT id, name, traffic_limit_bytes, reset_day, max_concurrent_ips,
                            allowed_tags_json, allowed_inbound_ids, default_template_id,
                            sub_title, sub_show_userinfo, sub_expire_notice, created_at
                     FROM plans WHERE id = ?1",
                    params![id],
                    map_plan,
                )
                .optional()?
            else {
                return Ok(None);
            };
            let mut vec = vec![plan];
            hydrate_plan_inbounds(conn, &mut vec)?;
            super::quotas::hydrate_plan_quota_pools(conn, &mut vec)?;
            Ok(vec.into_iter().next())
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_plan(
        &self,
        id: String,
        name: String,
        traffic_limit_bytes: i64,
        reset_day: Option<i64>,
        max_concurrent_ips: i64,
        allowed_tags: Vec<String>,
        allowed_inbound_ids: Vec<String>,
        default_template_id: Option<String>,
        sub_title: String,
        sub_show_userinfo: Option<bool>,
        sub_expire_notice: Option<bool>,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        let tags_json = serde_json::to_string(&allowed_tags)?;
        let show_ui_int = sub_show_userinfo.map(|b| if b { 1i64 } else { 0i64 });
        let exp_notice_int = sub_expire_notice.map(|b| if b { 1i64 } else { 0i64 });
        self.write(move |conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO plans (id, name, traffic_limit_bytes, reset_day, max_concurrent_ips, allowed_tags_json, allowed_inbound_ids, default_template_id, sub_title, sub_show_userinfo, sub_expire_notice, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, '[]', ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name, traffic_limit_bytes=excluded.traffic_limit_bytes,
                   reset_day=excluded.reset_day, max_concurrent_ips=excluded.max_concurrent_ips,
                   allowed_tags_json=excluded.allowed_tags_json, allowed_inbound_ids='[]',
                   default_template_id=excluded.default_template_id,
                   sub_title=excluded.sub_title,
                   sub_show_userinfo=excluded.sub_show_userinfo,
                   sub_expire_notice=excluded.sub_expire_notice",
                params![id, name, traffic_limit_bytes, reset_day, max_concurrent_ips, tags_json, default_template_id, sub_title, show_ui_int, exp_notice_int, now],
            )?;
            tx.execute("DELETE FROM plan_inbounds WHERE plan_id = ?1", params![id])?;
            for iid in &allowed_inbound_ids {
                tx.execute(
                    "INSERT OR IGNORE INTO plan_inbounds (plan_id, inbound_id)
                     SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM inbounds WHERE id = ?2)",
                    params![id, iid],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn delete_plan(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM plans WHERE id = ?1", params![id])?;
            Ok(())
        })
        .await
    }

    pub async fn list_users(&self) -> Result<Vec<UserRow>> {
        self.read(|conn| {
            let sql = format!("{USER_SELECT} ORDER BY sub_pinned DESC, sub_sort_order ASC, created_at ASC");
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map([], map_user)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            super::quotas::hydrate_user_quota_pools(conn, &mut out)?;
            Ok(out)
        })
        .await
    }

    pub async fn get_user(&self, id: &str) -> Result<Option<UserRow>> {
        let id = id.to_string();
        self.read(move |conn| {
            let sql = format!("{USER_SELECT} WHERE id = ?1");
            let Some(u) = conn.query_row(&sql, params![id], map_user).optional()? else {
                return Ok(None);
            };
            let mut vec = vec![u];
            super::quotas::hydrate_user_quota_pools(conn, &mut vec)?;
            Ok(vec.into_iter().next())
        })
        .await
    }

    pub async fn get_user_by_sub_token(&self, token: &str) -> Result<Option<UserRow>> {
        let token = token.to_string();
        self.read(move |conn| {
            let sql = format!("{USER_SELECT} WHERE sub_token = ?1 OR (sub_alias != '' AND sub_alias = ?1)");
            let Some(u) = conn.query_row(&sql, params![token], map_user).optional()? else {
                return Ok(None);
            };
            let mut vec = vec![u];
            super::quotas::hydrate_user_quota_pools(conn, &mut vec)?;
            Ok(vec.into_iter().next())
        })
        .await
    }

    pub async fn find_admin_for_login(&self, username: &str) -> Result<Option<(String, String, String)>> {
        let username = username.to_string();
        self.read(move |conn| {
            conn.query_row(
                "SELECT id, username, COALESCE(password_hash, '') FROM users WHERE username = ?1 AND role = 'admin' AND status = 'active'",
                params![username],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(Into::into)
        })
        .await
    }

    pub async fn create_session(
        &self,
        id: String,
        user_id: String,
        token_hash: String,
        ip: String,
        user_agent: String,
        expires_at: i64,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO sessions (id, user_id, token_hash, ip, user_agent, expires_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, user_id, token_hash, ip, user_agent, expires_at, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn verify_admin_session(&self, token_hash: &str) -> Result<Option<(String, String)>> {
        let token_hash = token_hash.to_string();
        let now = Utc::now().timestamp();
        self.read(move |conn| {
            conn.query_row(
                "SELECT u.id, u.username
                 FROM sessions s JOIN users u ON s.user_id = u.id
                 WHERE s.token_hash = ?1 AND s.expires_at > ?2 AND u.role = 'admin' AND u.status = 'active'",
                params![token_hash, now],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(Into::into)
        })
        .await
    }

    pub async fn delete_session(&self, token_hash: &str) -> Result<()> {
        let token_hash = token_hash.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM sessions WHERE token_hash = ?1", params![token_hash])?;
            Ok(())
        })
        .await
    }

    pub async fn delete_user_sessions_except(
        &self,
        user_id: &str,
        keep_token_hash: Option<&str>,
    ) -> Result<()> {
        let user_id = user_id.to_string();
        let keep = keep_token_hash.map(ToOwned::to_owned);
        self.write(move |conn| {
            match keep {
                Some(h) => {
                    conn.execute(
                        "DELETE FROM sessions WHERE user_id = ?1 AND token_hash != ?2",
                        params![user_id, h],
                    )?;
                }
                None => {
                    conn.execute("DELETE FROM sessions WHERE user_id = ?1", params![user_id])?;
                }
            }
            Ok(())
        })
        .await
    }

    pub async fn update_admin_password(&self, user_id: &str, new_hash: &str) -> Result<()> {
        let user_id = user_id.to_string();
        let new_hash = new_hash.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE users SET password_hash = ?2 WHERE id = ?1",
                params![user_id, new_hash],
            )?;
            Ok(())
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_member(
        &self,
        id: String,
        username: String,
        plan_id: Option<String>,
        proxy_uuid: String,
        proxy_password: String,
        sub_token: String,
        sub_enabled: bool,
        traffic_limit_bytes: Option<i64>,
        expires_at: Option<i64>,
        max_concurrent_ips: Option<i64>,
        notes: String,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO users (id, username, role, plan_id, proxy_uuid, proxy_password, sub_token, sub_enabled,
                                    traffic_limit_bytes, expires_at, max_concurrent_ips, status, notes, created_at)
                 VALUES (?1, ?2, 'member', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'active', ?11, ?12)",
                params![
                    id, username, plan_id, proxy_uuid, proxy_password, sub_token,
                    sub_enabled as i64, traffic_limit_bytes, expires_at, max_concurrent_ips, notes, now
                ],
            )?;
            Ok(())
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn update_member(
        &self,
        id: &str,
        plan_id: Option<String>,
        sub_enabled: bool,
        sub_open_until: Option<i64>,
        traffic_limit_bytes: Option<i64>,
        expires_at: Option<i64>,
        max_concurrent_ips: Option<i64>,
        status: &str,
        notes: &str,
    ) -> Result<()> {
        let id = id.to_string();
        let status = status.to_string();
        let notes = notes.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE users SET plan_id=?2, sub_enabled=?3, sub_open_until=?4, traffic_limit_bytes=?5,
                 expires_at=?6, max_concurrent_ips=?7, status=?8, notes=?9 WHERE id=?1",
                params![
                    id, plan_id, sub_enabled as i64, sub_open_until, traffic_limit_bytes,
                    expires_at, max_concurrent_ips, status, notes
                ],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn update_user_tg_chat_id(&self, id: &str, tg_chat_id: &str) -> Result<()> {
        let id = id.to_string();
        let tg_chat_id = tg_chat_id.trim().to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE users SET tg_chat_id=?2 WHERE id=?1",
                params![id, tg_chat_id],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn reset_user_credentials(
        &self,
        id: &str,
        new_uuid: &str,
        new_password: &str,
        new_sub_token: &str,
    ) -> Result<()> {
        let id = id.to_string();
        let new_uuid = new_uuid.to_string();
        let new_password = new_password.to_string();
        let new_sub_token = new_sub_token.to_string();
        self.write(move |conn| {
            conn.execute(
                "UPDATE users SET proxy_uuid=?2, proxy_password=?3, sub_token=?4 WHERE id=?1",
                params![id, new_uuid, new_password, new_sub_token],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn reset_user_traffic(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "UPDATE users SET traffic_used_up=0, traffic_used_down=0, traffic_reset_at=?2,
                 status = CASE WHEN status = 'exhausted' THEN 'active' ELSE status END
                 WHERE id=?1",
                params![id, now],
            )?;
            tx.execute(
                "DELETE FROM user_node_usage WHERE user_id = ?1",
                params![id],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn delete_user(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM users WHERE id = ?1 AND role != 'admin'", params![id])?;
            Ok(())
        })
        .await
    }
}
