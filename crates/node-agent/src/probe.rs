//! Embeds `vendor/monitor-agent/src/collect.rs` directly without modifying
//! upstream files, preserving seamless `git pull` updates while running inside
//! the single `node-agent` process.

#[allow(dead_code)]
#[path = "../../../vendor/monitor-agent/src/collect.rs"]
pub mod collect;

use anyhow::{anyhow, Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use collect::{Collector, Facts, Ifaces};
use shared_proto::BasicSystemMetrics;

#[derive(Deserialize)]
struct RpcFrame {
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Deserialize, Clone)]
struct PingTask {
    id: i64,
    target: String,
    interval: u64,
}

#[derive(Deserialize)]
struct Capabilities {
    #[serde(default)]
    sticky: Vec<String>,
}

#[derive(Default)]
struct Sticky {
    keys: Vec<String>,
    sent: serde_json::Map<String, Value>,
}

impl Sticky {
    fn new(mut keys: Vec<String>) -> Self {
        keys.sort();
        keys.dedup();
        Self {
            keys,
            sent: serde_json::Map::new(),
        }
    }

    fn omit_unchanged(&mut self, report: &mut Value) {
        let Some(fields) = report.as_object_mut() else {
            return;
        };
        for key in &self.keys {
            match fields.get(key) {
                Some(v) if self.sent.get(key) == Some(v) => {
                    fields.remove(key);
                }
                Some(v) => {
                    self.sent.insert(key.clone(), v.clone());
                }
                None => {}
            }
        }
    }
}

pub fn sample_basic_metrics(collector: &mut Collector) -> BasicSystemMetrics {
    let rep = collector.collect();
    let v = serde_json::to_value(&rep).unwrap_or(Value::Null);
    BasicSystemMetrics {
        cpu_percent: v.get("cpu").and_then(|x| x.as_f64()).unwrap_or(0.0),
        mem_used_bytes: v.get("mem_used").and_then(|x| x.as_u64()).unwrap_or(0),
        mem_total_bytes: v.get("mem_total").and_then(|x| x.as_u64()).unwrap_or(0),
        disk_used_bytes: v.get("disk_used").and_then(|x| x.as_u64()).unwrap_or(0),
        disk_total_bytes: v.get("disk_total").and_then(|x| x.as_u64()).unwrap_or(0),
        uptime_secs: v.get("uptime").and_then(|x| x.as_u64()).unwrap_or(0),
        net_rx_bytes: v.get("net_in").and_then(|x| x.as_u64()).unwrap_or(0),
        net_tx_bytes: v.get("net_out").and_then(|x| x.as_u64()).unwrap_or(0),
    }
}

fn probe_ws_url(server: &str, insecure: bool) -> String {
    let base = server.trim_end_matches('/');
    let ws_base = if let Some(rest) = base.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = base.strip_prefix("http://") {
        format!("ws://{rest}")
    } else if base.starts_with("ws://") || base.starts_with("wss://") {
        base.to_string()
    } else if insecure {
        format!("ws://{base}")
    } else {
        format!("wss://{base}")
    };
    format!("{ws_base}/ws/probe")
}

/// Runs the upstream-compatible `monitor-probe` reporting loop inside `node-agent`.
pub async fn run_probe_loop(server: String, probe_token: String, interval_secs: u64, insecure: bool) {
    let url = probe_ws_url(&server, insecure);
    let ifaces = Ifaces::parse("").unwrap_or_else(|_| Ifaces::parse("").unwrap());
    let mut collector = Collector::new(ifaces);
    let mut wait = 1u64;

    loop {
        let started = Instant::now();
        if let Err(e) = run_probe_session(&url, &probe_token, &mut collector, interval_secs).await {
            tracing::warn!("probe session ended: {e:#}");
        }
        if started.elapsed() > Duration::from_secs(30) {
            wait = 1;
        } else {
            wait = (wait * 2).min(60);
        }
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }
}

fn collect_facts(collector: &mut Collector) -> Facts {
    let mut facts = collector.facts();
    facts.agent_version = format!("1.3.0+node-agent-{}", env!("CARGO_PKG_VERSION"));
    facts
}

async fn run_probe_session(
    url: &str,
    token: &str,
    collector: &mut Collector,
    interval: u64,
) -> Result<()> {
    let mut req = url.into_client_request()?;
    req.headers_mut().insert(
        "Authorization",
        format!("Bearer {token}")
            .parse()
            .context("invalid probe token")?,
    );
    let (mut ws, _) = tokio::time::timeout(
        Duration::from_secs(30),
        tokio_tungstenite::connect_async(req),
    )
    .await
    .map_err(|_| anyhow!("probe ws connect timeout"))??;

    let mut facts: Facts = collect_facts(collector);
    let mut hello = serde_json::to_value(&facts)?;
    if let Some(map) = hello.as_object_mut() {
        for (k, v) in collector.capacities() {
            map.insert(k.to_string(), json!(v));
        }
    }
    ws.send(Message::Text(
        json!({ "method": "hello", "params": hello }).to_string().into(),
    ))
    .await?;

    let (ping_tx, mut ping_rx) = mpsc::channel::<Message>(64);
    let mut ping_handles: BTreeMap<i64, tokio::task::JoinHandle<()>> = BTreeMap::new();
    let mut sticky = Sticky::default();

    collector.collect();
    let mut ticker = tokio::time::interval_at(
        Instant::now() + Duration::from_secs(1),
        Duration::from_secs(interval.clamp(1, 60)),
    );
    let mut recheck = tokio::time::interval(Duration::from_secs(60));
    let mut last_frame = Instant::now();

    let res: Result<()> = loop {
        tokio::select! {
            _ = ticker.tick() => {
                let mut m = serde_json::to_value(collector.collect())?;
                sticky.omit_unchanged(&mut m);
                let frame = json!({ "method": "report", "params": m }).to_string();
                if let Err(e) = ws.send(Message::Text(frame.into())).await {
                    break Err(e.into());
                }
            }
            _ = recheck.tick() => {
                let fresh = collect_facts(collector);
                if fresh != facts {
                    let frame = json!({ "method": "hello", "params": serde_json::to_value(&fresh)? }).to_string();
                    if let Err(e) = ws.send(Message::Text(frame.into())).await {
                        break Err(e.into());
                    }
                    facts = fresh;
                }
            }
            Some(msg) = ping_rx.recv() => {
                if let Err(e) = ws.send(msg).await {
                    break Err(e.into());
                }
            }
            _ = tokio::time::sleep(Duration::from_secs(90)) => {
                if last_frame.elapsed() >= Duration::from_secs(90) {
                    break Err(anyhow!("probe hub silence timeout"));
                }
            }
            incoming = ws.next() => {
                last_frame = Instant::now();
                match incoming {
                    Some(Ok(Message::Text(txt))) => {
                        if let Ok(rpc) = serde_json::from_str::<RpcFrame>(&txt) {
                            if rpc.method == "capabilities" {
                                if let Ok(c) = serde_json::from_value::<Capabilities>(rpc.params) {
                                    sticky = Sticky::new(c.sticky);
                                }
                            } else if rpc.method == "ping.tasks" {
                                if let Ok(tasks) = serde_json::from_value::<Vec<PingTask>>(rpc.params) {
                                    for (_, h) in std::mem::take(&mut ping_handles) {
                                        h.abort();
                                    }
                                    for t in tasks {
                                        let tx = ping_tx.clone();
                                        let handle = tokio::spawn(run_tcp_ping_task(t.clone(), tx));
                                        ping_handles.insert(t.id, handle);
                                    }
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break Ok(()),
                    Some(Err(e)) => break Err(e.into()),
                    _ => {}
                }
            }
        }
    };

    for (_, h) in ping_handles {
        h.abort();
    }
    res
}

async fn run_tcp_ping_task(task: PingTask, tx: mpsc::Sender<Message>) {
    let mut tick = tokio::time::interval(Duration::from_secs(task.interval.clamp(10, 3600)));
    loop {
        tick.tick().await;
        let t0 = Instant::now();
        let addr = if task.target.contains(':') {
            task.target.clone()
        } else {
            format!("{}:443", task.target)
        };
        let latency_ms = match tokio::time::timeout(
            Duration::from_secs(5),
            tokio::net::TcpStream::connect(&addr),
        )
        .await
        {
            Ok(Ok(_)) => Some(t0.elapsed().as_secs_f64() * 1000.0),
            _ => None,
        };
        let msg = json!({
            "method": "ping.result",
            "params": {
                "task_id": task.id,
                "ms": latency_ms
            }
        });
        if tx.send(Message::Text(msg.to_string().into())).await.is_err() {
            break;
        }
    }
}
