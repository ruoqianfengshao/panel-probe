use anyhow::{anyhow, Context, Result};
use futures_util::{SinkExt, StreamExt};
use std::path::PathBuf;
use std::time::Duration;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use crate::forward_mgr::ForwardManager;
use crate::kernel_mgr::{self_upgrade_agent, KernelManager};
use crate::probe::{collect::Ifaces, sample_basic_metrics};
use crate::sni_mux::SniMuxManager;
use crate::stats::StatsCollector;
use shared_proto::{
    AgentSyncRequest, AgentSyncResponse, ApplyResultPayload, CommandResultPayload, Envelope,
    ExecOpPayload, HelloPayload, SyncConfigPayload, TrafficAckPayload,
};

fn ws_control_url(server: &str, insecure: bool) -> String {
    let base = server.trim_end_matches('/');
    let ws = if let Some(rest) = base.strip_prefix("https://") {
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
    format!("{ws}/ws/control")
}

fn http_base_url(server: &str, insecure: bool) -> String {
    let base = server.trim_end_matches('/');
    if base.starts_with("http://") || base.starts_with("https://") {
        base.to_string()
    } else if let Some(rest) = base.strip_prefix("wss://") {
        format!("https://{rest}")
    } else if let Some(rest) = base.strip_prefix("ws://") {
        format!("http://{rest}")
    } else if insecure {
        format!("http://{base}")
    } else {
        format!("https://{base}")
    }
}

fn http_sync_url(server: &str, insecure: bool) -> String {
    format!("{}/api/agent/v1/sync", http_base_url(server, insecure))
}

pub async fn run_control_loop(
    server: String,
    token: String,
    data_dir: PathBuf,
    insecure: bool,
) {
    let mut kernels = KernelManager::new(data_dir.clone());
    let mut forwards = ForwardManager::new();
    let mut sni_mux = SniMuxManager::new();
    let mut stats = StatsCollector::new(data_dir.clone());
    let ifaces = Ifaces::parse("").unwrap_or_else(|_| Ifaces::parse("").unwrap());
    let mut collector = crate::probe::collect::Collector::new(ifaces);
    collector.collect();

    // Offline autonomy: restore last applied config snapshot immediately on startup
    let snapshot_path = data_dir.join("last_applied.json");
    if let Ok(raw) = tokio::fs::read_to_string(&snapshot_path).await {
        if let Ok(sync) = serde_json::from_str::<SyncConfigPayload>(&raw) {
            tracing::info!(
                "restoring local config snapshot (rev={}, forwards={})",
                sync.revision,
                sync.forward_rules.len()
            );
            let _ = apply_full_sync(
                &data_dir,
                &mut kernels,
                &mut forwards,
                &mut sni_mux,
                &mut stats,
                &sync,
                false,
            )
            .await;
        }
    }

    let ws_url = ws_control_url(&server, insecure);
    let pull_url = http_sync_url(&server, insecure);
    let mut consecutive_ws_failures = 0u32;

    loop {
        if consecutive_ws_failures >= 3 {
            tracing::warn!(
                "WSS failed {consecutive_ws_failures} times; falling back to HTTPS Pull sync"
            );
            run_https_pull_fallback(
                &pull_url,
                &token,
                &data_dir,
                &mut kernels,
                &mut forwards,
                &mut sni_mux,
                &mut stats,
                &mut collector,
            )
            .await;
            consecutive_ws_failures = 0;
        }

        match run_ws_session(
            &ws_url,
            &server,
            &token,
            &data_dir,
            &mut kernels,
            &mut forwards,
            &mut sni_mux,
            &mut stats,
            &mut collector,
        )
        .await
        {
            Ok(()) => consecutive_ws_failures = 0,
            Err(e) => {
                consecutive_ws_failures += 1;
                tracing::warn!("control WS disconnected ({consecutive_ws_failures}): {e:#}");
            }
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

fn build_hello(
    kernels: &KernelManager,
    collector: &mut crate::probe::collect::Collector,
) -> HelloPayload {
    let facts = collector.facts();
    let sys = sample_basic_metrics(collector);
    HelloPayload {
        agent_version: env!("CARGO_PKG_VERSION").to_string(),
        arch: std::env::consts::ARCH.to_string(),
        os: std::env::consts::OS.to_string(),
        hostname: facts.hostname,
        installed_kernels: kernels.installed_versions.clone(),
        running_kernels: kernels.running_statuses.clone(),
        applied_revision: kernels.applied_revision.clone(),
        system_metrics: Some(sys),
    }
}

async fn run_ws_session(
    ws_url: &str,
    server: &str,
    token: &str,
    data_dir: &PathBuf,
    kernels: &mut KernelManager,
    forwards: &mut ForwardManager,
    sni_mux: &mut SniMuxManager,
    stats: &mut StatsCollector,
    collector: &mut crate::probe::collect::Collector,
) -> Result<()> {
    let mut req = ws_url.into_client_request()?;
    req.headers_mut().insert(
        "Authorization",
        format!("Bearer {token}")
            .parse()
            .context("invalid agent token")?,
    );
    let (mut ws, _) = tokio::time::timeout(
        Duration::from_secs(20),
        tokio_tungstenite::connect_async(req),
    )
    .await
    .map_err(|_| anyhow!("WS handshake timeout"))??;

    let hello = build_hello(kernels, collector);
    let hello_env = Envelope::new(
        "hello",
        uuid::Uuid::new_v4().to_string(),
        serde_json::to_value(&hello)?,
    );
    ws.send(Message::Text(serde_json::to_string(&hello_env)?.into()))
        .await?;

    let mut report_tick = tokio::time::interval(Duration::from_secs(15));
    let mut child_tick = tokio::time::interval(Duration::from_secs(5));

    loop {
        tokio::select! {
            _ = child_tick.tick() => {
                kernels.poll_children();
            }
            _ = report_tick.tick() => {
                let sys = sample_basic_metrics(collector);
                let report = stats.sample_and_build_report(data_dir, forwards, Some(sys)).await;
                let env = Envelope::new(
                    "traffic_report",
                    uuid::Uuid::new_v4().to_string(),
                    serde_json::to_value(&report)?,
                );
                ws.send(Message::Text(serde_json::to_string(&env)?.into())).await?;
            }
            incoming = ws.next() => {
                match incoming {
                    Some(Ok(Message::Text(txt))) => {
                        if let Ok(env) = serde_json::from_str::<Envelope>(&txt) {
                            match env.msg_type.as_str() {
                                "sync_config" => {
                                    if let Ok(sync) = serde_json::from_value::<SyncConfigPayload>(env.payload) {
                                        let apply_res = apply_full_sync(data_dir, kernels, forwards, sni_mux, stats, &sync, true).await;
                                        let ack_env = Envelope::new(
                                            "apply_result",
                                            env.req_id,
                                            serde_json::to_value(apply_res)?,
                                        );
                                        ws.send(Message::Text(serde_json::to_string(&ack_env)?.into())).await?;
                                    }
                                }
                                "traffic_ack" => {
                                    if let Ok(ack) = serde_json::from_value::<TrafficAckPayload>(env.payload) {
                                        stats.ack(&ack.report_id);
                                    }
                                }
                                "exec_op" => {
                                    if let Ok(op) = serde_json::from_value::<ExecOpPayload>(env.payload) {
                                        let (res, should_exit) = execute_op(&server, kernels, &op).await;
                                        let reply = Envelope::new(
                                            "command_result",
                                            env.req_id,
                                            serde_json::to_value(&res)?,
                                        );
                                        let _ = ws.send(Message::Text(serde_json::to_string(&reply)?.into())).await;
                                        if should_exit {
                                            tokio::time::sleep(Duration::from_millis(300)).await;
                                            std::process::exit(0);
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => return Ok(()),
                    Some(Err(e)) => return Err(e.into()),
                    _ => {}
                }
            }
        }
    }
}

async fn run_https_pull_fallback(
    pull_url: &str,
    token: &str,
    data_dir: &PathBuf,
    kernels: &mut KernelManager,
    forwards: &mut ForwardManager,
    sni_mux: &mut SniMuxManager,
    stats: &mut StatsCollector,
    collector: &mut crate::probe::collect::Collector,
) {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap();

    // Run 4 fallback rounds (60s), then retry primary WSS
    for _ in 0..4 {
        kernels.poll_children();
        let hello = build_hello(kernels, collector);
        let report = stats
            .sample_and_build_report(data_dir, forwards, hello.system_metrics.clone())
            .await;
        let req_body = AgentSyncRequest {
            hello,
            traffic_report: Some(report),
        };
        if let Ok(resp) = client
            .post(pull_url)
            .bearer_auth(token)
            .json(&req_body)
            .send()
            .await
        {
            if let Ok(sync_resp) = resp.json::<AgentSyncResponse>().await {
                if let Some(ack_id) = sync_resp.ack_report_id {
                    stats.ack(&ack_id);
                }
                if let Some(sync) = sync_resp.sync_config {
                    let _ = apply_full_sync(data_dir, kernels, forwards, sni_mux, stats, &sync, true).await;
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(15)).await;
    }
}

async fn apply_full_sync(
    data_dir: &PathBuf,
    kernels: &mut KernelManager,
    forwards: &mut ForwardManager,
    sni_mux: &mut SniMuxManager,
    stats: &mut StatsCollector,
    sync: &SyncConfigPayload,
    persist_snapshot: bool,
) -> ApplyResultPayload {
    // Apply configs/certs first so TLS forward servers find freshly written cert files
    let res = kernels.apply_sync(sync).await;
    forwards.reconcile(&sync.forward_rules, &kernels.cert_dir()).await;
    sni_mux.reconcile(&sync.sni_mux_rules).await;
    stats.update_blocked_ips(sync.blocked_user_ips.clone()).await;
    if res.is_ok() && persist_snapshot {
        if let Ok(json) = serde_json::to_string(sync) {
            let tmp = data_dir.join("last_applied.json.tmp");
            let dst = data_dir.join("last_applied.json");
            if tokio::fs::write(&tmp, json).await.is_ok() {
                let _ = tokio::fs::rename(&tmp, &dst).await;
            }
        }
    }
    match res {
        Ok(()) => ApplyResultPayload {
            revision: sync.revision.clone(),
            success: true,
            kernel_statuses: kernels.running_statuses.clone(),
            error_msg: None,
            rolled_back_to: None,
        },
        Err(e) => ApplyResultPayload {
            revision: kernels.applied_revision.clone(),
            success: false,
            kernel_statuses: kernels.running_statuses.clone(),
            error_msg: Some(format!("{e:#}")),
            rolled_back_to: Some(kernels.applied_revision.clone()),
        },
    }
}

async fn execute_op(
    server: &str,
    kernels: &mut KernelManager,
    op: &ExecOpPayload,
) -> (CommandResultPayload, bool) {
    match op.op.as_str() {
        "fetch_logs" => {
            let kernel = op.params["kernel"].as_str().unwrap_or("sing-box");
            let lines = op.params["lines"].as_u64().unwrap_or(120) as usize;
            let txt = kernels.tail_logs(kernel, lines);
            (CommandResultPayload { ok: true, output: txt }, false)
        }
        "restart_kernel" => {
            let kernel = op.params["kernel"].as_str().unwrap_or("sing-box");
            match kernels.restart_kernel(kernel).await {
                Ok(()) => (
                    CommandResultPayload {
                        ok: true,
                        output: format!("restarted {kernel}"),
                    },
                    false,
                ),
                Err(e) => (
                    CommandResultPayload {
                        ok: false,
                        output: format!("{e:#}"),
                    },
                    false,
                ),
            }
        }
        "upgrade_agent" => {
            let default_url = format!(
                "{}/assets/agent/node-agent-linux-{}",
                http_base_url(server, false),
                std::env::consts::ARCH
            );
            let url = op.params["download_url"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&default_url);
            let sha = op.params["sha256"].as_str().unwrap_or("");
            match self_upgrade_agent(url, sha).await {
                Ok(msg) => (CommandResultPayload { ok: true, output: msg }, true),
                Err(e) => (
                    CommandResultPayload {
                        ok: false,
                        output: format!("{e:#}"),
                    },
                    false,
                ),
            }
        }
        "diagnose_forward" => {
            let host = op.params["target_host"].as_str().unwrap_or("");
            let port = op.params["target_port"].as_u64().unwrap_or(443) as u16;
            let timeout_ms = op.params["timeout_ms"].as_u64().unwrap_or(5000);
            if host.is_empty() {
                return (
                    CommandResultPayload {
                        ok: false,
                        output: "missing target_host".into(),
                    },
                    false,
                );
            }
            let start = std::time::Instant::now();
            match tokio::time::timeout(
                Duration::from_millis(timeout_ms),
                tokio::net::TcpStream::connect(format!("{host}:{port}")),
            )
            .await
            {
                Ok(Ok(stream)) => {
                    let rtt = start.elapsed().as_millis();
                    let peer = stream.peer_addr().map(|a| a.to_string()).unwrap_or_default();
                    (
                        CommandResultPayload {
                            ok: true,
                            output: format!("TCP 连通成功: {host}:{port} ({peer}) · 握手延迟 {rtt} ms"),
                        },
                        false,
                    )
                }
                Ok(Err(e)) => (
                    CommandResultPayload {
                        ok: false,
                        output: format!("TCP 连接失败: {host}:{port} -> {e}"),
                    },
                    false,
                ),
                Err(_) => (
                    CommandResultPayload {
                        ok: false,
                        output: format!("TCP 连接超时 (>{timeout_ms} ms): {host}:{port}"),
                    },
                    false,
                ),
            }
        }
        "test_outbound" => {
            let tag = op.params["tag"].as_str().unwrap_or("").trim();
            let outbound_type = op.params["outbound_type"].as_str().unwrap_or("");
            let settings = &op.params["settings"];
            let test_url = op.params["url"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("https://cp.cloudflare.com/generate_204");
            let timeout_ms = op.params["timeout_ms"].as_u64().unwrap_or(5000).clamp(1000, 15000);

            if tag.is_empty() {
                return (
                    CommandResultPayload {
                        ok: false,
                        output: "missing outbound tag".into(),
                    },
                    false,
                );
            }

            let client = reqwest::Client::builder()
                .timeout(Duration::from_millis(timeout_ms + 1500))
                .build()
                .unwrap_or_default();

            let encoded_tag = url_encode_component(tag);
            let encoded_url = url_encode_component(test_url);
            let clash_url = format!(
                "http://127.0.0.1:9090/proxies/{encoded_tag}/delay?timeout={timeout_ms}&url={encoded_url}"
            );

            let mut clash_unavailable = false;
            match client.get(&clash_url).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    if status == reqwest::StatusCode::NOT_FOUND {
                        clash_unavailable = true;
                    } else {
                        let body: serde_json::Value = resp.json().await.unwrap_or_else(|_| serde_json::json!({}));
                        if status.is_success() {
                            let delay = body["delay"].as_u64().unwrap_or(0);
                            return (
                                CommandResultPayload {
                                    ok: true,
                                    output: format!("出站连通正常 ({tag}) · 延迟 {delay} ms · {test_url}"),
                                },
                                false,
                            );
                        } else {
                            let msg = body["message"]
                                .as_str()
                                .unwrap_or("request failed");
                            return (
                                CommandResultPayload {
                                    ok: false,
                                    output: format!("出站测试失败 ({tag}, HTTP {}): {msg}", status.as_u16()),
                                },
                                false,
                            );
                        }
                    }
                }
                Err(_) => {
                    clash_unavailable = true;
                }
            }

            if clash_unavailable && matches!(outbound_type, "socks" | "http" | "https") {
                return (
                    test_direct_proxy_outbound(tag, outbound_type, settings, test_url, timeout_ms).await,
                    false,
                );
            }

            (
                CommandResultPayload {
                    ok: false,
                    output: format!(
                        "无法连接本机 sing-box Clash API (127.0.0.1:9090) 测试 {outbound_type} 出站 ({tag})，请确认 sing-box 内核已启用并运行"
                    ),
                },
                false,
            )
        }
        "probe_latency" => {
            let targets = op.params["targets"].as_array().cloned().unwrap_or_default();
            let timeout_ms = op.params["timeout_ms"].as_u64().unwrap_or(3500);
            let mut results = Vec::new();
            for item in targets.into_iter().take(20) {
                let id = item["id"].as_str().unwrap_or("").to_string();
                let name = item["name"].as_str().unwrap_or("").to_string();
                let host = item["host"].as_str().unwrap_or("").to_string();
                let port = item["port"].as_u64().unwrap_or(443) as u16;
                if host.is_empty() {
                    continue;
                }
                let start = std::time::Instant::now();
                let (ok, rtt_ms, error) = match tokio::time::timeout(
                    Duration::from_millis(timeout_ms),
                    tokio::net::TcpStream::connect(format!("{host}:{port}")),
                )
                .await
                {
                    Ok(Ok(_)) => (true, start.elapsed().as_millis() as i64, String::new()),
                    Ok(Err(e)) => (false, 0, e.to_string()),
                    Err(_) => (false, 0, format!("timeout >{timeout_ms}ms")),
                };
                results.push(serde_json::json!({
                    "id": id,
                    "name": name,
                    "target": format!("{host}:{port}"),
                    "ok": ok,
                    "rtt_ms": rtt_ms,
                    "error": error,
                }));
            }
            (
                CommandResultPayload {
                    ok: true,
                    output: serde_json::to_string(&results).unwrap_or_else(|_| "[]".into()),
                },
                false,
            )
        }
        other => (
            CommandResultPayload {
                ok: false,
                output: format!("unsupported op: {other}"),
            },
            false,
        ),
    }
}

fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

async fn test_direct_proxy_outbound(
    tag: &str,
    outbound_type: &str,
    settings: &serde_json::Value,
    test_url: &str,
    timeout_ms: u64,
) -> CommandResultPayload {
    let server = settings["server"].as_str().unwrap_or("").trim();
    let default_port: u64 = match outbound_type {
        "socks" => 1080,
        "https" => 443,
        _ => 8080,
    };
    let port = settings["port"]
        .as_u64()
        .or_else(|| settings["server_port"].as_u64())
        .unwrap_or(default_port);

    if server.is_empty() {
        return CommandResultPayload {
            ok: false,
            output: format!("出站 ({tag}) 未配置 server 地址"),
        };
    }

    let scheme = if outbound_type == "socks" {
        "socks5h"
    } else if outbound_type == "https" {
        "https"
    } else {
        "http"
    };
    let proxy_url = format!("{scheme}://{server}:{port}");
    let mut proxy = match reqwest::Proxy::all(&proxy_url) {
        Ok(p) => p,
        Err(e) => {
            return CommandResultPayload {
                ok: false,
                output: format!("构造代理参数失败 ({proxy_url}): {e}"),
            };
        }
    };

    let username = settings["username"].as_str().unwrap_or("");
    let password = settings["password"].as_str().unwrap_or("");
    if !username.is_empty() {
        proxy = proxy.basic_auth(username, password);
    }

    let insecure = settings["skip_cert_verify"].as_bool().unwrap_or(false);
    let client = match reqwest::Client::builder()
        .proxy(proxy)
        .danger_accept_invalid_certs(insecure)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(timeout_ms))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return CommandResultPayload {
                ok: false,
                output: format!("创建探测客户端失败: {e}"),
            };
        }
    };

    // Low-traffic mode: prefer HEAD (0-byte body) and avoid downloading response bodies.
    let start = std::time::Instant::now();
    let probe_res = match client.head(test_url).send().await {
        Ok(resp) if resp.status() == reqwest::StatusCode::METHOD_NOT_ALLOWED => {
            client.get(test_url).send().await
        }
        other => other,
    };
    match probe_res {
        Ok(resp) => {
            let status = resp.status().as_u16();
            drop(resp);
            let rtt = start.elapsed().as_millis();
            CommandResultPayload {
                ok: true,
                output: format!(
                    "低流量代理测试成功 ({tag} · {outbound_type}) · HTTP {status} · {rtt} ms · {test_url}"
                ),
            }
        }
        Err(e) => CommandResultPayload {
            ok: false,
            output: format!("直连代理测试失败 ({tag} · {server}:{port}): {e}"),
        },
    }
}
