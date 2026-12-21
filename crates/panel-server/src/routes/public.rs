use axum::{
    body::Body,
    extract::{ConnectInfo, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use std::net::SocketAddr;
use tokio_util::io::ReaderStream;

use crate::auth::client_ip;
use crate::subscription::render::node_to_share_uri;
use crate::subscription::{
    build_user_nodes, detect_client_from_ua, generate_user_subscription, is_browser_ua,
    make_notice_node, render_user_subscription_with_notices,
};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct SubQuery {
    pub client: Option<String>,
}

fn percent_encode_rfc5987(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => {
                use std::fmt::Write;
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

async fn effective_sub_title(
    state: &AppState,
    username: &str,
    user_title: Option<&str>,
    plan_title: Option<&str>,
) -> String {
    let pick = |s: Option<&str>| {
        s.map(str::trim)
            .filter(|v| !v.is_empty())
            .map(ToOwned::to_owned)
    };
    let raw = if let Some(t) = pick(user_title) {
        t
    } else if let Some(t) = pick(plan_title) {
        t
    } else if let Some(t) = state
        .db
        .get_setting("sub_title")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
    {
        t
    } else {
        state
            .db
            .get_setting("app_name")
            .await
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Panel-Probe".to_string())
    };
    raw.replace("{username}", username)
}

async fn effective_sub_base_url(state: &AppState, headers: &HeaderMap) -> String {
    if let Ok(Some(val)) = state.db.get_setting("sub_base_url").await {
        if let Some(s) = val.as_str().filter(|v| !v.trim().is_empty()) {
            return s.trim_end_matches('/').to_string();
        }
    }
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("http");
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:8080");
    format!("{proto}://{host}")
}

/// Public UA-adaptive subscription endpoint (`GET /s/:token`).
pub async fn subscription_handler(
    Path(token): Path<String>,
    Query(query): Query<SubQuery>,
    headers: HeaderMap,
    peer: Option<axum::extract::Extension<ConnectInfo<SocketAddr>>>,
    State(state): State<AppState>,
) -> Response {
    let ip = client_ip(&headers, peer.as_ref());
    if !state.sub_limiter.allow(ip) {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded").into_response();
    }

    let Ok(Some(user)) = state.db.get_user_by_sub_token(&token).await else {
        return (StatusCode::NOT_FOUND, "subscription not found").into_response();
    };

    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    // If opened in a regular browser without explicit `?client=...`, serve SPA Portal
    if query.client.is_none() && is_browser_ua(ua) {
        return serve_spa_index(&state).await;
    }

    let now = Utc::now().timestamp();
    let client = detect_client_from_ua(ua, query.client.as_deref());
    let ip_str = ip.to_string();

    let plan = match &user.plan_id {
        Some(pid) => state.db.get_plan(pid).await.ok().flatten(),
        None => None,
    };
    let user_cfg = state.db.get_user_sub_config(&user.id).await.ok();
    let sys_expire_notice = state
        .db
        .get_setting("sub_expire_notice")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let show_notice = user_cfg
        .as_ref()
        .and_then(|c| c.sub_expire_notice)
        .or_else(|| plan.as_ref().and_then(|p| p.sub_expire_notice))
        .unwrap_or(sys_expire_notice);
    let notice_days = state
        .db
        .get_setting("sub_notice_days")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_i64())
        .unwrap_or(15)
        .max(1);

    let plan_limit = plan.as_ref().map(|p| p.traffic_limit_bytes).unwrap_or(0);
    let effective_limit = user.traffic_limit_bytes.unwrap_or(plan_limit).max(0);
    let used_total = (user.traffic_used_up + user.traffic_used_down).max(0);
    let is_exhausted =
        user.status == "exhausted" || (effective_limit > 0 && used_total >= effective_limit);
    let is_expired = user.status == "expired"
        || user.expires_at.is_some_and(|exp| exp > 0 && exp <= now);

    let allow_notice_only =
        show_notice && (user.status == "exhausted" || user.status == "expired");

    if user.status != "active" && !allow_notice_only {
        let _ = state
            .db
            .record_sub_pull(
                user.id.clone(),
                client,
                ip_str,
                ua.to_string(),
                false,
                format!("account status: {}", user.status),
            )
            .await;
        return (
            StatusCode::FORBIDDEN,
            "account is not active",
        )
            .into_response();
    }
    if user.blocked_ips.iter().any(|b| b == &ip_str) {
        let _ = state
            .db
            .record_sub_pull(
                user.id.clone(),
                client,
                ip_str,
                ua.to_string(),
                false,
                "blocked IP".into(),
            )
            .await;
        return (
            StatusCode::FORBIDDEN,
            "client IP is blocked",
        )
            .into_response();
    }
    let timed_open_valid = user.sub_open_until.map(|until| until > now).unwrap_or(false);
    if !user.sub_enabled && !timed_open_valid {
        let _ = state
            .db
            .record_sub_pull(
                user.id.clone(),
                client,
                ip_str,
                ua.to_string(),
                false,
                "locked".into(),
            )
            .await;
        return (
            StatusCode::FORBIDDEN,
            "subscription pulling is currently locked by administrator",
        )
            .into_response();
    }

    if user.max_pull_ips > 0 {
        let since = now - 86400;
        let known = state
            .db
            .is_recent_pull_ip(&user.id, &ip_str, since)
            .await
            .unwrap_or(false);
        if !known {
            let distinct_cnt = state
                .db
                .count_recent_pull_ips(&user.id, since)
                .await
                .unwrap_or(0);
            if distinct_cnt >= user.max_pull_ips {
                let _ = state
                    .db
                    .record_sub_pull(
                        user.id.clone(),
                        client,
                        ip_str,
                        ua.to_string(),
                        false,
                        format!("pull IP limit exceeded ({}/{})", distinct_cnt, user.max_pull_ips),
                    )
                    .await;
                return (
                    StatusCode::FORBIDDEN,
                    "24h subscription pull IP limit exceeded",
                )
                    .into_response();
            }
        }
    }

    let base_url = effective_sub_base_url(&state, &headers).await;

    let mut notice_nodes = Vec::new();
    let mut replace_real_nodes = false;
    if show_notice {
        if is_exhausted {
            notice_nodes.push(make_notice_node("⚠️ 流量已耗尽，请联系管理员续费".into()));
            replace_real_nodes = true;
        } else if is_expired {
            notice_nodes.push(make_notice_node("⚠️ 套餐已到期，请联系管理员续费".into()));
            replace_real_nodes = true;
        } else {
            if let Some(exp) = user.expires_at.filter(|e| *e > now) {
                let rem_secs = exp - now;
                if rem_secs <= notice_days * 86400 {
                    let days_left = ((rem_secs + 86399) / 86400).max(1);
                    let date_str = chrono::DateTime::from_timestamp(exp, 0)
                        .map(|dt| dt.format("%Y-%m-%d").to_string())
                        .unwrap_or_default();
                    notice_nodes.push(make_notice_node(format!(
                        "⏳ 套餐将于 {days_left} 天后到期 ({date_str})"
                    )));
                }
            }
            if effective_limit > 0 && used_total.saturating_mul(10) >= effective_limit.saturating_mul(9) {
                let pct = ((used_total as f64 / effective_limit as f64) * 100.0).min(99.9);
                notice_nodes.push(make_notice_node(format!(
                    "⚠️ 流量即将耗尽（已用 {pct:.0}%）"
                )));
            }
        }
    }

    let (mut body, etag, content_type) = if notice_nodes.is_empty() && !replace_real_nodes {
        match generate_user_subscription(&state.db, &state.sub_cache, &user, &client, &base_url).await {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("subscription render failed: {e:#}");
                return (StatusCode::INTERNAL_SERVER_ERROR, "render error").into_response();
            }
        }
    } else {
        match render_user_subscription_with_notices(
            &state.db,
            &user,
            &client,
            &base_url,
            notice_nodes,
            replace_real_nodes,
        )
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("subscription render failed: {e:#}");
                return (StatusCode::INTERNAL_SERVER_ERROR, "render error").into_response();
            }
        }
    };

    // Record pull log & audit log
    let _ = state
        .db
        .record_sub_pull(
            user.id.clone(),
            client.clone(),
            ip.to_string(),
            ua.to_string(),
            true,
            "ok".into(),
        )
        .await;
    let _ = state
        .db
        .append_audit_log(
            &user.id,
            "sub_fetch",
            &client,
            json!({ "ua": ua }),
            &ip.to_string(),
        )
        .await;

    // Check ETag after resolving title & userinfo so header changes bust 304 caches
    let sys_show_userinfo = state
        .db
        .get_setting("sub_show_userinfo")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let show_userinfo = user_cfg
        .as_ref()
        .and_then(|c| c.sub_show_userinfo)
        .or_else(|| plan.as_ref().and_then(|p| p.sub_show_userinfo))
        .unwrap_or(sys_show_userinfo);

    let sub_title = effective_sub_title(
        &state,
        &user.username,
        user_cfg.as_ref().map(|c| c.sub_title.as_str()),
        plan.as_ref().map(|p| p.sub_title.as_str()),
    )
    .await;

    let effective_etag = format!(
        "\"{}\"",
        &shared_proto::sha256_hex(
            format!("{etag}|{sub_title}|{show_userinfo}").as_bytes()
        )[..16]
    );

    // ETag conditional response
    if let Some(inm) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    {
        if inm.trim() == effective_etag {
            return StatusCode::NOT_MODIFIED.into_response();
        }
    }

    let is_shadowrocket = client == "base64" && ua.to_ascii_lowercase().contains("shadowrocket");
    if is_shadowrocket {
        if let Ok(decoded_bytes) = B64.decode(body.as_bytes()) {
            if let Ok(decoded_str) = String::from_utf8(decoded_bytes) {
                let with_remarks = if decoded_str.is_empty() {
                    format!("REMARKS={sub_title}")
                } else {
                    format!("REMARKS={sub_title}\n{decoded_str}")
                };
                body = B64.encode(with_remarks.as_bytes());
            }
        }
    }

    let encoded_title = percent_encode_rfc5987(&sub_title);
    let b64_title = format!("base64:{}", B64.encode(sub_title.as_bytes()));

    let mut resp = Response::new(Body::from(body));
    *resp.status_mut() = StatusCode::OK;
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    if let Ok(ev) = HeaderValue::from_str(&effective_etag) {
        h.insert(header::ETAG, ev);
    }
    let cd_val = if sub_title.is_ascii() {
        let safe_ascii: String = sub_title
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ') { c } else { '_' })
            .collect();
        format!("attachment; filename=\"{safe_ascii}\"; filename*=UTF-8''{encoded_title}")
    } else {
        format!("attachment; filename*=UTF-8''{encoded_title}")
    };
    if let Ok(cd) = HeaderValue::from_str(&cd_val) {
        h.insert(header::CONTENT_DISPOSITION, cd);
    }
    if let Ok(pt) = HeaderValue::from_str(&b64_title) {
        h.insert("profile-title", pt);
    }
    if show_userinfo {
        let plan_limit = plan.as_ref().map(|p| p.traffic_limit_bytes).unwrap_or(0);
        let total = user.traffic_limit_bytes.unwrap_or(plan_limit).max(0);
        let expire = user.expires_at.unwrap_or(0);
        let userinfo = format!(
            "upload={}; download={}; total={}; expire={}",
            user.traffic_used_up, user.traffic_used_down, total, expire
        );
        if let Ok(ui) = HeaderValue::from_str(&userinfo) {
            h.insert("subscription-userinfo", ui);
        }
    }
    h.insert(
        "profile-update-interval",
        HeaderValue::from_static("12"),
    );
    resp
}

/// Public friend self-service portal JSON (`GET /api/portal/:token`).
pub async fn portal_info_handler(
    Path(token): Path<String>,
    headers: HeaderMap,
    peer: Option<axum::extract::Extension<ConnectInfo<SocketAddr>>>,
    State(state): State<AppState>,
) -> Response {
    let ip = client_ip(&headers, peer.as_ref());
    if !state.sub_limiter.allow(ip) {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded").into_response();
    }
    let Ok(Some(user)) = state.db.get_user_by_sub_token(&token).await else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "invalid token" }))).into_response();
    };
    let plan = match &user.plan_id {
        Some(pid) => state.db.get_plan(pid).await.ok().flatten(),
        None => None,
    };
    let effective_limit = user
        .traffic_limit_bytes
        .or_else(|| plan.as_ref().map(|p| p.traffic_limit_bytes))
        .unwrap_or(0);
    let reset_day = plan.as_ref().and_then(|p| p.reset_day);
    let now = Utc::now().timestamp();
    let pull_allowed = user.sub_enabled || user.sub_open_until.map(|u| u > now).unwrap_or(false);

    let nodes_list = build_user_nodes(&state.db, &user)
        .await
        .map(|(n, _)| n)
        .unwrap_or_default();
    let share_links: Vec<serde_json::Value> = nodes_list
        .iter()
        .filter_map(|n| {
            node_to_share_uri(n).map(|uri| {
                json!({
                    "name": n.name,
                    "protocol": n.protocol,
                    "uri": uri
                })
            })
        })
        .collect();

    let base_url = effective_sub_base_url(&state, &headers).await;
    let sub_url = format!("{base_url}/s/{token}");
    let plan_title = plan.as_ref().map(|p| p.sub_title.as_str());
    let user_cfg = state.db.get_user_sub_config(&user.id).await.ok();
    let sub_title = effective_sub_title(
        &state,
        &user.username,
        user_cfg.as_ref().map(|c| c.sub_title.as_str()),
        plan_title,
    )
    .await;

    let sub_notice_days = state
        .db
        .get_setting("sub_notice_days")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_i64())
        .unwrap_or(15)
        .max(1);

    let all_nodes = state.db.list_nodes().await.unwrap_or_default();
    let node_name_map: std::collections::HashMap<String, String> = all_nodes
        .into_iter()
        .map(|n| {
            let label = if n.flag_emoji.is_empty() {
                n.name
            } else {
                format!("{} {}", n.flag_emoji, n.name)
            };
            (n.id, label)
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
    let quota_pools: Vec<serde_json::Value> = eff_pools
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

    Json(json!({
        "username": user.username,
        "status": user.status,
        "plan_name": plan.map(|p| p.name).unwrap_or_else(|| "Custom".into()),
        "traffic_used_up": user.traffic_used_up,
        "traffic_used_down": user.traffic_used_down,
        "traffic_limit_bytes": effective_limit,
        "reset_day": reset_day,
        "expires_at": user.expires_at,
        "pull_allowed": pull_allowed,
        "sub_open_until": user.sub_open_until,
        "sub_url": sub_url,
        "sub_title": sub_title,
        "sub_notice_days": sub_notice_days,
        "tg_chat_id": user.tg_chat_id,
        "quota_pools": quota_pools,
        "nodes": share_links
    }))
    .into_response()
}

#[derive(Debug, Deserialize)]
pub struct UpdatePortalTgReq {
    #[serde(default)]
    pub tg_chat_id: String,
}

/// Public self-service Telegram Chat ID binding (`POST /api/portal/:token/tg`).
pub async fn portal_update_tg_handler(
    Path(token): Path<String>,
    headers: HeaderMap,
    peer: Option<axum::extract::Extension<ConnectInfo<SocketAddr>>>,
    State(state): State<AppState>,
    Json(req): Json<UpdatePortalTgReq>,
) -> Response {
    let ip = client_ip(&headers, peer.as_ref());
    if !state.sub_limiter.allow(ip) {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded").into_response();
    }
    let Ok(Some(user)) = state.db.get_user_by_sub_token(&token).await else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "invalid token" }))).into_response();
    };
    let clean = req.tg_chat_id.trim();
    if !clean.is_empty()
        && (clean.len() > 64 || !clean.chars().all(|c| c.is_ascii_digit() || c == '-'))
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid Telegram Chat ID" })),
        )
            .into_response();
    }
    if let Err(e) = state.db.update_user_tg_chat_id(&user.id, clean).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e:#}") })),
        )
            .into_response();
    }
    Json(json!({ "ok": true, "tg_chat_id": clean })).into_response()
}

/// Zero-copy streaming handler for locally cached rule-providers (`GET /rules/:name`).
pub async fn serve_rule_provider(
    Path(name): Path<String>,
    State(state): State<AppState>,
) -> Response {
    let clean_name = name.trim_end_matches(".yaml").trim_end_matches(".mrs").trim_end_matches(".srs").trim_end_matches(".list");
    let Ok(Some(rp)) = state.db.get_rule_provider_by_name(clean_name).await else {
        return (StatusCode::NOT_FOUND, "rule provider not found").into_response();
    };
    if rp.local_file_path.is_empty() {
        return (StatusCode::NOT_FOUND, "rule provider not cached yet").into_response();
    }
    let path = state.config.data_dir.join("rules").join(&rp.local_file_path);
    let Ok(file) = tokio::fs::File::open(&path).await else {
        return (StatusCode::NOT_FOUND, "rule file missing").into_response();
    };
    let stream = ReaderStream::new(file);
    let body = Body::from_stream(stream);
    let ct = match rp.format.as_str() {
        "yaml" => "text/yaml; charset=utf-8",
        "text" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    ([(header::CONTENT_TYPE, ct)], body).into_response()
}

/// Kernel release cache & streaming relay (`GET /assets/kernels/:kernel/:version/:arch`).
pub async fn relay_kernel_binary(
    Path((kernel, version, arch)): Path<(String, String, String)>,
    State(state): State<AppState>,
) -> Response {
    if !matches!(kernel.as_str(), "sing-box" | "xray" | "snell" | "mieru") {
        return (StatusCode::BAD_REQUEST, "unsupported kernel").into_response();
    }
    if !matches!(arch.as_str(), "x86_64" | "aarch64" | "amd64" | "arm64") {
        return (StatusCode::BAD_REQUEST, "unsupported arch").into_response();
    }
    let norm_arch = match arch.as_str() {
        "x86_64" | "amd64" => "amd64",
        _ => "arm64",
    };
    // Sanitize version
    if !version
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        return (StatusCode::BAD_REQUEST, "invalid version").into_response();
    }

    let cache_name = format!("{kernel}-{version}-linux-{norm_arch}.bin");
    let cache_path = state.config.data_dir.join("kernels").join(&cache_name);
    if !cache_path.exists() {
        let gh_proxy = state
            .db
            .get_setting("gh_proxy_url")
            .await
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(ToOwned::to_owned))
            .unwrap_or_default();
        let upstream = kernel_upstream_url(&kernel, &version, norm_arch);
        let url = if gh_proxy.trim().is_empty() {
            upstream
        } else {
            format!("{}/{upstream}", gh_proxy.trim().trim_end_matches('/'))
        };
        if let Err(e) = download_and_extract_kernel(&state.http, &kernel, &url, &cache_path).await {
            tracing::warn!("kernel relay failed for {kernel} {version} {norm_arch}: {e:#}");
            return (
                StatusCode::BAD_GATEWAY,
                format!("failed to fetch kernel archive from upstream: {e:#}"),
            )
                .into_response();
        }
    }

    let Ok(file) = tokio::fs::File::open(&cache_path).await else {
        return (StatusCode::NOT_FOUND, "kernel cache missing").into_response();
    };
    let stream = ReaderStream::new(file);
    (
        [(header::CONTENT_TYPE, "application/octet-stream")],
        Body::from_stream(stream),
    )
        .into_response()
}

fn kernel_upstream_url(kernel: &str, version: &str, norm_arch: &str) -> String {
    let v_clean = version.trim_start_matches('v');
    match kernel {
        "sing-box" => format!(
            "https://github.com/SagerNet/sing-box/releases/download/v{v_clean}/sing-box-{v_clean}-linux-{norm_arch}.tar.gz"
        ),
        "xray" => {
            let xray_arch = if norm_arch == "amd64" { "64" } else { "arm64-v8a" };
            format!("https://github.com/XTLS/Xray-core/releases/download/v{v_clean}/Xray-linux-{xray_arch}.zip")
        }
        "snell" => format!(
            "https://dl.nssurge.com/snell/snell-server-v{v_clean}-linux-{norm_arch}.zip"
        ),
        "mieru" => format!(
            "https://github.com/enfein/mieru/releases/download/v{v_clean}/mita_{v_clean}_linux_{norm_arch}.tar.gz"
        ),
        _ => String::new(),
    }
}

async fn download_and_extract_kernel(
    http: &reqwest::Client,
    kernel: &str,
    url: &str,
    dest_path: &std::path::Path,
) -> anyhow::Result<()> {
    let resp = http
        .get(url)
        .timeout(std::time::Duration::from_secs(120))
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("upstream HTTP {}", resp.status());
    }
    let bytes = resp.bytes().await?;
    let dest = dest_path.to_path_buf();
    let kernel_name = kernel.to_string();
    let is_tar_gz = url.ends_with(".tar.gz");

    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let tmp = dest.with_extension("tmp");
        if is_tar_gz {
            let gz = flate2::read::GzDecoder::new(&bytes[..]);
            let mut archive = tar::Archive::new(gz);
            for entry in archive.entries()? {
                let mut entry = entry?;
                let path = entry.path()?;
                if let Some(fname) = path.file_name().and_then(|s| s.to_str()) {
                    if fname == kernel_name || fname == "sing-box" || fname == "mita" {
                        let mut out = std::fs::File::create(&tmp)?;
                        std::io::copy(&mut entry, &mut out)?;
                        std::fs::rename(&tmp, &dest)?;
                        return Ok(());
                    }
                }
            }
            anyhow::bail!("binary not found in tar.gz");
        } else {
            // Extract `xray` or `snell-server` binary from .zip archive
            let cursor = std::io::Cursor::new(&bytes[..]);
            let mut archive = zip::ZipArchive::new(cursor)?;
            for i in 0..archive.len() {
                let mut file = archive.by_index(i)?;
                let name = file.name().rsplit('/').next().unwrap_or("");
                if name == kernel_name || name == "xray" || name == "snell-server" {
                    let mut out = std::fs::File::create(&tmp)?;
                    std::io::copy(&mut file, &mut out)?;
                    std::fs::rename(&tmp, &dest)?;
                    return Ok(());
                }
            }
            anyhow::bail!("binary '{kernel_name}' not found in zip archive");
        }
    })
    .await??;
    Ok(())
}

/// Serves prebuilt `node-agent` binaries from `<data_dir>/agent/` or `/app/agent/`.
pub async fn serve_agent_binary(
    Path(filename): Path<String>,
    State(state): State<AppState>,
) -> Response {
    if !matches!(
        filename.as_str(),
        "node-agent-linux-x86_64" | "node-agent-linux-aarch64"
    ) {
        return (StatusCode::NOT_FOUND, "agent binary not found").into_response();
    }
    let candidate_data = state.config.data_dir.join("agent").join(&filename);
    let candidate_app = std::path::Path::new("/app/agent").join(&filename);
    let path = if candidate_data.exists() {
        candidate_data
    } else if candidate_app.exists() {
        candidate_app
    } else {
        return (StatusCode::NOT_FOUND, "agent binary not staged on server").into_response();
    };

    let Ok(file) = tokio::fs::File::open(&path).await else {
        return (StatusCode::NOT_FOUND, "cannot open agent binary").into_response();
    };
    let stream = ReaderStream::new(file);
    (
        [(header::CONTENT_TYPE, "application/octet-stream")],
        Body::from_stream(stream),
    )
        .into_response()
}

const STATUS_HISTORY_SHIM: &str = r#"<script>(function(){var P='/status',H=history,oPush=H.pushState.bind(H),oRep=H.replaceState.bind(H);function toIn(u){if(typeof u!=='string')return u;return u.indexOf(P)===0?(u.slice(P.length)||'/'):u;}function toOut(u){if(typeof u!=='string'||u.charAt(0)!=='/')return u;if(u==='/')return P;return(u===P||u.indexOf(P+'/')===0)?u:P+u;}oRep(H.state,'',toIn(location.pathname)+location.search+location.hash);H.pushState=function(s,t,u){return oPush(s,t,toOut(u));};H.replaceState=function(s,t,u){return oRep(s,t,toOut(u));};window.addEventListener('DOMContentLoaded',function(){oRep(H.state,'',toOut(location.pathname+location.search+location.hash));},{once:true});window.addEventListener('popstate',function(){var p=location.pathname;if(p===P||p.indexOf(P+'/')===0){oRep(H.state,'',toIn(p)+location.search+location.hash);queueMicrotask(function(){oRep(H.state,'',toOut(location.pathname+location.search+location.hash));});}},true);})();</script>"#;
const STATUS_RESTORE_MODULE_SHIM: &str = r#"<script type="module">(function(){var P='/status',p=location.pathname;if(p!==P&&p.indexOf(P+'/')!==0){history.replaceState(history.state,'',p+location.search+location.hash);}})();</script>"#;

fn rewrite_status_text(
    input: &str,
    is_html: bool,
    is_js: bool,
    is_css: bool,
    inject_history_shim: bool,
) -> String {
    let mut out = input
        .replace("\"/assets/", "\"/status/r2/assets/")
        .replace("'/assets/", "'/status/r2/assets/")
        .replace("`/assets/", "`/status/r2/assets/")
        .replace("}/assets/", "}/status/r2/assets/")
        .replace("\"/images/", "\"/status/r2/images/")
        .replace("'/images/", "'/status/r2/images/")
        .replace("`/images/", "`/status/r2/images/")
        .replace("}/images/", "}/status/r2/images/")
        .replace("\"/api/", "\"/status/api/")
        .replace("'/api/", "'/status/api/")
        .replace("`/api/", "`/status/api/")
        .replace("}/api/", "}/status/api/")
        .replace("\"/api$", "\"/status/api$")
        .replace("'/api$", "'/status/api$")
        .replace("`/api$", "`/status/api$")
        .replace("\"/admin/assets/", "\"/status/r2/admin/assets/")
        .replace("'/admin/assets/", "'/status/r2/admin/assets/")
        .replace("`/admin/assets/", "`/status/r2/admin/assets/")
        .replace("\"/admin\"", "\"/status/admin\"")
        .replace("'/admin'", "'/status/admin'")
        .replace("\"/admin/", "\"/status/admin/")
        .replace("'/admin/", "'/status/admin/")
        .replace("`/admin", "`/status/admin")
        .replace("\"/favicon.svg", "\"/status/favicon.svg")
        .replace("'/favicon.svg", "'/status/favicon.svg")
        .replace("`/favicon.svg", "`/status/favicon.svg");
    if is_js {
        out = out
            .replace("\"assets/", "\"status/r2/assets/")
            .replace("href:`/`", "href:`/status`")
            .replace("href:\"/\"", "href:\"/status\"");
    }
    if is_css {
        out = out
            .replace("url(/assets/", "url(/status/r2/assets/")
            .replace("url(/images/", "url(/status/r2/images/");
    }
    if is_html {
        out = out
            .replace("\"/manifest.json\"", "\"/status/manifest.json\"")
            .replace("\"/favicon.ico\"", "\"/status/favicon.ico\"");
        if inject_history_shim {
            if let Some(idx) = out.find("<head>") {
                let insert_at = idx + "<head>".len();
                out.insert_str(insert_at, STATUS_HISTORY_SHIM);
            }
            if let Some(idx) = out.find("</head>") {
                out.insert_str(idx, STATUS_RESTORE_MODULE_SHIM);
            }
        }
    }
    out
}

/// Axum middleware wrapping the in-process embedded `monitor-hub` router when mounted under `/status`.
/// Strips `Accept-Encoding` so compressed upstream assets are rewritten as plain text before
/// outer `CompressionLayer`, bridges authenticated Panel-Probe admin sessions into `monitor_session`,
/// adapts HTML/JS/CSS/theme-config `/assets/`, `/images/` and `/api/` prefixes, injects the SPA
/// history shim, and rewrites root-relative redirects cleanly under `/status`.
pub async fn status_rewrite_middleware(
    State(state): State<AppState>,
    mut req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let is_ws = req
        .headers()
        .get(header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    if let Some(pq) = req.uri().path_and_query().map(|x| x.as_str().to_string()) {
        if let Some(stripped) = pq.strip_prefix("/r2") {
            let next_pq = if stripped.is_empty() { "/" } else { stripped };
            if let Ok(uri) = next_pq.parse::<axum::http::Uri>() {
                *req.uri_mut() = uri;
            }
        }
    }
    let req_path = req.uri().path().to_string();
    let is_admin_route = req_path == "/admin" || req_path.starts_with("/admin/");
    let is_admin_asset = req_path.starts_with("/admin/assets/")
        || req_path == "/admin/favicon.svg"
        || req_path == "/admin/apple-touch-icon.png";
    req.headers_mut().remove(header::ACCEPT_ENCODING);

    let mut panel_authed = false;
    if let Some(panel_tok) = crate::auth::extract_cookie(req.headers(), crate::auth::SESSION_COOKIE) {
        let hash = crate::crypto::sha256_hex(&panel_tok);
        panel_authed = matches!(state.db.verify_admin_session(&hash).await, Ok(Some(_)));
    }
    if is_admin_route && !is_admin_asset && !panel_authed {
        return axum::response::Redirect::to("/").into_response();
    }

    // Bridge authenticated Panel-Probe admin session (`panel_session`) into embedded monitor-hub
    // so admins logged into Panel-Probe can view/manage `/status` & `/status/admin` seamlessly.
    if panel_authed {
        if let Some(hub) = &state.embedded_monitor {
            let has_mon_cookie = crate::auth::extract_cookie(req.headers(), "monitor_session").is_some();
            if !has_mon_cookie {
                if let Ok(mon_tok) = hub.internal_admin_session_token() {
                    let existing = req
                        .headers()
                        .get(header::COOKIE)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .trim();
                    let next_cookie = if existing.is_empty() {
                        format!("monitor_session={mon_tok}")
                    } else {
                        format!("{existing}; monitor_session={mon_tok}")
                    };
                    if let Ok(val) = HeaderValue::from_str(&next_cookie) {
                        req.headers_mut().insert(header::COOKIE, val);
                    }
                }
            }
        }
    }

    let resp = next.run(req).await;
    if is_ws || resp.status() == StatusCode::SWITCHING_PROTOCOLS {
        return resp;
    }

    let (mut parts, body) = resp.into_parts();
    if let Some(loc) = parts.headers.get(header::LOCATION).and_then(|v| v.to_str().ok()) {
        if loc.starts_with('/') && !loc.starts_with("/status") {
            let prefixed = if loc == "/" {
                "/status".to_string()
            } else {
                format!("/status{loc}")
            };
            if let Ok(val) = HeaderValue::from_str(&prefixed) {
                parts.headers.insert(header::LOCATION, val);
            }
        }
    }

    let ct_str = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let is_html = ct_str.contains("text/html");
    let is_js = ct_str.contains("javascript");
    let is_css = ct_str.contains("text/css");
    let is_theme_cfg_json =
        ct_str.contains("application/json") && req_path.starts_with("/api/themes/") && req_path.ends_with("/config");
    if (!is_html && !is_js && !is_css && !is_theme_cfg_json)
        || parts.status == StatusCode::NO_CONTENT
        || parts.status == StatusCode::NOT_MODIFIED
    {
        return Response::from_parts(parts, body);
    }

    let bytes = axum::body::to_bytes(body, 16 * 1024 * 1024)
        .await
        .unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let rewritten = if is_theme_cfg_json {
        text.replace("\"/assets/", "\"/status/r2/assets/")
            .replace("\"/images/", "\"/status/r2/images/")
    } else {
        rewrite_status_text(&text, is_html, is_js, is_css, !is_admin_route)
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.remove(header::ETAG);
    parts
        .headers
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    Response::from_parts(parts, Body::from(rewritten))
}

pub fn build_embedded_status_router(
    hub: std::sync::Arc<monitor_embed::EmbeddedMonitor>,
    state: AppState,
) -> axum::Router {
    hub.router
        .clone()
        .layer(axum::middleware::from_fn_with_state(
            state,
            status_rewrite_middleware,
        ))
}

/// Proxies `/status` and `/status/*` to the internal `monitor-probe/monitor` server.
pub async fn proxy_status_page(
    State(state): State<AppState>,
    req: axum::extract::Request,
) -> Response {
    let Some(monitor_url) = &state.config.monitor_url else {
        return Html("<h2>Monitor Probe not running</h2><p>Start monitor-probe/monitor and pass --monitor-url to enable the public status page.</p>").into_response();
    };
    let path_and_q = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");
    let stripped = path_and_q
        .strip_prefix("/status")
        .unwrap_or(path_and_q);
    let target_path = if stripped.is_empty() { "/" } else { stripped };
    let inject_shim = !target_path.starts_with("/admin");
    let target_url = format!("{}{}", monitor_url.trim_end_matches('/'), target_path);

    let req_method = reqwest::Method::from_bytes(req.method().as_str().as_bytes())
        .unwrap_or(reqwest::Method::GET);
    let mut up_req = state.http.request(req_method, &target_url);
    for hdr_name in [
        header::HOST,
        header::COOKIE,
        header::CONTENT_TYPE,
        header::AUTHORIZATION,
        header::ORIGIN,
        header::REFERER,
        header::HeaderName::from_static("x-forwarded-proto"),
        header::HeaderName::from_static("x-forwarded-for"),
    ] {
        if let Some(val) = req.headers().get(&hdr_name) {
            if let Ok(s) = val.to_str() {
                up_req = up_req.header(hdr_name.as_str(), s);
            }
        }
    }
    let body_bytes = axum::body::to_bytes(req.into_body(), 8 * 1024 * 1024)
        .await
        .unwrap_or_default();
    if !body_bytes.is_empty() {
        up_req = up_req.body(body_bytes.to_vec());
    }

    match up_req.send().await {
        Ok(up) => {
            let status = StatusCode::from_u16(up.status().as_u16()).unwrap_or(StatusCode::OK);
            let ct = up
                .headers()
                .get(header::CONTENT_TYPE)
                .cloned()
                .unwrap_or_else(|| HeaderValue::from_static("text/html; charset=utf-8"));
            let ct_str = ct.to_str().unwrap_or("").to_string();
            let set_cookies: Vec<HeaderValue> = up
                .headers()
                .get_all(header::SET_COOKIE)
                .iter()
                .cloned()
                .collect();
            let cache_ctrl = up.headers().get(header::CACHE_CONTROL).cloned();
            let bytes = up.bytes().await.unwrap_or_default();

            let is_html = ct_str.contains("text/html");
            let is_js = ct_str.contains("javascript");
            let is_css = ct_str.contains("text/css");
            let body = if is_html || is_js || is_css {
                let text = String::from_utf8_lossy(&bytes);
                Body::from(rewrite_status_text(&text, is_html, is_js, is_css, inject_shim))
            } else {
                Body::from(bytes)
            };
            let mut resp = Response::new(body);
            *resp.status_mut() = status;
            resp.headers_mut().insert(header::CONTENT_TYPE, ct);
            if let Some(cc) = cache_ctrl {
                resp.headers_mut().insert(header::CACHE_CONTROL, cc);
            }
            for sc in set_cookies {
                resp.headers_mut().append(header::SET_COOKIE, sc);
            }
            resp
        }
        Err(_) => (StatusCode::BAD_GATEWAY, "status backend unreachable").into_response(),
    }
}

/// Proxies `/status/api/ws` WebSocket to internal `monitor-probe/monitor` `/api/ws`.
pub async fn proxy_status_ws(
    ws: axum::extract::WebSocketUpgrade,
    headers: HeaderMap,
    State(state): State<AppState>,
) -> Response {
    let Some(monitor_url) = state.config.monitor_url.clone() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "monitor-probe not configured").into_response();
    };
    let cookie_hdr = headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);
    ws.on_upgrade(move |client_ws| async move {
        use futures_util::{SinkExt, StreamExt};
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        use tokio_tungstenite::tungstenite::Message as TungMsg;
        use axum::extract::ws::Message as AxumMsg;

        let upstream = monitor_url
            .trim_end_matches('/')
            .replacen("http://", "ws://", 1)
            .replacen("https://", "wss://", 1)
            + "/api/ws";
        let Ok(mut req) = upstream.into_client_request() else {
            return;
        };
        if let Some(c) = cookie_hdr {
            if let Ok(val) = c.parse() {
                req.headers_mut().insert(header::COOKIE, val);
            }
        }
        let Ok((up_ws, _)) = tokio_tungstenite::connect_async(req).await else {
            return;
        };
        let (mut c_tx, mut c_rx) = client_ws.split();
        let (mut u_tx, mut u_rx) = up_ws.split();
        let c2u = async {
            while let Some(Ok(m)) = c_rx.next().await {
                let mapped = match m {
                    AxumMsg::Text(t) => TungMsg::Text(t.to_string().into()),
                    AxumMsg::Binary(b) => TungMsg::Binary(b),
                    AxumMsg::Ping(p) => TungMsg::Ping(p),
                    AxumMsg::Pong(p) => TungMsg::Pong(p),
                    AxumMsg::Close(_) => break,
                };
                if u_tx.send(mapped).await.is_err() {
                    break;
                }
            }
        };
        let u2c = async {
            while let Some(Ok(m)) = u_rx.next().await {
                let mapped = match m {
                    TungMsg::Text(t) => AxumMsg::Text(t.to_string().into()),
                    TungMsg::Binary(b) => AxumMsg::Binary(b),
                    TungMsg::Ping(p) => AxumMsg::Ping(p),
                    TungMsg::Pong(p) => AxumMsg::Pong(p),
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

pub async fn serve_spa_index(state: &AppState) -> Response {
    let index_path = state.config.web_dir.join("index.html");
    match tokio::fs::read_to_string(&index_path).await {
        Ok(html) => Html(html).into_response(),
        Err(_) => Html(
            "<!doctype html><html><body><h3>Panel-Probe Frontend not built yet</h3><p>Run <code>pnpm --dir web build</code>.</p></body></html>",
        )
        .into_response(),
    }
}

/// Public ACME HTTP-01 challenge responder (`GET /.well-known/acme-challenge/{token}`).
pub async fn acme_http01_challenge(
    Path(token): Path<String>,
    State(state): State<AppState>,
) -> Response {
    let guard = state.http01_challenges.read().await;
    if let Some(key_auth) = guard.get(&token) {
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            key_auth.clone(),
        )
            .into_response();
    }
    (StatusCode::NOT_FOUND, "challenge token not found").into_response()
}

#[cfg(test)]
mod tests {
    use super::rewrite_status_text;

    #[test]
    fn rewrite_status_html_injects_shim_only_for_public_theme() {
        let public_html = r#"<html><head><script src="/assets/app.js"></script></head><body></body></html>"#;
        let rewritten_pub = rewrite_status_text(public_html, true, false, false, true);
        assert!(rewritten_pub.contains("var P='/status'"));
        assert!(rewritten_pub.contains("STATUS_RESTORE_MODULE_SHIM") || rewritten_pub.contains("p!==P&&p.indexOf"));
        assert!(rewritten_pub.contains("\"/status/r2/assets/app.js\""));

        let admin_html = r#"<html><head><link rel="icon" href="/admin/favicon.svg" /><script src="/admin/assets/index.js"></script></head><body></body></html>"#;
        let rewritten_admin = rewrite_status_text(admin_html, true, false, false, false);
        assert!(!rewritten_admin.contains("var P='/status'"));
        assert!(rewritten_admin.contains("\"/status/r2/admin/assets/index.js\""));
        assert!(rewritten_admin.contains("\"/status/admin/favicon.svg\""));

        let admin_js = r#"fetch(`/api${e}`);icon="/favicon.svg?theme";p="/admin/ping";jsx("a",{href:`/`})"#;
        let rewritten_js = rewrite_status_text(admin_js, false, true, false, false);
        assert!(rewritten_js.contains("`/status/api${e}`"));
        assert!(rewritten_js.contains("\"/status/favicon.svg?theme\""));
        assert!(rewritten_js.contains("\"/status/admin/ping\""));
        assert!(rewritten_js.contains("href:`/status`"));
    }
}
