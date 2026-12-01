use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::task::JoinHandle;

use shared_proto::{ForwardEngine, ForwardRuleSpec};

#[derive(Clone)]
pub struct ForwardCounters {
    pub up: Arc<AtomicU64>,
    pub down: Arc<AtomicU64>,
}

struct RunningRule {
    spec: ForwardRuleSpec,
    counters: ForwardCounters,
    handles: Vec<JoinHandle<()>>,
}

/// Manages TCP/UDP port forwarding rules.
/// - `Userspace`: runs inside `node-agent` using Tokio, works completely unprivileged.
/// - `Nftables`: applies isolated `table inet panel_probe` rules when `CAP_NET_ADMIN` is present.
const MAX_UDP_SESSIONS: usize = 2048;

pub struct ForwardManager {
    active: HashMap<String, RunningRule>,
    nft_active: bool,
}

impl ForwardManager {
    pub fn new() -> Self {
        Self {
            active: HashMap::new(),
            nft_active: false,
        }
    }

    pub async fn reconcile(&mut self, rules: &[ForwardRuleSpec]) {
        let mut desired: HashMap<String, &ForwardRuleSpec> = HashMap::new();
        for r in rules.iter().filter(|r| r.enabled) {
            desired.insert(r.id.clone(), r);
        }

        // Stop removed or changed rules
        let existing_ids: Vec<String> = self.active.keys().cloned().collect();
        for id in existing_ids {
            let needs_restart = match desired.get(&id) {
                None => true,
                Some(new_spec) => {
                    let old = &self.active[&id].spec;
                    old.listen_port != new_spec.listen_port
                        || old.target_host != new_spec.target_host
                        || old.target_port != new_spec.target_port
                        || old.protocol != new_spec.protocol
                        || old.engine != new_spec.engine
                }
            };
            if needs_restart {
                if let Some(removed) = self.active.remove(&id) {
                    for h in removed.handles {
                        h.abort();
                    }
                }
            }
        }

        // Start newly added userspace rules
        let mut nft_rules = Vec::new();
        for (id, spec) in desired {
            if spec.engine == ForwardEngine::Nftables {
                nft_rules.push((*spec).clone());
                continue;
            }
            if self.active.contains_key(&id) {
                continue;
            }
            let counters = ForwardCounters {
                up: Arc::new(AtomicU64::new(0)),
                down: Arc::new(AtomicU64::new(0)),
            };
            let mut handles = Vec::new();
            if spec.protocol.contains("tcp") {
                handles.push(tokio::spawn(run_tcp_forward(
                    spec.listen_port,
                    spec.target_host.clone(),
                    spec.target_port,
                    counters.clone(),
                )));
            }
            if spec.protocol.contains("udp") {
                handles.push(tokio::spawn(run_udp_forward(
                    spec.listen_port,
                    spec.target_host.clone(),
                    spec.target_port,
                    counters.clone(),
                )));
            }
            self.active.insert(
                id,
                RunningRule {
                    spec: (*spec).clone(),
                    counters,
                    handles,
                },
            );
        }

        if !nft_rules.is_empty() {
            apply_nftables_rules(&nft_rules).await;
            self.nft_active = true;
        } else if self.nft_active {
            clear_nftables_rules().await;
            self.nft_active = false;
        }
    }

    pub fn drain_deltas(&self) -> Vec<(String, u64, u64)> {
        let mut out = Vec::new();
        for (id, rule) in &self.active {
            let up = rule.counters.up.swap(0, Ordering::Relaxed);
            let down = rule.counters.down.swap(0, Ordering::Relaxed);
            if up > 0 || down > 0 {
                out.push((format!("fwd:{id}"), up, down));
            }
        }
        out
    }
}

async fn run_tcp_forward(
    listen_port: u16,
    target_host: String,
    target_port: u16,
    counters: ForwardCounters,
) {
    let bind_addr = format!("0.0.0.0:{listen_port}");
    let Ok(listener) = TcpListener::bind(&bind_addr).await else {
        tracing::error!("failed to bind TCP forwarder on {bind_addr}");
        return;
    };
    tracing::info!("TCP forwarder listening on {bind_addr} -> {target_host}:{target_port}");

    loop {
        let Ok((mut inbound, _)) = listener.accept().await else {
            continue;
        };
        let target = format!("{target_host}:{target_port}");
        let c = counters.clone();
        tokio::spawn(async move {
            let Ok(mut outbound) = TcpStream::connect(&target).await else {
                return;
            };
            if let Ok((up, down)) = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await {
                c.up.fetch_add(up, Ordering::Relaxed);
                c.down.fetch_add(down, Ordering::Relaxed);
            }
        });
    }
}

async fn run_udp_forward(
    listen_port: u16,
    target_host: String,
    target_port: u16,
    counters: ForwardCounters,
) {
    let bind_addr = format!("0.0.0.0:{listen_port}");
    let Ok(sock) = UdpSocket::bind(&bind_addr).await else {
        tracing::error!("failed to bind UDP forwarder on {bind_addr}");
        return;
    };
    let sock = Arc::new(sock);
    let target_str = format!("{target_host}:{target_port}");
    let sessions: Arc<tokio::sync::Mutex<HashMap<SocketAddr, Arc<UdpSocket>>>> =
        Arc::new(tokio::sync::Mutex::new(HashMap::new()));

    let mut buf = vec![0u8; 65535];
    loop {
        let Ok((n, peer)) = sock.recv_from(&mut buf).await else {
            continue;
        };
        counters.up.fetch_add(n as u64, Ordering::Relaxed);
        let upstream = {
            let mut map = sessions.lock().await;
            if let Some(u) = map.get(&peer) {
                u.clone()
            } else if map.len() >= MAX_UDP_SESSIONS {
                continue;
            } else {
                let Ok(u) = UdpSocket::bind("0.0.0.0:0").await else {
                    continue;
                };
                if u.connect(&target_str).await.is_err() {
                    continue;
                }
                let u = Arc::new(u);
                map.insert(peer, u.clone());

                let u_rx = u.clone();
                let s_tx = sock.clone();
                let map_ref = sessions.clone();
                let c_ref = counters.clone();
                tokio::spawn(async move {
                    let mut rbuf = vec![0u8; 65535];
                    loop {
                        match tokio::time::timeout(
                            std::time::Duration::from_secs(60),
                            u_rx.recv(&mut rbuf),
                        )
                        .await
                        {
                            Ok(Ok(rn)) => {
                                c_ref.down.fetch_add(rn as u64, Ordering::Relaxed);
                                let _ = s_tx.send_to(&rbuf[..rn], peer).await;
                            }
                            _ => {
                                map_ref.lock().await.remove(&peer);
                                break;
                            }
                        }
                    }
                });
                u
            }
        };
        let _ = upstream.send(&buf[..n]).await;
    }
}

async fn apply_nftables_rules(rules: &[ForwardRuleSpec]) {
    let mut script = String::from(
        "table inet panel_probe\nflush table inet panel_probe\ntable inet panel_probe {\n  chain prerouting {\n    type nat hook prerouting priority dstnat; policy accept;\n",
    );
    for r in rules {
        let protos: Vec<&str> = match r.protocol.as_str() {
            "tcp" => vec!["tcp"],
            "udp" => vec!["udp"],
            _ => vec!["tcp", "udp"],
        };
        for p in protos {
            script.push_str(&format!(
                "    {} dport {} dnat to {}:{}\n",
                p, r.listen_port, r.target_host, r.target_port
            ));
        }
    }
    script.push_str("  }\n  chain postrouting {\n    type nat hook postrouting priority srcnat; policy accept;\n    masquerade\n  }\n}\n");

    let child = tokio::process::Command::new("nft")
        .arg("-f")
        .arg("-")
        .stdin(std::process::Stdio::piped())
        .spawn();

    if let Ok(mut c) = child {
        if let Some(mut stdin) = c.stdin.take() {
            use tokio::io::AsyncWriteExt;
            let _ = stdin.write_all(script.as_bytes()).await;
        }
        let _ = c.wait().await;
    } else {
        tracing::warn!("nft command unavailable or missing CAP_NET_ADMIN; skipped nftables rules");
    }
}

async fn clear_nftables_rules() {
    let _ = tokio::process::Command::new("nft")
        .args(["delete", "table", "inet", "panel_probe"])
        .status()
        .await;
}
