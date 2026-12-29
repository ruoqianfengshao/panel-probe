use axum::{
    extract::{
        ws::{Message as AxumWsMsg, WebSocket, WebSocketUpgrade},
        ConnectInfo, State,
    },
    http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use futures_util::{SinkExt, StreamExt};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot, RwLock};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message as TungMsg;

use crate::crypto::sha256_hex;
use crate::db::stats::TrafficDelta;
use crate::AppState;
use shared_proto::{
    kernel_user_tag, AgentSyncRequest, AgentSyncResponse, ApplyResultPayload, BasicSystemMetrics,
    CommandResultPayload, Envelope, ExecOpPayload, HelloPayload, SyncConfigPayload,
    TrafficAckPayload, TrafficReportPayload,
};

#[derive(Clone)]
pub struct ConnectedAgent {
    pub tx: mpsc::Sender<Envelope>,
    pub arch: String,
    pub os: String,
    pub hostname: String,
    pub system_metrics: Option<BasicSystemMetrics>,
    pub active_ips: BTreeMap<String, u32>,
    pub active_ip_lists: BTreeMap<String, Vec<String>>,
    pub connected_at: i64,
}

#[derive(Clone)]
pub struct AgentHub {
    pub sessions: Arc<RwLock<HashMap<String, ConnectedAgent>>>,
    pub pending_ops: Arc<RwLock<HashMap<String, Vec<Envelope>>>>,
    pub op_waiters: Arc<RwLock<HashMap<String, oneshot::Sender<CommandResultPayload>>>>,
    pub traffic_tx: mpsc::Sender<TrafficDelta>,
}

pub async fn resolve_public_http_base_url(state: &AppState) -> String {
    for key in ["agent_ws_url", "panel_public_url"] {
        if let Ok(Some(val)) = state.db.get_setting(key).await {
            if let Some(raw) = val.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                let base = raw.trim_end_matches('/');
                if let Some(rest) = base.strip_prefix("wss://") {
                    return format!("https://{rest}");
                }
                if let Some(rest) = base.strip_prefix("ws://") {
                    return format!("http://{rest}");
                }
                if base.starts_with("http://") || base.starts_with("https://") {
                    return base.to_string();
                }
                return format!("https://{base}");
            }
        }
    }
    String::new()
}

impl AgentHub {
    pub fn spawn(
        state_db: crate::db::Db,
        notifier: crate::notify::Notifier,
        on_exhausted_tx: mpsc::Sender<()>,
    ) -> Self {
        let (traffic_tx, mut traffic_rx) = mpsc::channel::<TrafficDelta>(4096);
        let sessions: Arc<RwLock<HashMap<String, ConnectedAgent>>> =
            Arc::new(RwLock::new(HashMap::new()));
        let pending_ops: Arc<RwLock<HashMap<String, Vec<Envelope>>>> =
            Arc::new(RwLock::new(HashMap::new()));
        let op_waiters: Arc<RwLock<HashMap<String, oneshot::Sender<CommandResultPayload>>>> =
            Arc::new(RwLock::new(HashMap::new()));

        // Batched SQLite traffic writer (5-second flush window eliminates SQLITE_BUSY under burst reports)
        let db_writer = state_db.clone();
        let notif_clone = notifier.clone();
        let sessions_clone = sessions.clone();
        tokio::spawn(async move {
            let mut buffer: Vec<TrafficDelta> = Vec::with_capacity(256);
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(5));
            loop {
                tokio::select! {
                    maybe = traffic_rx.recv() => {
                        match maybe {
                            Some(delta) => {
                                buffer.push(delta);
                                if buffer.len() >= 256 {
                                    flush_traffic(&db_writer, &notif_clone, &sessions_clone, &on_exhausted_tx, &mut buffer).await;
                                }
                            }
                            None => break,
                        }
                    }
                    _ = ticker.tick() => {
                        if !buffer.is_empty() {
                            flush_traffic(&db_writer, &notif_clone, &sessions_clone, &on_exhausted_tx, &mut buffer).await;
                        }
                    }
                }
            }
        });

        Self {
            sessions,
            pending_ops,
            op_waiters,
            traffic_tx,
        }
    }

    pub async fn exec_node_op(
        &self,
        node_id: &str,
        op: &str,
        params: serde_json::Value,
    ) -> anyhow::Result<CommandResultPayload> {
        let req_id = uuid::Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        {
            let mut waiters = self.op_waiters.write().await;
            waiters.insert(req_id.clone(), tx);
        }
        let env = Envelope::new(
            "exec_op",
            req_id.clone(),
            serde_json::to_value(ExecOpPayload {
                op: op.to_string(),
                params,
            })?,
        );

        let sent_ws = {
            let guard = self.sessions.read().await;
            if let Some(agent) = guard.get(node_id) {
                agent.tx.send(env).await.is_ok()
            } else {
                false
            }
        };
        if !sent_ws {
            self.op_waiters.write().await.remove(&req_id);
            anyhow::bail!("node {node_id} is not connected via WebSocket");
        }

        match tokio::time::timeout(std::time::Duration::from_secs(15), rx).await {
            Ok(Ok(res)) => Ok(res),
            Ok(Err(_)) => anyhow::bail!("operation waiter dropped"),
            Err(_) => {
                self.op_waiters.write().await.remove(&req_id);
                anyhow::bail!("remote operation timed out after 15s")
            }
        }
    }

    pub async fn push_envelope(&self, node_id: &str, env: Envelope) {
        let guard = self.sessions.read().await;
        if let Some(agent) = guard.get(node_id) {
            if agent.tx.send(env.clone()).await.is_ok() {
                return;
            }
        }
        drop(guard);
        // Queue for HTTPS Pull fallback or next reconnect if not a transient sync
        if env.msg_type != "sync_config" {
            let mut pending = self.pending_ops.write().await;
            pending.entry(node_id.to_string()).or_default().push(env);
        }
    }

    pub async fn sync_node(&self, state: &AppState, node_id: &str) {
        let arch = {
            let guard = self.sessions.read().await;
            guard
                .get(node_id)
                .map(|a| a.arch.clone())
                .unwrap_or_else(|| "x86_64".into())
        };
        let base_url = resolve_public_http_base_url(state).await;

        if let Ok(cfg) =
            crate::compiler::compile_node_sync_config(&state.db, &state.cipher, &base_url, node_id, &arch)
                .await
        {
            let env = Envelope::new(
                "sync_config",
                uuid::Uuid::new_v4().to_string(),
                serde_json::to_value(&cfg).unwrap_or_default(),
            );
            self.push_envelope(node_id, env).await;
        }
    }

    pub async fn sync_all_online(&self, state: &AppState) {
        let ids: Vec<String> = {
            let guard = self.sessions.read().await;
            guard.keys().cloned().collect()
        };
        for id in ids {
            self.sync_node(state, &id).await;
        }
    }
}

async fn flush_traffic(
    db: &crate::db::Db,
    notifier: &crate::notify::Notifier,
    _sessions: &Arc<RwLock<HashMap<String, ConnectedAgent>>>,
    on_exhausted_tx: &mpsc::Sender<()>,
    buffer: &mut Vec<TrafficDelta>,
) {
    let batch = std::mem::take(buffer);
    match db.apply_traffic_batch(batch).await {
        Ok(outcome) => {
            if !outcome.exhausted_users.is_empty()
                || outcome.disabled_forwards
                || !outcome.exhausted_pool_nodes.is_empty()
                || !outcome.exhausted_nodes.is_empty()
            {
                let _ = on_exhausted_tx.try_send(());
            }
            for nid in outcome.exhausted_nodes {
                let node_opt = db.get_node(&nid).await.ok().flatten();
                let nname = node_opt
                    .as_ref()
                    .map(|n| n.name.clone())
                    .unwrap_or_else(|| nid.clone());
                notifier.send_event(
                    "node_traffic_exhausted",
                    "warn",
                    "Node Monthly Traffic Cap Reached",
                    format!("Node '{nname}' ({nid}) reached its monthly traffic cap and paused member proxy access."),
                );
            }
            for uid in outcome.exhausted_users {
                let user_opt = db.get_user(&uid).await.ok().flatten();
                let uname = user_opt
                    .as_ref()
                    .map(|u| u.username.clone())
                    .unwrap_or_else(|| uid.clone());
                notifier.send_event(
                    "traffic_exhausted",
                    "warn",
                    "User Traffic Exhausted",
                    format!("User '{uname}' ({uid}) reached their traffic quota and was disabled."),
                );
                if let Some(tg) = user_opt
                    .as_ref()
                    .map(|u| u.tg_chat_id.trim())
                    .filter(|s| !s.is_empty())
                {
                    notifier.send_direct_tg(
                        tg,
                        "⚠️ 流量已耗尽",
                        format!("你好 {uname}，你的节点流量已用尽，请联系管理员重置或续费。"),
                    );
                }
            }
        }
        Err(e) => {
            tracing::error!("failed to flush traffic batch: {e:#}");
        }
    }
}

fn extract_bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
}

/// Primary control WebSocket handler (`WSS /ws/control`).
pub async fn control_ws_handler(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    State(state): State<AppState>,
) -> Response {
    let Some(token) = extract_bearer(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing bearer token").into_response();
    };
    let hash = sha256_hex(token);
    let Ok(Some(node)) = state.db.find_node_by_token_hash(&hash).await else {
        return (StatusCode::UNAUTHORIZED, "invalid node token").into_response();
    };

    ws.on_upgrade(move |socket| handle_control_socket(socket, state, node.id))
}

async fn handle_control_socket(socket: WebSocket, state: AppState, node_id: String) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let (tx, mut rx) = mpsc::channel::<Envelope>(64);

    {
        let mut sessions = state.hub.sessions.write().await;
        sessions.insert(
            node_id.clone(),
            ConnectedAgent {
                tx: tx.clone(),
                arch: "x86_64".into(),
                os: "linux".into(),
                hostname: String::new(),
                system_metrics: None,
                active_ips: BTreeMap::new(),
                active_ip_lists: BTreeMap::new(),
                connected_at: chrono::Utc::now().timestamp(),
            },
        );
    }

    let mut hb = tokio::time::interval(std::time::Duration::from_secs(30));
    loop {
        tokio::select! {
            _ = hb.tick() => {
                if ws_tx.send(AxumWsMsg::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
            maybe_out = rx.recv() => {
                let Some(env) = maybe_out else { break };
                let text = serde_json::to_string(&env).unwrap_or_default();
                if ws_tx.send(AxumWsMsg::Text(text.into())).await.is_err() {
                    break;
                }
            }
            incoming = ws_rx.next() => {
                match incoming {
                    Some(Ok(AxumWsMsg::Text(text))) => {
                        if let Ok(env) = serde_json::from_str::<Envelope>(&text) {
                            process_agent_envelope(&state, &node_id, &tx, env).await;
                        }
                    }
                    Some(Ok(AxumWsMsg::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }

    let mut sessions = state.hub.sessions.write().await;
    sessions.remove(&node_id);
}

async fn process_agent_envelope(
    state: &AppState,
    node_id: &str,
    tx: &mpsc::Sender<Envelope>,
    env: Envelope,
) {
    match env.msg_type.as_str() {
        "hello" => {
            if let Ok(hello) = serde_json::from_value::<HelloPayload>(env.payload) {
                {
                    let mut sessions = state.hub.sessions.write().await;
                    if let Some(a) = sessions.get_mut(node_id) {
                        a.arch = hello.arch.clone();
                        a.os = hello.os.clone();
                        a.hostname = hello.hostname.clone();
                        a.system_metrics = hello.system_metrics.clone();
                    }
                }
                let _ = state
                    .db
                    .update_node_agent_state(
                        node_id,
                        "online",
                        Some(&hello.agent_version),
                        Some(&hello.applied_revision),
                        None,
                        Some(&hello.running_kernels),
                        Some(&hello.installed_kernels),
                    )
                    .await;

                if let Ok(cfg) = build_sync_if_needed(
                    state,
                    node_id,
                    &hello.arch,
                    &hello.applied_revision,
                    &hello.running_kernels,
                )
                .await
                {
                    if let Some(sync) = cfg {
                        let _ = tx
                            .send(Envelope::new(
                                "sync_config",
                                uuid::Uuid::new_v4().to_string(),
                                serde_json::to_value(sync).unwrap_or_default(),
                            ))
                            .await;
                    }
                }
            }
        }
        "apply_result" => {
            if let Ok(res) = serde_json::from_value::<ApplyResultPayload>(env.payload) {
                let err = if res.success { "" } else { res.error_msg.as_deref().unwrap_or("apply failed") };
                let _ = state
                    .db
                    .update_node_agent_state(
                        node_id,
                        "online",
                        None,
                        Some(&res.revision),
                        Some(err),
                        Some(&res.kernel_statuses),
                        None,
                    )
                    .await;
            }
        }
        "traffic_report" => {
            if let Ok(rep) = serde_json::from_value::<TrafficReportPayload>(env.payload) {
                {
                    let mut sessions = state.hub.sessions.write().await;
                    if let Some(a) = sessions.get_mut(node_id) {
                        if let Some(sys) = &rep.system_metrics {
                            a.system_metrics = Some(sys.clone());
                        }
                        a.active_ips = rep.active_ips.clone();
                        a.active_ip_lists = rep.active_ip_lists.clone();
                    }
                }
                let _ = state
                    .db
                    .update_node_agent_state(node_id, "online", None, None, None, None, None)
                    .await;

                enforce_concurrent_ip_limits(state).await;

                for item in rep.items {
                    let _ = state
                        .hub
                        .traffic_tx
                        .try_send(TrafficDelta {
                            node_id: node_id.to_string(),
                            inbound_id: item.inbound_id,
                            user_tag: item.user_tag,
                            up_bytes: item.up_bytes as i64,
                            down_bytes: item.down_bytes as i64,
                        });
                }

                let ack = Envelope::new(
                    "traffic_ack",
                    env.req_id,
                    serde_json::to_value(TrafficAckPayload {
                        report_id: rep.report_id,
                    })
                    .unwrap_or_default(),
                );
                let _ = tx.send(ack).await;
            }
        }
        "command_result" => {
            if let Ok(res) = serde_json::from_value::<CommandResultPayload>(env.payload) {
                if let Some(waiter) = state.hub.op_waiters.write().await.remove(&env.req_id) {
                    let _ = waiter.send(res);
                }
            }
        }
        _ => {}
    }
}

async fn enforce_concurrent_ip_limits(state: &AppState) {
    let Ok(users) = state.db.list_users().await else {
        return;
    };
    let plans = state.db.list_plans().await.unwrap_or_default();
    let plan_map: HashMap<String, i64> = plans
        .into_iter()
        .map(|p| (p.id, p.max_concurrent_ips))
        .collect();
    let action = state
        .db
        .get_setting("ip_limit_action")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_else(|| "suspend".into());

    let sessions = state.hub.sessions.read().await;
    let mut agg_ips: HashMap<String, HashSet<String>> = HashMap::new();
    let mut agg_counts: HashMap<String, u32> = HashMap::new();
    for agent in sessions.values() {
        for (utag, ips) in &agent.active_ip_lists {
            let entry = agg_ips.entry(utag.clone()).or_default();
            for ip in ips {
                entry.insert(ip.clone());
            }
        }
        for (utag, cnt) in &agent.active_ips {
            let e = agg_counts.entry(utag.clone()).or_insert(0);
            *e = (*e).max(*cnt);
        }
    }
    drop(sessions);

    let mut suspended_any = false;
    for u in users {
        if u.role == "admin" || u.status != "active" {
            continue;
        }
        let limit = u
            .max_concurrent_ips
            .or_else(|| u.plan_id.as_ref().and_then(|pid| plan_map.get(pid).copied()))
            .unwrap_or(0);
        if limit <= 0 {
            continue;
        }
        let utag = kernel_user_tag(&u.id);
        let active_count = agg_ips
            .get(&utag)
            .map(|s| s.len() as i64)
            .unwrap_or_else(|| agg_counts.get(&utag).copied().unwrap_or(0) as i64);
        if active_count > limit {
            state.notifier.send_event(
                "ip_limit",
                "critical",
                "Concurrent IP Limit Exceeded",
                format!(
                    "User '{}' active on {} IPs (limit {}), action={}.",
                    u.username, active_count, limit, action
                ),
            );
            let _ = state
                .db
                .append_audit_log(
                    "system",
                    "ip_limit_exceeded",
                    &u.username,
                    serde_json::json!({ "active_ips": active_count, "limit": limit, "action": action }),
                    "",
                )
                .await;
            if action == "suspend" && state.db.disable_user(&u.id).await.is_ok() {
                suspended_any = true;
            } else if action == "temp_pause" {
                let mins = state
                    .db
                    .get_setting("ip_temp_pause_minutes")
                    .await
                    .ok()
                    .flatten()
                    .and_then(|v| v.as_i64())
                    .unwrap_or(15)
                    .max(1);
                let until = chrono::Utc::now().timestamp() + mins * 60;
                if state.db.set_temp_paused_until(&u.id, until).await.is_ok() {
                    suspended_any = true;
                }
            }
        }
    }
    if suspended_any {
        state.sub_cache.invalidate();
        state.hub.sync_all_online(state).await;
    }
}

fn should_push_sync(
    cfg: &SyncConfigPayload,
    applied_rev: &str,
    running_kernels: &BTreeMap<String, String>,
) -> bool {
    if cfg.revision != applied_rev {
        return true;
    }
    !cfg.configs
        .keys()
        .all(|k| running_kernels.get(k).map(|s| s.as_str()) == Some("running"))
}

async fn build_sync_if_needed(
    state: &AppState,
    node_id: &str,
    arch: &str,
    applied_rev: &str,
    running_kernels: &BTreeMap<String, String>,
) -> anyhow::Result<Option<SyncConfigPayload>> {
    let base_url = resolve_public_http_base_url(state).await;
    let cfg = crate::compiler::compile_node_sync_config(
        &state.db,
        &state.cipher,
        &base_url,
        node_id,
        arch,
    )
    .await?;
    if should_push_sync(&cfg, applied_rev, running_kernels) {
        Ok(Some(cfg))
    } else {
        Ok(None)
    }
}

/// HTTPS Pull fallback endpoint (`POST /api/agent/v1/sync`).
pub async fn agent_pull_sync_handler(
    headers: HeaderMap,
    State(state): State<AppState>,
    Json(req): Json<AgentSyncRequest>,
) -> Response {
    let Some(token) = extract_bearer(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing bearer token").into_response();
    };
    let hash = sha256_hex(token);
    let Ok(Some(node)) = state.db.find_node_by_token_hash(&hash).await else {
        return (StatusCode::UNAUTHORIZED, "invalid node token").into_response();
    };

    {
        let mut sessions = state.hub.sessions.write().await;
        sessions.insert(
            node.id.clone(),
            ConnectedAgent {
                tx: mpsc::channel(1).0,
                arch: req.hello.arch.clone(),
                os: req.hello.os.clone(),
                hostname: req.hello.hostname.clone(),
                system_metrics: req.hello.system_metrics.clone(),
                active_ips: req
                    .traffic_report
                    .as_ref()
                    .map(|r| r.active_ips.clone())
                    .unwrap_or_default(),
                active_ip_lists: req
                    .traffic_report
                    .as_ref()
                    .map(|r| r.active_ip_lists.clone())
                    .unwrap_or_default(),
                connected_at: chrono::Utc::now().timestamp(),
            },
        );
    }

    let _ = state
        .db
        .update_node_agent_state(
            &node.id,
            "online",
            Some(&req.hello.agent_version),
            Some(&req.hello.applied_revision),
            None,
            Some(&req.hello.running_kernels),
            Some(&req.hello.installed_kernels),
        )
        .await;

    let mut ack_report_id = None;
    if let Some(rep) = req.traffic_report {
        ack_report_id = Some(rep.report_id);
        for item in rep.items {
            let _ = state.hub.traffic_tx.try_send(TrafficDelta {
                node_id: node.id.clone(),
                inbound_id: item.inbound_id,
                user_tag: item.user_tag,
                up_bytes: item.up_bytes as i64,
                down_bytes: item.down_bytes as i64,
            });
        }
    }

    let sync_config = build_sync_if_needed(
        &state,
        &node.id,
        &req.hello.arch,
        &req.hello.applied_revision,
        &req.hello.running_kernels,
    )
    .await
    .ok()
    .flatten();

    let pending_ops = {
        let mut pending = state.hub.pending_ops.write().await;
        pending.remove(&node.id).unwrap_or_default()
    };

    Json(AgentSyncResponse {
        ack_report_id,
        sync_config,
        pending_ops,
    })
    .into_response()
}

/// Handles `WSS /ws/probe`: routes directly into the in-process embedded Monitor-Probe
/// engine when running in single-service mode, or proxies to external `PANEL_MONITOR_URL`.
pub async fn probe_ws_proxy_handler(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    peer: Option<axum::extract::Extension<ConnectInfo<SocketAddr>>>,
    State(state): State<AppState>,
) -> Response {
    if let Some(hub) = state.embedded_monitor.clone() {
        let addr = peer
            .map(|axum::extract::Extension(ConnectInfo(a))| a)
            .unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], 0)));
        return hub.agent_ws(ws, addr, headers).await;
    }
    let Some(monitor_url) = state.config.monitor_url.clone() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "monitor-probe backend not configured")
            .into_response();
    };
    let forward_header_names = [
        header::AUTHORIZATION,
        header::USER_AGENT,
        HeaderName::from_static("cf-connecting-ip"),
        HeaderName::from_static("x-forwarded-for"),
        HeaderName::from_static("x-real-ip"),
    ];
    let mut forwarded: Vec<(HeaderName, HeaderValue)> = forward_header_names
        .iter()
        .filter_map(|name| {
            headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| HeaderValue::from_str(s).ok())
                .map(|val| (name.clone(), val))
        })
        .collect();
    let has_ip_hdr = forwarded.iter().any(|(n, _)| {
        let s = n.as_str();
        s == "cf-connecting-ip" || s == "x-forwarded-for" || s == "x-real-ip"
    });
    if !has_ip_hdr {
        if let Some(axum::extract::Extension(ConnectInfo(addr))) = peer {
            if let Ok(val) = HeaderValue::from_str(&addr.ip().to_string()) {
                forwarded.push((HeaderName::from_static("x-forwarded-for"), val));
            }
        }
    }

    ws.on_upgrade(move |client_ws| async move {
        let upstream_ws_url = monitor_url
            .trim_end_matches('/')
            .replacen("http://", "ws://", 1)
            .replacen("https://", "wss://", 1)
            + "/api/agent/ws";

        let Ok(mut req) = upstream_ws_url.into_client_request() else {
            return;
        };
        for (name, val) in forwarded {
            req.headers_mut().insert(name, val);
        }
        let Ok((upstream_ws, _)) = tokio_tungstenite::connect_async(req).await else {
            return;
        };

        let (mut c_tx, mut c_rx) = client_ws.split();
        let (mut u_tx, mut u_rx) = upstream_ws.split();

        let c2u = async {
            while let Some(Ok(msg)) = c_rx.next().await {
                let mapped = match msg {
                    AxumWsMsg::Text(t) => TungMsg::Text(t.to_string().into()),
                    AxumWsMsg::Binary(b) => TungMsg::Binary(b),
                    AxumWsMsg::Ping(p) => TungMsg::Ping(p),
                    AxumWsMsg::Pong(p) => TungMsg::Pong(p),
                    AxumWsMsg::Close(_) => break,
                };
                if u_tx.send(mapped).await.is_err() {
                    break;
                }
            }
        };
        let u2c = async {
            while let Some(Ok(msg)) = u_rx.next().await {
                let mapped = match msg {
                    TungMsg::Text(t) => AxumWsMsg::Text(t.to_string().into()),
                    TungMsg::Binary(b) => AxumWsMsg::Binary(b),
                    TungMsg::Ping(p) => AxumWsMsg::Ping(p),
                    TungMsg::Pong(p) => AxumWsMsg::Pong(p),
                    TungMsg::Close(_) => break,
                    _ => continue,
                };
                if c_tx.send(mapped).await.is_err() {
                    break;
                }
            }
        };

        tokio::select! {
            _ = c2u => {}
            _ = u2c => {}
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_sync(rev: &str, kernels: &[&str]) -> SyncConfigPayload {
        let mut configs = BTreeMap::new();
        for k in kernels {
            configs.insert((*k).to_string(), serde_json::json!({}));
        }
        SyncConfigPayload {
            revision: rev.to_string(),
            kernels: vec![],
            configs,
            certificates: vec![],
            forward_rules: vec![],
            sni_mux_rules: vec![],
            stats_endpoints: BTreeMap::new(),
            blocked_user_ips: BTreeMap::new(),
        }
    }

    #[test]
    fn should_push_sync_when_revision_matches_but_kernel_not_running() {
        let cfg = sample_sync("sha256:abc", &["xray"]);
        let empty = BTreeMap::new();
        assert!(should_push_sync(&cfg, "sha256:abc", &empty));

        let mut errored = BTreeMap::new();
        errored.insert("xray".to_string(), "error".to_string());
        assert!(should_push_sync(&cfg, "sha256:abc", &errored));
    }

    #[test]
    fn should_skip_sync_when_revision_matches_and_all_kernels_running() {
        let cfg = sample_sync("sha256:abc", &["xray", "sing-box"]);
        let mut running = BTreeMap::new();
        running.insert("xray".to_string(), "running".to_string());
        running.insert("sing-box".to_string(), "running".to_string());
        assert!(!should_push_sync(&cfg, "sha256:abc", &running));
    }

    #[test]
    fn should_push_sync_when_revision_differs() {
        let cfg = sample_sync("sha256:new", &["xray"]);
        let mut running = BTreeMap::new();
        running.insert("xray".to_string(), "running".to_string());
        assert!(should_push_sync(&cfg, "sha256:old", &running));
    }
}
