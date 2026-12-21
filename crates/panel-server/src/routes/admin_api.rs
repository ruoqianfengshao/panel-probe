use axum::{
    extract::{ConnectInfo, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;

use crate::acme::{generate_reality_keypair, generate_self_signed, issue_acme_dns01, issue_acme_http01};
use crate::auth::{client_ip, extract_cookie, AdminUser, SessionUser, SESSION_COOKIE};
use crate::crypto::{hash_password, random_token, sha256_hex, verify_password};
use crate::db::models::UserSubConfigRow;
use crate::ssrf::fetch_url_bounded_opts;
use crate::subscription::parser::parse_external_content;
use crate::subscription::render::render_subscription;
use crate::subscription::rules::sync_rule_provider;
use crate::AppState;

fn err_json(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({ "error": msg.into() }))).into_response()
}

// ==========================================
// 1. Auth
// ==========================================

#[derive(Deserialize)]
pub struct LoginReq {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub turnstile_token: String,
    #[serde(default)]
    pub totp_code: String,
}

pub async fn login(
    headers: HeaderMap,
    peer: Option<axum::extract::Extension<ConnectInfo<SocketAddr>>>,
    State(state): State<AppState>,
    Json(req): Json<LoginReq>,
) -> Response {
    let ip = client_ip(&headers, peer.as_ref());
    if !state.login_limiter.allow(ip) {
        return err_json(StatusCode::TOO_MANY_REQUESTS, "too many login attempts");
    }

    let captcha_on = state
        .db
        .get_setting("captcha_enabled")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if captcha_on {
        let secret = state
            .db
            .get_setting("turnstile_secret_key")
            .await
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(ToOwned::to_owned))
            .unwrap_or_default();
        if !secret.trim().is_empty() {
            if req.turnstile_token.trim().is_empty() {
                return err_json(StatusCode::BAD_REQUEST, "请先完成 Turnstile 人机验证");
            }
            let verify = state
                .http
                .post("https://challenges.cloudflare.com/turnstile/v0/siteverify")
                .form(&[
                    ("secret", secret.trim()),
                    ("response", req.turnstile_token.trim()),
                ])
                .send()
                .await;
            let ok = match verify {
                Ok(r) if r.status().is_success() => r
                    .json::<Value>()
                    .await
                    .ok()
                    .and_then(|v| v.get("success").and_then(|s| s.as_bool()))
                    .unwrap_or(false),
                _ => false,
            };
            if !ok {
                return err_json(StatusCode::FORBIDDEN, "Turnstile 人机验证未通过");
            }
        }
    }

    let Ok(Some((user, hash))) = state.db.find_user_for_login(&req.username).await else {
        return err_json(StatusCode::UNAUTHORIZED, "invalid credentials");
    };

    let disable_pw = state
        .db
        .get_setting("disable_password_login")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if disable_pw && user.role == "admin" {
        let has_passkey = !state
            .db
            .list_passkeys(&user.id)
            .await
            .unwrap_or_default()
            .is_empty();
        if has_passkey || user.github_id.is_some() {
            return err_json(
                StatusCode::FORBIDDEN,
                "已开启禁止密码登录，请使用 Passkey 或 GitHub 登录",
            );
        }
    }

    if hash.is_empty() || !verify_password(&req.password, &hash) {
        return err_json(StatusCode::UNAUTHORIZED, "invalid credentials");
    }

    if let Ok(Some((true, secret_enc_str))) = state.db.get_user_totp_secret(&user.id).await {
        if req.totp_code.trim().is_empty() {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "请输入 TOTP 两步验证码", "totp_required": true })),
            )
                .into_response();
        }
        let secret_ok = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            secret_enc_str.trim(),
        )
        .ok()
        .and_then(|raw| state.cipher.decrypt_str(&raw).ok())
        .map(|sec| crate::totp::verify_totp_code(&sec, &req.totp_code, None))
        .unwrap_or(false);
        if !secret_ok {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "TOTP 验证码错误或已过期", "totp_required": true })),
            )
                .into_response();
        }
    }
    let uid = user.id.clone();
    let uname = user.username.clone();
    let role = user.role.clone();

    let raw_token = random_token(32);
    let token_hash = sha256_hex(&raw_token);
    let expires_at = Utc::now().timestamp() + 7 * 86400;
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    if let Err(e) = state
        .db
        .create_session(
            uuid::Uuid::new_v4().to_string(),
            uid.clone(),
            token_hash,
            ip.to_string(),
            ua,
            expires_at,
        )
        .await
    {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }

    let _ = state
        .db
        .append_audit_log(&uid, "login", &uname, json!({ "role": role }), &ip.to_string())
        .await;
    if role == "admin" {
        state
            .notifier
            .send_event("login_alert", "info", "Admin Login", format!("Admin '{uname}' logged in from {ip}"));
    }

    let is_https = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        == Some("https");
    let secure_attr = if is_https { "; Secure" } else { "" };
    let cookie = format!(
        "{SESSION_COOKIE}={raw_token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=604800{secure_attr}"
    );

    let mut resp = Json(json!({ "ok": true, "user_id": uid, "username": uname, "role": role })).into_response();
    if let Ok(hv) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, hv);
    }
    resp
}

pub async fn logout(headers: HeaderMap, State(state): State<AppState>) -> Response {
    if let Some(tok) = extract_cookie(&headers, SESSION_COOKIE) {
        let _ = state.db.delete_session(&sha256_hex(&tok)).await;
    }
    let mut resp = Json(json!({ "ok": true })).into_response();
    resp.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static("pp_session=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0"),
    );
    resp
}

pub async fn me(SessionUser(user): SessionUser) -> Json<Value> {
    Json(json!({
        "user_id": user.id,
        "username": user.username,
        "role": user.role,
        "github_id": user.github_id,
        "totp_enabled": user.totp_enabled,
        "sub_token": user.sub_token,
        "sub_alias": user.sub_alias,
    }))
}

#[derive(Deserialize)]
pub struct ChangePasswordReq {
    pub new_password: String,
}

pub async fn change_password(
    headers: HeaderMap,
    SessionUser(user): SessionUser,
    State(state): State<AppState>,
    Json(req): Json<ChangePasswordReq>,
) -> Response {
    if req.new_password.len() < 8 {
        return err_json(StatusCode::BAD_REQUEST, "password must be at least 8 characters");
    }
    let Ok(hash) = hash_password(&req.new_password) else {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "hash failed");
    };
    if let Err(e) = state.db.update_admin_password(&user.id, &hash).await {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }
    let current_hash = extract_cookie(&headers, SESSION_COOKIE).map(|t| sha256_hex(&t));
    let _ = state
        .db
        .delete_user_sessions_except(&user.id, current_hash.as_deref())
        .await;
    Json(json!({ "ok": true })).into_response()
}

// ==========================================
// 2. Dashboard Overview & Probe Bridge
// ==========================================

pub async fn overview(_admin: AdminUser, State(state): State<AppState>) -> Response {
    let nodes = state.db.list_nodes().await.unwrap_or_default();
    let users = state.db.list_users().await.unwrap_or_default();
    let inbounds = state.db.list_inbounds(None).await.unwrap_or_default();
    let forwards = state.db.list_forward_rules(None).await.unwrap_or_default();
    let daily = state.db.get_daily_traffic(30).await.unwrap_or_default();

    let live_sessions = state.hub.sessions.read().await;
    let online_nodes = nodes.iter().filter(|n| n.status == "online" || live_sessions.contains_key(&n.id)).count();

    let total_used_up: i64 = users.iter().map(|u| u.traffic_used_up).sum();
    let total_used_down: i64 = users.iter().map(|u| u.traffic_used_down).sum();
    let active_members = users.iter().filter(|u| u.role == "member" && u.status == "active").count();

    // Aggregate daily stats by date for 30-day chart
    let mut by_date: std::collections::BTreeMap<String, (i64, i64)> = std::collections::BTreeMap::new();
    for d in daily {
        let e = by_date.entry(d.stat_date).or_insert((0, 0));
        e.0 += d.uplink_bytes;
        e.1 += d.downlink_bytes;
    }
    let chart: Vec<Value> = by_date
        .into_iter()
        .map(|(date, (up, down))| json!({ "date": date, "up": up, "down": down }))
        .collect();

    // Optional live monitor-probe nodes summary
    let probe_nodes = fetch_probe_nodes(&state).await;
    let db_size_bytes = std::fs::metadata(&state.config.db_path)
        .map(|m| m.len())
        .unwrap_or(0);

    Json(json!({
        "nodes_total": nodes.len(),
        "nodes_online": online_nodes,
        "inbounds_count": inbounds.len(),
        "forwards_count": forwards.len(),
        "members_active": active_members,
        "members_total": users.iter().filter(|u| u.role == "member").count(),
        "total_used_up": total_used_up,
        "total_used_down": total_used_down,
        "traffic_30d": chart,
        "probe_connected": probe_nodes.is_some(),
        "probe_nodes": probe_nodes.unwrap_or_default(),
        "db_size_bytes": db_size_bytes,
    }))
    .into_response()
}

async fn fetch_probe_nodes(state: &AppState) -> Option<Vec<Value>> {
    let saved_url = state
        .db
        .get_setting("probe_sync_url")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default();
    if saved_url.trim().is_empty() && state.config.monitor_url.is_none() {
        if let Some(hub) = &state.embedded_monitor {
            return hub.list_nodes().ok();
        }
    }
    let (base, password) = crate::prober::resolve_probe_config(state, None, None).await.ok()?;
    crate::prober::fetch_monitor_nodes(state, &base, &password).await.ok()
}

// ==========================================
// 3. Nodes & Kernels
// ==========================================

pub fn paginate_vec<T>(items: Vec<T>, page: Option<usize>, page_size: Option<usize>) -> (Vec<T>, usize, usize, usize) {
    let total = items.len();
    if page.is_none() && page_size.is_none() {
        return (items, total, 1, total.max(1));
    }
    let ps = page_size.unwrap_or(20).clamp(1, 200);
    let max_page = total.div_ceil(ps).max(1);
    let p = page.unwrap_or(1).clamp(1, max_page);
    let start = (p - 1).saturating_mul(ps).min(total);
    let sliced = items.into_iter().skip(start).take(ps).collect();
    (sliced, total, p, ps)
}

pub fn parse_csv_param(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

#[derive(Deserialize, Default)]
pub struct ListPageQuery {
    pub page: Option<usize>,
    pub page_size: Option<usize>,
    pub q: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct StatisticsQuery {
    pub days: Option<i64>,
    pub node_id: Option<String>,
    pub user_id: Option<String>,
}

pub async fn get_statistics(
    Query(q): Query<StatisticsQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let days = q.days.unwrap_or(30).clamp(1, 90);
    match state
        .db
        .get_detailed_statistics(days, q.node_id, q.user_id)
        .await
    {
        Ok(mut data) => {
            let sessions = state.hub.sessions.read().await;
            let mut node_ip_counts: std::collections::HashMap<String, usize> =
                std::collections::HashMap::new();
            let mut tag_unique_ips: std::collections::HashMap<
                String,
                std::collections::HashSet<String>,
            > = std::collections::HashMap::new();
            let mut tag_fallback_counts: std::collections::HashMap<String, usize> =
                std::collections::HashMap::new();
            let mut total_online_ips: usize = 0;

            for (nid, agent) in sessions.iter() {
                let mut node_total = 0usize;
                for (tag, cnt) in &agent.active_ips {
                    let c = (*cnt).max(0) as usize;
                    node_total += c;
                    *tag_fallback_counts.entry(tag.clone()).or_insert(0) += c;
                }
                for (tag, ips) in &agent.active_ip_lists {
                    let entry = tag_unique_ips.entry(tag.clone()).or_default();
                    for ip in ips {
                        entry.insert(ip.clone());
                    }
                }
                node_ip_counts.insert(nid.clone(), node_total);
                total_online_ips += node_total;
            }
            drop(sessions);

            if let Some(summary) = data.get_mut("summary").and_then(|v| v.as_object_mut()) {
                summary.insert("online_ips".into(), json!(total_online_ips));
            }
            if let Some(by_node) = data.get_mut("by_node").and_then(|v| v.as_array_mut()) {
                for row in by_node {
                    if let Some(obj) = row.as_object_mut() {
                        let nid = obj.get("node_id").and_then(|v| v.as_str()).unwrap_or("");
                        let cnt = node_ip_counts.get(nid).copied().unwrap_or(0);
                        obj.insert("online_ips".into(), json!(cnt));
                    }
                }
            }
            if let Some(by_user) = data.get_mut("by_user").and_then(|v| v.as_array_mut()) {
                for row in by_user {
                    if let Some(obj) = row.as_object_mut() {
                        let uid = obj.get("user_id").and_then(|v| v.as_str()).unwrap_or("");
                        let tag = shared_proto::kernel_user_tag(uid);
                        let cnt = tag_unique_ips
                            .get(&tag)
                            .map(|s| s.len())
                            .filter(|c| *c > 0)
                            .unwrap_or_else(|| tag_fallback_counts.get(&tag).copied().unwrap_or(0));
                        obj.insert("online_ips".into(), json!(cnt));
                    }
                }
            }

            Json(data).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

pub async fn list_nodes(
    Query(pq): Query<ListPageQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let Ok(nodes) = state.db.list_nodes().await else {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "db error");
    };
    let sessions = state.hub.sessions.read().await;
    let probe_nodes = fetch_probe_nodes(&state).await;
    let kw = pq.q.as_deref().unwrap_or("").trim().to_lowercase();

    let mut out = Vec::with_capacity(nodes.len());
    for n in nodes {
        if !kw.is_empty() {
            let matched = n.name.to_lowercase().contains(&kw)
                || n.public_host.to_lowercase().contains(&kw)
                || n.region_code.to_lowercase().contains(&kw)
                || n.tags.iter().any(|t| t.to_lowercase().contains(&kw));
            if !matched {
                continue;
            }
        }
        let kernels = state.db.list_node_kernels(&n.id).await.unwrap_or_default();
        let live = sessions.get(&n.id);
        out.push(json!({
            "node": n,
            "kernels": kernels,
            "live": live.map(|l| json!({
                "arch": l.arch,
                "hostname": l.hostname,
                "system_metrics": l.system_metrics,
                "active_ips": l.active_ips,
                "active_ip_lists": l.active_ip_lists,
                "connected_at": l.connected_at,
            }))
        }));
    }

    let (items, total, page, page_size) = paginate_vec(out, pq.page, pq.page_size);
    Json(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
        "probe_nodes": probe_nodes.unwrap_or_default()
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct CreateNodeReq {
    pub name: String,
    #[serde(default)]
    pub region_code: String,
    #[serde(default)]
    pub flag_emoji: String,
    pub public_host: String,
    #[serde(default)]
    pub probe_node_id: Option<String>,
    #[serde(default)]
    pub probe_token: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "default_billing")]
    pub billing_cycle: String,
    #[serde(default)]
    pub price_cents: i64,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub traffic_reset_day: Option<i64>,
    #[serde(default)]
    pub traffic_limit_bytes: i64,
}
fn default_billing() -> String { "monthly".into() }
fn default_currency() -> String { "USD".into() }

fn node_region_fields(req: &CreateNodeReq) -> (String, String) {
    let region_code = crate::regions::normalize_region_code(&req.region_code);
    let derived_flag = crate::regions::flag_emoji(&region_code);
    let flag_emoji = if derived_flag.is_empty() {
        req.flag_emoji.trim().to_string()
    } else {
        derived_flag
    };
    (region_code, flag_emoji)
}

pub async fn create_node(
    admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<CreateNodeReq>,
) -> Response {
    let id = uuid::Uuid::new_v4().to_string();
    let raw_token = random_token(24);
    let token_hash = sha256_hex(&raw_token);

    let mut probe_node_id = req.probe_node_id.clone();
    let mut probe_token = req
        .probe_token
        .clone()
        .filter(|s| !s.trim().is_empty());

    // Auto-provision in internal monitor-probe/monitor if configured and no explicit probe_token passed
    if probe_token.is_none() {
        if let Some((pid, ptok)) = try_auto_provision_probe_node(&state, &req.name).await {
            probe_node_id = Some(pid);
            probe_token = Some(ptok);
        }
    }
    let (region_code, flag_emoji) = node_region_fields(&req);

    match state
        .db
        .create_node(
            id.clone(),
            req.name,
            region_code,
            flag_emoji,
            req.public_host,
            token_hash,
            probe_node_id,
            req.tags,
            req.billing_cycle,
            req.price_cents,
            req.currency,
            req.expires_at,
            req.traffic_reset_day,
        )
        .await
    {
        Ok(mut node) => {
            if req.traffic_limit_bytes > 0 {
                let _ = state
                    .db
                    .update_node_traffic_limit(&id, req.traffic_limit_bytes)
                    .await;
                node.traffic_limit_bytes = req.traffic_limit_bytes;
            }
            let _ = state
                .db
                .append_audit_log(&admin.user_id, "create_node", &id, json!({}), "")
                .await;
            let resolved_url = crate::agent_hub::resolve_public_http_base_url(&state).await;
            let agent_url = if resolved_url.is_empty() {
                "https://YOUR_PANEL_HOST".to_string()
            } else {
                resolved_url
            };
            let probe_arg = probe_token
                .as_ref()
                .map(|t| format!(" --probe-token {t}"))
                .unwrap_or_default();
            let install_cmd = format!(
                "curl -fsSL {agent_url}/install-agent.sh | sudo bash -s -- --server {agent_url} --token {raw_token}{probe_arg}"
            );
            Json(json!({
                "node": node,
                "agent_token": raw_token,
                "probe_token": probe_token,
                "install_command": install_cmd
            }))
            .into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

async fn try_auto_provision_probe_node(
    state: &AppState,
    name: &str,
) -> Option<(String, String)> {
    let saved_url = state
        .db
        .get_setting("probe_sync_url")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default();
    if saved_url.trim().is_empty() && state.config.monitor_url.is_none() {
        if let Some(hub) = &state.embedded_monitor {
            return hub.provision_node(name).ok();
        }
    }

    let base = state.config.monitor_url.as_ref()?.trim_end_matches('/');
    let mon_pass = state
        .db
        .get_setting("monitor_admin_password")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .filter(|s| !s.trim().is_empty())?;

    let cookie = crate::prober::probe_login_cookie(state, base, &mon_pass).await?;

    let create_resp = state
        .http
        .post(format!("{base}/api/nodes"))
        .header(header::COOKIE, &cookie)
        .json(&json!({ "name": name }))
        .send()
        .await
        .ok()?;
    if !create_resp.status().is_success() {
        return None;
    }
    let created: Value = create_resp.json().await.ok()?;
    let pid = created["id"].as_i64()?.to_string();

    let tok_resp = state
        .http
        .get(format!("{base}/api/nodes/{pid}/token"))
        .header(header::COOKIE, &cookie)
        .send()
        .await
        .ok()?;
    let tok_val: Value = tok_resp.json().await.ok()?;
    let ptok = tok_val["token"].as_str()?.to_string();
    Some((pid, ptok))
}

pub async fn update_node(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<CreateNodeReq>,
) -> Response {
    let (region_code, flag_emoji) = node_region_fields(&req);
    match state
        .db
        .update_node(
            &id,
            &req.name,
            &region_code,
            &flag_emoji,
            &req.public_host,
            req.probe_node_id,
            req.tags,
            &req.billing_cycle,
            req.price_cents,
            &req.currency,
            req.expires_at,
            req.traffic_reset_day,
        )
        .await
    {
        Ok(()) => {
            let _ = state
                .db
                .update_node_traffic_limit(&id, req.traffic_limit_bytes)
                .await;
            state.sub_cache.invalidate();
            state.hub.sync_node(&state, &id).await;
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

pub async fn reset_node_traffic(
    Path(id): Path<String>,
    admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    if let Err(e) = state.db.reset_node_traffic(&id).await {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    let _ = state
        .db
        .append_audit_log(&admin.user_id, "reset_node_traffic", &id, json!({}), "")
        .await;
    state.hub.sync_node(&state, &id).await;
    Json(json!({ "ok": true })).into_response()
}

pub async fn rotate_node_token(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let raw_token = random_token(24);
    let hash = sha256_hex(&raw_token);
    if let Err(e) = state.db.rotate_node_token(&id, &hash).await {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    let probe_token = if let Ok(Some(node)) = state.db.get_node(&id).await {
        node.probe_node_id
            .as_deref()
            .and_then(|pid| pid.parse::<i64>().ok())
            .and_then(|pid| {
                state
                    .embedded_monitor
                    .as_ref()
                    .and_then(|hub| hub.node_token(pid).ok().flatten())
            })
    } else {
        None
    };
    let resolved_url = crate::agent_hub::resolve_public_http_base_url(&state).await;
    let agent_url = if resolved_url.is_empty() {
        "https://YOUR_PANEL_HOST".to_string()
    } else {
        resolved_url
    };
    let probe_arg = probe_token
        .as_ref()
        .map(|t| format!(" --probe-token {t}"))
        .unwrap_or_default();
    let install_command = format!(
        "curl -fsSL {agent_url}/install-agent.sh | sudo bash -s -- --server {agent_url} --token {raw_token}{probe_arg}"
    );
    Json(json!({
        "agent_token": raw_token,
        "probe_token": probe_token,
        "install_command": install_command
    }))
    .into_response()
}

pub async fn delete_node(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    if let Err(e) = state.db.delete_node(&id).await {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    state.sub_cache.invalidate();
    Json(json!({ "ok": true })).into_response()
}

pub async fn sync_node_now(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    state.hub.sync_node(&state, &id).await;
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub struct SyncProbeNodesReq {
    #[serde(default)]
    pub probe_url: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub auto_sync: Option<bool>,
    #[serde(default)]
    pub save_settings: bool,
}

pub async fn sync_probe_nodes(
    admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<SyncProbeNodesReq>,
) -> Response {
    if req.save_settings {
        if let Some(u) = &req.probe_url {
            let _ = state
                .db
                .set_setting("probe_sync_url", Value::String(u.trim().to_string()))
                .await;
        }
        if let Some(p) = &req.password {
            if p != crate::backup::SECRET_MASK {
                let _ = state
                    .db
                    .set_setting("probe_sync_password", Value::String(p.trim().to_string()))
                    .await;
            }
        }
        if let Some(auto) = req.auto_sync {
            let _ = state
                .db
                .set_setting("probe_sync_auto", Value::Bool(auto))
                .await;
        }
    }

    match crate::prober::sync_nodes_from_probe(
        &state,
        req.probe_url.as_deref(),
        req.password.as_deref(),
    )
    .await
    {
        Ok(res) => {
            let _ = state
                .db
                .append_audit_log(&admin.user_id, "sync_probe_nodes", "nodes", res.clone(), "")
                .await;
            Json(res).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_GATEWAY, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct NodeOpReq {
    pub op: String,
    #[serde(default)]
    pub params: Value,
}

pub async fn exec_node_op(
    Path(id): Path<String>,
    admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<NodeOpReq>,
) -> Response {
    let _ = state
        .db
        .append_audit_log(&admin.user_id, "node_op", &id, json!({ "op": req.op }), "")
        .await;
    match state.hub.exec_node_op(&id, &req.op, req.params).await {
        Ok(res) => Json(json!(res)).into_response(),
        Err(e) => err_json(StatusCode::BAD_GATEWAY, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct UpdateKernelReq {
    pub kernel_type: String,
    pub desired_version: String,
    pub enabled: bool,
}

pub async fn update_node_kernel(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpdateKernelReq>,
) -> Response {
    if let Err(e) = state
        .db
        .upsert_node_kernel(&id, &req.kernel_type, &req.desired_version, req.enabled)
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    state.hub.sync_node(&state, &id).await;
    Json(json!({ "ok": true })).into_response()
}

// ==========================================
// 4. Certificates & Reality Keypair Tool
// ==========================================

pub async fn list_certificates(
    Query(pq): Query<ListPageQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_certificates().await {
        Ok(mut items) => {
            let kw = pq.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|c| {
                    c.domain.to_lowercase().contains(&kw)
                        || c.provider.to_lowercase().contains(&kw)
                });
            }
            let (paged, total, page, page_size) = paginate_vec(items, pq.page, pq.page_size);
            Json(json!({ "items": paged, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct UpsertCertReq {
    #[serde(default)]
    pub id: Option<String>,
    pub domain: String,
    pub provider: String, // self_signed | custom | cloudflare | alidns
    #[serde(default)]
    pub credentials: Option<Value>,
    #[serde(default)]
    pub cert_pem: String,
    #[serde(default)]
    pub key_pem: String,
    #[serde(default = "default_true")]
    pub auto_renew: bool,
}
fn default_true() -> bool { true }

pub async fn upsert_certificate(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertCertReq>,
) -> Response {
    let existing_id = req.id.clone();
    let id = req.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let existing_cert = if let Some(existing_id) = existing_id.as_deref() {
        state.db.get_certificate_secret(existing_id).await.ok().flatten()
    } else {
        None
    };
    let creds_enc = match req.credentials {
        Some(v) if !v.is_null() => match state.cipher.encrypt_str(&v.to_string()) {
            Ok(b) => Some(b),
            Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
        },
        _ => None,
    };

    let (mut cert_pem, mut key_pem, mut expires_at) = (req.cert_pem, req.key_pem, None);
    let self_signed_needs_issue = match &existing_cert {
        Some(cert) => cert.cert_pem.trim().is_empty() || cert.domain != req.domain,
        None => true,
    };
    if req.provider == "self_signed" && cert_pem.trim().is_empty() && self_signed_needs_issue {
        match generate_self_signed(&req.domain) {
            Ok((c, k, exp)) => {
                cert_pem = c;
                key_pem = k;
                expires_at = Some(exp);
            }
            Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
        }
    }

    let key_enc = if !key_pem.trim().is_empty() {
        match state.cipher.encrypt_str(&key_pem) {
            Ok(b) => Some(b),
            Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
        }
    } else {
        None
    };

    if let Err(e) = state
        .db
        .upsert_certificate(
            id.clone(),
            req.domain,
            req.provider,
            creds_enc,
            cert_pem,
            key_enc,
            expires_at,
            req.auto_renew,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }

    Json(json!({ "ok": true, "id": id })).into_response()
}

pub async fn issue_certificate(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let Ok(Some(cert)) = state.db.get_certificate_secret(&id).await else {
        return err_json(StatusCode::NOT_FOUND, "certificate not found");
    };
    let res = if cert.provider == "self_signed" {
        match generate_self_signed(&cert.domain) {
            Ok((c, k, exp)) => match state.cipher.encrypt_str(&k) {
                Ok(k_enc) => state.db.update_certificate_material(&cert.id, &c, k_enc, exp).await,
                Err(e) => Err(e),
            },
            Err(e) => Err(e),
        }
    } else if cert.provider == "http01" || cert.provider == "http-01" {
        issue_acme_http01(&state.db, &state.cipher, &cert, &state.http01_challenges)
            .await
            .map(|_| ())
    } else {
        issue_acme_dns01(&state.db, &state.cipher, &cert)
            .await
            .map(|_| ())
    };

    match res {
        Ok(()) => {
            state.hub.sync_all_online(&state).await;
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => {
            let msg = format!("{e:#}");
            let _ = state.db.set_certificate_error(&cert.id, &msg).await;
            err_json(StatusCode::BAD_REQUEST, msg)
        }
    }
}

pub async fn delete_certificate(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let _ = state.db.delete_certificate(&id).await;
    Json(json!({ "ok": true })).into_response()
}

pub async fn gen_reality_keypair(_admin: AdminUser) -> Json<Value> {
    Json(json!(generate_reality_keypair()))
}

// ==========================================
// 5. Inbounds, Templates, Outbounds, Forwards
// ==========================================

pub async fn list_inbound_templates(_admin: AdminUser, State(state): State<AppState>) -> Response {
    match state.db.list_inbound_templates().await {
        Ok(items) => Json(json!({ "items": items })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct NodeFilterQuery {
    pub node_id: Option<String>,
    pub page: Option<usize>,
    pub page_size: Option<usize>,
    pub q: Option<String>,
}

pub async fn list_inbounds(
    Query(q): Query<NodeFilterQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_inbounds(q.node_id.as_deref()).await {
        Ok(mut items) => {
            let kw = q.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|i| {
                    i.tag.to_lowercase().contains(&kw)
                        || i.protocol.to_lowercase().contains(&kw)
                        || i.kernel_type.to_lowercase().contains(&kw)
                        || i.listen_port.to_string().contains(&kw)
                });
            }
            let (paged, total, page, page_size) = paginate_vec(items, q.page, q.page_size);
            Json(json!({ "items": paged, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct UpsertInboundReq {
    #[serde(default)]
    pub id: Option<String>,
    pub node_id: String,
    #[serde(default)]
    pub template_id: Option<String>,
    pub tag: String,
    pub kernel_type: String,
    pub protocol: String,
    pub listen_port: i64,
    #[serde(default)]
    pub public_port: Option<i64>,
    #[serde(default)]
    pub cert_id: Option<String>,
    pub settings: Value,
    #[serde(default)]
    pub override_json: Option<Value>,
    #[serde(default = "default_acct")]
    pub accounting_mode: String,
    #[serde(default = "default_mult")]
    pub traffic_multiplier: f64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub hide_direct_in_sub: bool,
}
fn default_acct() -> String { "per_user".into() }
fn default_mult() -> f64 { 1.0 }

fn enrich_inbound_settings(protocol: &str, mut settings: Value) -> Value {
    if protocol == "vless-reality" {
        let needs_keys = settings
            .get("private_key")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().is_empty())
            .unwrap_or(true);
        if needs_keys {
            let kp = generate_reality_keypair();
            if let Some(m) = settings.as_object_mut() {
                m.insert("private_key".into(), Value::String(kp.private_key));
                m.insert("public_key".into(), Value::String(kp.public_key));
                m.entry("short_id").or_insert_with(|| Value::String(kp.short_id));
            }
        }
    }
    if protocol == "ss2022" {
        let needs_srv = settings
            .get("server_password")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().is_empty())
            .unwrap_or(true);
        if needs_srv {
            let method = settings
                .get("method")
                .and_then(|v| v.as_str())
                .unwrap_or("2022-blake3-aes-128-gcm");
            let len = if method.contains("256") || method.contains("chacha20") { 32 } else { 16 };
            let mut buf = vec![0u8; len];
            rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut buf);
            let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &buf);
            if let Some(m) = settings.as_object_mut() {
                m.insert("server_password".into(), Value::String(b64));
            }
        }
    }
    settings
}

pub async fn create_inbound(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertInboundReq>,
) -> Response {
    let id = req.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let settings = enrich_inbound_settings(&req.protocol, req.settings);
    let override_val = req.override_json.unwrap_or_else(|| json!({}));

    if let Err(e) = state
        .db
        .create_inbound(
            id.clone(),
            req.node_id.clone(),
            req.template_id,
            req.tag,
            req.kernel_type,
            req.protocol,
            req.listen_port,
            req.public_port,
            req.cert_id,
            settings,
            override_val,
            req.accounting_mode,
            req.traffic_multiplier,
            req.enabled,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    if let Err(e) = state
        .db
        .set_inbound_hide_direct(&id, req.hide_direct_in_sub)
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }

    state.sub_cache.invalidate();
    state.hub.sync_node(&state, &req.node_id).await;
    if req.enabled {
        let st = state.clone();
        let ob_id = id.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            if let Ok(list) = st.db.list_node_outbounds(None).await {
                if let Some(ob) = list.into_iter().find(|o| o.id == ob_id) {
                    let _ = crate::prober::probe_single_outbound(
                        &st,
                        &ob,
                        "https://cp.cloudflare.com/generate_204",
                        5000,
                    )
                    .await;
                }
            }
        });
    }
    Json(json!({ "ok": true, "id": id })).into_response()
}

#[derive(Deserialize)]
pub struct BatchDeployReq {
    pub template_id: String,
    pub node_ids: Vec<String>,
    #[serde(default)]
    pub port_override: Option<i64>,
    #[serde(default)]
    pub cert_id: Option<String>,
}

pub async fn batch_deploy_inbound(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<BatchDeployReq>,
) -> Response {
    let Ok(templates) = state.db.list_inbound_templates().await else {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "db error");
    };
    let Some(tpl) = templates.into_iter().find(|t| t.id == req.template_id) else {
        return err_json(StatusCode::NOT_FOUND, "template not found");
    };

    let port = req.port_override.unwrap_or(tpl.default_port);
    let mut created_ids = Vec::new();
    for nid in &req.node_ids {
        let id = uuid::Uuid::new_v4().to_string();
        let tag = format!("{}-{}", tpl.protocol, port);
        let settings = enrich_inbound_settings(&tpl.protocol, tpl.settings.clone());
        if state
            .db
            .create_inbound(
                id.clone(),
                nid.clone(),
                Some(tpl.id.clone()),
                tag,
                tpl.kernel_type.clone(),
                tpl.protocol.clone(),
                port,
                None,
                req.cert_id.clone(),
                settings,
                json!({}),
                if tpl.protocol == "snell" { "shared_node".into() } else { "per_user".into() },
                1.0,
                true,
            )
            .await
            .is_ok()
        {
            created_ids.push(id);
            state.hub.sync_node(&state, nid).await;
        }
    }
    state.sub_cache.invalidate();
    Json(json!({ "ok": true, "created_ids": created_ids })).into_response()
}

pub async fn update_inbound(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertInboundReq>,
) -> Response {
    let settings = enrich_inbound_settings(&req.protocol, req.settings);
    let override_val = req.override_json.unwrap_or_else(|| json!({}));
    if let Err(e) = state
        .db
        .update_inbound(
            &id,
            &req.tag,
            req.listen_port,
            req.public_port,
            req.cert_id,
            settings,
            override_val,
            &req.accounting_mode,
            req.traffic_multiplier,
            req.enabled,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    if let Err(e) = state
        .db
        .set_inbound_hide_direct(&id, req.hide_direct_in_sub)
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    state.sub_cache.invalidate();
    state.hub.sync_node(&state, &req.node_id).await;
    Json(json!({ "ok": true })).into_response()
}

pub async fn delete_inbound(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let node_id = state.db.get_inbound(&id).await.ok().flatten().map(|i| i.node_id);
    let _ = state.db.delete_inbound(&id).await;
    state.sub_cache.invalidate();
    if let Some(nid) = node_id {
        state.hub.sync_node(&state, &nid).await;
    }
    Json(json!({ "ok": true })).into_response()
}

pub async fn list_outbounds(
    Query(q): Query<NodeFilterQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_node_outbounds(q.node_id.as_deref()).await {
        Ok(mut items) => {
            let kw = q.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|o| {
                    o.tag.to_lowercase().contains(&kw)
                        || o.outbound_type.to_lowercase().contains(&kw)
                });
            }
            let health_map = state
                .db
                .get_latest_probe_map("outbound")
                .await
                .unwrap_or_default();
            let enriched: Vec<Value> = items
                .into_iter()
                .map(|o| {
                    let h = health_map.get(&o.id).map(|row| {
                        json!({
                            "ok": row.ok,
                            "rtt_ms": row.rtt_ms,
                            "error": row.error,
                            "target": row.target,
                            "checked_at": row.checked_at,
                        })
                    });
                    let mut val = serde_json::to_value(&o).unwrap_or_else(|_| json!({}));
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("health".into(), h.unwrap_or(Value::Null));
                    }
                    val
                })
                .collect();
            let (paged, total, page, page_size) = paginate_vec(enriched, q.page, q.page_size);
            Json(json!({ "items": paged, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct UpsertOutboundReq {
    #[serde(default)]
    pub id: Option<String>,
    pub node_id: String,
    pub tag: String,
    pub outbound_type: String,
    pub settings: Value,
    #[serde(default)]
    pub routing_rules: Option<Value>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

pub async fn upsert_outbound(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertOutboundReq>,
) -> Response {
    let id = req.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    if let Err(e) = state
        .db
        .upsert_node_outbound(
            id.clone(),
            req.node_id.clone(),
            req.tag,
            req.outbound_type,
            req.settings,
            req.routing_rules.unwrap_or_else(|| json!([])),
            req.enabled,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    state.hub.sync_node(&state, &req.node_id).await;
    if req.enabled {
        let st = state.clone();
        let ob_id = id.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            if let Ok(list) = st.db.list_node_outbounds(None).await {
                if let Some(ob) = list.into_iter().find(|o| o.id == ob_id) {
                    let _ = crate::prober::probe_single_outbound(
                        &st,
                        &ob,
                        "https://cp.cloudflare.com/generate_204",
                        5000,
                    )
                    .await;
                }
            }
        });
    }
    Json(json!({ "ok": true, "id": id })).into_response()
}

pub async fn delete_outbound(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let _ = state.db.delete_node_outbound(&id).await;
    state.hub.sync_all_online(&state).await;
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize, Default)]
pub struct TestOutboundReq {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

pub async fn test_outbound(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
    req: Option<Json<TestOutboundReq>>,
) -> Response {
    let outbounds = state.db.list_node_outbounds(None).await.unwrap_or_default();
    let Some(ob) = outbounds.into_iter().find(|o| o.id == id) else {
        return err_json(StatusCode::NOT_FOUND, "outbound not found");
    };
    let body = req.map(|Json(v)| v).unwrap_or_default();
    let url = body
        .url
        .as_deref()
        .map(str::trim)
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .unwrap_or("https://cp.cloudflare.com/generate_204")
        .to_string();
    let timeout_ms = body.timeout_ms.unwrap_or(5000).clamp(1000, 15000);

    let (ok, rtt_ms, output) =
        crate::prober::probe_single_outbound(&state, &ob, &url, timeout_ms).await;
    Json(json!({
        "ok": ok,
        "rtt_ms": rtt_ms,
        "output": output,
    }))
    .into_response()
}

pub async fn list_forwards(
    Query(q): Query<NodeFilterQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_forward_rules(q.node_id.as_deref()).await {
        Ok(mut items) => {
            let kw = q.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|f| {
                    f.name.to_lowercase().contains(&kw)
                        || f.target_host.to_lowercase().contains(&kw)
                        || f.protocol.to_lowercase().contains(&kw)
                        || f.tunnel_mode.to_lowercase().contains(&kw)
                        || f.listen_port.to_string().contains(&kw)
                        || f.target_port.to_string().contains(&kw)
                });
            }
            let (paged, total, page, page_size) = paginate_vec(items, q.page, q.page_size);
            Json(json!({ "items": paged, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct UpsertTunnelReq {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default = "default_tunnel_type")]
    pub tunnel_type: String,
    #[serde(default)]
    pub entry_node_ids: Vec<String>,
    #[serde(default)]
    pub exit_node_ids: Vec<String>,
    #[serde(default = "default_tunnel_mode")]
    pub protocol: String,
    #[serde(default = "default_engine")]
    pub engine: String,
    #[serde(default)]
    pub cert_id: Option<String>,
    #[serde(default)]
    pub sni: String,
    #[serde(default = "default_ws_path")]
    pub ws_path: String,
    #[serde(default = "default_true")]
    pub insecure_skip_verify: bool,
    #[serde(default)]
    pub proxy_protocol: bool,
    #[serde(default = "default_one")]
    pub traffic_multiplier: f64,
    #[serde(default = "default_billing_mode")]
    pub billing_mode: String,
    #[serde(default = "default_port_start")]
    pub port_range_start: i64,
    #[serde(default = "default_port_end")]
    pub port_range_end: i64,
    #[serde(default = "default_blocked_ports")]
    pub blocked_ports: Vec<i64>,
    #[serde(default = "default_true")]
    pub is_public: bool,
    #[serde(default)]
    pub allowed_user_ids: Vec<String>,
    #[serde(default)]
    pub default_speed_limit_mbps: i64,
    #[serde(default = "default_true")]
    pub enabled: bool,
}
fn default_tunnel_type() -> String { "port_forward".into() }
fn default_ws_path() -> String { "/tunnel".into() }
fn default_one() -> f64 { 1.0 }
fn default_billing_mode() -> String { "both".into() }
fn default_port_start() -> i64 { 10000 }
fn default_port_end() -> i64 { 60000 }
fn default_blocked_ports() -> Vec<i64> { vec![22, 80, 443, 3306, 6379] }

pub async fn list_tunnels(
    Query(pq): Query<ListPageQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_tunnels().await {
        Ok(mut items) => {
            let kw = pq.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|t| t.name.to_lowercase().contains(&kw));
            }
            let (paged, total, page, page_size) = paginate_vec(items, pq.page, pq.page_size);
            Json(json!({ "items": paged, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

pub async fn upsert_tunnel(
    admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertTunnelReq>,
) -> Response {
    if req.name.trim().is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "tunnel name is required");
    }
    if req.entry_node_ids.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "at least one entry node is required");
    }
    let tunnel_type = if req.tunnel_type == "tunnel_forward" {
        if req.exit_node_ids.is_empty() {
            return err_json(
                StatusCode::BAD_REQUEST,
                "tunnel_forward requires at least one exit node",
            );
        }
        "tunnel_forward".to_string()
    } else {
        "port_forward".to_string()
    };
    let protocol = if tunnel_type == "tunnel_forward" {
        match req.protocol.as_str() {
            "tls" | "wss" | "ws" | "mtls" => req.protocol.clone(),
            _ => "tls".to_string(),
        }
    } else {
        "direct".to_string()
    };
    let billing_mode = match req.billing_mode.as_str() {
        "down_only" | "up_only" => req.billing_mode.clone(),
        _ => "both".to_string(),
    };
    let lo = req.port_range_start.clamp(1024, 65535);
    let hi = req.port_range_end.clamp(lo, 65535);
    let id = req.id.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let row = crate::db::models::TunnelRow {
        id: id.clone(),
        name: req.name.trim().to_string(),
        tunnel_type,
        entry_node_ids: req.entry_node_ids.clone(),
        exit_node_ids: req.exit_node_ids.clone(),
        protocol,
        engine: if req.engine == "nftables" { "nftables".into() } else { "userspace".into() },
        cert_id: req.cert_id.filter(|s| !s.trim().is_empty()),
        sni: req.sni.trim().to_string(),
        ws_path: if req.ws_path.trim().is_empty() { "/tunnel".into() } else { req.ws_path.trim().to_string() },
        insecure_skip_verify: req.insecure_skip_verify,
        proxy_protocol: req.proxy_protocol,
        traffic_multiplier: if req.traffic_multiplier.is_finite() && req.traffic_multiplier >= 0.0 {
            req.traffic_multiplier
        } else {
            1.0
        },
        billing_mode,
        port_range_start: lo,
        port_range_end: hi,
        blocked_ports: req.blocked_ports,
        is_public: req.is_public,
        allowed_user_ids: if req.is_public { Vec::new() } else { req.allowed_user_ids },
        default_speed_limit_mbps: req.default_speed_limit_mbps.max(0),
        enabled: req.enabled,
        created_at: 0,
    };
    if let Err(e) = state.db.upsert_tunnel(row).await {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    let _ = state
        .db
        .append_audit_log(
            &admin.user_id,
            "upsert_tunnel",
            &id,
            json!({ "name": req.name }),
            "",
        )
        .await;
    state.sub_cache.invalidate();
    state.hub.sync_all_online(&state).await;
    Json(json!({ "ok": true, "id": id })).into_response()
}

pub async fn delete_tunnel(
    Path(id): Path<String>,
    admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let _ = state.db.delete_tunnel(&id).await;
    let _ = state
        .db
        .append_audit_log(&admin.user_id, "delete_tunnel", &id, json!({}), "")
        .await;
    state.sub_cache.invalidate();
    state.hub.sync_all_online(&state).await;
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub struct UpsertForwardReq {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub node_id: String,
    #[serde(default)]
    pub tunnel_id: Option<String>,
    #[serde(default = "default_engine")]
    pub engine: String,
    #[serde(default = "default_proto")]
    pub protocol: String,
    #[serde(default)]
    pub listen_port: i64,
    pub target_host: String,
    pub target_port: i64,
    #[serde(default)]
    pub target_inbound_id: Option<String>,
    #[serde(default = "default_tunnel_mode")]
    pub tunnel_mode: String,
    #[serde(default)]
    pub tunnel_opts: Value,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default = "default_true")]
    pub enabled: bool,
}
fn default_engine() -> String { "userspace".into() }
fn default_proto() -> String { "tcp+udp".into() }
fn default_tunnel_mode() -> String { "direct".into() }

pub async fn upsert_forward(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertForwardReq>,
) -> Response {
    let id = req
        .id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let tunnel_id = req.tunnel_id.filter(|s| !s.trim().is_empty());

    let mut effective_node_id = req.node_id.clone();
    let mut listen_port = req.listen_port;
    let mut exit_port: Option<i64> = None;
    let mut sync_nodes: Vec<String> = Vec::new();

    if let Some(tid) = &tunnel_id {
        let Ok(Some(tunnel)) = state.db.get_tunnel(tid).await else {
            return err_json(StatusCode::BAD_REQUEST, "tunnel not found");
        };
        if tunnel.entry_node_ids.is_empty() {
            return err_json(StatusCode::BAD_REQUEST, "tunnel has no entry nodes");
        }
        if effective_node_id.is_empty() || !tunnel.entry_node_ids.contains(&effective_node_id) {
            effective_node_id = tunnel.entry_node_ids[0].clone();
        }
        if listen_port <= 0 {
            match state
                .db
                .allocate_port_for_nodes(
                    tunnel.entry_node_ids.clone(),
                    tunnel.port_range_start,
                    tunnel.port_range_end,
                    &tunnel.blocked_ports,
                    Some(id.clone()),
                )
                .await
            {
                Ok(Some(p)) => listen_port = p,
                _ => {
                    return err_json(
                        StatusCode::CONFLICT,
                        "no available port in tunnel port range",
                    );
                }
            }
        } else {
            if listen_port < tunnel.port_range_start || listen_port > tunnel.port_range_end {
                return err_json(
                    StatusCode::BAD_REQUEST,
                    format!(
                        "listen_port must be within tunnel range {}..{}",
                        tunnel.port_range_start, tunnel.port_range_end
                    ),
                );
            }
            if tunnel.blocked_ports.contains(&listen_port) {
                return err_json(StatusCode::BAD_REQUEST, "listen_port is blocked by tunnel");
            }
            if let Ok(used) = state
                .db
                .collect_used_ports(tunnel.entry_node_ids.clone(), Some(id.clone()))
                .await
            {
                if used.contains(&listen_port) {
                    return err_json(
                        StatusCode::CONFLICT,
                        "listen_port conflicts with an existing port on entry node(s)",
                    );
                }
            }
        }

        if tunnel.tunnel_type == "tunnel_forward" && !tunnel.exit_node_ids.is_empty() {
            let existing_exit = state
                .db
                .list_forward_rules(None)
                .await
                .unwrap_or_default()
                .into_iter()
                .find(|f| f.id == id)
                .and_then(|f| f.exit_port);
            if let Some(ep) = existing_exit {
                exit_port = Some(ep);
            } else {
                match state
                    .db
                    .allocate_port_for_nodes(
                        tunnel.exit_node_ids.clone(),
                        20000,
                        60000,
                        &tunnel.blocked_ports,
                        Some(id.clone()),
                    )
                    .await
                {
                    Ok(Some(p)) => exit_port = Some(p),
                    _ => {
                        return err_json(
                            StatusCode::CONFLICT,
                            "no available exit port on exit node(s)",
                        );
                    }
                }
            }
        }
        sync_nodes.extend(tunnel.entry_node_ids.clone());
        sync_nodes.extend(tunnel.exit_node_ids.clone());
    } else {
        if effective_node_id.is_empty() {
            return err_json(StatusCode::BAD_REQUEST, "node_id or tunnel_id is required");
        }
        if listen_port <= 0 {
            match state
                .db
                .allocate_port_for_nodes(
                    vec![effective_node_id.clone()],
                    10000,
                    60000,
                    &[22, 80, 443, 3306, 6379],
                    Some(id.clone()),
                )
                .await
            {
                Ok(Some(p)) => listen_port = p,
                _ => return err_json(StatusCode::CONFLICT, "no available port on node"),
            }
        }
        sync_nodes.push(effective_node_id.clone());
    }

    if let Err(e) = state
        .db
        .upsert_forward_rule_with_tunnel(
            id.clone(),
            req.name,
            effective_node_id.clone(),
            None,
            tunnel_id,
            exit_port,
            req.engine,
            req.protocol,
            listen_port,
            req.target_host,
            req.target_port,
            req.target_inbound_id,
            req.tunnel_mode,
            req.tunnel_opts,
            req.sort_order,
            req.enabled,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    state.sub_cache.invalidate();
    let mut synced = std::collections::HashSet::new();
    for nid in sync_nodes {
        if synced.insert(nid.clone()) {
            state.hub.sync_node(&state, &nid).await;
        }
    }
    Json(json!({ "ok": true, "id": id, "listen_port": listen_port, "exit_port": exit_port })).into_response()
}

pub async fn delete_forward(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let mut sync_nodes: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Ok(all) = state.db.list_forward_rules(None).await {
        if let Some(rule) = all.into_iter().find(|r| r.id == id) {
            sync_nodes.insert(rule.node_id);
            if let Some(tid) = rule.tunnel_id {
                if let Ok(Some(t)) = state.db.get_tunnel(&tid).await {
                    sync_nodes.extend(t.entry_node_ids);
                    sync_nodes.extend(t.exit_node_ids);
                }
            }
        }
    }
    let _ = state.db.delete_forward_rule(&id).await;
    state.sub_cache.invalidate();
    if sync_nodes.is_empty() {
        state.hub.sync_all_online(&state).await;
    } else {
        for nid in sync_nodes {
            state.hub.sync_node(&state, &nid).await;
        }
    }
    Json(json!({ "ok": true })).into_response()
}

// ==========================================
// 6. Plans & Users
// ==========================================

pub async fn list_plans(
    Query(pq): Query<ListPageQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_plans().await {
        Ok(mut items) => {
            let kw = pq.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|p| p.name.to_lowercase().contains(&kw));
            }
            let (paged, total, page, page_size) = paginate_vec(items, pq.page, pq.page_size);
            Json(json!({ "items": paged, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

pub async fn list_tags(
    Query(pq): Query<ListPageQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_tags().await {
        Ok(mut items) => {
            let kw = pq.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|t| t.name.to_lowercase().contains(&kw));
            }
            let (paged, total, page, page_size) = paginate_vec(items, pq.page, pq.page_size);
            Json(json!({ "items": paged, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct UpsertTagReq {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
}

pub async fn upsert_tag(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertTagReq>,
) -> Response {
    match state.db.upsert_tag(req.id, req.name).await {
        Ok(tag) => Json(json!({ "ok": true, "tag": tag })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

pub async fn delete_tag(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.delete_tag(&id).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct UpsertPlanReq {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub traffic_limit_bytes: i64,
    #[serde(default)]
    pub reset_day: Option<i64>,
    #[serde(default)]
    pub max_concurrent_ips: i64,
    #[serde(default)]
    pub allowed_tags: Vec<String>,
    #[serde(default)]
    pub allowed_inbound_ids: Vec<String>,
    #[serde(default)]
    pub default_template_id: Option<String>,
    #[serde(default)]
    pub sub_title: String,
    #[serde(default)]
    pub sub_show_userinfo: Option<bool>,
    #[serde(default)]
    pub sub_expire_notice: Option<bool>,
    #[serde(default)]
    pub quota_pools: Option<Vec<crate::db::models::QuotaPoolInput>>,
}

pub async fn upsert_plan(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertPlanReq>,
) -> Response {
    let id = req.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    if let Err(e) = state
        .db
        .upsert_plan(
            id.clone(),
            req.name,
            req.traffic_limit_bytes,
            req.reset_day,
            req.max_concurrent_ips,
            req.allowed_tags,
            req.allowed_inbound_ids,
            req.default_template_id,
            req.sub_title,
            req.sub_show_userinfo,
            req.sub_expire_notice,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    if let Some(pools) = req.quota_pools {
        if let Err(e) = state.db.replace_plan_quota_pools(&id, pools).await {
            return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
        }
    }
    state.sub_cache.invalidate();
    state.hub.sync_all_online(&state).await;
    Json(json!({ "ok": true, "id": id })).into_response()
}

pub async fn delete_plan(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let _ = state.db.delete_plan(&id).await;
    state.sub_cache.invalidate();
    Json(json!({ "ok": true })).into_response()
}

pub async fn list_users(
    Query(pq): Query<ListPageQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_users().await {
        Ok(mut items) => {
            let kw = pq.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|u| {
                    u.username.to_lowercase().contains(&kw)
                        || u.notes.to_lowercase().contains(&kw)
                        || u.sub_group.to_lowercase().contains(&kw)
                        || u.sub_alias.to_lowercase().contains(&kw)
                        || u.sub_tags.iter().any(|t| t.to_lowercase().contains(&kw))
                });
            }
            let (paged, total, page, page_size) = paginate_vec(items, pq.page, pq.page_size);
            let sessions = state.hub.sessions.read().await;
            let mut tag_unique_ips: std::collections::HashMap<
                String,
                std::collections::HashSet<String>,
            > = std::collections::HashMap::new();
            let mut tag_fallback_counts: std::collections::HashMap<String, usize> =
                std::collections::HashMap::new();
            for agent in sessions.values() {
                for (tag, cnt) in &agent.active_ips {
                    *tag_fallback_counts.entry(tag.clone()).or_insert(0) += (*cnt).max(0) as usize;
                }
                for (tag, ips) in &agent.active_ip_lists {
                    let entry = tag_unique_ips.entry(tag.clone()).or_default();
                    for ip in ips {
                        entry.insert(ip.clone());
                    }
                }
            }
            drop(sessions);

            let usage_map = state.db.list_all_user_node_usage().await.unwrap_or_default();
            let plans_map: std::collections::HashMap<String, crate::db::models::PlanRow> = state
                .db
                .list_plans()
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|p| (p.id.clone(), p))
                .collect();

            let enriched: Vec<Value> = paged
                .into_iter()
                .map(|u| {
                    let tag = shared_proto::kernel_user_tag(&u.id);
                    let active_ip_count = tag_unique_ips
                        .get(&tag)
                        .map(|s| s.len())
                        .filter(|c| *c > 0)
                        .unwrap_or_else(|| tag_fallback_counts.get(&tag).copied().unwrap_or(0));
                    let (eff_pools, pool_source) = if !u.quota_pools.is_empty() {
                        (u.quota_pools.as_slice(), "user")
                    } else if let Some(p) = u.plan_id.as_ref().and_then(|pid| plans_map.get(pid)) {
                        (p.quota_pools.as_slice(), "plan")
                    } else {
                        (&[][..], "none")
                    };
                    let pool_usages: Vec<Value> = eff_pools
                        .iter()
                        .map(|pool| {
                            let used: i64 = pool
                                .node_ids
                                .iter()
                                .map(|nid| {
                                    usage_map
                                        .get(&(u.id.clone(), nid.clone()))
                                        .map(|(up, dn)| up + dn)
                                        .unwrap_or(0)
                                })
                                .sum();
                            json!({
                                "id": pool.id,
                                "name": pool.name,
                                "node_ids": pool.node_ids,
                                "used_bytes": used,
                                "traffic_limit_bytes": pool.traffic_limit_bytes,
                                "exhausted": pool.traffic_limit_bytes > 0 && used >= pool.traffic_limit_bytes,
                                "source": pool_source,
                            })
                        })
                        .collect();
                    let mut v = json!(u);
                    if let Some(obj) = v.as_object_mut() {
                        obj.insert("active_ip_count".into(), json!(active_ip_count));
                        if !pool_usages.is_empty() {
                            obj.insert("quota_pool_usages".into(), Value::Array(pool_usages));
                        }
                    }
                    v
                })
                .collect();
            Json(json!({ "items": enriched, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct CreateMemberReq {
    pub username: String,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub plan_id: Option<String>,
    #[serde(default = "default_true")]
    pub sub_enabled: bool,
    #[serde(default)]
    pub traffic_limit_bytes: Option<i64>,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub max_concurrent_ips: Option<i64>,
    #[serde(default)]
    pub max_pull_ips: Option<i64>,
    #[serde(default)]
    pub forward_limit_bytes: Option<i64>,
    #[serde(default)]
    pub max_forward_rules: Option<i64>,
    #[serde(default)]
    pub sub_group: Option<String>,
    #[serde(default)]
    pub sub_tags: Option<Vec<String>>,
    #[serde(default)]
    pub sub_alias: Option<String>,
    #[serde(default)]
    pub speed_limit_mbps: Option<i64>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub quota_pools: Option<Vec<crate::db::models::QuotaPoolInput>>,
}

pub async fn create_user(
    admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<CreateMemberReq>,
) -> Response {
    let id = uuid::Uuid::new_v4().to_string();
    let proxy_uuid = uuid::Uuid::new_v4().to_string();
    let proxy_pw = random_token(18);
    let sub_token = random_token(24);

    if let Err(e) = state
        .db
        .create_member(
            id.clone(),
            req.username.clone(),
            req.plan_id,
            proxy_uuid,
            proxy_pw,
            sub_token.clone(),
            req.sub_enabled,
            req.traffic_limit_bytes,
            req.expires_at,
            req.max_concurrent_ips,
            req.notes,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }

    if let Some(pw) = req.password.as_deref().filter(|s| s.len() >= 6) {
        if let Ok(pw_hash) = hash_password(pw) {
            let _ = state.db.update_admin_password(&id, &pw_hash).await;
        }
    }
    let _ = state
        .db
        .update_member_extended(
            &id,
            req.sub_group,
            req.sub_tags,
            None,
            None,
            req.max_pull_ips,
            req.forward_limit_bytes.map(Some),
            req.max_forward_rules,
            None,
        )
        .await;
    if req.sub_alias.is_some() || req.speed_limit_mbps.is_some() {
        let _ = state
            .db
            .update_user_alias_and_speed(
                &id,
                req.sub_alias.unwrap_or_default(),
                req.speed_limit_mbps.unwrap_or(0),
            )
            .await;
    }
    if let Some(pools) = req.quota_pools {
        let _ = state.db.replace_user_quota_pools(&id, pools).await;
    }

    let _ = state
        .db
        .append_audit_log(&admin.user_id, "create_user", &req.username, json!({}), "")
        .await;
    state.sub_cache.invalidate();
    state.hub.sync_all_online(&state).await;
    Json(json!({ "ok": true, "id": id, "sub_token": sub_token })).into_response()
}

#[derive(Deserialize)]
pub struct UpdateMemberReq {
    #[serde(default)]
    pub plan_id: Option<String>,
    #[serde(default = "default_true")]
    pub sub_enabled: bool,
    #[serde(default)]
    pub sub_open_until: Option<i64>,
    #[serde(default)]
    pub traffic_limit_bytes: Option<i64>,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub max_concurrent_ips: Option<i64>,
    #[serde(default = "default_active")]
    pub status: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub sub_alias: Option<String>,
    #[serde(default)]
    pub speed_limit_mbps: Option<i64>,
    #[serde(default)]
    pub tg_chat_id: Option<String>,
    #[serde(default)]
    pub quota_pools: Option<Vec<crate::db::models::QuotaPoolInput>>,
}
fn default_active() -> String { "active".into() }

pub async fn update_user(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpdateMemberReq>,
) -> Response {
    if let Err(e) = state
        .db
        .update_member(
            &id,
            req.plan_id,
            req.sub_enabled,
            req.sub_open_until,
            req.traffic_limit_bytes,
            req.expires_at,
            req.max_concurrent_ips,
            &req.status,
            &req.notes,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    if req.sub_alias.is_some() || req.speed_limit_mbps.is_some() {
        let cur = state.db.get_user(&id).await.ok().flatten();
        let alias = req
            .sub_alias
            .unwrap_or_else(|| cur.as_ref().map(|u| u.sub_alias.clone()).unwrap_or_default());
        let speed = req
            .speed_limit_mbps
            .unwrap_or_else(|| cur.as_ref().map(|u| u.speed_limit_mbps).unwrap_or(0));
        if let Err(e) = state.db.update_user_alias_and_speed(&id, alias, speed).await {
            return err_json(StatusCode::BAD_REQUEST, format!("alias conflict or invalid: {e:#}"));
        }
    }
    if let Some(tg) = req.tg_chat_id {
        let _ = state.db.update_user_tg_chat_id(&id, &tg).await;
    }
    if let Some(pools) = req.quota_pools {
        if let Err(e) = state.db.replace_user_quota_pools(&id, pools).await {
            return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
        }
    }
    state.sub_cache.invalidate();
    state.hub.sync_all_online(&state).await;
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub struct TimedSubReq {
    pub minutes: i64,
}

pub async fn open_timed_sub(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<TimedSubReq>,
) -> Response {
    let Ok(Some(u)) = state.db.get_user(&id).await else {
        return err_json(StatusCode::NOT_FOUND, "user not found");
    };
    let until = Utc::now().timestamp() + req.minutes.clamp(1, 1440) * 60;
    if let Err(e) = state
        .db
        .update_member(
            &id,
            u.plan_id,
            u.sub_enabled,
            Some(until),
            u.traffic_limit_bytes,
            u.expires_at,
            u.max_concurrent_ips,
            &u.status,
            &u.notes,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    Json(json!({ "ok": true, "sub_open_until": until })).into_response()
}

pub async fn reset_user_creds(
    Path(id): Path<String>,
    admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let new_uuid = uuid::Uuid::new_v4().to_string();
    let new_pw = random_token(18);
    let new_sub = random_token(24);
    if let Err(e) = state
        .db
        .reset_user_credentials(&id, &new_uuid, &new_pw, &new_sub)
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    let _ = state
        .db
        .append_audit_log(&admin.user_id, "reset_creds", &id, json!({}), "")
        .await;
    state.sub_cache.invalidate();
    state.hub.sync_all_online(&state).await;
    Json(json!({ "ok": true, "sub_token": new_sub })).into_response()
}

pub async fn reset_user_traffic(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    if let Err(e) = state.db.reset_user_traffic(&id).await {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    state.sub_cache.invalidate();
    state.hub.sync_all_online(&state).await;
    Json(json!({ "ok": true })).into_response()
}

pub async fn delete_user(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let _ = state.db.delete_user(&id).await;
    state.sub_cache.invalidate();
    state.hub.sync_all_online(&state).await;
    Json(json!({ "ok": true })).into_response()
}

// ==========================================
// 7. Subscriptions, External Sources, Rules
// ==========================================

pub async fn list_external_sources(
    Query(pq): Query<ListPageQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_external_sources().await {
        Ok(mut items) => {
            let kw = pq.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|s| {
                    s.name.to_lowercase().contains(&kw)
                        || s.source_type.to_lowercase().contains(&kw)
                        || s.source_url.to_lowercase().contains(&kw)
                });
            }
            let (paged, total, page, page_size) = paginate_vec(items, pq.page, pq.page_size);
            Json(json!({ "items": paged, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct UpsertExtSourceReq {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub source_type: String,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub manual_content: String,
    #[serde(default = "default_interval")]
    pub update_interval_min: i64,
    #[serde(default)]
    pub name_prefix: String,
    #[serde(default)]
    pub include_regex: String,
    #[serde(default)]
    pub exclude_regex: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}
fn default_interval() -> i64 { 360 }

pub async fn upsert_external_source(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertExtSourceReq>,
) -> Response {
    let id = req.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    if let Err(e) = state
        .db
        .upsert_external_source(
            id.clone(),
            req.name,
            req.source_type.clone(),
            req.source_url,
            req.manual_content.clone(),
            req.update_interval_min,
            req.name_prefix,
            req.include_regex,
            req.exclude_regex,
            req.enabled,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    if req.source_type == "manual_links" {
        let parsed = parse_external_content(&req.manual_content);
        let _ = state
            .db
            .update_external_source_cache(&id, json!(parsed), "")
            .await;
    }
    state.sub_cache.invalidate();
    Json(json!({ "ok": true, "id": id })).into_response()
}

pub async fn sync_external_source(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let Ok(Some(src)) = state.db.get_external_source(&id).await else {
        return err_json(StatusCode::NOT_FOUND, "external source not found");
    };
    let parsed = if src.source_type == "manual_links" {
        parse_external_content(&src.manual_content)
    } else {
        let allow_local = state
            .db
            .get_setting("fetch_allow_local")
            .await
            .ok()
            .flatten()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        match fetch_url_bounded_opts(&src.source_url, 5 * 1024 * 1024, 20, "clash-verge/v2.0.0", allow_local).await {
            Ok((bytes, _)) => {
                let text = String::from_utf8_lossy(&bytes);
                parse_external_content(&text)
            }
            Err(e) => {
                let msg = format!("{e:#}");
                let _ = state
                    .db
                    .update_external_source_cache(&id, src.cached_nodes, &msg)
                    .await;
                return err_json(StatusCode::BAD_GATEWAY, msg);
            }
        }
    };
    let count = parsed.len();
    let _ = state
        .db
        .update_external_source_cache(&id, json!(parsed), "")
        .await;
    state.sub_cache.invalidate();
    Json(json!({ "ok": true, "node_count": count })).into_response()
}

pub async fn delete_external_source(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let _ = state.db.delete_external_source(&id).await;
    state.sub_cache.invalidate();
    Json(json!({ "ok": true })).into_response()
}

pub async fn list_rule_providers(
    Query(pq): Query<ListPageQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_rule_providers().await {
        Ok(mut items) => {
            let kw = pq.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|r| {
                    r.name.to_lowercase().contains(&kw)
                        || r.behavior.to_lowercase().contains(&kw)
                        || r.upstream_url.to_lowercase().contains(&kw)
                });
            }
            let (paged, total, page, page_size) = paginate_vec(items, pq.page, pq.page_size);
            Json(json!({ "items": paged, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct UpsertRuleProviderReq {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default = "default_yaml")]
    pub format: String,
    #[serde(default = "default_classical")]
    pub behavior: String,
    pub upstream_url: String,
    #[serde(default = "default_true")]
    pub use_gh_proxy: bool,
}
fn default_yaml() -> String { "yaml".into() }
fn default_classical() -> String { "classical".into() }

pub async fn upsert_rule_provider(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertRuleProviderReq>,
) -> Response {
    let id = req.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    if let Err(e) = state
        .db
        .upsert_rule_provider(
            id.clone(),
            req.name,
            req.format,
            req.behavior,
            req.upstream_url,
            req.use_gh_proxy,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    state.sub_cache.invalidate();
    Json(json!({ "ok": true, "id": id })).into_response()
}

pub async fn sync_rule_provider_now(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let Ok(Some(rp)) = state.db.get_rule_provider(&id).await else {
        return err_json(StatusCode::NOT_FOUND, "rule provider not found");
    };
    match sync_rule_provider(&state.db, &state.config.data_dir, &rp).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => err_json(StatusCode::BAD_GATEWAY, format!("{e:#}")),
    }
}

pub async fn delete_rule_provider(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let _ = state.db.delete_rule_provider(&id).await;
    state.sub_cache.invalidate();
    Json(json!({ "ok": true })).into_response()
}

pub async fn list_sub_templates(
    Query(pq): Query<ListPageQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_sub_templates().await {
        Ok(mut items) => {
            let kw = pq.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|t| {
                    t.name.to_lowercase().contains(&kw)
                        || t.target_client.to_lowercase().contains(&kw)
                });
            }
            let (paged, total, page, page_size) = paginate_vec(items, pq.page, pq.page_size);
            Json(json!({ "items": paged, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct UpsertSubTemplateReq {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub target_client: String,
    pub template_body: String,
    pub proxy_groups: Value,
    #[serde(default)]
    pub rename_rules: Option<Value>,
    #[serde(default)]
    pub is_default: bool,
}

pub async fn upsert_sub_template(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertSubTemplateReq>,
) -> Response {
    let id = req.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    if let Err(e) = state
        .db
        .upsert_sub_template(
            id.clone(),
            req.name,
            req.target_client,
            req.template_body,
            req.proxy_groups,
            req.rename_rules.unwrap_or_else(|| json!([])),
            req.is_default,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    state.sub_cache.invalidate();
    Json(json!({ "ok": true, "id": id })).into_response()
}

pub async fn delete_sub_template(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let _ = state.db.delete_sub_template(&id).await;
    state.sub_cache.invalidate();
    Json(json!({ "ok": true })).into_response()
}

pub async fn get_user_sub_config(
    Path(user_id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.get_user_sub_config(&user_id).await {
        Ok(cfg) => Json(json!(cfg)).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

pub async fn put_user_sub_config(
    Path(user_id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(mut cfg): Json<UserSubConfigRow>,
) -> Response {
    cfg.user_id = user_id;
    if let Err(e) = state.db.upsert_user_sub_config(cfg).await {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    state.sub_cache.invalidate();
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub struct PreviewSubQuery {
    pub user_id: String,
    pub client: String,
}

pub async fn preview_subscription(
    Query(q): Query<PreviewSubQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let Ok(Some(user)) = state.db.get_user(&q.user_id).await else {
        return err_json(StatusCode::NOT_FOUND, "user not found");
    };
    let Ok((nodes, tpl_id)) = crate::subscription::build_user_nodes(&state.db, &user).await else {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "build nodes error");
    };
    let templates = state.db.list_sub_templates().await.unwrap_or_default();
    let rule_providers = state.db.list_rule_providers().await.unwrap_or_default();
    let tpl = tpl_id
        .and_then(|id| templates.iter().find(|t| t.id == id && t.target_client == q.client))
        .or_else(|| templates.iter().find(|t| t.target_client == q.client && t.is_default));
    let base_url = state
        .db
        .get_setting("sub_base_url")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default();
    let (rendered, _) = render_subscription(&q.client, &nodes, tpl, &rule_providers, &base_url);
    Json(json!({ "node_count": nodes.len(), "content": rendered })).into_response()
}

// ==========================================
// 8. Settings, Alerts, Audit Logs
// ==========================================

pub async fn get_settings(_admin: AdminUser, State(state): State<AppState>) -> Response {
    match state.db.get_all_settings().await {
        Ok(mut map) => {
            map.remove("acme_account_enc");
            map.remove("gist_passphrase");
            for key in crate::backup::MASKED_SETTING_KEYS {
                if map
                    .get(*key)
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.is_empty())
                {
                    map.insert(
                        (*key).to_string(),
                        Value::String(crate::backup::SECRET_MASK.to_string()),
                    );
                }
            }
            Json(Value::Object(map)).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

pub async fn put_settings(
    admin: AdminUser,
    State(state): State<AppState>,
    Json(body): Json<HashMap<String, Value>>,
) -> Response {
    for (k, v) in body {
        if k == "acme_account_enc" || k == "gist_passphrase" {
            continue;
        }
        if crate::backup::MASKED_SETTING_KEYS.contains(&k.as_str())
            && v.as_str() == Some(crate::backup::SECRET_MASK)
        {
            continue;
        }
        let _ = state.db.set_setting(&k, v).await;
    }
    let _ = state
        .db
        .append_audit_log(&admin.user_id, "update_settings", "system_settings", json!({}), "")
        .await;
    state.sub_cache.invalidate();
    Json(json!({ "ok": true })).into_response()
}

pub async fn test_notify(_admin: AdminUser, State(state): State<AppState>) -> Response {
    state.notifier.send_event(
        "test",
        "info",
        "Panel-Probe Test Alert",
        "Telegram / Webhook notification pipeline is working.",
    );
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize, Default)]
pub struct AuditLogsQuery {
    pub page: Option<usize>,
    pub page_size: Option<usize>,
    pub q: Option<String>,
    pub actions: Option<String>,
    pub actors: Option<String>,
}

pub async fn list_audit_logs(
    Query(aq): Query<AuditLogsQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let actions = parse_csv_param(aq.actions.as_deref());
    let actors = parse_csv_param(aq.actors.as_deref());
    let kw = aq.q.unwrap_or_default();
    let page = aq.page.unwrap_or(1).max(1);
    let page_size = aq.page_size.unwrap_or(20).clamp(1, 200);
    match state
        .db
        .query_audit_logs(actions, actors, kw, page, page_size)
        .await
    {
        Ok((items, total, available_actions, available_actors)) => Json(json!({
            "items": items,
            "total": total,
            "page": page,
            "page_size": page_size,
            "available_actions": available_actions,
            "available_actors": available_actors,
        }))
        .into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

pub async fn download_db_backup(admin: AdminUser, State(state): State<AppState>) -> Response {
    let tmp = state
        .config
        .data_dir
        .join(format!("admin-backup-{}.db", uuid::Uuid::new_v4()));
    if let Err(e) = state.db.create_hot_backup(tmp.clone()).await {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }
    let bytes = match tokio::fs::read(&tmp).await {
        Ok(b) => b,
        Err(e) => {
            let _ = tokio::fs::remove_file(&tmp).await;
            return err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
        }
    };
    let _ = tokio::fs::remove_file(&tmp).await;
    let _ = state
        .db
        .append_audit_log(&admin.user_id, "download_backup", "panel.db", json!({}), "")
        .await;

    (
        [
            (header::CONTENT_TYPE, "application/octet-stream"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"panel-probe-backup.db\"",
            ),
        ],
        bytes,
    )
        .into_response()
}

// ==========================================
// 11. Embedded Monitor-Probe Status & Themes
// ==========================================

fn require_embedded_monitor(
    state: &AppState,
) -> Result<&std::sync::Arc<monitor_embed::EmbeddedMonitor>, Response> {
    state.embedded_monitor.as_ref().ok_or_else(|| {
        err_json(
            StatusCode::SERVICE_UNAVAILABLE,
            "当前运行在外部探针代理模式（PANEL_MONITOR_URL），未启用内置探针引擎",
        )
    })
}

pub async fn probe_settings(_admin: AdminUser, State(state): State<AppState>) -> Response {
    let Ok(hub) = require_embedded_monitor(&state) else {
        return Json(json!({ "embedded": false })).into_response();
    };
    let mut val = hub.settings_json();
    if let Some(obj) = val.as_object_mut() {
        obj.insert("embedded".into(), json!(true));
    }
    Json(val).into_response()
}

pub async fn update_probe_settings(
    admin: AdminUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let hub = match require_embedded_monitor(&state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    // Accept both boolean `public_page` and upstream `"on"`/`"off"` strings for ergonomics
    let mut normalized = body;
    if let Some(obj) = normalized.as_object_mut() {
        if let Some(pp) = obj.get("public_page").and_then(|v| v.as_bool()) {
            obj.insert("public_page".into(), json!(if pp { "on" } else { "off" }));
        }
        if let Some(rd) = obj.get("retention_days").and_then(|v| v.as_i64()) {
            obj.insert("retention_days".into(), json!(rd.to_string()));
        }
    }
    let resp = hub.save_settings(headers, normalized).await;
    if resp.status().is_success() {
        let _ = state
            .db
            .append_audit_log(&admin.user_id, "update_probe_settings", "monitor.db", json!({}), "")
            .await;
    }
    resp
}

pub async fn probe_themes(_admin: AdminUser, State(state): State<AppState>) -> Response {
    let hub = match require_embedded_monitor(&state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    match hub.list_themes() {
        Ok(themes) => Json(json!({ "themes": themes })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

pub async fn probe_theme_preview(
    _admin: AdminUser,
    Path(short): Path<String>,
    State(state): State<AppState>,
) -> Response {
    let hub = match require_embedded_monitor(&state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    hub.theme_preview(&short).await
}

pub async fn probe_theme_config(
    _admin: AdminUser,
    Path(short): Path<String>,
    State(state): State<AppState>,
) -> Response {
    let hub = match require_embedded_monitor(&state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    match hub.theme_config(&short) {
        Ok(cfg) => Json(cfg).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

pub async fn save_probe_theme_config(
    admin: AdminUser,
    Path(short): Path<String>,
    State(state): State<AppState>,
    Json(values): Json<serde_json::Map<String, Value>>,
) -> Response {
    let hub = match require_embedded_monitor(&state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    let resp = hub.save_theme_config(&short, values).await;
    if resp.status().is_success() {
        let _ = state
            .db
            .append_audit_log(&admin.user_id, "save_probe_theme_config", &short, json!({}), "")
            .await;
    }
    resp
}

#[derive(Deserialize)]
pub struct InstallThemeReq {
    pub url: String,
}

pub async fn probe_install_theme(
    admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<InstallThemeReq>,
) -> Response {
    let hub = match require_embedded_monitor(&state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    let resp = hub.install_theme(&req.url).await;
    if resp.status().is_success() {
        let _ = state
            .db
            .append_audit_log(&admin.user_id, "install_probe_theme", &req.url, json!({}), "")
            .await;
    }
    resp
}

pub async fn probe_update_theme(
    admin: AdminUser,
    Path(short): Path<String>,
    State(state): State<AppState>,
) -> Response {
    let hub = match require_embedded_monitor(&state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    let resp = hub.update_theme(&short).await;
    if resp.status().is_success() {
        let _ = state
            .db
            .append_audit_log(&admin.user_id, "update_probe_theme", &short, json!({}), "")
            .await;
    }
    resp
}

pub async fn probe_delete_theme(
    admin: AdminUser,
    Path(short): Path<String>,
    State(state): State<AppState>,
) -> Response {
    let hub = match require_embedded_monitor(&state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    let resp = hub.delete_theme(&short).await;
    if resp.status().is_success() {
        let _ = state
            .db
            .append_audit_log(&admin.user_id, "delete_probe_theme", &short, json!({}), "")
            .await;
    }
    resp
}

pub async fn probe_upload_theme(
    admin: AdminUser,
    State(state): State<AppState>,
    body: axum::body::Bytes,
) -> Response {
    let hub = match require_embedded_monitor(&state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    match hub.upload_theme_archive(body.to_vec()).await {
        Ok(theme) => {
            let _ = state
                .db
                .append_audit_log(&admin.user_id, "upload_probe_theme", &theme.short, json!({}), "")
                .await;
            Json(json!({ "theme": theme })).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}
