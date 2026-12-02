use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{header, request::Parts, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::crypto::sha256_hex;
use crate::AppState;

pub const SESSION_COOKIE: &str = "pp_session";

/// Simple in-memory fixed-window IP rate limiter for login and public token endpoints.
pub struct IpRateLimiter {
    max_requests: u32,
    window: Duration,
    buckets: Mutex<HashMap<IpAddr, (u32, Instant)>>,
}

impl IpRateLimiter {
    pub fn new(max_requests: u32, window: Duration) -> Self {
        Self {
            max_requests,
            window,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    pub fn allow(&self, ip: IpAddr) -> bool {
        let mut map = self.buckets.lock().expect("rate limiter lock");
        let now = Instant::now();
        if map.len() > 4096 {
            map.retain(|_, (_, ts)| now.duration_since(*ts) < self.window);
        }
        let entry = map.entry(ip).or_insert((0, now));
        if now.duration_since(entry.1) >= self.window {
            *entry = (1, now);
            return true;
        }
        if entry.0 >= self.max_requests {
            return false;
        }
        entry.0 += 1;
        true
    }
}

pub fn client_ip(
    headers: &HeaderMap,
    peer: Option<&axum::extract::Extension<ConnectInfo<SocketAddr>>>,
) -> IpAddr {
    if let Some(cf) = headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()) {
        if let Ok(ip) = cf.trim().parse::<IpAddr>() {
            return ip;
        }
    }
    if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        if let Some(first) = xff.split(',').next() {
            if let Ok(ip) = first.trim().parse::<IpAddr>() {
                return ip;
            }
        }
    }
    peer.map(|c| c.0 .0.ip())
        .unwrap_or_else(|| "127.0.0.1".parse().unwrap())
}

pub struct AdminUser {
    pub user_id: String,
    pub username: String,
}

pub struct SessionUser(pub crate::db::models::UserRow);

pub struct AuthRejection;

impl IntoResponse for AuthRejection {
    fn into_response(self) -> Response {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "unauthorized" })),
        )
            .into_response()
    }
}

pub fn extract_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=') {
            if k.trim() == name {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = AuthRejection;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            .map(ToOwned::to_owned)
            .or_else(|| extract_cookie(&parts.headers, SESSION_COOKIE))
            .ok_or(AuthRejection)?;

        let token_hash = sha256_hex(&token);
        let session = state
            .db
            .verify_admin_session(&token_hash)
            .await
            .map_err(|_| AuthRejection)?
            .ok_or(AuthRejection)?;

        Ok(AdminUser {
            user_id: session.0,
            username: session.1,
        })
    }
}

impl FromRequestParts<AppState> for SessionUser {
    type Rejection = AuthRejection;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            .map(ToOwned::to_owned)
            .or_else(|| extract_cookie(&parts.headers, SESSION_COOKIE))
            .ok_or(AuthRejection)?;

        let token_hash = sha256_hex(&token);
        let user = state
            .db
            .verify_any_session(&token_hash)
            .await
            .map_err(|_| AuthRejection)?
            .ok_or(AuthRejection)?;
        Ok(SessionUser(user))
    }
}
