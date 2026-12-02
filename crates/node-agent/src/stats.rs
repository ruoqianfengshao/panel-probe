use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use crate::forward_mgr::ForwardManager;
use shared_proto::{split_inbound_user_tag, TrafficItem, TrafficReportPayload};

/// Collects traffic deltas from `sing-box` (`v2ray_api` gRPC), `Xray-core` (`StatsService` gRPC),
/// and forwarding rules, merging and persisting unacknowledged items until `traffic_ack`.
pub struct StatsCollector {
    pending: Vec<TrafficItem>,
    pending_file: PathBuf,
    grpc_http: reqwest::Client,
    clash_http: reqwest::Client,
    blocked_user_ips: BTreeMap<String, Vec<String>>,
}

impl StatsCollector {
    pub fn new(data_dir: PathBuf) -> Self {
        let pending_file = data_dir.join("pending_traffic.json");
        let pending = std::fs::read_to_string(&pending_file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let grpc_http = reqwest::Client::builder()
            .http2_prior_knowledge()
            .no_proxy()
            .pool_max_idle_per_host(1)
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let clash_http = reqwest::Client::builder()
            .no_proxy()
            .pool_max_idle_per_host(1)
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            pending,
            pending_file,
            grpc_http,
            clash_http,
            blocked_user_ips: BTreeMap::new(),
        }
    }

    pub async fn update_blocked_ips(&mut self, blocked: BTreeMap<String, Vec<String>>) {
        self.blocked_user_ips = blocked;
        if let Some(val) = self.fetch_clash_connections().await {
            self.kick_blocked_in_snapshot(&val).await;
        }
    }

    async fn fetch_clash_connections(&self) -> Option<serde_json::Value> {
        let resp = self
            .clash_http
            .get("http://127.0.0.1:9090/connections")
            .send()
            .await
            .ok()?;
        resp.json::<serde_json::Value>().await.ok()
    }

    async fn kick_blocked_in_snapshot(&self, val: &serde_json::Value) {
        if self.blocked_user_ips.is_empty() {
            return;
        }
        let Some(conns) = val.get("connections").and_then(|c| c.as_array()) else {
            return;
        };
        for c in conns {
            let conn_id = c.get("id").and_then(|v| v.as_str()).unwrap_or("");
            if conn_id.is_empty() {
                continue;
            }
            let meta = &c["metadata"];
            let raw_user = meta["inboundUser"]
                .as_str()
                .or_else(|| meta["user"].as_str())
                .unwrap_or("");
            let (utag, _) = split_inbound_user_tag(raw_user);
            let ip = meta["sourceIP"].as_str().unwrap_or("");
            if let Some(blocked) = self.blocked_user_ips.get(utag) {
                if blocked.iter().any(|b| b == ip) {
                    let _ = self
                        .clash_http
                        .delete(format!("http://127.0.0.1:9090/connections/{conn_id}"))
                        .send()
                        .await;
                }
            }
        }
    }

    pub async fn sample_and_build_report(
        &mut self,
        _data_dir: &std::path::Path,
        forwards: &ForwardManager,
        sys_metrics: Option<shared_proto::BasicSystemMetrics>,
    ) -> TrafficReportPayload {
        // 1. Drain forwarder counters
        for (fwd_id, up, down) in forwards.drain_deltas() {
            self.merge_item(TrafficItem {
                inbound_id: fwd_id,
                user_tag: "__shared__".into(),
                up_bytes: up,
                down_bytes: down,
            });
        }

        // 2. Query sing-box v2ray_api gRPC stats (127.0.0.1:10085)
        if let Ok(stats) = query_v2ray_grpc_stats(
            &self.grpc_http,
            "http://127.0.0.1:10085/v2ray.core.app.stats.command.StatsService/QueryStats",
        )
        .await
        {
            for item in aggregate_user_stats("singbox-agg", &stats) {
                self.merge_item(item);
            }
        }

        // 3. Query Xray StatsService gRPC stats (127.0.0.1:10086)
        if let Ok(stats) = query_v2ray_grpc_stats(
            &self.grpc_http,
            "http://127.0.0.1:10086/xray.app.stats.command.StatsService/QueryStats",
        )
        .await
        {
            for item in aggregate_user_stats("xray-agg", &stats) {
                self.merge_item(item);
            }
        }

        let _ = std::fs::write(
            &self.pending_file,
            serde_json::to_string(&self.pending).unwrap_or_default(),
        );

        // 4. Fetch sing-box clash_api /connections once, evict blocked IPs & report active user IPs
        let (active_ips, active_ip_lists) = match self.fetch_clash_connections().await {
            Some(val) => {
                self.kick_blocked_in_snapshot(&val).await;
                parse_clash_connections_ips(&val)
            }
            None => (BTreeMap::new(), BTreeMap::new()),
        };

        TrafficReportPayload {
            report_id: format!("rep_{}", uuid::Uuid::new_v4()),
            period_sec: 15,
            items: self.pending.clone(),
            active_ips,
            active_ip_lists,
            system_metrics: sys_metrics,
        }
    }

    fn merge_item(&mut self, item: TrafficItem) {
        if item.up_bytes == 0 && item.down_bytes == 0 {
            return;
        }
        if let Some(existing) = self
            .pending
            .iter_mut()
            .find(|x| x.inbound_id == item.inbound_id && x.user_tag == item.user_tag)
        {
            existing.up_bytes += item.up_bytes;
            existing.down_bytes += item.down_bytes;
        } else {
            self.pending.push(item);
        }
    }

    pub fn ack(&mut self, _report_id: &str) {
        self.pending.clear();
        let _ = std::fs::remove_file(&self.pending_file);
    }
}

pub fn parse_clash_connections_ips(
    val: &serde_json::Value,
) -> (BTreeMap<String, u32>, BTreeMap<String, Vec<String>>) {
    let mut by_user: HashMap<String, HashSet<String>> = HashMap::new();
    if let Some(conns) = val.get("connections").and_then(|c| c.as_array()) {
        for c in conns {
            let meta = &c["metadata"];
            let raw_user = meta["inboundUser"]
                .as_str()
                .or_else(|| meta["user"].as_str())
                .unwrap_or("");
            let (user, _) = split_inbound_user_tag(raw_user);
            let ip = meta["sourceIP"].as_str().unwrap_or("");
            if !user.is_empty() && !ip.is_empty() {
                by_user
                    .entry(user.to_string())
                    .or_default()
                    .insert(ip.to_string());
            }
        }
    }
    let mut counts = BTreeMap::new();
    let mut lists = BTreeMap::new();
    for (u, set) in by_user {
        let mut vec: Vec<String> = set.into_iter().collect();
        vec.sort();
        counts.insert(u.clone(), vec.len() as u32);
        lists.insert(u, vec);
    }
    (counts, lists)
}

fn aggregate_user_stats(source_tag: &str, stats: &[(String, u64)]) -> Vec<TrafficItem> {
    let mut by_user_inbound: HashMap<(String, String), (u64, u64)> = HashMap::new();
    for (name, value) in stats {
        if *value == 0 {
            continue;
        }
        let parts: Vec<&str> = name.split(">>>").collect();
        if parts.len() == 4 && parts[0] == "user" && parts[2] == "traffic" {
            let (utag, opt_inb) = split_inbound_user_tag(parts[1]);
            let inbound_id = opt_inb.unwrap_or(source_tag).to_string();
            let entry = by_user_inbound
                .entry((utag.to_string(), inbound_id))
                .or_insert((0, 0));
            if parts[3] == "uplink" {
                entry.0 += *value;
            } else if parts[3] == "downlink" {
                entry.1 += *value;
            }
        }
    }
    by_user_inbound
        .into_iter()
        .map(|((user_tag, inbound_id), (up_bytes, down_bytes))| TrafficItem {
            inbound_id,
            user_tag,
            up_bytes,
            down_bytes,
        })
        .collect()
}

/// Pure-Rust HTTP/2 gRPC call for `QueryStatsRequest { pattern: "", reset: true }`.
async fn query_v2ray_grpc_stats(
    client: &reqwest::Client,
    url: &str,
) -> anyhow::Result<Vec<(String, u64)>> {
    // gRPC frame: compressed=0, length=2, protobuf: field 2 (reset) = true -> 0x10 0x01
    let body: Vec<u8> = vec![0x00, 0x00, 0x00, 0x00, 0x02, 0x10, 0x01];
    let resp = client
        .post(url)
        .header("content-type", "application/grpc")
        .header("te", "trailers")
        .body(body)
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("gRPC HTTP {}", resp.status());
    }
    let bytes = resp.bytes().await?;
    Ok(decode_query_stats_grpc_frame(&bytes))
}

fn decode_query_stats_grpc_frame(data: &[u8]) -> Vec<(String, u64)> {
    if data.len() < 5 {
        return Vec::new();
    }
    let len = u32::from_be_bytes([data[1], data[2], data[3], data[4]]) as usize;
    let payload = data.get(5..5 + len).unwrap_or(&data[5..]);
    decode_query_stats_response(payload)
}

fn read_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut val = 0u64;
    let mut shift = 0;
    while *pos < buf.len() && shift < 64 {
        let b = buf[*pos];
        *pos += 1;
        val |= ((b & 0x7F) as u64) << shift;
        if (b & 0x80) == 0 {
            return Some(val);
        }
        shift += 7;
    }
    None
}

fn decode_query_stats_response(buf: &[u8]) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < buf.len() {
        let Some(tag) = read_varint(buf, &mut pos) else {
            break;
        };
        let wire = (tag & 0x07) as u8;
        let field = tag >> 3;
        match wire {
            0 => {
                let _ = read_varint(buf, &mut pos);
            }
            2 => {
                let Some(len) = read_varint(buf, &mut pos) else {
                    break;
                };
                let end = pos.saturating_add(len as usize).min(buf.len());
                if field == 1 {
                    if let Some(stat) = decode_stat_msg(&buf[pos..end]) {
                        out.push(stat);
                    }
                }
                pos = end;
            }
            _ => break,
        }
    }
    out
}

fn decode_stat_msg(buf: &[u8]) -> Option<(String, u64)> {
    let mut pos = 0;
    let mut name = String::new();
    let mut value = 0u64;
    while pos < buf.len() {
        let tag = read_varint(buf, &mut pos)?;
        let wire = (tag & 0x07) as u8;
        let field = tag >> 3;
        match wire {
            0 => {
                let v = read_varint(buf, &mut pos)?;
                if field == 2 {
                    value = v;
                }
            }
            2 => {
                let len = read_varint(buf, &mut pos)? as usize;
                let end = pos.saturating_add(len).min(buf.len());
                if field == 1 {
                    name = String::from_utf8_lossy(&buf[pos..end]).into_owned();
                }
                pos = end;
            }
            _ => break,
        }
    }
    if name.is_empty() {
        None
    } else {
        Some((name, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_v2ray_query_stats_protobuf_frame() {
        // Construct Stat { name: "user>>>u_abc>>>traffic>>>uplink", value: 1500 }
        let name = b"user>>>u_abc>>>traffic>>>uplink";
        let mut stat = Vec::new();
        stat.push(0x0A);
        stat.push(name.len() as u8);
        stat.extend_from_slice(name);
        stat.push(0x10);
        // 1500 in varint: 0xDC 0x0B
        stat.push(0xDC);
        stat.push(0x0B);

        let mut resp = Vec::new();
        resp.push(0x0A);
        resp.push(stat.len() as u8);
        resp.extend_from_slice(&stat);

        let mut frame = vec![0x00, 0x00, 0x00, 0x00, resp.len() as u8];
        frame.extend_from_slice(&resp);

        let decoded = decode_query_stats_grpc_frame(&frame);
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].0, "user>>>u_abc>>>traffic>>>uplink");
        assert_eq!(decoded[0].1, 1500);
    }

    #[test]
    fn parses_clash_connections_active_ips() {
        let val = serde_json::json!({
            "connections": [
                { "metadata": { "inboundUser": "u_alice", "sourceIP": "1.2.3.4" } },
                { "metadata": { "inboundUser": "u_alice", "sourceIP": "1.2.3.4" } },
                { "metadata": { "inboundUser": "u_alice", "sourceIP": "5.6.7.8" } },
                { "metadata": { "inboundUser": "u_bob", "sourceIP": "9.9.9.9" } }
            ]
        });
        let (counts, lists) = parse_clash_connections_ips(&val);
        assert_eq!(counts["u_alice"], 2);
        assert_eq!(lists["u_alice"].len(), 2);
        assert_eq!(counts["u_bob"], 1);
    }
}
