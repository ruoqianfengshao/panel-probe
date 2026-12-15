use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, OptionalExtension, Row};

use super::models::{ExternalSourceRow, RuleProviderRow, SubTemplateRow, UserSubConfigRow};
use super::Db;

fn map_ext_source(r: &Row) -> rusqlite::Result<ExternalSourceRow> {
    let cached_str: String = r.get(9)?;
    Ok(ExternalSourceRow {
        id: r.get(0)?,
        name: r.get(1)?,
        source_type: r.get(2)?,
        source_url: r.get(3)?,
        manual_content: r.get(4)?,
        update_interval_min: r.get(5)?,
        name_prefix: r.get(6)?,
        include_regex: r.get(7)?,
        exclude_regex: r.get(8)?,
        cached_nodes: serde_json::from_str(&cached_str).unwrap_or_else(|_| serde_json::json!([])),
        last_error: r.get(10)?,
        last_synced_at: r.get(11)?,
        enabled: r.get::<_, i64>(12)? != 0,
        created_at: r.get(13)?,
    })
}

fn map_rule_provider(r: &Row) -> rusqlite::Result<RuleProviderRow> {
    Ok(RuleProviderRow {
        id: r.get(0)?,
        name: r.get(1)?,
        format: r.get(2)?,
        behavior: r.get(3)?,
        upstream_url: r.get(4)?,
        use_gh_proxy: r.get::<_, i64>(5)? != 0,
        local_file_path: r.get(6)?,
        etag: r.get(7)?,
        size_bytes: r.get(8)?,
        last_error: r.get(9)?,
        last_fetched_at: r.get(10)?,
        created_at: r.get(11)?,
    })
}

fn map_sub_template(r: &Row) -> rusqlite::Result<SubTemplateRow> {
    let groups_str: String = r.get(4)?;
    let rename_str: String = r.get(5)?;
    Ok(SubTemplateRow {
        id: r.get(0)?,
        name: r.get(1)?,
        target_client: r.get(2)?,
        template_body: r.get(3)?,
        proxy_groups: serde_json::from_str(&groups_str).unwrap_or_else(|_| serde_json::json!([])),
        rename_rules: serde_json::from_str(&rename_str).unwrap_or_else(|_| serde_json::json!([])),
        is_default: r.get::<_, i64>(6)? != 0,
        updated_at: r.get(7)?,
    })
}

impl Db {
    pub async fn list_external_sources(&self) -> Result<Vec<ExternalSourceRow>> {
        self.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, source_type, source_url, manual_content, update_interval_min,
                        name_prefix, include_regex, exclude_regex, cached_nodes_json,
                        last_error, last_synced_at, enabled, created_at
                 FROM external_sources ORDER BY created_at ASC",
            )?;
            let rows = stmt.query_map([], map_ext_source)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn get_external_source(&self, id: &str) -> Result<Option<ExternalSourceRow>> {
        let id = id.to_string();
        self.read(move |conn| {
            conn.query_row(
                "SELECT id, name, source_type, source_url, manual_content, update_interval_min,
                        name_prefix, include_regex, exclude_regex, cached_nodes_json,
                        last_error, last_synced_at, enabled, created_at
                 FROM external_sources WHERE id = ?1",
                params![id],
                map_ext_source,
            )
            .optional()
            .map_err(Into::into)
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_external_source(
        &self,
        id: String,
        name: String,
        source_type: String,
        source_url: String,
        manual_content: String,
        update_interval_min: i64,
        name_prefix: String,
        include_regex: String,
        exclude_regex: String,
        enabled: bool,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO external_sources (id, name, source_type, source_url, manual_content, update_interval_min,
                                               name_prefix, include_regex, exclude_regex, enabled, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name, source_type=excluded.source_type, source_url=excluded.source_url,
                   manual_content=excluded.manual_content, update_interval_min=excluded.update_interval_min,
                   name_prefix=excluded.name_prefix, include_regex=excluded.include_regex,
                   exclude_regex=excluded.exclude_regex, enabled=excluded.enabled",
                params![
                    id, name, source_type, source_url, manual_content, update_interval_min,
                    name_prefix, include_regex, exclude_regex, enabled as i64, now
                ],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn update_external_source_cache(
        &self,
        id: &str,
        cached_nodes: serde_json::Value,
        last_error: &str,
    ) -> Result<()> {
        let id = id.to_string();
        let nodes_str = cached_nodes.to_string();
        let err = last_error.to_string();
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "UPDATE external_sources SET cached_nodes_json=?2, last_error=?3, last_synced_at=?4 WHERE id=?1",
                params![id, nodes_str, err, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn delete_external_source(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM external_sources WHERE id = ?1", params![id])?;
            Ok(())
        })
        .await
    }

    pub async fn list_rule_providers(&self) -> Result<Vec<RuleProviderRow>> {
        self.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, format, behavior, upstream_url, use_gh_proxy, local_file_path,
                        etag, size_bytes, last_error, last_fetched_at, created_at
                 FROM rule_providers ORDER BY name ASC",
            )?;
            let rows = stmt.query_map([], map_rule_provider)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn get_rule_provider_by_name(&self, name: &str) -> Result<Option<RuleProviderRow>> {
        let name = name.to_string();
        self.read(move |conn| {
            conn.query_row(
                "SELECT id, name, format, behavior, upstream_url, use_gh_proxy, local_file_path,
                        etag, size_bytes, last_error, last_fetched_at, created_at
                 FROM rule_providers WHERE name = ?1",
                params![name],
                map_rule_provider,
            )
            .optional()
            .map_err(Into::into)
        })
        .await
    }

    pub async fn get_rule_provider(&self, id: &str) -> Result<Option<RuleProviderRow>> {
        let id = id.to_string();
        self.read(move |conn| {
            conn.query_row(
                "SELECT id, name, format, behavior, upstream_url, use_gh_proxy, local_file_path,
                        etag, size_bytes, last_error, last_fetched_at, created_at
                 FROM rule_providers WHERE id = ?1",
                params![id],
                map_rule_provider,
            )
            .optional()
            .map_err(Into::into)
        })
        .await
    }

    pub async fn upsert_rule_provider(
        &self,
        id: String,
        name: String,
        format: String,
        behavior: String,
        upstream_url: String,
        use_gh_proxy: bool,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO rule_providers (id, name, format, behavior, upstream_url, use_gh_proxy, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name, format=excluded.format, behavior=excluded.behavior,
                   upstream_url=excluded.upstream_url, use_gh_proxy=excluded.use_gh_proxy",
                params![id, name, format, behavior, upstream_url, use_gh_proxy as i64, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn update_rule_provider_cache(
        &self,
        id: &str,
        local_file_path: &str,
        etag: &str,
        size_bytes: i64,
        last_error: &str,
    ) -> Result<()> {
        let id = id.to_string();
        let local_file_path = local_file_path.to_string();
        let etag = etag.to_string();
        let last_error = last_error.to_string();
        let now = Utc::now().timestamp();
        self.write(move |conn| {
            conn.execute(
                "UPDATE rule_providers SET local_file_path=?2, etag=?3, size_bytes=?4, last_error=?5, last_fetched_at=?6 WHERE id=?1",
                params![id, local_file_path, etag, size_bytes, last_error, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn delete_rule_provider(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM rule_providers WHERE id = ?1", params![id])?;
            Ok(())
        })
        .await
    }

    pub async fn list_sub_templates(&self) -> Result<Vec<SubTemplateRow>> {
        self.read(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, target_client, template_body, proxy_groups_json, rename_rules_json, is_default, updated_at
                 FROM sub_templates ORDER BY is_default DESC, updated_at DESC",
            )?;
            let rows = stmt.query_map([], map_sub_template)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn get_sub_template(&self, id: &str) -> Result<Option<SubTemplateRow>> {
        let id = id.to_string();
        self.read(move |conn| {
            conn.query_row(
                "SELECT id, name, target_client, template_body, proxy_groups_json, rename_rules_json, is_default, updated_at
                 FROM sub_templates WHERE id = ?1",
                params![id],
                map_sub_template,
            )
            .optional()
            .map_err(Into::into)
        })
        .await
    }

    pub async fn upsert_sub_template(
        &self,
        id: String,
        name: String,
        target_client: String,
        template_body: String,
        proxy_groups: serde_json::Value,
        rename_rules: serde_json::Value,
        is_default: bool,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        let groups_str = proxy_groups.to_string();
        let rename_str = rename_rules.to_string();
        self.write(move |conn| {
            if is_default {
                conn.execute(
                    "UPDATE sub_templates SET is_default = 0 WHERE target_client = ?1",
                    params![target_client],
                )?;
            }
            conn.execute(
                "INSERT INTO sub_templates (id, name, target_client, template_body, proxy_groups_json, rename_rules_json, is_default, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                   name=excluded.name, target_client=excluded.target_client,
                   template_body=excluded.template_body, proxy_groups_json=excluded.proxy_groups_json,
                   rename_rules_json=excluded.rename_rules_json, is_default=excluded.is_default,
                   updated_at=excluded.updated_at",
                params![id, name, target_client, template_body, groups_str, rename_str, is_default as i64, now],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn delete_sub_template(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            conn.execute("DELETE FROM sub_templates WHERE id = ?1", params![id])?;
            Ok(())
        })
        .await
    }

    pub async fn get_user_sub_config(&self, user_id: &str) -> Result<UserSubConfigRow> {
        let uid = user_id.to_string();
        let uid_ret = uid.clone();
        self.read(move |conn| {
            let row = conn
                .query_row(
                    "SELECT user_id, external_source_ids, hidden_inbound_ids, sub_template_id,
                            sub_title, sub_show_userinfo, sub_expire_notice
                     FROM user_sub_configs WHERE user_id = ?1",
                    params![uid],
                    |r| {
                        let ext_str: String = r.get(1)?;
                        let hid_str: String = r.get(2)?;
                        let show_ui_int: Option<i64> = r.get(5)?;
                        let exp_notice_int: Option<i64> = r.get(6)?;
                        Ok(UserSubConfigRow {
                            user_id: r.get(0)?,
                            external_source_ids: serde_json::from_str(&ext_str).unwrap_or_default(),
                            hidden_inbound_ids: serde_json::from_str(&hid_str).unwrap_or_default(),
                            sub_template_id: r.get(3)?,
                            sub_title: r.get(4)?,
                            sub_show_userinfo: show_ui_int.map(|v| v != 0),
                            sub_expire_notice: exp_notice_int.map(|v| v != 0),
                        })
                    },
                )
                .optional()?;
            Ok(row.unwrap_or(UserSubConfigRow {
                user_id: uid_ret,
                external_source_ids: Vec::new(),
                hidden_inbound_ids: Vec::new(),
                sub_template_id: None,
                sub_title: String::new(),
                sub_show_userinfo: None,
                sub_expire_notice: None,
            }))
        })
        .await
    }

    pub async fn upsert_user_sub_config(&self, cfg: UserSubConfigRow) -> Result<()> {
        let ext_str = serde_json::to_string(&cfg.external_source_ids)?;
        let hid_str = serde_json::to_string(&cfg.hidden_inbound_ids)?;
        let show_ui_int = cfg.sub_show_userinfo.map(|b| if b { 1i64 } else { 0i64 });
        let exp_notice_int = cfg.sub_expire_notice.map(|b| if b { 1i64 } else { 0i64 });
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO user_sub_configs (user_id, external_source_ids, hidden_inbound_ids, sub_template_id, sub_title, sub_show_userinfo, sub_expire_notice)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(user_id) DO UPDATE SET
                   external_source_ids=excluded.external_source_ids,
                   hidden_inbound_ids=excluded.hidden_inbound_ids,
                   sub_template_id=excluded.sub_template_id,
                   sub_title=excluded.sub_title,
                   sub_show_userinfo=excluded.sub_show_userinfo,
                   sub_expire_notice=excluded.sub_expire_notice",
                params![cfg.user_id, ext_str, hid_str, cfg.sub_template_id, cfg.sub_title, show_ui_int, exp_notice_int],
            )?;
            Ok(())
        })
        .await
    }
}
