use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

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

    let sem = Arc::new(Semaphore::new(16));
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
                probe_tcp(&host, port, 3000).await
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
