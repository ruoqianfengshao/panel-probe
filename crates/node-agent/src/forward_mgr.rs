use futures_util::{SinkExt, StreamExt};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::{DigitallySignedStruct, SignatureScheme};
use rustls_pki_types::{CertificateDer, ServerName, UnixTime};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::task::JoinHandle;
use tokio_rustls::{TlsAcceptor, TlsConnector};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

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

const MAX_UDP_SESSIONS: usize = 512;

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

    pub async fn reconcile(&mut self, rules: &[ForwardRuleSpec], cert_dir: &Path) {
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
                        || old.tunnel_mode != new_spec.tunnel_mode
                        || old.speed_limit_mbps != new_spec.speed_limit_mbps
                        || serde_json::to_string(&old.tunnel_opts).unwrap_or_default()
                            != serde_json::to_string(&new_spec.tunnel_opts).unwrap_or_default()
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

        let mut nft_rules = Vec::new();
        for (id, spec) in desired {
            if spec.engine == ForwardEngine::Nftables
                && (spec.tunnel_mode.is_empty() || spec.tunnel_mode == "direct")
            {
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
            let mode = if spec.tunnel_mode.is_empty() {
                "direct".to_string()
            } else {
                spec.tunnel_mode.clone()
            };
            let is_direct = mode == "direct";

            if spec.protocol.contains("tcp") || !is_direct {
                let s_clone = (*spec).clone();
                let c_dir = cert_dir.to_path_buf();
                let ctr = counters.clone();
                let mode_task = mode.clone();
                handles.push(tokio::spawn(async move {
                    if mode_task == "direct" {
                        run_tcp_forward(
                            s_clone.listen_port,
                            s_clone.target_host,
                            s_clone.target_port,
                            s_clone.tunnel_opts.proxy_protocol,
                            s_clone.speed_limit_mbps,
                            ctr,
                        )
                        .await;
                    } else {
                        run_tunnel_forward(s_clone, c_dir, ctr).await;
                    }
                }));
            }
            if is_direct && spec.protocol.contains("udp") {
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

async fn write_proxy_protocol_v1<W: AsyncWrite + Unpin>(
    writer: &mut W,
    peer: SocketAddr,
    local_port: u16,
) -> std::io::Result<()> {
    let header = match peer {
        SocketAddr::V4(v4) => format!(
            "PROXY TCP4 {} 127.0.0.1 {} {}\r\n",
            v4.ip(),
            v4.port(),
            local_port
        ),
        SocketAddr::V6(v6) => format!(
            "PROXY TCP6 {} ::1 {} {}\r\n",
            v6.ip(),
            v6.port(),
            local_port
        ),
    };
    writer.write_all(header.as_bytes()).await
}

#[derive(Clone)]
struct RateLimiter {
    bytes_per_sec: f64,
    state: Arc<std::sync::Mutex<(f64, std::time::Instant)>>,
}

impl RateLimiter {
    fn new(mbps: u32) -> Option<Self> {
        if mbps == 0 {
            return None;
        }
        let bps = (mbps as f64) * 125_000.0; // 1 Mbps = 125,000 bytes/sec
        Some(Self {
            bytes_per_sec: bps,
            state: Arc::new(std::sync::Mutex::new((bps, std::time::Instant::now()))),
        })
    }

    async fn consume(&self, bytes: usize) {
        let needed = bytes as f64;
        let wait_secs = {
            let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let now = std::time::Instant::now();
            let elapsed = now.duration_since(g.1).as_secs_f64();
            g.0 = (g.0 + elapsed * self.bytes_per_sec).min(self.bytes_per_sec);
            g.1 = now;
            if g.0 >= needed {
                g.0 -= needed;
                0.0
            } else {
                let deficit = needed - g.0;
                g.0 = 0.0;
                deficit / self.bytes_per_sec
            }
        };
        if wait_secs > 0.0 {
            tokio::time::sleep(std::time::Duration::from_secs_f64(wait_secs.min(0.5))).await;
        }
    }
}

const HALF_CLOSE_TIMEOUT: Duration = Duration::from_secs(10);
const TCP_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

async fn copy_one_way<R, W>(
    reader: &mut R,
    writer: &mut W,
    limiter: Option<&RateLimiter>,
) -> std::io::Result<u64>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    let mut buf = [0u8; 16 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf).await?;
        if n == 0 {
            let _ = writer.shutdown().await;
            return Ok(total);
        }
        if let Some(lim) = limiter {
            lim.consume(n).await;
        }
        writer.write_all(&buf[..n]).await?;
        total += n as u64;
    }
}

async fn copy_bidirectional_with_timeout<A, B>(
    a: &mut A,
    b: &mut B,
    limiter: Option<&RateLimiter>,
    half_close_timeout: Duration,
) -> std::io::Result<(u64, u64)>
where
    A: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    B: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let (mut ar, mut aw) = tokio::io::split(a);
    let (mut br, mut bw) = tokio::io::split(b);

    let a_to_b = copy_one_way(&mut ar, &mut bw, limiter);
    let b_to_a = copy_one_way(&mut br, &mut aw, limiter);
    tokio::pin!(a_to_b);
    tokio::pin!(b_to_a);

    tokio::select! {
        res_ab = &mut a_to_b => {
            let up = res_ab?;
            let down = tokio::time::timeout(half_close_timeout, &mut b_to_a)
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or(0);
            Ok((up, down))
        }
        res_ba = &mut b_to_a => {
            let down = res_ba?;
            let up = tokio::time::timeout(half_close_timeout, &mut a_to_b)
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or(0);
            Ok((up, down))
        }
    }
}

async fn copy_bidirectional_limited<A, B>(
    a: &mut A,
    b: &mut B,
    limiter: Option<&RateLimiter>,
) -> std::io::Result<(u64, u64)>
where
    A: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    B: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    copy_bidirectional_with_timeout(a, b, limiter, HALF_CLOSE_TIMEOUT).await
}

async fn run_tcp_forward(
    listen_port: u16,
    target_host: String,
    target_port: u16,
    proxy_protocol: bool,
    speed_limit_mbps: u32,
    counters: ForwardCounters,
) {
    let bind_addr = format!("0.0.0.0:{listen_port}");
    let Ok(listener) = TcpListener::bind(&bind_addr).await else {
        tracing::error!("failed to bind TCP forwarder on {bind_addr}");
        return;
    };
    let limiter = RateLimiter::new(speed_limit_mbps);
    tracing::info!("TCP forwarder listening on {bind_addr} -> {target_host}:{target_port}");

    loop {
        let Ok((mut inbound, peer)) = listener.accept().await else {
            continue;
        };
        let _ = inbound.set_nodelay(true);
        let target = format!("{target_host}:{target_port}");
        let c = counters.clone();
        let lim = limiter.clone();
        tokio::spawn(async move {
            let Ok(Ok(mut outbound)) =
                tokio::time::timeout(TCP_CONNECT_TIMEOUT, TcpStream::connect(&target)).await
            else {
                return;
            };
            let _ = outbound.set_nodelay(true);
            if proxy_protocol && write_proxy_protocol_v1(&mut outbound, peer, listen_port).await.is_err() {
                return;
            }
            if let Ok((up, down)) = copy_bidirectional_limited(&mut inbound, &mut outbound, lim.as_ref()).await {
                c.up.fetch_add(up, Ordering::Relaxed);
                c.down.fetch_add(down, Ordering::Relaxed);
            }
        });
    }
}

async fn run_tunnel_forward(
    spec: ForwardRuleSpec,
    cert_dir: std::path::PathBuf,
    counters: ForwardCounters,
) {
    let bind_addr = format!("0.0.0.0:{}", spec.listen_port);
    let Ok(listener) = TcpListener::bind(&bind_addr).await else {
        tracing::error!("failed to bind tunnel forwarder on {bind_addr}");
        return;
    };
    let limiter = RateLimiter::new(spec.speed_limit_mbps);
    let mode = spec.tunnel_mode.as_str();
    tracing::info!(
        "Encrypted tunnel ({mode}) listening on {bind_addr} -> {}:{}",
        spec.target_host,
        spec.target_port
    );

    let acceptor = if mode == "tls_server" || mode == "wss_server" || mode == "mtls_server" {
        match load_tls_acceptor(&cert_dir, spec.tunnel_opts.cert_id.as_deref()) {
            Ok(a) => Some(a),
            Err(e) => {
                tracing::error!("tunnel {} failed to load TLS server cert: {e:#}", spec.id);
                return;
            }
        }
    } else {
        None
    };

    let connector = if mode == "tls_client" || mode == "mtls_client" {
        Some(build_tls_connector(spec.tunnel_opts.insecure_skip_verify))
    } else {
        None
    };

    loop {
        let Ok((inbound, peer)) = listener.accept().await else {
            continue;
        };
        let spec_ref = spec.clone();
        let ctr = counters.clone();
        let acc = acceptor.clone();
        let conn = connector.clone();
        let lim = limiter.clone();

        tokio::spawn(async move {
            let m = spec_ref.tunnel_mode.as_str();
            let target = format!("{}:{}", spec_ref.target_host, spec_ref.target_port);
            match m {
                "tls_client" | "mtls_client" => {
                    let Some(tls_conn) = conn else { return };
                    let Ok(mut in_tcp) = Ok::<TcpStream, ()>(inbound) else { return };
                    let Ok(out_tcp) = TcpStream::connect(&target).await else { return };
                    let sni_name = if spec_ref.tunnel_opts.sni.is_empty() {
                        spec_ref.target_host.clone()
                    } else {
                        spec_ref.tunnel_opts.sni.clone()
                    };
                    let Ok(server_name) = ServerName::try_from(sni_name) else { return };
                    let Ok(mut out_tls) = tls_conn.connect(server_name, out_tcp).await else {
                        return;
                    };
                    if let Ok((up, down)) = copy_bidirectional_limited(&mut in_tcp, &mut out_tls, lim.as_ref()).await {
                        ctr.up.fetch_add(up, Ordering::Relaxed);
                        ctr.down.fetch_add(down, Ordering::Relaxed);
                    }
                }
                "tls_server" | "mtls_server" => {
                    let Some(tls_acc) = acc else { return };
                    let Ok(mut in_tls) = tls_acc.accept(inbound).await else { return };
                    let Ok(mut out_tcp) = TcpStream::connect(&target).await else { return };
                    if spec_ref.tunnel_opts.proxy_protocol
                        && write_proxy_protocol_v1(&mut out_tcp, peer, spec_ref.listen_port)
                            .await
                            .is_err()
                    {
                        return;
                    }
                    if let Ok((up, down)) = copy_bidirectional_limited(&mut in_tls, &mut out_tcp, lim.as_ref()).await {
                        ctr.up.fetch_add(up, Ordering::Relaxed);
                        ctr.down.fetch_add(down, Ordering::Relaxed);
                    }
                }
                "ws_client" | "wss_client" => {
                    let scheme = if m == "wss_client" { "wss" } else { "ws" };
                    let path = if spec_ref.tunnel_opts.ws_path.is_empty() {
                        "/tunnel"
                    } else {
                        spec_ref.tunnel_opts.ws_path.as_str()
                    };
                    let url = format!("{scheme}://{}{path}", target);
                    let Ok(mut req) = url.into_client_request() else { return };
                    if !spec_ref.tunnel_opts.sni.is_empty() {
                        if let Ok(hv) = spec_ref.tunnel_opts.sni.parse() {
                            req.headers_mut().insert("Host", hv);
                        }
                    }
                    let Ok((ws_stream, _)) = tokio_tungstenite::connect_async(req).await else {
                        return;
                    };
                    pipe_tcp_and_ws(inbound, ws_stream, ctr).await;
                }
                "ws_server" => {
                    let Ok(ws_stream) = tokio_tungstenite::accept_async(inbound).await else {
                        return;
                    };
                    let Ok(mut out_tcp) = TcpStream::connect(&target).await else { return };
                    if spec_ref.tunnel_opts.proxy_protocol
                        && write_proxy_protocol_v1(&mut out_tcp, peer, spec_ref.listen_port)
                            .await
                            .is_err()
                    {
                        return;
                    }
                    pipe_tcp_and_ws(out_tcp, ws_stream, ctr).await;
                }
                "wss_server" => {
                    let Some(tls_acc) = acc else { return };
                    let Ok(tls_stream) = tls_acc.accept(inbound).await else { return };
                    let Ok(ws_stream) = tokio_tungstenite::accept_async(tls_stream).await else {
                        return;
                    };
                    let Ok(mut out_tcp) = TcpStream::connect(&target).await else { return };
                    if spec_ref.tunnel_opts.proxy_protocol
                        && write_proxy_protocol_v1(&mut out_tcp, peer, spec_ref.listen_port)
                            .await
                            .is_err()
                    {
                        return;
                    }
                    pipe_tcp_and_ws(out_tcp, ws_stream, ctr).await;
                }
                _ => {
                    let Ok(mut out_tcp) = TcpStream::connect(&target).await else { return };
                    let mut in_tcp = inbound;
                    if let Ok((up, down)) = copy_bidirectional_limited(&mut in_tcp, &mut out_tcp, lim.as_ref()).await {
                        ctr.up.fetch_add(up, Ordering::Relaxed);
                        ctr.down.fetch_add(down, Ordering::Relaxed);
                    }
                }
            }
        });
    }
}

async fn pipe_tcp_and_ws<S>(
    tcp: TcpStream,
    ws: tokio_tungstenite::WebSocketStream<S>,
    counters: ForwardCounters,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (mut tcp_rx, mut tcp_tx) = tcp.into_split();
    let (mut ws_tx, mut ws_rx) = ws.split();
    let c1 = counters.clone();
    let c2 = counters;

    let up_task = async move {
        let mut buf = vec![0u8; 32768];
        loop {
            match tcp_rx.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    c1.up.fetch_add(n as u64, Ordering::Relaxed);
                    if ws_tx.send(Message::Binary(buf[..n].to_vec().into())).await.is_err() {
                        break;
                    }
                }
            }
        }
        let _ = ws_tx.close().await;
    };

    let down_task = async move {
        while let Some(Ok(msg)) = ws_rx.next().await {
            match msg {
                Message::Binary(data) => {
                    c2.down.fetch_add(data.len() as u64, Ordering::Relaxed);
                    if tcp_tx.write_all(&data).await.is_err() {
                        break;
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    };

    tokio::select! {
        _ = up_task => {},
        _ = down_task => {},
    }
}

fn load_tls_acceptor(cert_dir: &Path, cert_id: Option<&str>) -> anyhow::Result<TlsAcceptor> {
    let cid = cert_id.ok_or_else(|| anyhow::anyhow!("TLS tunnel server requires cert_id"))?;
    let crt_bytes = std::fs::read(cert_dir.join(format!("{cid}.crt")))?;
    let key_bytes = std::fs::read(cert_dir.join(format!("{cid}.key")))?;
    let certs: Vec<CertificateDer<'static>> =
        rustls_pemfile::certs(&mut &crt_bytes[..]).collect::<Result<Vec<_>, _>>()?;
    let key = rustls_pemfile::private_key(&mut &key_bytes[..])?
        .ok_or_else(|| anyhow::anyhow!("no private key in {cid}.key"))?;
    let cfg = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)?;
    Ok(TlsAcceptor::from(Arc::new(cfg)))
}

#[derive(Debug)]
struct NoCertVerifier;

impl ServerCertVerifier for NoCertVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::RSA_PKCS1_SHA256,
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::ECDSA_NISTP384_SHA384,
            SignatureScheme::ED25519,
            SignatureScheme::RSA_PSS_SHA256,
        ]
    }
}

fn build_tls_connector(insecure_skip_verify: bool) -> TlsConnector {
    let cfg = if insecure_skip_verify {
        rustls::ClientConfig::builder()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoCertVerifier))
            .with_no_client_auth()
    } else {
        let root_store = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        rustls::ClientConfig::builder()
            .with_root_certificates(root_store)
            .with_no_client_auth()
    };
    TlsConnector::from(Arc::new(cfg))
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
    let sessions: Arc<std::sync::Mutex<HashMap<SocketAddr, Arc<UdpSocket>>>> =
        Arc::new(std::sync::Mutex::new(HashMap::new()));

    let mut buf = vec![0u8; 16384];
    loop {
        let Ok((n, peer)) = sock.recv_from(&mut buf).await else {
            continue;
        };
        counters.up.fetch_add(n as u64, Ordering::Relaxed);
        let existing = {
            let map = sessions.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(u) = map.get(&peer) {
                Some(Some(u.clone()))
            } else if map.len() >= MAX_UDP_SESSIONS {
                Some(None)
            } else {
                None
            }
        };
        let upstream = match existing {
            Some(Some(u)) => u,
            Some(None) => continue,
            None => {
                let Ok(u) = UdpSocket::bind("0.0.0.0:0").await else {
                    continue;
                };
                if u.connect(&target_str).await.is_err() {
                    continue;
                }
                let u = Arc::new(u);
                {
                    let mut map = sessions.lock().unwrap_or_else(|e| e.into_inner());
                    if map.len() >= MAX_UDP_SESSIONS {
                        continue;
                    }
                    map.insert(peer, u.clone());
                }

                let u_rx = u.clone();
                let s_tx = sock.clone();
                let map_ref = sessions.clone();
                let c_ref = counters.clone();
                tokio::spawn(async move {
                    let mut rbuf = vec![0u8; 16384];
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
                                map_ref
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .remove(&peer);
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
    }
}

async fn clear_nftables_rules() {
    let _ = tokio::process::Command::new("nft")
        .args(["delete", "table", "inet", "panel_probe"])
        .status()
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn copy_bidirectional_terminates_after_half_close_timeout() {
        let (mut client_end, mut proxy_in) = tokio::io::duplex(1024);
        let (mut proxy_out, mut server_end) = tokio::io::duplex(1024);

        let relay = tokio::spawn(async move {
            copy_bidirectional_with_timeout(
                &mut proxy_in,
                &mut proxy_out,
                None,
                Duration::from_millis(80),
            )
            .await
        });

        // Server sends data and closes its write half, while client stays silent (never sends FIN).
        server_end.write_all(b"hello").await.unwrap();
        server_end.shutdown().await.unwrap();

        let mut buf = [0u8; 16];
        let n = client_end.read(&mut buf).await.unwrap();
        assert_eq!(&buf[..n], b"hello");

        let res = tokio::time::timeout(Duration::from_secs(1), relay)
            .await
            .expect("relay should not hang forever on half-closed peer")
            .unwrap()
            .unwrap();
        assert_eq!(res.1, 5);
    }
}
