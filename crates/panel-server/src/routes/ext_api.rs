use axum::{
    extract::{ConnectInfo, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use base64::engine::general_purpose::{STANDARD as B64_STD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use chrono::Utc;
use hmac::{Hmac, Mac};
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::Sha256;
use std::net::SocketAddr;

use crate::auth::{client_ip, extract_cookie, AdminUser, SessionUser, SESSION_COOKIE};
use crate::backup::{
    export_json_backup, import_json_backup, push_gist_backup, restore_gist_backup, SECRET_MASK,
};
use crate::crypto::{random_token, sha256_hex};
use crate::prober::{probe_external_source, probe_node_services};
use crate::ssrf::{fetch_url_bounded_opts, validate_external_url};
use crate::subscription::parser::{sanitize_node_name, ProxyNode};
use crate::subscription::render::node_to_share_uri;
use crate::subscription::build_user_nodes;
use crate::totp::{build_otpauth_uri, generate_totp_secret, verify_totp_code};
use crate::webauthn::{parse_registration_attestation, verify_login_assertion};
use crate::AppState;
use shared_proto::kernel_user_tag;

fn err_json(code: StatusCode, msg: impl Into<String>) -> Response {
    (code, Json(json!({ "error": msg.into() }))).into_response()
}

fn issue_session_cookie_header(headers: &HeaderMap, raw_token: &str) -> Option<HeaderValue> {
    let is_https = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        == Some("https");
    let secure_attr = if is_https { "; Secure" } else { "" };
    let cookie = format!(
        "{SESSION_COOKIE}={raw_token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=604800{secure_attr}"
    );
    HeaderValue::from_str(&cookie).ok()
}

fn resolve_rp_id(headers: &HeaderMap) -> String {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost");
    host.split(':').next().unwrap_or("localhost").to_string()
}

async fn create_user_session(
    state: &AppState,
    user_id: &str,
    headers: &HeaderMap,
    peer: Option<&axum::extract::Extension<ConnectInfo<SocketAddr>>>,
) -> anyhow::Result<String> {
    let raw_token = random_token(32);
    let token_hash = sha256_hex(&raw_token);
    let expires_at = Utc::now().timestamp() + 7 * 86400;
    let ip = client_ip(headers, peer).to_string();
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    state
        .db
        .create_session(
            uuid::Uuid::new_v4().to_string(),
            user_id.to_string(),
            token_hash,
            ip,
            ua,
            expires_at,
        )
        .await?;
    Ok(raw_token)
}

// ==========================================
// Passkey (WebAuthn ES256 P-256)
// ==========================================

pub async fn list_passkeys(SessionUser(user): SessionUser, State(state): State<AppState>) -> Response {
    match state.db.list_passkeys(&user.id).await {
        Ok(items) => Json(json!({ "items": items })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

pub async fn delete_passkey(
    Path(id): Path<String>,
    SessionUser(user): SessionUser,
    State(state): State<AppState>,
) -> Response {
    let _ = state.db.delete_passkey(&id, &user.id).await;
    Json(json!({ "ok": true })).into_response()
}

pub async fn passkey_register_options(
    SessionUser(user): SessionUser,
    headers: HeaderMap,
    State(state): State<AppState>,
) -> Response {
    let rp_id = resolve_rp_id(&headers);
    let challenge = state.webauthn.issue_challenge(Some(user.id.clone()), rp_id.clone());
    let existing = state.db.list_passkeys(&user.id).await.unwrap_or_default();
    let exclude: Vec<Value> = existing
        .into_iter()
        .map(|k| json!({ "type": "public-key", "id": k.credential_id }))
        .collect();

    Json(json!({
        "challenge": challenge,
        "rp": { "name": "Panel-Probe", "id": rp_id },
        "user": {
            "id": URL_SAFE_NO_PAD.encode(user.id.as_bytes()),
            "name": user.username,
            "displayName": user.username,
        },
        "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }],
        "timeout": 60000,
        "attestation": "none",
        "excludeCredentials": exclude,
        "authenticatorSelection": {
            "residentKey": "preferred",
            "userVerification": "preferred"
        }
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct PasskeyRegVerifyReq {
    pub challenge: String,
    pub attestation_object: String,
    pub client_data_json: String,
    #[serde(default = "default_pk_label")]
    pub label: String,
}
fn default_pk_label() -> String { "Passkey".into() }

pub async fn passkey_register_verify(
    SessionUser(user): SessionUser,
    State(state): State<AppState>,
    Json(req): Json<PasskeyRegVerifyReq>,
) -> Response {
    let Some(pending) = state.webauthn.take_challenge(&req.challenge) else {
        return err_json(StatusCode::BAD_REQUEST, "challenge expired or invalid");
    };
    if pending.user_id.as_deref() != Some(user.id.as_str()) {
        return err_json(StatusCode::FORBIDDEN, "challenge owner mismatch");
    }
    let (cred_id, px, py) = match parse_registration_attestation(
        &req.attestation_object,
        &req.client_data_json,
        &req.challenge,
    ) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
    };
    let id = uuid::Uuid::new_v4().to_string();
    if let Err(e) = state
        .db
        .create_passkey(id.clone(), user.id, cred_id, px, py, req.label)
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    Json(json!({ "ok": true, "id": id })).into_response()
}

pub async fn passkey_login_options(headers: HeaderMap, State(state): State<AppState>) -> Response {
    let rp_id = resolve_rp_id(&headers);
    let challenge = state.webauthn.issue_challenge(None, rp_id.clone());
    Json(json!({
        "challenge": challenge,
        "rpId": rp_id,
        "timeout": 60000,
        "userVerification": "preferred"
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct PasskeyLoginVerifyReq {
    pub challenge: String,
    pub credential_id: String,
    pub authenticator_data: String,
    pub client_data_json: String,
    pub signature: String,
}

pub async fn passkey_login_verify(
    headers: HeaderMap,
    peer: Option<axum::extract::Extension<ConnectInfo<SocketAddr>>>,
    State(state): State<AppState>,
    Json(req): Json<PasskeyLoginVerifyReq>,
) -> Response {
    let ip = client_ip(&headers, peer.as_ref());
    if !state.login_limiter.allow(ip) {
        return err_json(StatusCode::TOO_MANY_REQUESTS, "too many login attempts");
    }
    if state.webauthn.take_challenge(&req.challenge).is_none() {
        return err_json(StatusCode::BAD_REQUEST, "challenge expired or invalid");
    }
    let Ok(Some((pk, user))) = state.db.get_passkey_by_credential_id(&req.credential_id).await else {
        return err_json(StatusCode::UNAUTHORIZED, "unknown passkey credential");
    };
    if user.status == "disabled" {
        return err_json(StatusCode::FORBIDDEN, "account is disabled");
    }
    let new_cnt = match verify_login_assertion(
        &pk.public_key_x,
        &pk.public_key_y,
        pk.sign_count,
        &req.authenticator_data,
        &req.client_data_json,
        &req.signature,
        &req.challenge,
    ) {
        Ok(c) => c,
        Err(e) => return err_json(StatusCode::UNAUTHORIZED, format!("{e:#}")),
    };
    let _ = state.db.update_passkey_sign_count(&pk.id, new_cnt).await;
    let Ok(raw_token) = create_user_session(&state, &user.id, &headers, peer.as_ref()).await else {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "session error");
    };
    let _ = state
        .db
        .append_audit_log(&user.id, "passkey_login", &user.username, json!({ "pk": pk.label }), &ip.to_string())
        .await;
    let mut resp = Json(json!({ "ok": true, "username": user.username, "role": user.role })).into_response();
    if let Some(hv) = issue_session_cookie_header(&headers, &raw_token) {
        resp.headers_mut().insert(header::SET_COOKIE, hv);
    }
    resp
}

// ==========================================
// GitHub OAuth
// ==========================================

fn sign_oauth_state(master_key: &[u8; 32], ts: i64, nonce: &str) -> String {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(master_key).expect("hmac key");
    mac.update(format!("{ts}:{nonce}").as_bytes());
    let sig = hex::encode(mac.finalize().into_bytes());
    format!("{ts}:{nonce}:{sig}")
}

fn verify_oauth_state(master_key: &[u8; 32], state_str: &str) -> bool {
    let parts: Vec<&str> = state_str.split(':').collect();
    if parts.len() != 3 {
        return false;
    }
    let Ok(ts) = parts[0].parse::<i64>() else {
        return false;
    };
    let now = Utc::now().timestamp();
    if (now - ts).abs() > 600 {
        return false;
    }
    let expected = sign_oauth_state(master_key, ts, parts[1]);
    shared_proto::constant_time_eq(expected.as_bytes(), state_str.as_bytes())
}

pub async fn github_oauth_start(headers: HeaderMap, State(state): State<AppState>) -> Response {
    let cid = state
        .db
        .get_setting("github_client_id")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default();
    if cid.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "GitHub OAuth Client ID not configured in Settings");
    }
    let st = sign_oauth_state(&state.config.master_key, Utc::now().timestamp(), &random_token(12));
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("http");
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:8080");
    let prefix = if state.config.admin_prefix == "/admin" {
        "/api/admin".to_string()
    } else {
        format!("{}/api", state.config.admin_prefix)
    };
    let redirect_uri = format!("{proto}://{host}{prefix}/auth/github/callback");
    let auth_url = format!(
        "https://github.com/login/oauth/authorize?client_id={}&redirect_uri={}&scope=read:user&state={}",
        url::form_urlencoded::byte_serialize(cid.as_bytes()).collect::<String>(),
        url::form_urlencoded::byte_serialize(redirect_uri.as_bytes()).collect::<String>(),
        url::form_urlencoded::byte_serialize(st.as_bytes()).collect::<String>(),
    );
    Redirect::temporary(&auth_url).into_response()
}

#[derive(Deserialize)]
pub struct GitHubCbQuery {
    pub code: Option<String>,
    pub state: Option<String>,
}

pub async fn github_oauth_callback(
    Query(q): Query<GitHubCbQuery>,
    headers: HeaderMap,
    peer: Option<axum::extract::Extension<ConnectInfo<SocketAddr>>>,
    State(state): State<AppState>,
) -> Response {
    let Some(code) = q.code else {
        return err_json(StatusCode::BAD_REQUEST, "missing code");
    };
    let Some(st) = q.state else {
        return err_json(StatusCode::BAD_REQUEST, "missing state");
    };
    if !verify_oauth_state(&state.config.master_key, &st) {
        return err_json(StatusCode::BAD_REQUEST, "invalid or expired OAuth state");
    }
    let cid = state
        .db
        .get_setting("github_client_id")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default();
    let csec = state
        .db
        .get_setting("github_client_secret")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default();
    if cid.is_empty() || csec.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "GitHub OAuth not configured");
    }

    let token_res = state
        .http
        .post("https://github.com/login/oauth/access_token")
        .header(header::ACCEPT, "application/json")
        .json(&json!({ "client_id": cid, "client_secret": csec, "code": code }))
        .send()
        .await;
    let Ok(tok_resp) = token_res else {
        return err_json(StatusCode::BAD_GATEWAY, "failed to reach GitHub");
    };
    let tok_json: Value = tok_resp.json().await.unwrap_or_default();
    let Some(access_token) = tok_json["access_token"].as_str() else {
        return err_json(StatusCode::UNAUTHORIZED, "GitHub token exchange failed");
    };

    let gh_user_res = state
        .http
        .get("https://api.github.com/user")
        .bearer_auth(access_token)
        .header(header::USER_AGENT, "panel-probe")
        .send()
        .await;
    let Ok(gh_user_resp) = gh_user_res else {
        return err_json(StatusCode::BAD_GATEWAY, "failed to fetch GitHub user");
    };
    let gh_user: Value = gh_user_resp.json().await.unwrap_or_default();
    let gh_id = gh_user["id"]
        .as_i64()
        .map(|n| n.to_string())
        .or_else(|| gh_user["id"].as_str().map(ToOwned::to_owned))
        .unwrap_or_default();
    if gh_id.is_empty() {
        return err_json(StatusCode::UNAUTHORIZED, "unable to read GitHub user id");
    }

    // If caller already has a valid session cookie, bind GitHub ID to current account
    if let Some(tok) = extract_cookie(&headers, SESSION_COOKIE) {
        if let Ok(Some(cur_user)) = state.db.verify_any_session(&sha256_hex(&tok)).await {
            let _ = state.db.link_github_id(&cur_user.id, Some(gh_id)).await;
            return Redirect::temporary("/").into_response();
        }
    }

    // Otherwise log in the bound user
    let Ok(Some(user)) = state.db.find_user_by_github_id(&gh_id).await else {
        return err_json(
            StatusCode::FORBIDDEN,
            format!("GitHub account #{gh_id} is not bound to any panel user; log in with password first and bind in Settings."),
        );
    };
    if user.status == "disabled" {
        return err_json(StatusCode::FORBIDDEN, "account is disabled");
    }
    let Ok(raw_token) = create_user_session(&state, &user.id, &headers, peer.as_ref()).await else {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "session creation error");
    };
    let mut resp = Redirect::temporary("/").into_response();
    if let Some(hv) = issue_session_cookie_header(&headers, &raw_token) {
        resp.headers_mut().insert(header::SET_COOKIE, hv);
    }
    resp
}

pub async fn github_unbind(SessionUser(user): SessionUser, State(state): State<AppState>) -> Response {
    let _ = state.db.link_github_id(&user.id, None).await;
    Json(json!({ "ok": true })).into_response()
}

// ==========================================
// Logged-in User Portal (Forwards & Subscription Separation)
// ==========================================

pub async fn portal_overview(SessionUser(user): SessionUser, State(state): State<AppState>) -> Response {
    let plan = match &user.plan_id {
        Some(pid) => state.db.get_plan(pid).await.ok().flatten(),
        None => None,
    };
    let sub_limit = user
        .traffic_limit_bytes
        .or_else(|| plan.as_ref().map(|p| p.traffic_limit_bytes))
        .unwrap_or(0);
    let forwards = state.db.list_member_forwards(&user.id).await.unwrap_or_default();
    let nodes = state.db.list_nodes().await.unwrap_or_default();
    let node_name_map: std::collections::HashMap<String, String> = nodes
        .iter()
        .map(|n| {
            let label = if n.flag_emoji.is_empty() {
                n.name.clone()
            } else {
                format!("{} {}", n.flag_emoji, n.name)
            };
            (n.id.clone(), label)
        })
        .collect();
    let user_node_usage = state.db.get_user_node_usage(&user.id).await.unwrap_or_default();
    let eff_pools = if !user.quota_pools.is_empty() {
        user.quota_pools.as_slice()
    } else if let Some(ref p) = plan {
        p.quota_pools.as_slice()
    } else {
        &[][..]
    };
    let quota_pools: Vec<Value> = eff_pools
        .iter()
        .map(|pool| {
            let used: i64 = pool
                .node_ids
                .iter()
                .map(|nid| user_node_usage.get(nid).map(|(u, d)| u + d).unwrap_or(0))
                .sum();
            let node_names: Vec<String> = pool
                .node_ids
                .iter()
                .map(|nid| node_name_map.get(nid).cloned().unwrap_or_else(|| nid.clone()))
                .collect();
            json!({
                "id": pool.id,
                "name": pool.name,
                "node_ids": pool.node_ids,
                "node_names": node_names,
                "used_bytes": used,
                "traffic_limit_bytes": pool.traffic_limit_bytes,
                "exhausted": pool.traffic_limit_bytes > 0 && used >= pool.traffic_limit_bytes,
            })
        })
        .collect();
    let available_nodes: Vec<Value> = nodes
        .into_iter()
        .map(|n| json!({ "id": n.id, "name": n.name, "flag_emoji": n.flag_emoji, "public_host": n.public_host, "status": n.status }))
        .collect();
    let sub_nodes = build_user_nodes(&state.db, &user)
        .await
        .map(|(ns, _)| {
            ns.into_iter()
                .map(|n| json!({ "name": n.name, "protocol": n.protocol, "uri": node_to_share_uri(&n).unwrap_or_default() }))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let available_tunnels: Vec<Value> = state
        .db
        .list_tunnels()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|t| {
            t.enabled
                && (user.role == "admin"
                    || t.is_public
                    || t.allowed_user_ids.iter().any(|uid| uid == &user.id))
        })
        .map(|t| {
            json!({
                "id": t.id,
                "name": t.name,
                "tunnel_type": t.tunnel_type,
                "entry_node_ids": t.entry_node_ids,
                "exit_node_ids": t.exit_node_ids,
                "protocol": t.protocol,
                "traffic_multiplier": t.traffic_multiplier,
                "billing_mode": t.billing_mode,
                "port_range_start": t.port_range_start,
                "port_range_end": t.port_range_end,
            })
        })
        .collect();
    Json(json!({
        "user": {
            "id": user.id,
            "username": user.username,
            "role": user.role,
            "status": user.status,
            "sub_token": user.sub_token,
            "traffic_used_up": user.traffic_used_up,
            "traffic_used_down": user.traffic_used_down,
            "traffic_limit_bytes": sub_limit,
            "forward_used_up": user.forward_used_up,
            "forward_used_down": user.forward_used_down,
            "forward_limit_bytes": user.forward_limit_bytes.unwrap_or(0),
            "max_forward_rules": user.max_forward_rules,
            "expires_at": user.expires_at,
            "tg_chat_id": user.tg_chat_id,
            "quota_pools": quota_pools,
        },
        "forwards": forwards,
        "available_nodes": available_nodes,
        "available_tunnels": available_tunnels,
        "sub_nodes": sub_nodes,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct MemberUpdateTgReq {
    #[serde(default)]
    pub tg_chat_id: String,
}

pub async fn member_update_tg(
    SessionUser(user): SessionUser,
    State(state): State<AppState>,
    Json(req): Json<MemberUpdateTgReq>,
) -> Response {
    let clean = req.tg_chat_id.trim();
    if !clean.is_empty()
        && (clean.len() > 64 || !clean.chars().all(|c| c.is_ascii_digit() || c == '-'))
    {
        return err_json(StatusCode::BAD_REQUEST, "invalid Telegram Chat ID");
    }
    if let Err(e) = state.db.update_user_tg_chat_id(&user.id, clean).await {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }
    Json(json!({ "ok": true, "tg_chat_id": clean })).into_response()
}

#[derive(Deserialize)]
pub struct MemberForwardReq {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub node_id: String,
    #[serde(default)]
    pub tunnel_id: Option<String>,
    #[serde(default = "def_tcpudp")]
    pub protocol: String,
    #[serde(default)]
    pub listen_port: i64,
    pub target_host: String,
    pub target_port: i64,
    #[serde(default = "def_direct")]
    pub tunnel_mode: String,
    #[serde(default)]
    pub tunnel_opts: Value,
}
fn def_tcpudp() -> String { "tcp+udp".into() }
fn def_direct() -> String { "direct".into() }

pub async fn member_upsert_forward(
    SessionUser(user): SessionUser,
    State(state): State<AppState>,
    Json(req): Json<MemberForwardReq>,
) -> Response {
    if user.status != "active" && user.role != "admin" {
        return err_json(StatusCode::FORBIDDEN, "account is not active");
    }
    if let Some(lim) = user.forward_limit_bytes.filter(|v| *v > 0) {
        if user.forward_used_up + user.forward_used_down >= lim {
            return err_json(StatusCode::FORBIDDEN, "forward traffic quota exceeded");
        }
    }
    let existing = state.db.list_member_forwards(&user.id).await.unwrap_or_default();
    let is_update = req.id.as_ref().map(|id| existing.iter().any(|r| &r.id == id)).unwrap_or(false);
    if !is_update && user.role != "admin" && (existing.len() as i64) >= user.max_forward_rules {
        return err_json(
            StatusCode::BAD_REQUEST,
            format!("forward rule limit ({}) reached", user.max_forward_rules),
        );
    }
    if req.target_port < 1 || req.target_port > 65535 {
        return err_json(StatusCode::BAD_REQUEST, "target_port must be 1..65535");
    }
    if !matches!(req.protocol.as_str(), "tcp" | "udp" | "tcp+udp") {
        return err_json(StatusCode::BAD_REQUEST, "protocol must be tcp, udp, or tcp+udp");
    }
    if !matches!(
        req.tunnel_mode.as_str(),
        "" | "direct"
            | "tls_client"
            | "tls_server"
            | "ws_client"
            | "ws_server"
            | "wss_client"
            | "wss_server"
            | "mtls_client"
            | "mtls_server"
    ) {
        return err_json(StatusCode::BAD_REQUEST, "invalid tunnel_mode");
    }
    if user.role != "admin"
        && req
            .tunnel_opts
            .get("cert_id")
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.is_empty())
    {
        return err_json(StatusCode::FORBIDDEN, "custom certificate binding requires admin");
    }
    let id = req.id.filter(|_| is_update).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let tunnel_id = req.tunnel_id.filter(|s| !s.trim().is_empty());
    let mut effective_node_id = req.node_id.clone();
    let mut listen_port = req.listen_port;
    let mut exit_port: Option<i64> = None;
    let mut sync_nodes: Vec<String> = Vec::new();

    if let Some(tid) = &tunnel_id {
        let Ok(Some(tunnel)) = state.db.get_tunnel(tid).await else {
            return err_json(StatusCode::BAD_REQUEST, "tunnel not found");
        };
        if !tunnel.enabled || tunnel.entry_node_ids.is_empty() {
            return err_json(StatusCode::BAD_REQUEST, "tunnel is disabled or has no entry nodes");
        }
        if user.role != "admin"
            && !tunnel.is_public
            && !tunnel.allowed_user_ids.iter().any(|uid| uid == &user.id)
        {
            return err_json(StatusCode::FORBIDDEN, "tunnel is not authorized for your account");
        }
        effective_node_id = tunnel.entry_node_ids[0].clone();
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
                _ => return err_json(StatusCode::CONFLICT, "no available port in tunnel range"),
            }
        } else {
            if listen_port < tunnel.port_range_start || listen_port > tunnel.port_range_end {
                return err_json(
                    StatusCode::BAD_REQUEST,
                    format!(
                        "listen_port must be within {}..{}",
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
                    return err_json(StatusCode::CONFLICT, "listen_port is already in use");
                }
            }
        }
        if tunnel.tunnel_type == "tunnel_forward" && !tunnel.exit_node_ids.is_empty() {
            let existing_exit = existing.iter().find(|r| r.id == id).and_then(|r| r.exit_port);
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
                    _ => return err_json(StatusCode::CONFLICT, "no available exit port"),
                }
            }
        }
        sync_nodes.extend(tunnel.entry_node_ids.clone());
        sync_nodes.extend(tunnel.exit_node_ids.clone());
    } else {
        if listen_port < 1024 || listen_port > 65535 {
            return err_json(StatusCode::BAD_REQUEST, "listen_port must be 1024..65535");
        }
        let Ok(Some(_node)) = state.db.get_node(&effective_node_id).await else {
            return err_json(StatusCode::BAD_REQUEST, "target node not found");
        };
        if let Ok(used) = state
            .db
            .collect_used_ports(vec![effective_node_id.clone()], Some(id.clone()))
            .await
        {
            if used.contains(&listen_port) {
                return err_json(StatusCode::CONFLICT, "listen_port conflicts with an existing port on this node");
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
            Some(user.id.clone()),
            tunnel_id,
            exit_port,
            "userspace".into(),
            req.protocol,
            listen_port,
            req.target_host,
            req.target_port,
            None,
            req.tunnel_mode,
            req.tunnel_opts,
            0,
            true,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    let mut synced = std::collections::HashSet::new();
    for nid in sync_nodes {
        if synced.insert(nid.clone()) {
            state.hub.sync_node(&state, &nid).await;
        }
    }
    Json(json!({ "ok": true, "id": id, "listen_port": listen_port, "exit_port": exit_port })).into_response()
}

pub async fn member_delete_forward(
    Path(id): Path<String>,
    SessionUser(user): SessionUser,
    State(state): State<AppState>,
) -> Response {
    let owned = state.db.list_member_forwards(&user.id).await.unwrap_or_default();
    let target_rule = owned.into_iter().find(|r| r.id == id);
    if user.role != "admin" && target_rule.is_none() {
        return err_json(StatusCode::FORBIDDEN, "not owner of forward rule");
    }
    let mut sync_nodes: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Some(rule) = target_rule {
        sync_nodes.insert(rule.node_id);
        if let Some(tid) = rule.tunnel_id {
            if let Ok(Some(t)) = state.db.get_tunnel(&tid).await {
                sync_nodes.extend(t.entry_node_ids);
                sync_nodes.extend(t.exit_node_ids);
            }
        }
    }
    let _ = state.db.delete_forward_rule(&id).await;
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
// SNI 443 Multiplexing Rules
// ==========================================

#[derive(Deserialize)]
pub struct SniMuxQuery {
    pub node_id: Option<String>,
    pub page: Option<usize>,
    pub page_size: Option<usize>,
    pub q: Option<String>,
}

pub async fn list_sni_mux(
    Query(q): Query<SniMuxQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_sni_mux_rules(q.node_id.as_deref()).await {
        Ok(mut items) => {
            let kw = q.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|r| {
                    r.sni_pattern.to_lowercase().contains(&kw)
                        || r.target_host.to_lowercase().contains(&kw)
                        || r.listen_port.to_string().contains(&kw)
                        || r.target_port.to_string().contains(&kw)
                });
            }
            let (paged, total, page, page_size) =
                super::admin_api::paginate_vec(items, q.page, q.page_size);
            Json(json!({ "items": paged, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct UpsertSniMuxReq {
    #[serde(default)]
    pub id: Option<String>,
    pub node_id: String,
    #[serde(default = "def_443")]
    pub listen_port: i64,
    pub sni_pattern: String,
    #[serde(default = "def_loopback")]
    pub target_host: String,
    pub target_port: i64,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default = "def_true")]
    pub enabled: bool,
}
fn def_443() -> i64 { 443 }
fn def_loopback() -> String { "127.0.0.1".into() }
fn def_true() -> bool { true }

pub async fn upsert_sni_mux(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertSniMuxReq>,
) -> Response {
    let id = req.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    if let Err(e) = state
        .db
        .upsert_sni_mux_rule(
            id.clone(),
            req.node_id.clone(),
            req.listen_port,
            req.sni_pattern,
            req.target_host,
            req.target_port,
            req.is_default,
            req.enabled,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    state.hub.sync_node(&state, &req.node_id).await;
    Json(json!({ "ok": true, "id": id })).into_response()
}

pub async fn delete_sni_mux(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let _ = state.db.delete_sni_mux_rule(&id).await;
    state.hub.sync_all_online(&state).await;
    Json(json!({ "ok": true })).into_response()
}

// ==========================================
// Forward Reorder, Batch Import & Diagnose
// ==========================================

#[derive(Deserialize)]
pub struct ReorderForwardsReq {
    pub ids: Vec<String>,
}

pub async fn reorder_forwards(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<ReorderForwardsReq>,
) -> Response {
    if let Err(e) = state.db.reorder_forward_rules(req.ids).await {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub struct BatchImportForwardItem {
    pub name: String,
    pub node_id: String,
    #[serde(default = "def_userspace")]
    pub engine: String,
    #[serde(default = "def_tcpudp")]
    pub protocol: String,
    pub listen_port: i64,
    pub target_host: String,
    pub target_port: i64,
    #[serde(default = "def_direct")]
    pub tunnel_mode: String,
    #[serde(default)]
    pub tunnel_opts: Value,
}
fn def_userspace() -> String { "userspace".into() }

#[derive(Deserialize)]
pub struct BatchImportForwardsReq {
    pub items: Vec<BatchImportForwardItem>,
}

pub async fn batch_import_forwards(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<BatchImportForwardsReq>,
) -> Response {
    let mut created = 0usize;
    let mut node_ids = std::collections::HashSet::new();
    for item in req.items {
        let id = uuid::Uuid::new_v4().to_string();
        if state
            .db
            .upsert_forward_rule_full(
                id,
                item.name,
                item.node_id.clone(),
                None,
                item.engine,
                item.protocol,
                item.listen_port,
                item.target_host,
                item.target_port,
                None,
                item.tunnel_mode,
                item.tunnel_opts,
                created as i64,
                true,
            )
            .await
            .is_ok()
        {
            node_ids.insert(item.node_id);
            created += 1;
        }
    }
    for nid in node_ids {
        state.hub.sync_node(&state, &nid).await;
    }
    Json(json!({ "ok": true, "created": created })).into_response()
}

pub async fn diagnose_forward(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let rules = state.db.list_forward_rules(None).await.unwrap_or_default();
    let Some(rule) = rules.into_iter().find(|r| r.id == id) else {
        return err_json(StatusCode::NOT_FOUND, "forward rule not found");
    };
    match state
        .hub
        .exec_node_op(
            &rule.node_id,
            "diagnose_forward",
            json!({
                "target_host": rule.target_host,
                "target_port": rule.target_port,
                "timeout_ms": 5000
            }),
        )
        .await
    {
        Ok(res) => Json(json!(res)).into_response(),
        Err(e) => err_json(StatusCode::GATEWAY_TIMEOUT, format!("{e:#}")),
    }
}

// ==========================================
// Subscription Pull Logs, Clone, Batch Ops & Metadata
// ==========================================

#[derive(Deserialize, Default)]
pub struct PullLogsQuery {
    pub user_id: Option<String>,
    pub user_ids: Option<String>,
    pub q: Option<String>,
    pub page: Option<usize>,
    pub page_size: Option<usize>,
}

pub async fn list_sub_pull_logs(
    Query(q): Query<PullLogsQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let mut uids = super::admin_api::parse_csv_param(q.user_ids.as_deref());
    if let Some(uid) = q.user_id.as_deref().filter(|s| !s.trim().is_empty()) {
        if !uids.iter().any(|u| u == uid) {
            uids.push(uid.to_string());
        }
    }
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 200);
    let kw = q.q.unwrap_or_default();
    match state
        .db
        .query_sub_pull_logs(uids, kw, page, page_size)
        .await
    {
        Ok((items, total, available_users)) => Json(json!({
            "items": items,
            "total": total,
            "page": page,
            "page_size": page_size,
            "available_users": available_users,
        }))
        .into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct BatchUsersReq {
    pub user_ids: Vec<String>,
    pub action: String, // enable | disable | renew_days | reset_traffic | set_group | set_tags
    #[serde(default)]
    pub value: Value,
}

pub async fn batch_users_action(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<BatchUsersReq>,
) -> Response {
    match state.db.batch_update_users(req.user_ids, req.action, req.value).await {
        Ok(affected) => {
            state.sub_cache.invalidate();
            state.hub.sync_all_online(&state).await;
            Json(json!({ "ok": true, "affected": affected })).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

pub async fn clone_user(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let Ok(Some(src)) = state.db.get_user(&id).await else {
        return err_json(StatusCode::NOT_FOUND, "user not found");
    };
    let new_id = uuid::Uuid::new_v4().to_string();
    let new_name = format!("{}-copy-{}", src.username, &random_token(2));
    if let Err(e) = state
        .db
        .create_member(
            new_id.clone(),
            new_name.clone(),
            src.plan_id,
            uuid::Uuid::new_v4().to_string(),
            random_token(18),
            random_token(24),
            src.sub_enabled,
            src.traffic_limit_bytes,
            src.expires_at,
            src.max_concurrent_ips,
            src.notes,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    let _ = state
        .db
        .update_member_extended(
            &new_id,
            Some(src.sub_group),
            Some(src.sub_tags),
            Some(src.sub_pinned),
            Some(src.sub_sort_order),
            Some(src.max_pull_ips),
            Some(src.forward_limit_bytes),
            Some(src.max_forward_rules),
            None,
        )
        .await;
    state.sub_cache.invalidate();
    state.hub.sync_all_online(&state).await;
    Json(json!({ "ok": true, "id": new_id, "username": new_name })).into_response()
}

#[derive(Deserialize)]
pub struct UpdateUserMetaReq {
    #[serde(default)]
    pub sub_group: Option<String>,
    #[serde(default)]
    pub sub_tags: Option<Vec<String>>,
    #[serde(default)]
    pub sub_pinned: Option<bool>,
    #[serde(default)]
    pub sub_sort_order: Option<i64>,
    #[serde(default)]
    pub max_pull_ips: Option<i64>,
    #[serde(default)]
    pub forward_limit_bytes: Option<Option<i64>>,
    #[serde(default)]
    pub max_forward_rules: Option<i64>,
}

pub async fn update_user_meta(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpdateUserMetaReq>,
) -> Response {
    if let Err(e) = state
        .db
        .update_member_extended(
            &id,
            req.sub_group,
            req.sub_tags,
            req.sub_pinned,
            req.sub_sort_order,
            req.max_pull_ips,
            req.forward_limit_bytes,
            req.max_forward_rules,
            None,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    state.sub_cache.invalidate();
    state.hub.sync_all_online(&state).await;
    Json(json!({ "ok": true })).into_response()
}

// ==========================================
// Cross-Panel Federation Sharing
// ==========================================

pub async fn list_federation(
    Query(pq): Query<super::admin_api::ListPageQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_federation_shares().await {
        Ok(mut items) => {
            let kw = pq.q.as_deref().unwrap_or("").trim().to_lowercase();
            if !kw.is_empty() {
                items.retain(|f| {
                    f.name.to_lowercase().contains(&kw)
                        || f.direction.to_lowercase().contains(&kw)
                        || f.peer_url.to_lowercase().contains(&kw)
                        || f.notes.to_lowercase().contains(&kw)
                });
            }
            let (paged, total, page, page_size) =
                super::admin_api::paginate_vec(items, pq.page, pq.page_size);
            Json(json!({ "items": paged, "total": total, "page": page, "page_size": page_size })).into_response()
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct UpsertFederationReq {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default = "def_outbound")]
    pub direction: String, // outbound | inbound
    #[serde(default)]
    pub peer_url: String,
    #[serde(default)]
    pub remote_token: String,
    #[serde(default)]
    pub allowed_node_ids: Vec<String>,
    #[serde(default)]
    pub quota_bytes: i64,
    #[serde(default = "def_true")]
    pub enabled: bool,
    #[serde(default)]
    pub notes: String,
}
fn def_outbound() -> String { "outbound".into() }

pub async fn upsert_federation(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<UpsertFederationReq>,
) -> Response {
    let is_new = req.id.is_none();
    let id = req.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let (token_hash, secret_token, returned_tok) = if req.direction == "outbound" {
        if is_new {
            let tok = format!("fed_{}", random_token(24));
            (sha256_hex(&tok), String::new(), Some(tok))
        } else {
            (String::new(), String::new(), None)
        }
    } else {
        (String::new(), req.remote_token, None)
    };
    if let Err(e) = state
        .db
        .upsert_federation_share(
            id.clone(),
            req.name,
            req.direction,
            req.peer_url,
            token_hash,
            secret_token,
            req.allowed_node_ids,
            req.quota_bytes,
            req.enabled,
            req.notes,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    Json(json!({ "ok": true, "id": id, "share_token": returned_tok })).into_response()
}

pub async fn delete_federation(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let _ = state.db.delete_federation_share(&id).await;
    Json(json!({ "ok": true })).into_response()
}

pub async fn fetch_federation_remote(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let Ok(Some((share, secret))) = state.db.get_federation_secret_token(&id).await else {
        return err_json(StatusCode::NOT_FOUND, "federation share not found");
    };
    if share.direction != "inbound" || share.peer_url.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "only inbound shares with peer_url can fetch remote nodes");
    }
    let url = format!("{}/api/federation/v1/nodes", share.peer_url.trim_end_matches('/'));
    let allow_local = state
        .db
        .get_setting("fetch_allow_local")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !allow_local {
        if let Err(e) = validate_external_url(&url).await {
            return err_json(StatusCode::BAD_REQUEST, format!("peer_url blocked by SSRF guard: {e:#}"));
        }
    }
    match state.http.get(&url).bearer_auth(&secret).send().await {
        Ok(r) if r.status().is_success() => {
            let body: Value = r.json().await.unwrap_or_default();
            Json(body).into_response()
        }
        Ok(r) => err_json(StatusCode::BAD_GATEWAY, format!("remote returned HTTP {}", r.status())),
        Err(e) => err_json(StatusCode::BAD_GATEWAY, format!("{e:#}")),
    }
}

/// Outbound federation API consumed by peer panels (`GET /api/federation/v1/nodes`).
pub async fn federation_gateway_nodes(headers: HeaderMap, State(state): State<AppState>) -> Response {
    let Some(tok) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim)
    else {
        return err_json(StatusCode::UNAUTHORIZED, "missing federation bearer token");
    };
    let Ok(Some(share)) = state.db.get_federation_share_by_token_hash(&sha256_hex(tok)).await else {
        return err_json(StatusCode::UNAUTHORIZED, "invalid or disabled federation token");
    };
    if share.quota_bytes > 0 && share.used_bytes >= share.quota_bytes {
        return err_json(StatusCode::FORBIDDEN, "federation quota exhausted");
    }
    let nodes = state.db.list_nodes().await.unwrap_or_default();
    let inbounds = state.db.list_inbounds(None).await.unwrap_or_default();

    let mut exported = Vec::new();
    for n in nodes {
        if !share.allowed_node_ids.is_empty() && !share.allowed_node_ids.contains(&n.id) {
            continue;
        }
        let ports: Vec<Value> = inbounds
            .iter()
            .filter(|i| i.node_id == n.id && i.enabled)
            .map(|i| {
                json!({
                    "id": i.id,
                    "tag": i.tag,
                    "protocol": i.protocol,
                    "port": i.public_port.unwrap_or(i.listen_port),
                })
            })
            .collect();
        exported.push(json!({
            "id": n.id,
            "name": n.name,
            "flag_emoji": n.flag_emoji,
            "public_host": n.public_host,
            "status": n.status,
            "inbounds": ports,
        }));
    }

    Json(json!({
        "share_name": share.name,
        "quota_bytes": share.quota_bytes,
        "used_bytes": share.used_bytes,
        "nodes": exported,
    }))
    .into_response()
}

/// Public safe site branding & login capability flags (`GET /api/site-info`).
pub async fn site_info(State(state): State<AppState>) -> Response {
    let map = state.db.get_all_settings().await.unwrap_or_default();
    let str_or = |k: &str, d: &str| -> String {
        map.get(k)
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(d)
            .to_string()
    };
    let bool_or = |k: &str, d: bool| -> bool {
        map.get(k).and_then(|v| v.as_bool()).unwrap_or(d)
    };
    let has_github_app = !str_or("github_client_id", "").trim().is_empty();
    let github_login_enabled = bool_or("github_login_enabled", true) && has_github_app;
    Json(json!({
        "app_name": str_or("app_name", "Panel-Probe"),
        "app_subtitle": str_or("app_subtitle", "multi-core admin"),
        "app_favicon": str_or("app_favicon", ""),
        "hide_footer_brand": bool_or("hide_footer_brand", false),
        "github_login_enabled": github_login_enabled,
        "disable_password_login": bool_or("disable_password_login", false),
        "captcha_enabled": bool_or("captcha_enabled", false),
        "turnstile_site_key": str_or("turnstile_site_key", ""),
    }))
    .into_response()
}

// ==========================================
// 7. TOTP 2FA Management
// ==========================================

pub async fn totp_setup(SessionUser(user): SessionUser, State(state): State<AppState>) -> Response {
    let secret = generate_totp_secret();
    let app_name = state
        .db
        .get_setting("app_name")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Panel-Probe".into());
    let uri = build_otpauth_uri(&app_name, &user.username, &secret);
    Json(json!({ "secret": secret, "otpauth_uri": uri })).into_response()
}

#[derive(Deserialize)]
pub struct TotpEnableReq {
    pub secret: String,
    pub code: String,
}

pub async fn totp_enable(
    SessionUser(user): SessionUser,
    State(state): State<AppState>,
    Json(req): Json<TotpEnableReq>,
) -> Response {
    if !verify_totp_code(&req.secret, &req.code, None) {
        return err_json(StatusCode::BAD_REQUEST, "动态验证码校验失败，请确认设备时间准确");
    }
    let enc = match state.cipher.encrypt_str(req.secret.trim()) {
        Ok(b) => B64_STD.encode(b),
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    };
    if let Err(e) = state.db.set_user_totp(&user.id, true, enc).await {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }
    let _ = state
        .db
        .append_audit_log(&user.id, "totp_enable", &user.username, json!({}), "")
        .await;
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub struct TotpDisableReq {
    #[serde(default)]
    pub code: String,
}

pub async fn totp_disable(
    SessionUser(user): SessionUser,
    State(state): State<AppState>,
    Json(req): Json<TotpDisableReq>,
) -> Response {
    if let Ok(Some((true, secret_enc))) = state.db.get_user_totp_secret(&user.id).await {
        if let Ok(raw) = B64_STD.decode(secret_enc.trim()) {
            if let Ok(sec) = state.cipher.decrypt_str(&raw) {
                if !req.code.trim().is_empty() && !verify_totp_code(&sec, &req.code, None) {
                    return err_json(StatusCode::BAD_REQUEST, "当前 TOTP 验证码无效");
                }
            }
        }
    }
    if let Err(e) = state.db.set_user_totp(&user.id, false, String::new()).await {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }
    let _ = state
        .db
        .append_audit_log(&user.id, "totp_disable", &user.username, json!({}), "")
        .await;
    Json(json!({ "ok": true })).into_response()
}

// ==========================================
// 8. Real-time Active Client IPs & Blocking
// ==========================================

pub async fn user_active_ips(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let Ok(Some(user)) = state.db.get_user(&id).await else {
        return err_json(StatusCode::NOT_FOUND, "user not found");
    };
    let nodes = state.db.list_nodes().await.unwrap_or_default();
    let node_names: std::collections::HashMap<String, String> = nodes
        .into_iter()
        .map(|n| (n.id, format!("{} {}", n.flag_emoji, n.name).trim().to_string()))
        .collect();
    let tag = kernel_user_tag(&id);
    let sessions = state.hub.sessions.read().await;
    let mut active = Vec::new();
    for (nid, agent) in sessions.iter() {
        let ips = agent.active_ip_lists.get(&tag).cloned().unwrap_or_default();
        for ip in ips {
            active.push(json!({
                "node_id": nid,
                "node_name": node_names.get(nid).cloned().unwrap_or_else(|| nid.clone()),
                "ip": ip,
            }));
        }
    }
    Json(json!({
        "user_id": id,
        "active_ips": active,
        "blocked_ips": user.blocked_ips,
    }))
    .into_response()
}

pub async fn node_active_ips(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let sessions = state.hub.sessions.read().await;
    let Some(agent) = sessions.get(&id) else {
        return Json(json!({ "node_id": id, "online": false, "items": [] })).into_response();
    };
    let mut items = Vec::new();
    for (tag, ips) in &agent.active_ip_lists {
        items.push(json!({ "user_tag": tag, "ips": ips, "count": ips.len() }));
    }
    Json(json!({ "node_id": id, "online": true, "items": items })).into_response()
}

#[derive(Deserialize)]
pub struct KickIpReq {
    pub ip: String,
    #[serde(default = "default_true_val")]
    pub block: bool,
}
fn default_true_val() -> bool { true }

pub async fn kick_user_ip(
    Path(id): Path<String>,
    admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<KickIpReq>,
) -> Response {
    let ip = req.ip.trim().to_string();
    if ip.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "ip is required");
    }
    match state.db.toggle_blocked_user_ip(&id, ip.clone(), req.block).await {
        Ok(list) => {
            let _ = state
                .db
                .append_audit_log(
                    &admin.user_id,
                    if req.block { "block_user_ip" } else { "unblock_user_ip" },
                    &id,
                    json!({ "ip": ip }),
                    "",
                )
                .await;
            state.hub.sync_all_online(&state).await;
            Json(json!({ "ok": true, "blocked_ips": list })).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

// ==========================================
// 9. Node Services & External Source Probing
// ==========================================

pub async fn probe_node_services_now(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match probe_node_services(&state, &id).await {
        Ok(val) => Json(val).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

pub async fn list_node_latency_logs(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match state.db.list_probe_latency_logs(Some(&id), None, 100).await {
        Ok(items) => Json(json!({ "items": items })).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

pub async fn probe_external_source_now(
    Path(id): Path<String>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    match probe_external_source(&state, &id).await {
        Ok(val) => Json(val).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

// ==========================================
// 10. Regex Preview & Remote Template Import
// ==========================================

#[derive(Deserialize)]
pub struct RegexTestReq {
    pub source_id: String,
    #[serde(default)]
    pub include_regex: String,
    #[serde(default)]
    pub exclude_regex: String,
    #[serde(default)]
    pub name_prefix: String,
    #[serde(default)]
    pub rename_pattern: String,
    #[serde(default)]
    pub rename_replace: String,
}

pub async fn test_external_source_regex(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<RegexTestReq>,
) -> Response {
    let Ok(Some(src)) = state.db.get_external_source(&req.source_id).await else {
        return err_json(StatusCode::NOT_FOUND, "external source not found");
    };
    let inc = if req.include_regex.trim().is_empty() {
        None
    } else {
        match Regex::new(&req.include_regex) {
            Ok(r) => Some(r),
            Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("包含正则语法错误: {e}")),
        }
    };
    let exc = if req.exclude_regex.trim().is_empty() {
        None
    } else {
        match Regex::new(&req.exclude_regex) {
            Ok(r) => Some(r),
            Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("排除正则语法错误: {e}")),
        }
    };
    let ren = if req.rename_pattern.trim().is_empty() {
        None
    } else {
        match Regex::new(&req.rename_pattern) {
            Ok(r) => Some(r),
            Err(e) => return err_json(StatusCode::BAD_REQUEST, format!("重命名正则错误: {e}")),
        }
    };

    let nodes: Vec<ProxyNode> =
        serde_json::from_value(src.cached_nodes).unwrap_or_default();
    let mut matched = Vec::new();
    let mut excluded = Vec::new();
    for n in nodes {
        let inc_ok = inc.as_ref().map(|r| r.is_match(&n.name)).unwrap_or(true);
        let exc_hit = exc.as_ref().map(|r| r.is_match(&n.name)).unwrap_or(false);
        if inc_ok && !exc_hit {
            let mut preview_name = if req.name_prefix.is_empty() {
                n.name.clone()
            } else {
                format!("{} {}", req.name_prefix, n.name)
            };
            if let Some(re) = &ren {
                preview_name = re.replace_all(&preview_name, req.rename_replace.as_str()).into_owned();
            }
            matched.push(json!({
                "original": n.name,
                "preview": sanitize_node_name(&preview_name),
                "server": n.server,
                "port": n.port,
            }));
        } else {
            excluded.push(n.name);
        }
    }
    Json(json!({ "matched": matched, "excluded": excluded })).into_response()
}

#[derive(Deserialize)]
pub struct ImportSubTplUrlReq {
    pub name: String,
    pub url: String,
    #[serde(default = "default_mihomo")]
    pub target_client: String,
}
fn default_mihomo() -> String { "mihomo".into() }

pub async fn import_sub_template_url(
    _admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<ImportSubTplUrlReq>,
) -> Response {
    let allow_local = state
        .db
        .get_setting("fetch_allow_local")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let bytes = match fetch_url_bounded_opts(
        &req.url,
        3 * 1024 * 1024,
        20,
        "clash-verge/v2.0.0",
        allow_local,
    )
    .await
    {
        Ok((b, _)) => b,
        Err(e) => return err_json(StatusCode::BAD_GATEWAY, format!("拉取远程模板失败: {e:#}")),
    };
    let text = String::from_utf8_lossy(&bytes).to_string();

    // Extract proxy-groups if YAML Mihomo/Clash template, or parse ACL4SSR-like INI groups
    let mut parsed_groups: Vec<Value> = Vec::new();
    if let Ok(yaml_val) = serde_yaml::from_str::<Value>(&text) {
        if let Some(arr) = yaml_val.get("proxy-groups").and_then(|v| v.as_array()) {
            for g in arr {
                let gname = g.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let gtype = g.get("type").and_then(|v| v.as_str()).unwrap_or("select").to_string();
                if gname.is_empty() {
                    continue;
                }
                let filter = g.get("filter").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let proxies = g.get("proxies").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                let extra: Vec<String> = proxies
                    .iter()
                    .filter_map(|p| p.as_str().map(ToOwned::to_owned))
                    .filter(|s| s == "DIRECT" || s == "REJECT" || arr.iter().any(|og| og.get("name").and_then(|n| n.as_str()) == Some(s.as_str())))
                    .collect();
                parsed_groups.push(json!({
                    "name": gname,
                    "type": gtype,
                    "include_all": g.get("include-all").and_then(|v| v.as_bool()).unwrap_or(filter.is_empty() && extra.is_empty()),
                    "filter_regex": filter,
                    "extra_proxies": extra,
                    "url": g.get("url").and_then(|v| v.as_str()),
                    "interval": g.get("interval").and_then(|v| v.as_u64()),
                }));
            }
        }
    } else {
        for line in text.lines() {
            if let Some(rest) = line.trim().strip_prefix("custom_proxy_group=") {
                let parts: Vec<&str> = rest.split('`').collect();
                if parts.len() >= 2 {
                    parsed_groups.push(json!({
                        "name": parts[0].trim(),
                        "type": parts[1].trim(),
                        "include_all": true,
                        "filter_regex": "",
                        "extra_proxies": [],
                    }));
                }
            }
        }
    }

    if parsed_groups.is_empty() {
        parsed_groups.push(json!({
            "name": "🚀 节点选择",
            "type": "select",
            "include_all": true,
            "filter_regex": "",
            "extra_proxies": ["DIRECT"]
        }));
    }

    let id = uuid::Uuid::new_v4().to_string();
    if let Err(e) = state
        .db
        .upsert_sub_template(
            id.clone(),
            req.name,
            req.target_client,
            text,
            Value::Array(parsed_groups.clone()),
            json!([]),
            false,
        )
        .await
    {
        return err_json(StatusCode::BAD_REQUEST, format!("{e:#}"));
    }
    state.sub_cache.invalidate();
    Json(json!({ "ok": true, "id": id, "group_count": parsed_groups.len() })).into_response()
}

// ==========================================
// 11. JSON Module Backup & GitHub Gist Cloud Backup
// ==========================================

#[derive(Deserialize)]
pub struct ExportJsonQuery {
    #[serde(default)]
    pub types: String,
}

pub async fn export_json_backup_handler(
    Query(q): Query<ExportJsonQuery>,
    _admin: AdminUser,
    State(state): State<AppState>,
) -> Response {
    let types: Vec<String> = q
        .types
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    match export_json_backup(&state.db, &types).await {
        Ok(val) => Json(val).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct ImportJsonBackupReq {
    #[serde(default)]
    pub types: Vec<String>,
    pub data: Value,
}

pub async fn import_json_backup_handler(
    admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<ImportJsonBackupReq>,
) -> Response {
    match import_json_backup(&state.db, &req.data, &req.types).await {
        Ok(sum) => {
            state.sub_cache.invalidate();
            state.hub.sync_all_online(&state).await;
            let _ = state
                .db
                .append_audit_log(&admin.user_id, "import_json_backup", "system", json!({ "summary": sum }), "")
                .await;
            Json(json!({ "ok": true, "summary": sum })).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct GistPushReq {
    pub token: String,
    #[serde(default)]
    pub gist_id: String,
    pub passphrase: String,
}

async fn resolve_gist_token(state: &AppState, input: &str) -> String {
    let trimmed = input.trim();
    if !trimmed.is_empty() && trimmed != SECRET_MASK {
        let _ = state.db.set_setting("gist_token", Value::String(trimmed.to_string())).await;
        return trimmed.to_string();
    }
    state
        .db
        .get_setting("gist_token")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default()
}

pub async fn push_gist_backup_handler(
    admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<GistPushReq>,
) -> Response {
    let token = resolve_gist_token(&state, &req.token).await;
    if token.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "GitHub PAT token is required");
    }
    let _ = state.db.set_setting("gist_passphrase", Value::String(String::new())).await;
    match push_gist_backup(&state, &token, &req.gist_id, &req.passphrase).await {
        Ok((gist_id, html_url)) => {
            let _ = state
                .db
                .append_audit_log(&admin.user_id, "gist_backup_push", &gist_id, json!({}), "")
                .await;
            Json(json!({ "ok": true, "gist_id": gist_id, "url": html_url })).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_GATEWAY, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct GistRestoreReq {
    pub token: String,
    pub gist_id: String,
    pub passphrase: String,
    #[serde(default)]
    pub types: Vec<String>,
}

pub async fn restore_gist_backup_handler(
    admin: AdminUser,
    State(state): State<AppState>,
    Json(req): Json<GistRestoreReq>,
) -> Response {
    let token = resolve_gist_token(&state, &req.token).await;
    if token.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "GitHub PAT token is required");
    }
    match restore_gist_backup(&state, &token, &req.gist_id, &req.passphrase, &req.types).await {
        Ok(sum) => {
            state.sub_cache.invalidate();
            state.hub.sync_all_online(&state).await;
            let _ = state
                .db
                .append_audit_log(&admin.user_id, "gist_backup_restore", &req.gist_id, json!({ "summary": sum }), "")
                .await;
            Json(json!({ "ok": true, "summary": sum })).into_response()
        }
        Err(e) => err_json(StatusCode::BAD_GATEWAY, format!("{e:#}")),
    }
}
