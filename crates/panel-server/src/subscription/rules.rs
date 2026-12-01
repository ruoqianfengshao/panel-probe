use anyhow::Result;
use std::path::Path;

use crate::db::models::RuleProviderRow;
use crate::db::Db;
use crate::ssrf::fetch_url_bounded;

const MAX_RULE_BYTES: usize = 32 * 1024 * 1024; // 32 MiB cap

pub fn apply_gh_proxy(url: &str, gh_proxy: &str) -> String {
    let proxy = gh_proxy.trim().trim_end_matches('/');
    if proxy.is_empty() {
        return url.to_string();
    }
    if url.starts_with("https://github.com/") || url.starts_with("https://raw.githubusercontent.com/") {
        format!("{proxy}/{url}")
    } else {
        url.to_string()
    }
}

pub async fn sync_rule_provider(db: &Db, data_dir: &Path, rp: &RuleProviderRow) -> Result<()> {
    let gh_proxy = db
        .get_setting("gh_proxy_url")
        .await?
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default();

    let fetch_url = if rp.use_gh_proxy {
        apply_gh_proxy(&rp.upstream_url, &gh_proxy)
    } else {
        rp.upstream_url.clone()
    };

    match fetch_url_bounded(&fetch_url, MAX_RULE_BYTES, 30, "panel-probe/0.1").await {
        Ok((bytes, etag)) => {
            let ext = match rp.format.as_str() {
                "mrs" => "mrs",
                "srs" => "srs",
                "text" => "list",
                _ => "yaml",
            };
            let rel_name = format!("{}.{}", rp.id, ext);
            let abs_path = data_dir.join("rules").join(&rel_name);
            let tmp_path = data_dir.join("rules").join(format!("{}.tmp", rp.id));
            tokio::fs::write(&tmp_path, &bytes).await?;
            tokio::fs::rename(&tmp_path, &abs_path).await?;
            db.update_rule_provider_cache(
                &rp.id,
                &rel_name,
                etag.as_deref().unwrap_or(""),
                bytes.len() as i64,
                "",
            )
            .await?;
            Ok(())
        }
        Err(e) => {
            let msg = format!("{e:#}");
            let _ = db
                .update_rule_provider_cache(&rp.id, &rp.local_file_path, &rp.etag, rp.size_bytes, &msg)
                .await;
            Err(e)
        }
    }
}
