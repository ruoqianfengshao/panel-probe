pub mod parser;
pub mod render;
pub mod rules;

use anyhow::Result;
use chrono::Utc;
use lru::LruCache;
use regex::Regex;
use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use crate::compiler::user_allowed_on_inbound;
use crate::db::models::{NodeRow, PlanRow, UserRow};
use crate::db::Db;
use parser::{sanitize_node_name, ProxyNode};
use shared_proto::{derive_ss2022_user_key, sha256_hex};

pub struct SubCache {
    revision: AtomicU64,
    lru: Mutex<LruCache<(String, String, u64), (String, String, &'static str)>>,
}

impl Default for SubCache {
    fn default() -> Self {
        Self {
            revision: AtomicU64::new(1),
            lru: Mutex::new(LruCache::new(NonZeroUsize::new(128).unwrap())),
        }
    }
}

impl SubCache {
    pub fn invalidate(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut guard) = self.lru.lock() {
            guard.clear();
        }
    }

    pub fn current_rev(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    pub fn get(&self, user_id: &str, client: &str) -> Option<(String, String, &'static str)> {
        let rev = self.current_rev();
        let mut guard = self.lru.lock().expect("sub cache lock");
        guard
            .get(&(user_id.to_string(), client.to_string(), rev))
            .cloned()
    }

    pub fn put(&self, user_id: &str, client: &str, body: String, etag: String, ct: &'static str) {
        let rev = self.current_rev();
        let mut guard = self.lru.lock().expect("sub cache lock");
        guard.put((user_id.to_string(), client.to_string(), rev), (body, etag, ct));
    }
}

pub fn detect_client_from_ua(ua: &str, explicit_client: Option<&str>) -> String {
    if let Some(c) = explicit_client.map(str::trim).filter(|s| !s.is_empty()) {
        return c.to_ascii_lowercase();
    }
    let lower = ua.to_ascii_lowercase();
    if lower.contains("egern") {
        "egern".into()
    } else if lower.contains("surfboard") {
        "surfboard".into()
    } else if lower.contains("stash") {
        "stash".into()
    } else if lower.contains("loon") {
        "loon".into()
    } else if lower.contains("quantumult") {
        "quanx".into()
    } else if lower.contains("clash") || lower.contains("mihomo") || lower.contains("flclash") {
        "mihomo".into()
    } else if lower.contains("sing-box") || lower.contains("sfa") || lower.contains("sfi") || lower.contains("nekobox") {
        "sing-box".into()
    } else if lower.contains("surge") {
        "surge".into()
    } else {
        "base64".into()
    }
}

pub fn is_browser_ua(ua: &str) -> bool {
    let lower = ua.to_ascii_lowercase();
    (lower.contains("mozilla/") || lower.contains("safari/") || lower.contains("chrome/") || lower.contains("firefox/"))
        && !lower.contains("clash")
        && !lower.contains("sing-box")
        && !lower.contains("shadowrocket")
        && !lower.contains("surge")
        && !lower.contains("quantumult")
}

/// Builds the complete list of normalized ProxyNodes for a user (panel inbounds + forward mappings + external sources).
pub async fn build_user_nodes(db: &Db, user: &UserRow) -> Result<(Vec<ProxyNode>, Option<String>)> {
    let nodes = db.list_nodes().await?;
    let inbounds = db.list_inbounds(None).await?;
    let forwards = db.list_forward_rules(None).await?;
    let plans = db.list_plans().await?;
    let certs = db.list_certificates().await?;
    let user_cfg = db.get_user_sub_config(&user.id).await?;
    let ext_sources = db.list_external_sources().await?;

    let node_map: HashMap<String, NodeRow> = nodes.into_iter().map(|n| (n.id.clone(), n)).collect();
    let plan_map: HashMap<String, PlanRow> = plans.into_iter().map(|p| (p.id.clone(), p)).collect();
    let cert_map: HashMap<String, String> = certs.into_iter().map(|c| (c.id, c.domain)).collect();
    let user_plan = user.plan_id.as_ref().and_then(|pid| plan_map.get(pid));
    let now = Utc::now().timestamp();

    let filter_offline = db
        .get_setting("sub_filter_offline")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let mut node_inbound_counts: HashMap<String, usize> = HashMap::new();
    for inb in inbounds.iter().filter(|i| i.enabled) {
        if user_cfg.hidden_inbound_ids.contains(&inb.id) {
            continue;
        }
        let Some(node) = node_map.get(&inb.node_id) else {
            continue;
        };
        if filter_offline && node.status != "online" {
            continue;
        }
        if !user_allowed_on_inbound(user, user_plan, node, inb, now) {
            continue;
        }
        *node_inbound_counts.entry(inb.node_id.clone()).or_insert(0) += 1;
    }

    let mut result = Vec::new();
    for inb in inbounds.iter().filter(|i| i.enabled) {
        if user_cfg.hidden_inbound_ids.contains(&inb.id) {
            continue;
        }
        let Some(node) = node_map.get(&inb.node_id) else {
            continue;
        };
        if filter_offline && node.status != "online" {
            continue;
        }
        if !user_allowed_on_inbound(user, user_plan, node, inb, now) {
            continue;
        }

        let mult_suffix = if (inb.traffic_multiplier - 1.0).abs() > 0.01 {
            format!(" [{:.1}x]", inb.traffic_multiplier)
        } else {
            String::new()
        };
        let prefix = if node.flag_emoji.is_empty() {
            String::new()
        } else {
            format!("{} ", node.flag_emoji)
        };
        let multi_inbound = node_inbound_counts.get(&inb.node_id).copied().unwrap_or(0) > 1;
        let label = if multi_inbound && !inb.tag.trim().is_empty() {
            format!("{} · {}", node.name, inb.tag)
        } else {
            node.name.clone()
        };
        let display_name = sanitize_node_name(&format!(
            "{}{} | {}{}",
            prefix,
            label,
            inb.protocol.to_uppercase(),
            mult_suffix
        ));

        let base_node = inbound_to_proxy_node(
            display_name,
            &node.public_host,
            inb.public_port.unwrap_or(inb.listen_port) as u16,
            inb,
            user,
            inb.cert_id.as_ref().and_then(|cid| cert_map.get(cid)).map(String::as_str),
        );
        if !inb.hide_direct_in_sub {
            result.push(base_node.clone());
        }

        // Also expose any enabled forward rules targeting this inbound!
        for fwd in forwards
            .iter()
            .filter(|f| f.enabled && f.target_inbound_id.as_deref() == Some(&inb.id))
        {
            if let Some(entry_node) = node_map.get(&fwd.node_id) {
                let mut fwd_proxy = base_node.clone();
                fwd_proxy.name = sanitize_node_name(&format!("⚡ {} -> {}", fwd.name, base_node.name));
                fwd_proxy.server = entry_node.public_host.clone();
                fwd_proxy.port = fwd.listen_port as u16;
                result.push(fwd_proxy);
            }
        }
    }

    // Merge external sources bound to this user (or all enabled if user didn't restrict)
    for src in ext_sources.iter().filter(|s| s.enabled) {
        if !user_cfg.external_source_ids.is_empty()
            && !user_cfg.external_source_ids.contains(&src.id)
        {
            continue;
        }
        if let Ok(ext_nodes) = serde_json::from_value::<Vec<ProxyNode>>(src.cached_nodes.clone()) {
            let inc_re = Regex::new(&src.include_regex).ok().filter(|_| !src.include_regex.is_empty());
            let exc_re = Regex::new(&src.exclude_regex).ok().filter(|_| !src.exclude_regex.is_empty());
            for mut en in ext_nodes {
                if filter_offline
                    && en.extra.get("alive").and_then(|v| v.as_bool()) == Some(false)
                {
                    continue;
                }
                if let Some(r) = &inc_re {
                    if !r.is_match(&en.name) {
                        continue;
                    }
                }
                if let Some(r) = &exc_re {
                    if r.is_match(&en.name) {
                        continue;
                    }
                }
                if !src.name_prefix.is_empty() {
                    en.name = sanitize_node_name(&format!("{} {}", src.name_prefix, en.name));
                }
                result.push(en);
            }
        }
    }

    let tpl_id = user_cfg
        .sub_template_id
        .or_else(|| user_plan.and_then(|p| p.default_template_id.clone()));

    Ok((result, tpl_id))
}

fn inbound_to_proxy_node(
    name: String,
    host: &str,
    port: u16,
    inb: &crate::db::models::InboundRow,
    user: &UserRow,
    cert_domain: Option<&str>,
) -> ProxyNode {
    let s = &inb.settings;
    let sni = s
        .get("server_name")
        .and_then(|v| v.as_str())
        .filter(|v| !v.is_empty())
        .or(cert_domain)
        .unwrap_or(host)
        .to_string();

    let method = s
        .get("method")
        .and_then(|v| v.as_str())
        .unwrap_or("2022-blake3-aes-128-gcm")
        .to_string();

    let password = if inb.protocol == "ss2022" || method.starts_with("2022-") {
        let key_len = if method.contains("256") || method.contains("chacha20") { 32 } else { 16 };
        let user_key = derive_ss2022_user_key(&user.proxy_password, key_len, &inb.id);
        let srv_key = s.get("server_password").and_then(|v| v.as_str()).unwrap_or("");
        if srv_key.is_empty() {
            user_key
        } else {
            format!("{srv_key}:{user_key}")
        }
    } else if inb.protocol == "snell" {
        s.get("psk").and_then(|v| v.as_str()).unwrap_or("").to_string()
    } else {
        user.proxy_password.clone()
    };

    let mut extra = s.clone();
    if inb.protocol == "naive" {
        if let Some(obj) = extra.as_object_mut() {
            obj.insert(
                "naive_user".into(),
                serde_json::Value::String(shared_proto::kernel_user_tag(&user.id)),
            );
        }
    }

    ProxyNode {
        name,
        protocol: match inb.protocol.as_str() {
            "vless-reality" | "vless-xhttp" | "vless-ws" | "vless-grpc" => "vless".into(),
            "hy2" => "hysteria2".into(),
            "ss2022" => "ss".into(),
            other => other.to_string(),
        },
        server: host.to_string(),
        port,
        uuid: user.proxy_uuid.clone(),
        username: String::new(),
        password,
        method,
        flow: s.get("flow").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        network: match inb.protocol.as_str() {
            "vless-xhttp" => "xhttp".into(),
            "vless-ws" => "ws".into(),
            "vless-grpc" => "grpc".into(),
            _ => s.get("network").and_then(|v| v.as_str()).unwrap_or("tcp").to_string(),
        },
        tls: !matches!(inb.protocol.as_str(), "ss2022" | "shadowsocks" | "snell" | "mieru"),
        sni,
        skip_cert_verify: s
            .get("insecure")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        reality_public_key: s
            .get("public_key")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        reality_short_id: s
            .get("short_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        ws_path: s.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        alpn: Vec::new(),
        up_mbps: s.get("up_mbps").and_then(|v| v.as_u64()),
        down_mbps: s.get("down_mbps").and_then(|v| v.as_u64()),
        obfs: s.get("obfs").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        obfs_password: s
            .get("obfs_password")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        dialer_proxy: None,
        extra,
    }
}

pub fn make_notice_node(name: String) -> ProxyNode {
    ProxyNode {
        name: sanitize_node_name(&name),
        protocol: "ss".into(),
        server: "127.0.0.1".into(),
        port: 65535,
        uuid: String::new(),
        username: String::new(),
        password: "notice-only-no-traffic".into(),
        method: "aes-256-gcm".into(),
        flow: String::new(),
        network: "tcp".into(),
        tls: false,
        sni: String::new(),
        skip_cert_verify: false,
        reality_public_key: String::new(),
        reality_short_id: String::new(),
        ws_path: String::new(),
        alpn: Vec::new(),
        up_mbps: None,
        down_mbps: None,
        obfs: String::new(),
        obfs_password: String::new(),
        dialer_proxy: None,
        extra: serde_json::json!({ "_notice": true }),
    }
}

pub async fn render_user_subscription_with_notices(
    db: &Db,
    user: &UserRow,
    client: &str,
    sub_base_url: &str,
    notice_nodes: Vec<ProxyNode>,
    replace_real_nodes: bool,
) -> Result<(String, String, &'static str)> {
    let (mut nodes, preferred_tpl_id) = if replace_real_nodes {
        let cfg = db.get_user_sub_config(&user.id).await.ok();
        let plan_tpl = match &user.plan_id {
            Some(pid) => db.get_plan(pid).await.ok().flatten().and_then(|p| p.default_template_id),
            None => None,
        };
        (Vec::new(), cfg.and_then(|c| c.sub_template_id).or(plan_tpl))
    } else {
        build_user_nodes(db, user).await?
    };
    let mut combined = notice_nodes;
    combined.append(&mut nodes);

    let templates = db.list_sub_templates().await?;
    let rule_providers = db.list_rule_providers().await?;

    let tpl = preferred_tpl_id
        .and_then(|id| templates.iter().find(|t| t.id == id && t.target_client == client))
        .or_else(|| templates.iter().find(|t| t.target_client == client && t.is_default))
        .or_else(|| templates.iter().find(|t| t.target_client == client));

    let (body, content_type) =
        render::render_subscription(client, &combined, tpl, &rule_providers, sub_base_url);
    let etag = format!("\"{}\"", &sha256_hex(body.as_bytes())[..16]);
    Ok((body, etag, content_type))
}

pub async fn generate_user_subscription(
    db: &Db,
    cache: &SubCache,
    user: &UserRow,
    client: &str,
    sub_base_url: &str,
) -> Result<(String, String, &'static str)> {
    if let Some(hit) = cache.get(&user.id, client) {
        return Ok(hit);
    }
    let (nodes, preferred_tpl_id) = build_user_nodes(db, user).await?;
    let templates = db.list_sub_templates().await?;
    let rule_providers = db.list_rule_providers().await?;

    let tpl = preferred_tpl_id
        .and_then(|id| templates.iter().find(|t| t.id == id && t.target_client == client))
        .or_else(|| templates.iter().find(|t| t.target_client == client && t.is_default))
        .or_else(|| templates.iter().find(|t| t.target_client == client));

    let (body, content_type) =
        render::render_subscription(client, &nodes, tpl, &rule_providers, sub_base_url);
    let etag = format!("\"{}\"", &sha256_hex(body.as_bytes())[..16]);
    cache.put(&user.id, client, body.clone(), etag.clone(), content_type);
    Ok((body, etag, content_type))
}
