use std::collections::{BTreeMap, HashMap};

use anyhow::{bail, Result};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use super::models::TagRow;
use super::Db;

pub const DEFAULT_TAG_NAMES: &[&str] = &[
    "直连",
    "中转",
    "流媒体",
    "AI 服务",
    "家宽",
    "低延迟",
    "高带宽",
    "游戏",
    "下载",
    "高倍率",
    "不限速",
    "测试",
];

pub fn normalize_tag_name(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('#')
        .trim()
        .chars()
        .filter(|c| !c.is_control() && *c != ',')
        .take(64)
        .collect()
}

fn parse_names(json: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(json).unwrap_or_default()
}

fn collect_catalog_names(conn: &Connection) -> Result<BTreeMap<String, String>> {
    let mut names = BTreeMap::new();
    for (table, column) in [
        ("nodes", "tags_json"),
        ("plans", "allowed_tags_json"),
        ("users", "sub_tags_json"),
    ] {
        let sql = format!("SELECT {column} FROM {table}");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for row in rows {
            for raw in parse_names(&row?) {
                let name = normalize_tag_name(&raw);
                if !name.is_empty() {
                    names.entry(name.to_lowercase()).or_insert(name);
                }
            }
        }
    }
    Ok(names)
}

fn tag_usage(conn: &Connection) -> Result<HashMap<String, i64>> {
    let mut usage = HashMap::new();
    for (table, column) in [
        ("nodes", "tags_json"),
        ("plans", "allowed_tags_json"),
        ("users", "sub_tags_json"),
    ] {
        let sql = format!("SELECT {column} FROM {table}");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for row in rows {
            for raw in parse_names(&row?) {
                let name = normalize_tag_name(&raw);
                if !name.is_empty() {
                    *usage.entry(name.to_lowercase()).or_insert(0) += 1;
                }
            }
        }
    }
    Ok(usage)
}

fn sync_catalog(conn: &Connection) -> Result<()> {
    let names = collect_catalog_names(conn)?;
    let now = Utc::now().timestamp();
    for name in names.values() {
        conn.execute(
            "INSERT OR IGNORE INTO tags (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![uuid::Uuid::new_v4().to_string(), name, now],
        )?;
    }
    Ok(())
}

fn replace_tag_in_json_column(
    conn: &Connection,
    table: &str,
    column: &str,
    old_name: &str,
    new_name: &str,
) -> Result<()> {
    let select_sql = format!("SELECT id, {column} FROM {table}");
    let mut updates = Vec::new();
    {
        let mut stmt = conn.prepare(&select_sql)?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (id, json) = row?;
            let mut names = parse_names(&json);
            let mut changed = false;
            for name in &mut names {
                if name.eq_ignore_ascii_case(old_name) {
                    *name = new_name.to_string();
                    changed = true;
                }
            }
            if changed {
                updates.push((id, serde_json::to_string(&names)?));
            }
        }
    }
    for (id, json) in updates {
        let update_sql = format!("UPDATE {table} SET {column}=?2 WHERE id=?1");
        conn.execute(&update_sql, params![id, json])?;
    }
    Ok(())
}

impl Db {
    pub async fn list_tags(&self) -> Result<Vec<TagRow>> {
        self.write(|conn| sync_catalog(conn)).await?;
        self.read(|conn| {
            let usage = tag_usage(conn)?;
            let mut stmt = conn.prepare(
                "SELECT id, name, created_at FROM tags ORDER BY name COLLATE NOCASE ASC",
            )?;
            let rows = stmt.query_map([], |r| {
                let name: String = r.get(1)?;
                Ok(TagRow {
                    id: r.get(0)?,
                    usage_count: *usage.get(&name.to_lowercase()).unwrap_or(&0),
                    name,
                    created_at: r.get(2)?,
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

    pub async fn upsert_tag(&self, id: Option<String>, name: String) -> Result<TagRow> {
        let name = normalize_tag_name(&name);
        if name.is_empty() {
            bail!("标签名称不能为空");
        }
        let id = id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let id_for_lookup = id.clone();
        self.write(move |conn| {
            let old_name: Option<String> = conn
                .query_row("SELECT name FROM tags WHERE id=?1", params![id], |r| r.get(0))
                .optional()?;
            let conflict: Option<String> = conn
                .query_row(
                    "SELECT id FROM tags WHERE name COLLATE NOCASE = ?1 AND id != ?2",
                    params![name, id],
                    |r| r.get(0),
                )
                .optional()?;
            if conflict.is_some() {
                bail!("标签「{}」已存在", name);
            }
            if let Some(old_name) = old_name.as_deref() {
                if old_name != name {
                    replace_tag_in_json_column(conn, "nodes", "tags_json", old_name, &name)?;
                    replace_tag_in_json_column(
                        conn,
                        "plans",
                        "allowed_tags_json",
                        old_name,
                        &name,
                    )?;
                    replace_tag_in_json_column(conn, "users", "sub_tags_json", old_name, &name)?;
                }
            }
            conn.execute(
                "INSERT INTO tags (id, name, created_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET name=excluded.name",
                params![id, name, Utc::now().timestamp()],
            )?;
            Ok(())
        })
        .await?;
        self.list_tags()
            .await?
            .into_iter()
            .find(|tag| tag.id == id_for_lookup)
            .ok_or_else(|| anyhow::anyhow!("标签保存后不存在"))
    }

    pub async fn delete_tag(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |conn| {
            let name: Option<String> = conn
                .query_row("SELECT name FROM tags WHERE id=?1", params![id], |r| r.get(0))
                .optional()?;
            let Some(name) = name else {
                bail!("标签不存在");
            };
            let count = *tag_usage(conn)?.get(&name.to_lowercase()).unwrap_or(&0);
            if count > 0 {
                bail!("标签「{}」仍被 {} 处引用，请先取消引用", name, count);
            }
            conn.execute("DELETE FROM tags WHERE id=?1", params![id])?;
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn normalizes_tag_names() {
        assert_eq!(normalize_tag_name("  #Direct  "), "Direct");
        assert_eq!(normalize_tag_name("stream,ing"), "streaming");
        assert_eq!(normalize_tag_name("  "), "");
    }

    #[tokio::test]
    async fn seeds_default_tag_catalog() {
        let db = Db::open_in_memory().unwrap();
        let tags = db.list_tags().await.unwrap();
        for name in DEFAULT_TAG_NAMES {
            assert!(tags.iter().any(|tag| tag.name == *name), "missing {name}");
        }
    }

    #[tokio::test]
    async fn rename_cascades_to_nodes_plans_users_and_delete_blocks_usage() {
        let db = Db::open_in_memory().unwrap();
        db.create_node(
            "node-1".into(),
            "HK-01".into(),
            "HK".into(),
            "🇭🇰".into(),
            "hk.example.com".into(),
            "token-hash".into(),
            None,
            vec!["direct".into(), "streaming".into()],
            "monthly".into(),
            0,
            "USD".into(),
            None,
            None,
        )
        .await
        .unwrap();
        db.upsert_plan(
            "plan-1".into(),
            "Streaming".into(),
            0,
            None,
            0,
            vec!["streaming".into()],
            vec![],
            None,
            String::new(),
            None,
            None,
        )
        .await
        .unwrap();
        db.create_member(
            "user-1".into(),
            "alice".into(),
            Some("plan-1".into()),
            "uuid-1".into(),
            "pass-1".into(),
            "sub-1".into(),
            true,
            None,
            None,
            None,
            String::new(),
        )
        .await
        .unwrap();
        db.update_member_extended(
            "user-1",
            None,
            Some(vec!["streaming".into()]),
            None,
            None,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();

        let streaming = db
            .list_tags()
            .await
            .unwrap()
            .into_iter()
            .find(|tag| tag.name == "streaming")
            .unwrap();
        assert_eq!(streaming.usage_count, 3);
        db.upsert_tag(Some(streaming.id), "media".into())
            .await
            .unwrap();

        assert_eq!(db.get_node("node-1").await.unwrap().unwrap().tags, vec!["direct", "media"]);
        assert_eq!(
            db.get_plan("plan-1").await.unwrap().unwrap().allowed_tags,
            vec!["media"]
        );
        assert_eq!(
            db.get_user("user-1").await.unwrap().unwrap().sub_tags,
            vec!["media"]
        );

        let direct = db
            .list_tags()
            .await
            .unwrap()
            .into_iter()
            .find(|tag| tag.name == "direct")
            .unwrap();
        assert!(db.delete_tag(&direct.id).await.is_err());

        let unused = db.upsert_tag(None, "unused".into()).await.unwrap();
        assert!(db.delete_tag(&unused.id).await.is_ok());
    }
}
