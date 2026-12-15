use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::mpsc;

use crate::agent_hub::AgentHub;
use crate::db::Db;
use crate::ssrf::validate_external_url;

#[derive(Debug, Clone)]
pub struct AlertEvent {
    pub event_key: String,
    pub title: String,
    pub message: String,
    pub level: String, // info | warn | critical
    pub target_tg_chat_id: Option<String>,
}

#[derive(Clone)]
pub struct Notifier {
    tx: mpsc::Sender<AlertEvent>,
}

impl Notifier {
    pub fn spawn(db: Db) -> Self {
        let (tx, mut rx) = mpsc::channel::<AlertEvent>(128);
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("notify http client");

        tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                let bot_token = get_str(&db, "telegram_bot_token").await;
                if let Some(direct_chat) = ev.target_tg_chat_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    if !bot_token.is_empty() {
                        let text = format!("{}\n{}", ev.title, ev.message);
                        send_tg_text(&http, &bot_token, direct_chat, &text).await;
                    }
                    continue;
                }

                if !get_bool(&db, "notify_enabled", true).await && ev.event_key != "test" {
                    continue;
                }
                let allowed_events = get_str(&db, "notify_events").await;
                if ev.event_key != "test" && ev.event_key != "general" && !allowed_events.is_empty() {
                    let list: Vec<&str> = allowed_events.split(',').map(str::trim).collect();
                    if !list.iter().any(|k| *k == ev.event_key) {
                        continue;
                    }
                }

                let chat_id = get_str(&db, "telegram_chat_id").await;
                let webhook = get_str(&db, "webhook_url").await;
                let allow_local = get_bool(&db, "fetch_allow_local", false).await;

                if !bot_token.is_empty() && !chat_id.is_empty() {
                    let url = format!("https://api.telegram.org/bot{bot_token}/sendMessage");
                    let text = format!("[{}] {}\n{}", ev.level.to_uppercase(), ev.title, ev.message);
                    let _ = http
                        .post(url)
                        .json(&json!({ "chat_id": chat_id, "text": text }))
                        .send()
                        .await;
                }

                if !webhook.is_empty() && (allow_local || validate_external_url(&webhook).await.is_ok()) {
                    let _ = http
                        .post(&webhook)
                        .json(&json!({
                            "event": ev.event_key,
                            "level": ev.level,
                            "title": ev.title,
                            "message": ev.message
                        }))
                        .send()
                        .await;
                }
            }
        });

        Self { tx }
    }

    pub fn send(&self, level: &str, title: impl Into<String>, message: impl Into<String>) {
        self.send_event("general", level, title, message);
    }

    pub fn send_event(
        &self,
        event_key: &str,
        level: &str,
        title: impl Into<String>,
        message: impl Into<String>,
    ) {
        let _ = self.tx.try_send(AlertEvent {
            event_key: event_key.to_string(),
            level: level.to_string(),
            title: title.into(),
            message: message.into(),
            target_tg_chat_id: None,
        });
    }

    pub fn send_direct_tg(
        &self,
        chat_id: impl Into<String>,
        title: impl Into<String>,
        message: impl Into<String>,
    ) {
        let _ = self.tx.try_send(AlertEvent {
            event_key: "direct_user".into(),
            level: "info".into(),
            title: title.into(),
            message: message.into(),
            target_tg_chat_id: Some(chat_id.into()),
        });
    }
}

async fn get_bool(db: &Db, key: &str, default_val: bool) -> bool {
    db.get_setting(key)
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(default_val)
}

async fn get_str(db: &Db, key: &str) -> String {
    db.get_setting(key)
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToOwned::to_owned))
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// Long-polling Telegram Bot command handler (`/help`, `/status`, `/users`, `/backup`).
/// Only responds to messages originating from the configured `telegram_chat_id`.
pub fn spawn_telegram_bot(db: Db, hub: AgentHub, data_dir: PathBuf) {
    tokio::spawn(async move {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(35))
            .build()
            .expect("tg bot http");
        let mut offset: i64 = 0;

        loop {
            let bot_token = get_str(&db, "telegram_bot_token").await;
            let allowed_chat = get_str(&db, "telegram_chat_id").await;
            if bot_token.is_empty() || allowed_chat.is_empty() {
                tokio::time::sleep(Duration::from_secs(15)).await;
                continue;
            }

            let url = format!(
                "https://api.telegram.org/bot{bot_token}/getUpdates?timeout=25&offset={offset}"
            );
            let Ok(resp) = http.get(&url).send().await else {
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            };
            let Ok(val) = resp.json::<Value>().await else {
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            };
            let Some(updates) = val.get("result").and_then(|r| r.as_array()) else {
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            };

            for upd in updates {
                if let Some(uid) = upd.get("update_id").and_then(|v| v.as_i64()) {
                    offset = offset.max(uid + 1);
                }
                let msg = &upd["message"];
                let chat_id = msg["chat"]["id"]
                    .as_i64()
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                if chat_id != allowed_chat {
                    continue;
                }
                let text = msg["text"].as_str().unwrap_or("").trim();
                if !text.starts_with('/') {
                    continue;
                }
                let cmd = text.split_whitespace().next().unwrap_or("");
                match cmd {
                    "/help" | "/start" => {
                        send_tg_text(
                            &http,
                            &bot_token,
                            &chat_id,
                            "Panel-Probe Bot Commands:\n/status - Live node & CPU/RAM overview\n/users - Member traffic & quota report\n/backup - Export SQLite database snapshot",
                        )
                        .await;
                    }
                    "/status" => {
                        let nodes = db.list_nodes().await.unwrap_or_default();
                        let sessions = hub.sessions.read().await;
                        let mut lines = vec![format!("Nodes: {} total", nodes.len())];
                        for n in nodes {
                            let sys_str = sessions
                                .get(&n.id)
                                .and_then(|s| s.system_metrics.as_ref())
                                .map(|m| {
                                    let mem_gb = (m.mem_used_bytes as f64) / 1073741824.0;
                                    format!("CPU {:.1}% | RAM {:.2}GB", m.cpu_percent, mem_gb)
                                })
                                .unwrap_or_else(|| "no live telemetry".into());
                            lines.push(format!("• {} {} [{}] - {}", n.flag_emoji, n.name, n.status, sys_str));
                        }
                        send_tg_text(&http, &bot_token, &chat_id, &lines.join("\n")).await;
                    }
                    "/users" => {
                        let users = db.list_users().await.unwrap_or_default();
                        let plans = db.list_plans().await.unwrap_or_default();
                        let mut lines = vec!["Active Members:".to_string()];
                        for u in users.into_iter().filter(|u| u.role == "member") {
                            let p_lim = u
                                .plan_id
                                .as_ref()
                                .and_then(|pid| plans.iter().find(|p| &p.id == pid))
                                .map(|p| p.traffic_limit_bytes)
                                .unwrap_or(0);
                            let lim = u.traffic_limit_bytes.unwrap_or(p_lim);
                            let used_gb =
                                ((u.traffic_used_up + u.traffic_used_down) as f64) / 1073741824.0;
                            let lim_str = if lim > 0 {
                                format!("{:.1}GB", (lim as f64) / 1073741824.0)
                            } else {
                                "∞".into()
                            };
                            lines.push(format!("• {} [{}]: {:.2}GB / {}", u.username, u.status, used_gb, lim_str));
                        }
                        send_tg_text(&http, &bot_token, &chat_id, &lines.join("\n")).await;
                    }
                    "/backup" => {
                        let tmp = data_dir.join(format!("tg-backup-{}.db", chrono::Utc::now().timestamp()));
                        match db.create_hot_backup(tmp.clone()).await {
                            Ok(()) => {
                                if let Ok(bytes) = tokio::fs::read(&tmp).await {
                                    let part = reqwest::multipart::Part::bytes(bytes)
                                        .file_name("panel-probe-backup.db");
                                    let form = reqwest::multipart::Form::new()
                                        .text("chat_id", chat_id.clone())
                                        .part("document", part);
                                    let _ = http
                                        .post(format!("https://api.telegram.org/bot{bot_token}/sendDocument"))
                                        .multipart(form)
                                        .send()
                                        .await;
                                }
                                let _ = tokio::fs::remove_file(&tmp).await;
                            }
                            Err(e) => {
                                send_tg_text(&http, &bot_token, &chat_id, &format!("Backup failed: {e:#}")).await;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    });
}

async fn send_tg_text(http: &reqwest::Client, token: &str, chat_id: &str, text: &str) {
    let url = format!("https://api.telegram.org/bot{token}/sendMessage");
    let _ = http
        .post(url)
        .json(&json!({ "chat_id": chat_id, "text": text }))
        .send()
        .await;
}
