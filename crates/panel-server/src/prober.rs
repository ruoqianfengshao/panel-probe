use anyhow::{anyhow, Result};
use chrono::{DateTime, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

use crate::backup::SECRET_MASK;
use crate::crypto::{random_token, sha256_hex};
use crate::ssrf::validate_external_url;
use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LatencyTarget {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
}

pub async fn probe_tcp(host: &str, port: u16, timeout_ms: u64) -> (bool, i64, String) {
    let target = format!("{host}:{port}");
    let start = Instant::now();
    match tokio::time::timeout(
        Duration::from_millis(timeout_ms),
        tokio::net::TcpStream::connect(&target),
    )
    .await
    {
        Ok(Ok(_)) => (true, start.elapsed().as_millis().max(1) as i64, String::new()),
        Ok(Err(e)) => (false, 0, e.to_string()),
        Err(_) => (false, 0, format!("timeout >{timeout_ms}ms")),
    }
}

pub async fn load_latency_targets(state: &AppState) -> Vec<LatencyTarget> {
    let val = state
        .db
        .get_setting("latency_targets")
        .await
        .ok()
        .flatten()
        .unwrap_or(Value::Array(vec![]));
    serde_json::from_value(val).unwrap_or_default()
}

/// Probes a node's enabled inbounds and forward rules from the panel, plus dispatches
/// custom latency targets via the connected agent if online.
pub async fn probe_node_services(state: &AppState, node_id: &str) -> Result<Value> {
    let node = state
        .db
        .get_node(node_id)
        .await?
        .ok_or_else(|| anyhow!("node not found"))?;
    let inbounds = state.db.list_inbounds(Some(node_id)).await?;
    let forwards = state.db.list_forward_rules(Some(node_id)).await?;

    let mut inbound_results = Vec::new();
    for inb in inbounds.into_iter().filter(|i| i.enabled) {
        let port = inb.public_port.unwrap_or(inb.listen_port) as u16;
        let (ok, rtt_ms, err) = probe_tcp(&node.public_host, port, 3000).await;
        let target = format!("{}:{port}", node.public_host);
        let _ = state
            .db
            .insert_probe_latency_log(
                "inbound".into(),
                inb.id.clone(),
                node.id.clone(),
                target.clone(),
                ok,
                rtt_ms,
                err.clone(),
            )
            .await;
        inbound_results.push(json!({
            "id": inb.id,
            "tag": inb.tag,
            "protocol": inb.protocol,
            "target": target,
            "ok": ok,
            "rtt_ms": rtt_ms,
            "error": err,
        }));
    }

    let mut forward_results = Vec::new();
    for fwd in forwards.into_iter().filter(|f| f.enabled) {
        let port = fwd.listen_port as u16;
        let (ok, rtt_ms, err) = probe_tcp(&node.public_host, port, 3000).await;
        let target = format!("{}:{port}", node.public_host);
        let _ = state
            .db
            .insert_probe_latency_log(
                "forward".into(),
                fwd.id.clone(),
                node.id.clone(),
                target.clone(),
                ok,
                rtt_ms,
                err.clone(),
            )
            .await;
        forward_results.push(json!({
            "id": fwd.id,
            "name": fwd.name,
            "target": target,
            "ok": ok,
            "rtt_ms": rtt_ms,
            "error": err,
        }));
    }

    // Dispatch custom latency targets via live agent if connected
    let mut custom_results = Vec::new();
    let targets = load_latency_targets(state).await;
    let is_online = {
        let guard = state.hub.sessions.read().await;
        guard.contains_key(node_id)
    };
    if is_online && !targets.is_empty() {
        if let Ok(res) = state
            .hub
            .exec_node_op(
                node_id,
                "probe_latency",
                json!({ "targets": targets, "timeout_ms": 3500 }),
            )
            .await
        {
            if let Ok(arr) = serde_json::from_str::<Vec<Value>>(&res.output) {
                for item in arr {
                    let tid = item["id"].as_str().unwrap_or("").to_string();
                    let target = item["target"].as_str().unwrap_or("").to_string();
                    let ok = item["ok"].as_bool().unwrap_or(false);
                    let rtt_ms = item["rtt_ms"].as_i64().unwrap_or(0);
                    let err = item["error"].as_str().unwrap_or("").to_string();
                    let _ = state
                        .db
                        .insert_probe_latency_log(
                            "custom".into(),
                            tid,
                            node.id.clone(),
                            target,
                            ok,
                            rtt_ms,
                            err,
                        )
                        .await;
                    custom_results.push(item);
                }
            }
        }
    }

    Ok(json!({
        "node_id": node.id,
        "inbounds": inbound_results,
        "forwards": forward_results,
        "custom_targets": custom_results,
    }))
}

/// Concurrently probes every cached node in an external subscription source and records alive + latency_ms.
pub async fn probe_external_source(state: &AppState, source_id: &str) -> Result<Value> {
    let src = state
        .db
        .get_external_source(source_id)
        .await?
        .ok_or_else(|| anyhow!("external source not found"))?;
    let nodes_arr = src
        .cached_nodes
        .as_array()
        .cloned()
        .unwrap_or_default();

    let sem = Arc::new(Semaphore::new(8));
    let mut handles = Vec::with_capacity(nodes_arr.len());
    for (idx, item) in nodes_arr.into_iter().enumerate() {
        let permit = sem.clone().acquire_owned().await?;
        handles.push(tokio::spawn(async move {
            let _permit = permit;
            let host = item["server"].as_str().unwrap_or("").to_string();
            let port = item["port"].as_u64().unwrap_or(443) as u16;
            let (ok, rtt_ms, err) = if host.is_empty() || port == 0 {
                (false, 0, "invalid host/port".to_string())
            } else {
                probe_tcp(&host, port, 2500).await
            };
            let mut updated = item;
            if let Some(obj) = updated.as_object_mut() {
                let mut extra = obj
                    .get("extra")
                    .and_then(|v| v.as_object())
                    .cloned()
                    .unwrap_or_default();
                extra.insert("alive".into(), Value::Bool(ok));
                extra.insert("latency_ms".into(), json!(rtt_ms));
                if !err.is_empty() {
                    extra.insert("probe_error".into(), Value::String(err));
                } else {
                    extra.remove("probe_error");
                }
                obj.insert("extra".into(), Value::Object(extra));
            }
            (idx, ok, rtt_ms, updated)
        }));
    }

    let mut out = vec![Value::Null; handles.len()];
    let mut alive_count = 0usize;
    for h in handles {
        let (idx, ok, _rtt, updated) = h.await?;
        if ok {
            alive_count += 1;
        }
        out[idx] = updated;
    }

    let total = out.len();
    state
        .db
        .update_external_source_cache(source_id, Value::Array(out.clone()), "")
        .await?;
    let _ = state
        .db
        .insert_probe_latency_log(
            "external".into(),
            source_id.to_string(),
            String::new(),
            format!("{} ({}/{})", src.name, alive_count, total),
            alive_count > 0 || total == 0,
            0,
            String::new(),
        )
        .await;
    state.sub_cache.invalidate();

    Ok(json!({
        "ok": true,
        "source_id": source_id,
        "alive": alive_count,
        "total": total,
        "nodes": out,
    }))
}

pub async fn run_periodic_probes(state: &AppState) {
    if let Ok(nodes) = state.db.list_nodes().await {
        for n in nodes.into_iter().filter(|n| n.status == "online") {
            let _ = probe_node_services(state, &n.id).await;
        }
    }
    if let Ok(sources) = state.db.list_external_sources().await {
        for src in sources.into_iter().filter(|s| s.enabled) {
            let _ = probe_external_source(state, &src.id).await;
        }
    }
}

pub async fn probe_login_cookie(state: &AppState, base: &str, password: &str) -> Option<String> {
    if password.trim().is_empty() {
        return None;
    }
    let login_resp = state
        .http
        .post(format!("{}/api/auth/login", base.trim_end_matches('/')))
        .json(&json!({ "password": password }))
        .send()
        .await
        .ok()?;
    if !login_resp.status().is_success() {
        return None;
    }
    let cookie = login_resp
        .headers()
        .get_all(axum::http::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|s| s.split(';').next())
        .collect::<Vec<_>>()
        .join("; ");
    if cookie.is_empty() { None } else { Some(cookie) }
}

pub async fn resolve_probe_config(
    state: &AppState,
    url_override: Option<&str>,
    pass_override: Option<&str>,
) -> Result<(String, String)> {
    let saved_url = state
        .db
        .get_setting("probe_sync_url")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default();
    let raw_url = url_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            let t = saved_url.trim();
            if t.is_empty() { None } else { Some(t.to_string()) }
        })
        .or_else(|| state.config.monitor_url.clone())
        .ok_or_else(|| anyhow!("未配置极简探针地址（probe_sync_url 或 PANEL_MONITOR_URL）"))?;
    let base = raw_url.trim_end_matches('/').to_string();

    let is_local_monitor = state
        .config
        .monitor_url
        .as_deref()
        .is_some_and(|m| m.trim_end_matches('/') == base);
    let allow_local = state
        .db
        .get_setting("fetch_allow_local")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !is_local_monitor && !allow_local {
        validate_external_url(&base).await?;
    }

    let saved_pass = state
        .db
        .get_setting("probe_sync_password")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default();
    let mon_pass = state
        .db
        .get_setting("monitor_admin_password")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default();
    let password = pass_override
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != SECRET_MASK)
        .map(ToOwned::to_owned)
        .or_else(|| if saved_pass.trim().is_empty() { None } else { Some(saved_pass) })
        .unwrap_or(mon_pass);

    Ok((base, password))
}

pub async fn fetch_monitor_nodes(
    state: &AppState,
    base: &str,
    password: &str,
) -> Result<Vec<Value>> {
    let url = format!("{}/api/nodes", base.trim_end_matches('/'));
    let mut req = state.http.get(&url).timeout(Duration::from_secs(10));
    if !password.trim().is_empty() {
        if let Some(cookie) = probe_login_cookie(state, base, password).await {
            req = req.header(axum::http::header::COOKIE, cookie);
        }
    }
    let resp = req.send().await?;
    if !resp.status().is_success() {
        anyhow::bail!("极简探针返回 HTTP {}", resp.status());
    }
    let body: Value = resp.json().await?;
    let arr = body
        .get("nodes")
        .and_then(|v| v.as_array())
        .or_else(|| body.as_array())
        .cloned()
        .ok_or_else(|| anyhow!("极简探针 /api/nodes 响应格式异常"))?;
    Ok(arr)
}

fn parse_probe_expires_at(raw: Option<&str>) -> Option<i64> {
    let s = raw?.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.timestamp());
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return d.and_hms_opt(23, 59, 59).map(|dt| dt.and_utc().timestamp());
    }
    None
}

fn is_public_ip(raw: &str) -> bool {
    let Ok(ip) = raw.trim().parse::<std::net::IpAddr>() else {
        return false;
    };
    match ip {
        std::net::IpAddr::V4(v4) => {
            let octets = v4.octets();
            let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 64;
            !v4.is_private()
                && !v4.is_loopback()
                && !v4.is_link_local()
                && !v4.is_broadcast()
                && !v4.is_documentation()
                && !v4.is_unspecified()
                && !v4.is_multicast()
                && !is_cgnat
        }
        std::net::IpAddr::V6(v6) => {
            let seg0 = v6.segments()[0];
            let is_ula = (seg0 & 0xfe00) == 0xfc00;
            let is_link_local = (seg0 & 0xffc0) == 0xfe80;
            !v6.is_loopback()
                && !v6.is_unspecified()
                && !v6.is_multicast()
                && !is_ula
                && !is_link_local
        }
    }
}

fn is_non_public_ip(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.parse::<std::net::IpAddr>().is_ok() && !is_public_ip(trimmed)
}

fn extract_probe_host(pn: &Value) -> String {
    let mut candidates: Vec<String> = Vec::new();
    for key in ["ip", "ipv4", "ipv6"] {
        if let Some(s) = pn.get(key).and_then(|v| v.as_str()).map(str::trim) {
            if !s.is_empty() {
                candidates.push(s.to_string());
            }
        }
    }
    if let Some(arr) = pn.get("addresses").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(s) = item
                .get("address")
                .or_else(|| item.get("ip"))
                .and_then(|v| v.as_str())
                .map(str::trim)
            {
                if !s.is_empty() {
                    candidates.push(s.to_string());
                }
            }
        }
    }
    if let Some(pub_ip) = candidates.iter().find(|s| is_public_ip(s)) {
        return pub_ip.clone();
    }
    if let Some(first) = candidates.into_iter().next() {
        return first;
    }
    if let Some(h) = pn.get("hostname").and_then(|v| v.as_str()).map(str::trim) {
        if !h.is_empty() {
            return h.to_string();
        }
    }
    String::new()
}

pub async fn sync_nodes_from_probe(
    state: &AppState,
    url_override: Option<&str>,
    pass_override: Option<&str>,
) -> Result<Value> {
    let explicit_url = url_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let saved_url = state
        .db
        .get_setting("probe_sync_url")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default();

    let (base, probe_nodes, use_embedded) =
        if explicit_url.is_none() && saved_url.trim().is_empty() && state.config.monitor_url.is_none() {
            if let Some(hub) = &state.embedded_monitor {
                ("embedded://monitor-hub".to_string(), hub.list_nodes()?, true)
            } else {
                let (b, p) = resolve_probe_config(state, url_override, pass_override).await?;
                let nodes = fetch_monitor_nodes(state, &b, &p).await?;
                (b, nodes, false)
            }
        } else {
            let (b, p) = resolve_probe_config(state, url_override, pass_override).await?;
            let nodes = fetch_monitor_nodes(state, &b, &p).await?;
            (b, nodes, false)
        };
    let existing = state.db.list_nodes().await?;

    let mut by_probe_id: HashMap<String, crate::db::models::NodeRow> = HashMap::new();
    let mut by_name: HashMap<String, crate::db::models::NodeRow> = HashMap::new();
    for n in existing {
        if let Some(pid) = &n.probe_node_id {
            by_probe_id.insert(pid.clone(), n.clone());
        }
        by_name.insert(n.name.clone(), n);
    }

    let http_base = crate::agent_hub::resolve_public_http_base_url(state).await;
    let install_base = if http_base.is_empty() {
        "https://YOUR_PANEL_HOST".to_string()
    } else {
        http_base
    };

    let mut created_count = 0usize;
    let mut updated_count = 0usize;
    let mut created_nodes = Vec::new();

    for pn in &probe_nodes {
        let Some(pid) = pn
            .get("id")
            .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(ToOwned::to_owned)))
            .filter(|s| !s.is_empty())
        else {
            continue;
        };

        let raw_name = pn["name"].as_str().unwrap_or("").trim();
        let name = if raw_name.is_empty() {
            format!("Probe-{pid}")
        } else {
            raw_name.to_string()
        };
        let region_code = crate::regions::normalize_region_code(
            pn["country"].as_str().unwrap_or(""),
        );
        let flag = crate::regions::flag_emoji(&region_code);
        let extracted_host = extract_probe_host(pn);
        let group = pn["group"].as_str().unwrap_or("").trim();
        let billing_cycle = match pn["billing_cycle"].as_str().unwrap_or("monthly") {
            "quarterly" | "half_yearly" | "yearly" | "one_time" => {
                pn["billing_cycle"].as_str().unwrap_or("monthly").to_string()
            }
            _ => "monthly".to_string(),
        };
        let price_cents = (pn["price"].as_f64().unwrap_or(0.0) * 100.0).round() as i64;
        let currency = pn["currency"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("USD")
            .to_string();
        let expires_at = parse_probe_expires_at(pn["expires_at"].as_str());
        let reset_day = pn["traffic_reset_day"]
            .as_i64()
            .filter(|d| (1..=31).contains(d));

        if let Some(cur) = by_probe_id.get(&pid).or_else(|| by_name.get(&name)) {
            let next_host = if (cur.public_host.is_empty()
                || cur.public_host == cur.name
                || (is_non_public_ip(&cur.public_host) && is_public_ip(&extracted_host)))
                && !extracted_host.is_empty()
            {
                extracted_host
            } else {
                cur.public_host.clone()
            };
            let next_tags = if cur.tags.is_empty() && !group.is_empty() {
                vec![group.to_string()]
            } else {
                cur.tags.clone()
            };
            let next_flag = if flag.is_empty() {
                cur.flag_emoji.clone()
            } else {
                flag
            };
            let next_region = if region_code.is_empty() {
                cur.region_code.clone()
            } else {
                region_code
            };
            state
                .db
                .update_node(
                    &cur.id,
                    &name,
                    &next_region,
                    &next_flag,
                    &next_host,
                    Some(pid),
                    next_tags,
                    &billing_cycle,
                    price_cents,
                    &currency,
                    expires_at.or(cur.expires_at),
                    reset_day.or(cur.traffic_reset_day),
                )
                .await?;
            updated_count += 1;
        } else {
            let new_id = uuid::Uuid::new_v4().to_string();
            let raw_token = random_token(24);
            let token_hash = sha256_hex(&raw_token);
            let needs_host = extracted_host.is_empty();
            let public_host = if needs_host {
                name.clone()
            } else {
                extracted_host
            };
            let tags = if group.is_empty() {
                vec!["probe-sync".to_string()]
            } else {
                vec![group.to_string()]
            };
            state
                .db
                .create_node(
                    new_id.clone(),
                    name.clone(),
                    region_code,
                    flag,
                    public_host.clone(),
                    token_hash,
                    Some(pid.clone()),
                    tags,
                    billing_cycle,
                    price_cents,
                    currency,
                    expires_at,
                    reset_day,
                )
                .await?;
            let probe_token = if use_embedded {
                state.embedded_monitor.as_ref().and_then(|hub| {
                    pid.parse::<i64>()
                        .ok()
                        .and_then(|id| hub.node_token(id).ok().flatten())
                })
            } else {
                None
            };
            let probe_arg = probe_token
                .as_ref()
                .map(|t| format!(" --probe-token {t}"))
                .unwrap_or_default();
            let install_cmd = format!(
                "curl -fsSL {install_base}/install-agent.sh | sudo bash -s -- --server {install_base} --token {raw_token}{probe_arg}"
            );
            created_nodes.push(json!({
                "id": new_id,
                "name": name,
                "public_host": public_host,
                "probe_node_id": pid,
                "agent_token": raw_token,
                "probe_token": probe_token,
                "install_command": install_cmd,
                "needs_host": needs_host,
            }));
            created_count += 1;
        }
    }

    if created_count > 0 || updated_count > 0 {
        state.sub_cache.invalidate();
    }

    Ok(json!({
        "ok": true,
        "probe_url": base,
        "total_probe_nodes": probe_nodes.len(),
        "created_count": created_count,
        "updated_count": updated_count,
        "created_nodes": created_nodes,
    }))
}

fn parse_ms_from_output(output: &str) -> i64 {
    // Matches patterns like "延迟 142 ms" or "· 142 ms"
    let tokens: Vec<&str> = output.split_whitespace().collect();
    for w in tokens.windows(2) {
        if w[1].starts_with("ms") {
            if let Ok(v) = w[0].parse::<i64>() {
                return v.max(1);
            }
        }
    }
    0
}

pub async fn probe_single_outbound(
    state: &AppState,
    ob: &crate::db::models::NodeOutboundRow,
    url: &str,
    timeout_ms: u64,
) -> (bool, i64, String) {
    let start = Instant::now();
    let res = state
        .hub
        .exec_node_op(
            &ob.node_id,
            "test_outbound",
            json!({
                "tag": ob.tag,
                "outbound_type": ob.outbound_type,
                "settings": ob.settings,
                "url": url,
                "timeout_ms": timeout_ms,
            }),
        )
        .await;

    let (ok, rtt_ms, message) = match res {
        Ok(r) => {
            let rtt = if r.ok {
                let parsed = parse_ms_from_output(&r.output);
                if parsed > 0 {
                    parsed
                } else {
                    start.elapsed().as_millis().max(1) as i64
                }
            } else {
                0
            };
            let msg = if !r.ok && r.output.contains("unsupported op: test_outbound") {
                "节点 Agent 版本过旧，请升级节点 Agent 以支持出站探测".to_string()
            } else {
                r.output
            };
            (r.ok, rtt, msg)
        }
        Err(e) => (false, 0, format!("{e:#}")),
    };

    let _ = state
        .db
        .insert_probe_latency_log(
            "outbound".into(),
            ob.id.clone(),
            ob.node_id.clone(),
            url.to_string(),
            ok,
            rtt_ms,
            if ok { String::new() } else { message.clone() },
        )
        .await;

    (ok, rtt_ms, message)
}

pub async fn probe_all_enabled_outbounds(state: &AppState) {
    let Ok(outbounds) = state.db.list_node_outbounds(None).await else {
        return;
    };
    let online_nodes: std::collections::HashSet<String> = {
        let sessions = state.hub.sessions.read().await;
        sessions.keys().cloned().collect()
    };
    let targets: Vec<_> = outbounds
        .into_iter()
        .filter(|o| o.enabled && online_nodes.contains(&o.node_id))
        .collect();
    if targets.is_empty() {
        return;
    }

    let sem = Arc::new(Semaphore::new(6));
    let mut handles = Vec::with_capacity(targets.len());
    for ob in targets {
        let st = state.clone();
        let permit_sem = sem.clone();
        handles.push(tokio::spawn(async move {
            let Ok(_permit) = permit_sem.acquire_owned().await else {
                return;
            };
            let _ = probe_single_outbound(
                &st,
                &ob,
                "https://cp.cloudflare.com/generate_204",
                5000,
            )
            .await;
        }));
    }
    for h in handles {
        let _ = h.await;
    }
}

#[cfg(test)]
mod tests {
    use super::{extract_probe_host, is_non_public_ip, is_public_ip};
    use serde_json::json;

    #[test]
    fn prefers_public_ip_over_private_interface_ipv4() {
        let node = json!({
            "id": 1,
            "name": "oracle-san-jose-arm",
            "ip": "170.9.13.84",
            "ipv4": "10.0.0.160",
            "ipv6": "2603:c024:c01f:5a01::1"
        });
        assert_eq!(extract_probe_host(&node), "170.9.13.84");
    }

    #[test]
    fn skips_cgnat_and_rfc1918_for_public_ipv6() {
        let node = json!({
            "ip": "100.64.0.10",
            "ipv4": "172.24.47.241",
            "ipv6": "2602:f32b:1:3227::1"
        });
        assert_eq!(extract_probe_host(&node), "2602:f32b:1:3227::1");
        assert!(is_non_public_ip("100.64.0.10"));
        assert!(is_non_public_ip("172.24.47.241"));
        assert!(!is_non_public_ip("node.example.com"));
        assert!(is_public_ip("68.164.13.244"));
    }
}
