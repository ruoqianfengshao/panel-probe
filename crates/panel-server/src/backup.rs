use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::db::Db;
use crate::AppState;

const GIST_FILENAME: &str = "panel-probe-backup.enc.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedEnvelope {
    pub v: u32,
    pub alg: String,
    pub nonce: String,
    pub ciphertext: String,
}

fn derive_key(passphrase: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"panel-probe-gist-backup-v1:");
    hasher.update(passphrase.as_bytes());
    let digest = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest);
    key
}

pub fn encrypt_json_with_passphrase(passphrase: &str, data: &Value) -> Result<String> {
    if passphrase.trim().len() < 4 {
        bail!("encryption passphrase must be at least 4 characters");
    }
    let key_bytes = derive_key(passphrase.trim());
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key_bytes));
    let mut nonce_bytes = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
    let plain = serde_json::to_vec(data)?;
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plain.as_ref())
        .map_err(|e| anyhow!("encrypt error: {e}"))?;
    let env = EncryptedEnvelope {
        v: 1,
        alg: "chacha20poly1305-sha256".into(),
        nonce: B64.encode(nonce_bytes),
        ciphertext: B64.encode(ct),
    };
    Ok(serde_json::to_string_pretty(&env)?)
}

pub fn decrypt_json_with_passphrase(passphrase: &str, raw: &str) -> Result<Value> {
    let env: EncryptedEnvelope =
        serde_json::from_str(raw).context("invalid encrypted backup format")?;
    let key_bytes = derive_key(passphrase.trim());
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key_bytes));
    let nonce_bytes = B64.decode(&env.nonce).context("invalid nonce base64")?;
    if nonce_bytes.len() != 12 {
        bail!("invalid nonce length");
    }
    let ct = B64
        .decode(&env.ciphertext)
        .context("invalid ciphertext base64")?;
    let plain = cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), ct.as_ref())
        .map_err(|_| anyhow!("解密失败：密码短语错误或数据已损坏"))?;
    Ok(serde_json::from_slice(&plain)?)
}

pub const SECRET_MASK: &str = "••••••••";

pub const MASKED_SETTING_KEYS: &[&str] = &[
    "gist_token",
    "github_client_secret",
    "turnstile_secret_key",
    "telegram_bot_token",
    "monitor_admin_password",
    "probe_sync_password",
];

pub const SECRET_SETTING_KEYS: &[&str] = &[
    "acme_account_enc",
    "gist_token",
    "gist_passphrase",
    "github_client_secret",
    "turnstile_secret_key",
    "telegram_bot_token",
    "monitor_admin_password",
    "probe_sync_password",
];

pub async fn export_json_backup(db: &Db, types: &[String]) -> Result<Value> {
    let want = |k: &str| types.is_empty() || types.iter().any(|t| t == k);
    let mut out = serde_json::Map::new();
    out.insert("version".into(), json!(1));
    out.insert("exported_at".into(), json!(chrono::Utc::now().timestamp()));

    if want("plans") {
        out.insert("plans".into(), json!(db.list_plans().await?));
    }
    if want("tags") {
        out.insert("tags".into(), json!(db.list_tags().await?));
    }
    if want("nodes") {
        out.insert("nodes".into(), json!(db.list_nodes().await?));
    }
    if want("inbounds") {
        out.insert("inbounds".into(), json!(db.list_inbounds(None).await?));
    }
    if want("outbounds") {
        out.insert("outbounds".into(), json!(db.list_node_outbounds(None).await?));
    }
    if want("forwards") {
        out.insert("forwards".into(), json!(db.list_forward_rules(None).await?));
    }
    if want("users") {
        let users: Vec<Value> = db
            .list_users()
            .await?
            .into_iter()
            .filter(|u| u.role != "admin")
            .map(|u| json!(u))
            .collect();
        out.insert("users".into(), Value::Array(users));
    }
    if want("sub_templates") {
        out.insert("sub_templates".into(), json!(db.list_sub_templates().await?));
    }
    if want("settings") {
        let mut settings = db.get_all_settings().await?;
        for k in SECRET_SETTING_KEYS {
            settings.remove(*k);
        }
        out.insert("settings".into(), Value::Object(settings));
    }

    Ok(Value::Object(out))
}

#[derive(Debug, Default, Serialize)]
pub struct ImportSummary {
    pub tags_imported: usize,
    pub plans_imported: usize,
    pub nodes_imported: usize,
    pub inbounds_imported: usize,
    pub outbounds_imported: usize,
    pub forwards_imported: usize,
    pub users_imported: usize,
    pub sub_templates_imported: usize,
    pub settings_imported: usize,
}

pub async fn import_json_backup(
    db: &Db,
    payload: &Value,
    types: &[String],
) -> Result<ImportSummary> {
    let want = |k: &str| types.is_empty() || types.iter().any(|t| t == k);
    let mut sum = ImportSummary::default();

    if want("settings") {
        if let Some(obj) = payload.get("settings").and_then(|v| v.as_object()) {
            for (k, v) in obj {
                if SECRET_SETTING_KEYS.contains(&k.as_str()) {
                    continue;
                }
                db.set_setting(k, v.clone()).await?;
                sum.settings_imported += 1;
            }
        }
    }

    if want("plans") {
        if let Some(arr) = payload.get("plans").and_then(|v| v.as_array()) {
            for p in arr {
                let id = p["id"].as_str().unwrap_or("").to_string();
                let name = p["name"].as_str().unwrap_or("").to_string();
                if id.is_empty() || name.is_empty() {
                    continue;
                }
                let allowed_tags: Vec<String> =
                    serde_json::from_value(p["allowed_tags"].clone()).unwrap_or_default();
                let allowed_inbounds: Vec<String> =
                    serde_json::from_value(p["allowed_inbound_ids"].clone()).unwrap_or_default();
                db.upsert_plan(
                    id,
                    name,
                    p["traffic_limit_bytes"].as_i64().unwrap_or(0),
                    p["reset_day"].as_i64(),
                    p["max_concurrent_ips"].as_i64().unwrap_or(0),
                    allowed_tags,
                    allowed_inbounds,
                    p["default_template_id"].as_str().map(ToOwned::to_owned),
                    p["sub_title"].as_str().unwrap_or("").to_string(),
                    p["sub_show_userinfo"].as_bool(),
                    p["sub_expire_notice"].as_bool(),
                )
                .await?;
                sum.plans_imported += 1;
            }
        }
    }

    if want("tags") {
        if let Some(arr) = payload.get("tags").and_then(|v| v.as_array()) {
            for tag in arr {
                let name = tag["name"].as_str().unwrap_or("").trim();
                if name.is_empty() {
                    continue;
                }
                db.upsert_tag(
                    tag["id"].as_str().map(ToOwned::to_owned),
                    name.to_string(),
                )
                .await?;
                sum.tags_imported += 1;
            }
        }
    }

    if want("nodes") {
        if let Some(arr) = payload.get("nodes").and_then(|v| v.as_array()) {
            for n in arr {
                let id = n["id"].as_str().unwrap_or("").to_string();
                let name = n["name"].as_str().unwrap_or("").to_string();
                let host = n["public_host"].as_str().unwrap_or("").to_string();
                if id.is_empty() || name.is_empty() || host.is_empty() {
                    continue;
                }
                let tags: Vec<String> =
                    serde_json::from_value(n["tags"].clone()).unwrap_or_default();
                if db.get_node(&id).await?.is_some() {
                    db.update_node(
                        &id,
                        &name,
                        n["region_code"].as_str().unwrap_or(""),
                        n["flag_emoji"].as_str().unwrap_or(""),
                        &host,
                        n["probe_node_id"].as_str().map(ToOwned::to_owned),
                        tags,
                        n["billing_cycle"].as_str().unwrap_or("monthly"),
                        n["price_cents"].as_i64().unwrap_or(0),
                        n["currency"].as_str().unwrap_or("USD"),
                        n["expires_at"].as_i64(),
                        n["traffic_reset_day"].as_i64(),
                    )
                    .await?;
                } else {
                    let tok_hash = crate::crypto::sha256_hex(&crate::crypto::random_token(24));
                    db.create_node(
                        id,
                        name,
                        n["region_code"].as_str().unwrap_or("").into(),
                        n["flag_emoji"].as_str().unwrap_or("").into(),
                        host,
                        tok_hash,
                        n["probe_node_id"].as_str().map(ToOwned::to_owned),
                        tags,
                        n["billing_cycle"].as_str().unwrap_or("monthly").into(),
                        n["price_cents"].as_i64().unwrap_or(0),
                        n["currency"].as_str().unwrap_or("USD").into(),
                        n["expires_at"].as_i64(),
                        n["traffic_reset_day"].as_i64(),
                    )
                    .await?;
                }
                sum.nodes_imported += 1;
            }
        }
    }

    if want("inbounds") {
        if let Some(arr) = payload.get("inbounds").and_then(|v| v.as_array()) {
            for i in arr {
                let id = i["id"].as_str().unwrap_or("").to_string();
                let node_id = i["node_id"].as_str().unwrap_or("").to_string();
                let tag = i["tag"].as_str().unwrap_or("").to_string();
                if id.is_empty() || node_id.is_empty() || tag.is_empty() {
                    continue;
                }
                if db.get_node(&node_id).await?.is_none() {
                    continue;
                }
                let _ = db
                    .create_inbound(
                        id,
                        node_id,
                        i["template_id"].as_str().map(ToOwned::to_owned),
                        tag,
                        i["kernel_type"].as_str().unwrap_or("sing-box").into(),
                        i["protocol"].as_str().unwrap_or("vless-reality").into(),
                        i["listen_port"].as_i64().unwrap_or(443),
                        i["public_port"].as_i64(),
                        i["cert_id"].as_str().map(ToOwned::to_owned),
                        i["settings"].clone(),
                        i["override_json"].clone(),
                        i["accounting_mode"].as_str().unwrap_or("per_user").into(),
                        i["traffic_multiplier"].as_f64().unwrap_or(1.0),
                        i["enabled"].as_bool().unwrap_or(true),
                    )
                    .await;
                sum.inbounds_imported += 1;
            }
        }
    }

    if want("outbounds") {
        if let Some(arr) = payload.get("outbounds").and_then(|v| v.as_array()) {
            for ob in arr {
                let id = ob["id"].as_str().unwrap_or("").to_string();
                let node_id = ob["node_id"].as_str().unwrap_or("").to_string();
                let tag = ob["tag"].as_str().unwrap_or("").to_string();
                if id.is_empty() || node_id.is_empty() || tag.is_empty() {
                    continue;
                }
                if db.get_node(&node_id).await?.is_none() {
                    continue;
                }
                let _ = db
                    .upsert_node_outbound(
                        id,
                        node_id,
                        tag,
                        ob["outbound_type"].as_str().unwrap_or("direct").into(),
                        ob["settings"].clone(),
                        ob["routing_rules"].clone(),
                        ob["enabled"].as_bool().unwrap_or(true),
                    )
                    .await;
                sum.outbounds_imported += 1;
            }
        }
    }

    if want("forwards") {
        if let Some(arr) = payload.get("forwards").and_then(|v| v.as_array()) {
            for f in arr {
                let id = f["id"].as_str().unwrap_or("").to_string();
                let node_id = f["node_id"].as_str().unwrap_or("").to_string();
                let name = f["name"].as_str().unwrap_or("").to_string();
                if id.is_empty() || node_id.is_empty() || name.is_empty() {
                    continue;
                }
                if db.get_node(&node_id).await?.is_none() {
                    continue;
                }
                let _ = db
                    .upsert_forward_rule_full(
                        id,
                        name,
                        node_id,
                        None,
                        f["engine"].as_str().unwrap_or("userspace").into(),
                        f["protocol"].as_str().unwrap_or("tcp+udp").into(),
                        f["listen_port"].as_i64().unwrap_or(20000),
                        f["target_host"].as_str().unwrap_or("127.0.0.1").into(),
                        f["target_port"].as_i64().unwrap_or(443),
                        f["target_inbound_id"].as_str().map(ToOwned::to_owned),
                        f["tunnel_mode"].as_str().unwrap_or("direct").into(),
                        f["tunnel_opts"].clone(),
                        f["sort_order"].as_i64().unwrap_or(0),
                        f["enabled"].as_bool().unwrap_or(true),
                    )
                    .await;
                sum.forwards_imported += 1;
            }
        }
    }

    if want("users") {
        if let Some(arr) = payload.get("users").and_then(|v| v.as_array()) {
            for u in arr {
                let id = u["id"].as_str().unwrap_or("").to_string();
                let username = u["username"].as_str().unwrap_or("").to_string();
                if id.is_empty() || username.is_empty() {
                    continue;
                }
                if db.get_user(&id).await?.is_none() {
                    let _ = db
                        .create_member(
                            id.clone(),
                            username,
                            u["plan_id"].as_str().map(ToOwned::to_owned),
                            u["proxy_uuid"]
                                .as_str()
                                .map(ToOwned::to_owned)
                                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
                            u["proxy_password"]
                                .as_str()
                                .map(ToOwned::to_owned)
                                .unwrap_or_else(|| crate::crypto::random_token(16)),
                            u["sub_token"]
                                .as_str()
                                .map(ToOwned::to_owned)
                                .unwrap_or_else(|| crate::crypto::random_token(24)),
                            u["sub_enabled"].as_bool().unwrap_or(true),
                            u["traffic_limit_bytes"].as_i64(),
                            u["expires_at"].as_i64(),
                            u["max_concurrent_ips"].as_i64(),
                            u["notes"].as_str().unwrap_or("").into(),
                        )
                        .await;
                }
                let _ = db
                    .update_member_extended(
                        &id,
                        u["sub_group"].as_str().map(ToOwned::to_owned),
                        serde_json::from_value(u["sub_tags"].clone()).ok(),
                        u["sub_pinned"].as_bool(),
                        u["sub_sort_order"].as_i64(),
                        u["max_pull_ips"].as_i64(),
                        Some(u["forward_limit_bytes"].as_i64()),
                        u["max_forward_rules"].as_i64(),
                        None,
                    )
                    .await;
                let _ = db
                    .update_user_alias_and_speed(
                        &id,
                        u["sub_alias"].as_str().unwrap_or("").into(),
                        u["speed_limit_mbps"].as_i64().unwrap_or(0),
                    )
                    .await;
                sum.users_imported += 1;
            }
        }
    }

    if want("sub_templates") {
        if let Some(arr) = payload.get("sub_templates").and_then(|v| v.as_array()) {
            for t in arr {
                let id = t["id"].as_str().unwrap_or("").to_string();
                let name = t["name"].as_str().unwrap_or("").to_string();
                if id.is_empty() || name.is_empty() {
                    continue;
                }
                db.upsert_sub_template(
                    id,
                    name,
                    t["target_client"].as_str().unwrap_or("mihomo").into(),
                    t["template_body"].as_str().unwrap_or("").into(),
                    t["proxy_groups"].clone(),
                    t["rename_rules"].clone(),
                    t["is_default"].as_bool().unwrap_or(false),
                )
                .await?;
                sum.sub_templates_imported += 1;
            }
        }
    }

    Ok(sum)
}

pub async fn push_gist_backup(
    state: &AppState,
    token: &str,
    gist_id: &str,
    passphrase: &str,
) -> Result<(String, String)> {
    let token = token.trim();
    if token.is_empty() {
        bail!("请先填写 GitHub Personal Access Token（需具备 gist 权限）");
    }
    let payload = export_json_backup(&state.db, &[]).await?;
    let encrypted = encrypt_json_with_passphrase(passphrase, &payload)?;

    let body = json!({
        "description": format!("Panel-Probe Encrypted Backup ({})", chrono::Utc::now().format("%Y-%m-%d %H:%M UTC")),
        "public": false,
        "files": {
            GIST_FILENAME: { "content": encrypted }
        }
    });

    let ua = "panel-probe/0.1";
    let gid = gist_id.trim();
    let resp = if gid.is_empty() {
        state
            .http
            .post("https://api.github.com/gists")
            .header("User-Agent", ua)
            .bearer_auth(token)
            .json(&body)
            .send()
            .await?
    } else {
        state
            .http
            .patch(format!("https://api.github.com/gists/{gid}"))
            .header("User-Agent", ua)
            .bearer_auth(token)
            .json(&body)
            .send()
            .await?
    };

    if !resp.status().is_success() {
        let code = resp.status();
        let txt = resp.text().await.unwrap_or_default();
        bail!("GitHub Gist API 返回 HTTP {code}: {txt}");
    }

    let j: Value = resp.json().await?;
    let new_id = j["id"].as_str().unwrap_or(gid).to_string();
    let html_url = j["html_url"].as_str().unwrap_or("").to_string();
    if !new_id.is_empty() && new_id != gid {
        let _ = state
            .db
            .set_setting("gist_id", Value::String(new_id.clone()))
            .await;
    }
    Ok((new_id, html_url))
}

pub async fn restore_gist_backup(
    state: &AppState,
    token: &str,
    gist_id: &str,
    passphrase: &str,
    types: &[String],
) -> Result<ImportSummary> {
    let token = token.trim();
    let gid = gist_id.trim();
    if token.is_empty() || gid.is_empty() {
        bail!("需要填写 GitHub Token 与 Gist ID");
    }
    let resp = state
        .http
        .get(format!("https://api.github.com/gists/{gid}"))
        .header("User-Agent", "panel-probe/0.1")
        .bearer_auth(token)
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!("读取 Gist 失败: HTTP {}", resp.status());
    }
    let j: Value = resp.json().await?;
    let content = j["files"][GIST_FILENAME]["content"]
        .as_str()
        .ok_or_else(|| anyhow!("Gist 中未找到备份文件 {GIST_FILENAME}"))?;
    let decrypted = decrypt_json_with_passphrase(passphrase, content)?;
    let summary = import_json_backup(&state.db, &decrypted, types).await?;
    state.sub_cache.invalidate();
    state.hub.sync_all_online(state).await;
    Ok(summary)
}
