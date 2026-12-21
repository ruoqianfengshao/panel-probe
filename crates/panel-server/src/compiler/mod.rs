pub mod mieru;
pub mod singbox;
pub mod snell;
pub mod xray;

use anyhow::Result;
use chrono::Utc;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::crypto::MasterCipher;
use crate::db::models::{InboundRow, NodeRow, PlanRow, UserRow};
use crate::db::Db;
use shared_proto::{
    sha256_hex, CertBundle, ForwardEngine, ForwardRuleSpec, KernelSpec, KernelType,
    SniMuxRuleSpec, SyncConfigPayload, TunnelForwardOpts,
};

pub fn node_traffic_exhausted(node: &NodeRow) -> bool {
    node.traffic_limit_bytes > 0
        && (node.traffic_used_up + node.traffic_used_down) >= node.traffic_limit_bytes
}

pub fn user_pool_exhausted_on_node(
    user: &UserRow,
    plan: Option<&PlanRow>,
    node_id: &str,
    usage_map: &HashMap<(String, String), (i64, i64)>,
) -> bool {
    if user.role == "admin" {
        return false;
    }
    let pools = if !user.quota_pools.is_empty() {
        &user.quota_pools
    } else if let Some(p) = plan {
        &p.quota_pools
    } else {
        return false;
    };
    for pool in pools {
        if pool.traffic_limit_bytes <= 0 {
            continue;
        }
        if !pool.node_ids.iter().any(|nid| nid == node_id) {
            continue;
        }
        let used: i64 = pool
            .node_ids
            .iter()
            .map(|nid| {
                usage_map
                    .get(&(user.id.clone(), nid.clone()))
                    .map(|(u, d)| u + d)
                    .unwrap_or(0)
            })
            .sum();
        if used >= pool.traffic_limit_bytes {
            return true;
        }
    }
    false
}

pub fn user_allowed_on_inbound(
    user: &UserRow,
    plan: Option<&PlanRow>,
    node: &NodeRow,
    inbound: &InboundRow,
    now: i64,
) -> bool {
    if user.status != "active" {
        return false;
    }
    if let Some(exp) = user.expires_at {
        if exp <= now {
            return false;
        }
    }
    if user.role == "admin" {
        return true;
    }
    let Some(p) = plan else {
        return true;
    };
    if p.allowed_inbound_ids.is_empty() && p.allowed_tags.is_empty() {
        return true;
    }
    if p.allowed_inbound_ids.iter().any(|id| id == &inbound.id) {
        return true;
    }
    if !p.allowed_tags.is_empty() && node.tags.iter().any(|t| p.allowed_tags.contains(t)) {
        return true;
    }
    false
}

const DISALLOWED_OVERRIDE_KEYS: &[&str] = &["exec", "command", "shell", "script", "pre_up", "post_up"];

/// Merges a user-supplied JSON override safely onto a compiled config object,
/// stripping any keys that could trigger shell execution.
pub fn merge_safe_override(target: &mut Value, override_val: &Value) {
    match (target, override_val) {
        (Value::Object(t_map), Value::Object(o_map)) => {
            for (k, v) in o_map {
                let lower = k.to_ascii_lowercase();
                if DISALLOWED_OVERRIDE_KEYS.iter().any(|bad| lower == *bad) {
                    continue;
                }
                match t_map.get_mut(k) {
                    Some(existing) if existing.is_object() && v.is_object() => {
                        merge_safe_override(existing, v);
                    }
                    _ => {
                        t_map.insert(k.clone(), sanitize_override_value(v));
                    }
                }
            }
        }
        _ => {}
    }
}

fn sanitize_override_value(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, val) in map {
                let lower = k.to_ascii_lowercase();
                if DISALLOWED_OVERRIDE_KEYS.iter().any(|bad| lower == *bad) {
                    continue;
                }
                out.insert(k.clone(), sanitize_override_value(val));
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(sanitize_override_value).collect()),
        other => other.clone(),
    }
}

fn normalize_http_base(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if let Some(rest) = trimmed.strip_prefix("wss://") {
        format!("https://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("ws://") {
        format!("http://{rest}")
    } else {
        trimmed.to_string()
    }
}

pub async fn compile_node_sync_config(
    db: &Db,
    cipher: &MasterCipher,
    base_public_url: &str,
    node_id: &str,
    arch: &str,
) -> Result<SyncConfigPayload> {
    let node = db
        .get_node(node_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("node {node_id} not found"))?;
    let kernels = db.list_node_kernels(node_id).await?;
    let inbounds = db.list_inbounds(Some(node_id)).await?;
    let outbounds = db.list_node_outbounds(Some(node_id)).await?;
    let all_forwards = db.list_forward_rules(None).await?;
    let all_tunnels = db.list_tunnels().await?;
    let all_nodes = db.list_nodes().await?;
    let sni_mux_db = db.list_sni_mux_rules(Some(node_id)).await?;
    let users = db.list_users().await?;
    let plans = db.list_plans().await?;
    let user_node_usage = db.list_all_user_node_usage().await?;

    let tunnel_map: HashMap<String, crate::db::models::TunnelRow> =
        all_tunnels.into_iter().map(|t| (t.id.clone(), t)).collect();
    let node_map: HashMap<String, crate::db::models::NodeRow> =
        all_nodes.into_iter().map(|n| (n.id.clone(), n)).collect();

    let plan_map: HashMap<String, PlanRow> = plans.into_iter().map(|p| (p.id.clone(), p)).collect();
    let now = Utc::now().timestamp();

    let enabled_inbounds: Vec<&InboundRow> = inbounds.iter().filter(|i| i.enabled).collect();
    let enabled_outbounds: Vec<&crate::db::models::NodeOutboundRow> =
        outbounds.iter().filter(|o| o.enabled).collect();

    // Map inbound_id -> authorized users
    let node_capped = node_traffic_exhausted(&node);
    let mut inbound_users: HashMap<String, Vec<&UserRow>> = HashMap::new();
    for inb in &enabled_inbounds {
        let mut allowed = Vec::new();
        for u in &users {
            let plan = u.plan_id.as_ref().and_then(|pid| plan_map.get(pid));
            if !user_allowed_on_inbound(u, plan, &node, inb, now) {
                continue;
            }
            if node_capped && u.role != "admin" {
                continue;
            }
            if user_pool_exhausted_on_node(u, plan, &node.id, &user_node_usage) {
                continue;
            }
            allowed.push(u);
        }
        inbound_users.insert(inb.id.clone(), allowed);
    }

    // Collect referenced certificates (from inbounds + TLS/WSS forward rules)
    let mut cert_ids = HashSet::new();
    for inb in &enabled_inbounds {
        if let Some(cid) = &inb.cert_id {
            cert_ids.insert(cid.clone());
        }
    }
    for f in &all_forwards {
        if !f.enabled {
            continue;
        }
        if f.node_id == node_id {
            if let Some(cid) = f
                .tunnel_opts
                .get("cert_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                cert_ids.insert(cid.to_string());
            }
        }
        if let Some(tid) = &f.tunnel_id {
            if let Some(t) = tunnel_map.get(tid) {
                if t.enabled && t.exit_node_ids.iter().any(|nid| nid == node_id) {
                    if let Some(cid) = t.cert_id.as_deref().filter(|s| !s.is_empty()) {
                        cert_ids.insert(cid.to_string());
                    }
                }
            }
        }
    }
    let mut certificates = Vec::new();
    let mut cert_paths = HashMap::new();
    for cid in cert_ids {
        if let Some(secret) = db.get_certificate_secret(&cid).await? {
            if !secret.cert_pem.is_empty() {
                if let Some(enc_key) = &secret.key_pem_enc {
                    if let Ok(key_pem) = cipher.decrypt_str(enc_key) {
                        cert_paths.insert(
                            cid.clone(),
                            (
                                format!("certs/{cid}.crt"),
                                format!("certs/{cid}.key"),
                            ),
                        );
                        certificates.push(CertBundle {
                            cert_id: cid,
                            domain: secret.domain,
                            cert_pem: secret.cert_pem,
                            key_pem,
                        });
                    }
                }
            }
        }
    }

    let mut blocked_user_ips: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for u in inbound_users.values().flat_map(|v| v.iter()) {
        if !u.blocked_ips.is_empty() {
            blocked_user_ips
                .entry(shared_proto::kernel_user_tag(&u.id))
                .or_insert_with(|| u.blocked_ips.clone());
        }
    }

    let mut configs = BTreeMap::new();
    let mut stats_endpoints = BTreeMap::new();

    let sb_inbounds: Vec<&InboundRow> = enabled_inbounds
        .iter()
        .copied()
        .filter(|i| i.kernel_type == "sing-box")
        .collect();
    if !sb_inbounds.is_empty() {
        configs.insert(
            "sing-box".into(),
            singbox::compile_singbox_config(
                &sb_inbounds,
                &enabled_outbounds,
                &inbound_users,
                &cert_paths,
                &blocked_user_ips,
                10085,
            ),
        );
        stats_endpoints.insert("sing-box".into(), "127.0.0.1:10085".into());
    }

    let xray_inbounds: Vec<&InboundRow> = enabled_inbounds
        .iter()
        .copied()
        .filter(|i| i.kernel_type == "xray")
        .collect();
    if !xray_inbounds.is_empty() {
        configs.insert(
            "xray".into(),
            xray::compile_xray_config(
                &xray_inbounds,
                &enabled_outbounds,
                &inbound_users,
                &cert_paths,
                10086,
            ),
        );
        stats_endpoints.insert("xray".into(), "127.0.0.1:10086".into());
    }

    let snell_inbounds: Vec<&InboundRow> = enabled_inbounds
        .iter()
        .copied()
        .filter(|i| i.kernel_type == "snell")
        .collect();
    if let Some(snell_cfg) = snell::compile_snell_config(&snell_inbounds) {
        configs.insert("snell".into(), snell_cfg);
    }

    let mieru_inbounds: Vec<&InboundRow> = enabled_inbounds
        .iter()
        .copied()
        .filter(|i| i.kernel_type == "mieru")
        .collect();
    if let Some(mieru_cfg) = mieru::compile_mieru_config(&mieru_inbounds, &inbound_users) {
        configs.insert("mieru".into(), mieru_cfg);
    }

    let kernel_specs: Vec<KernelSpec> = kernels
        .into_iter()
        .filter_map(|k| {
            let kt = match k.kernel_type.as_str() {
                "sing-box" => KernelType::SingBox,
                "xray" => KernelType::Xray,
                "snell" => KernelType::Snell,
                "mieru" => KernelType::Mieru,
                _ => return None,
            };
            let active = configs.contains_key(k.kernel_type.as_str());
            let http_base = normalize_http_base(base_public_url);
            let download_url = if http_base.is_empty() {
                String::new()
            } else {
                format!(
                    "{}/assets/kernels/{}/{}/{}",
                    http_base,
                    k.kernel_type,
                    k.desired_version,
                    arch
                )
            };
            Some(KernelSpec {
                kernel_type: kt,
                version: k.desired_version,
                download_url,
                sha256: String::new(),
                enabled: k.enabled && active,
            })
        })
        .collect();

    let user_map: HashMap<String, &UserRow> =
        users.iter().map(|u| (u.id.clone(), u)).collect();
    let mut forward_rules: Vec<ForwardRuleSpec> = Vec::new();
    for f in all_forwards.into_iter().filter(|f| f.enabled) {
        // Auto-suspend member forwards if owner is inactive, expired, or over forward quota
        // (automatically resumes when renewed, reactivated, or quota reset)
        let mut owner_speed_limit: u32 = 0;
        if let Some(uid) = &f.owner_user_id {
            if let Some(owner) = user_map.get(uid) {
                if owner.role != "admin" {
                    let inactive = owner.status != "active";
                    let expired = owner.expires_at.is_some_and(|exp| exp > 0 && exp <= now);
                    let over_quota = owner
                        .forward_limit_bytes
                        .filter(|lim| *lim > 0)
                        .is_some_and(|lim| (owner.forward_used_up + owner.forward_used_down) >= lim);
                    if inactive || expired || over_quota {
                        continue;
                    }
                }
                owner_speed_limit = owner.speed_limit_mbps.max(0) as u32;
            }
        }
        let effective_speed = |tunnel_limit: i64| -> u32 {
            let tl = tunnel_limit.max(0) as u32;
            match (owner_speed_limit, tl) {
                (0, b) => b,
                (a, 0) => a,
                (a, b) => a.min(b),
            }
        };
        if let Some(tid) = &f.tunnel_id {
            let Some(t) = tunnel_map.get(tid) else {
                continue;
            };
            if !t.enabled {
                continue;
            }
            let speed_limit_mbps = effective_speed(t.default_speed_limit_mbps);
            let engine = if t.engine == "nftables" {
                ForwardEngine::Nftables
            } else {
                ForwardEngine::Userspace
            };
            let is_encrypted_tunnel =
                t.tunnel_type == "tunnel_forward" && !t.exit_node_ids.is_empty();
            if is_encrypted_tunnel {
                let exit_port = f.exit_port.unwrap_or(f.listen_port) as u16;
                let proto = match t.protocol.as_str() {
                    "wss" | "ws" | "mtls" => t.protocol.as_str(),
                    _ => "tls",
                };
                if t.entry_node_ids.iter().any(|nid| nid == node_id) || f.node_id == node_id {
                    // Pick first online exit node, fallback to first exit node
                    let exit_node = t
                        .exit_node_ids
                        .iter()
                        .filter_map(|eid| node_map.get(eid))
                        .find(|n| n.status == "online")
                        .or_else(|| t.exit_node_ids.first().and_then(|eid| node_map.get(eid)));
                    if let Some(en) = exit_node {
                        forward_rules.push(ForwardRuleSpec {
                            id: f.id.clone(),
                            name: f.name.clone(),
                            engine: ForwardEngine::Userspace,
                            protocol: f.protocol.clone(),
                            listen_port: f.listen_port as u16,
                            target_host: en.public_host.clone(),
                            target_port: exit_port,
                            enabled: true,
                            tunnel_mode: format!("{proto}_client"),
                            tunnel_opts: TunnelForwardOpts {
                                sni: if t.sni.is_empty() {
                                    en.public_host.clone()
                                } else {
                                    t.sni.clone()
                                },
                                ws_path: t.ws_path.clone(),
                                cert_id: None,
                                insecure_skip_verify: t.insecure_skip_verify,
                                proxy_protocol: t.proxy_protocol,
                                ..Default::default()
                            },
                            speed_limit_mbps,
                        });
                    }
                }
                if t.exit_node_ids.iter().any(|nid| nid == node_id) {
                    forward_rules.push(ForwardRuleSpec {
                        id: format!("exit:{}", f.id),
                        name: format!("{} (exit)", f.name),
                        engine: ForwardEngine::Userspace,
                        protocol: f.protocol.clone(),
                        listen_port: exit_port,
                        target_host: f.target_host.clone(),
                        target_port: f.target_port as u16,
                        enabled: true,
                        tunnel_mode: format!("{proto}_server"),
                        tunnel_opts: TunnelForwardOpts {
                            sni: t.sni.clone(),
                            ws_path: t.ws_path.clone(),
                            cert_id: t.cert_id.clone(),
                            insecure_skip_verify: false,
                            proxy_protocol: t.proxy_protocol,
                            ..Default::default()
                        },
                        speed_limit_mbps: 0,
                    });
                }
            } else if t.entry_node_ids.iter().any(|nid| nid == node_id) || f.node_id == node_id {
                forward_rules.push(ForwardRuleSpec {
                    id: f.id,
                    name: f.name,
                    engine,
                    protocol: f.protocol,
                    listen_port: f.listen_port as u16,
                    target_host: f.target_host,
                    target_port: f.target_port as u16,
                    enabled: true,
                    tunnel_mode: "direct".into(),
                    tunnel_opts: TunnelForwardOpts {
                        proxy_protocol: t.proxy_protocol,
                        ..Default::default()
                    },
                    speed_limit_mbps,
                });
            }
        } else if f.node_id == node_id {
            let tunnel_opts: TunnelForwardOpts =
                serde_json::from_value(f.tunnel_opts.clone()).unwrap_or_default();
            forward_rules.push(ForwardRuleSpec {
                id: f.id,
                name: f.name,
                engine: if f.engine == "nftables" {
                    ForwardEngine::Nftables
                } else {
                    ForwardEngine::Userspace
                },
                protocol: f.protocol,
                listen_port: f.listen_port as u16,
                target_host: f.target_host,
                target_port: f.target_port as u16,
                enabled: f.enabled,
                tunnel_mode: f.tunnel_mode,
                tunnel_opts,
                speed_limit_mbps: owner_speed_limit,
            });
        }
    }

    let sni_mux_rules: Vec<SniMuxRuleSpec> = sni_mux_db
        .into_iter()
        .filter(|m| m.enabled)
        .map(|m| SniMuxRuleSpec {
            id: m.id,
            listen_port: m.listen_port as u16,
            sni_pattern: m.sni_pattern,
            target_host: m.target_host,
            target_port: m.target_port as u16,
            is_default: m.is_default,
            enabled: m.enabled,
        })
        .collect();

    // Canonical revision hash (ignoring dynamic download_url base if identical)
    let revision_basis = serde_json::json!({
        "configs": &configs,
        "certificates": &certificates,
        "forward_rules": &forward_rules,
        "sni_mux_rules": &sni_mux_rules,
        "blocked_user_ips": &blocked_user_ips,
        "kernels": kernel_specs.iter().map(|k| (&k.kernel_type, &k.version, k.enabled)).collect::<Vec<_>>()
    });
    let revision = format!("sha256:{}", sha256_hex(revision_basis.to_string().as_bytes()));

    Ok(SyncConfigPayload {
        revision,
        kernels: kernel_specs,
        certificates,
        configs,
        forward_rules,
        sni_mux_rules,
        stats_endpoints,
        blocked_user_ips,
    })
}
