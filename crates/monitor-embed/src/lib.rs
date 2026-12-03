#![allow(dead_code, unused_imports)]

#[macro_export]
macro_rules! refuse {
    ($($arg:tt)*) => {
        return Err(anyhow::Error::msg($crate::Shown(format!($($arg)*))))
    };
}

#[path = "../../../vendor/monitor-server/src/agent_ws.rs"]
pub mod agent_ws;
pub mod api {
    include!(concat!(env!("OUT_DIR"), "/upstream_api.rs"));
}
#[path = "../../../vendor/monitor-server/src/auth.rs"]
pub mod auth;
pub mod db {
    include!(concat!(env!("OUT_DIR"), "/upstream_db.rs"));
}
#[path = "../../../vendor/monitor-server/src/frontend.rs"]
pub mod frontend;
#[path = "../../../vendor/monitor-server/src/notify.rs"]
pub mod notify;
#[path = "../../../vendor/monitor-server/src/recurring.rs"]
pub mod recurring;
#[path = "../../../vendor/monitor-server/src/zone.rs"]
pub mod zone;

include!(concat!(env!("OUT_DIR"), "/upstream_main.rs"));

mod embed_impl {
    use super::*;

    /// Handle to the in-process Monitor-Probe hub engine (`vendor/monitor-server`),
    /// running on its own independent SQLite database (`monitor.db`) and themes dir
    /// inside the single `panel-server` process.
    #[derive(Clone)]
    pub struct EmbeddedMonitor {
        pub app: Shared,
        pub router: axum::Router,
        pub db_path: std::path::PathBuf,
        pub themes_dir: std::path::PathBuf,
        internal_session: std::sync::Arc<std::sync::Mutex<Option<(String, i64)>>>,
    }

    impl EmbeddedMonitor {
        /// Initializes an independent `monitor.db` + `themes` directory (creating fresh
        /// schema automatically on first boot) and spawns Monitor-Probe's background
        /// housekeeping, metric batching, and notification tasks on the Tokio runtime.
        pub fn start(
            db_path: &std::path::Path,
            themes_dir: &std::path::Path,
            site: &str,
        ) -> anyhow::Result<Self> {
            if let Some(parent) = db_path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            std::fs::create_dir_all(themes_dir)?;
            let db_str = db_path.to_string_lossy().into_owned();
            if let Err(e) = db::temp_files_beside(&db_str) {
                tracing::warn!("monitor SQLite temp files fallback: {e:#}");
            }
            let (notes, inbox) = tokio::sync::mpsc::channel(notify::QUEUE);
            let app = std::sync::Arc::new(App::new(
                db::Db::open(&db_str)?,
                site.trim_end_matches('/').to_string(),
                themes_dir.to_path_buf(),
                notes,
            ));
            if app.db.get("admin_password_hash").is_none() {
                // Fresh bootstrap: initialize admin_password_hash quietly without hijacking panel-server's stdout
                if let Ok(pw) = auth::hash_password(&auth::random_token()[..24]) {
                    let _ = app.db.replace_password(&pw);
                }
            }
            if let Err(e) = notify::unpin_default_text(&app) {
                tracing::warn!("clearing monitor default notify text failed: {e:#}");
            }

            tokio::spawn(housekeeping(app.clone()));
            tokio::spawn(commit_batches(app.clone()));
            tokio::spawn(notify::deliver(app.clone(), inbox));
            tokio::spawn(notify::watch(app.clone()));

            let router = router(app.clone());
            Ok(Self {
                app,
                router,
                db_path: db_path.to_path_buf(),
                themes_dir: themes_dir.to_path_buf(),
                internal_session: std::sync::Arc::new(std::sync::Mutex::new(None)),
            })
        }

        /// Returns a cached 24h `monitor_session` token stored in `monitor.db`, allowing
        /// authenticated Panel-Probe admins to access `/status` & `/status/admin` seamlessly.
        pub fn internal_admin_session_token(&self) -> anyhow::Result<String> {
            let now = chrono::Utc::now().timestamp();
            let mut guard = self.internal_session.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((tok, exp)) = guard.as_ref() {
                if now + 3600 < *exp {
                    return Ok(tok.clone());
                }
            }
            let tok = auth::random_token();
            let exp = now + 86_400;
            self.app.db.create_session(&auth::sha256(&tok), exp)?;
            *guard = Some((tok.clone(), exp));
            Ok(tok)
        }

        /// Reads all visible nodes and live telemetry directly from monitor-hub's in-memory snapshot/DB.
        pub fn list_nodes(&self) -> anyhow::Result<Vec<serde_json::Value>> {
            api::with_visible_nodes(&self.app, true, |views| {
                views
                    .iter()
                    .filter_map(|v| serde_json::to_value(v).ok())
                    .collect()
            })
        }

        /// Provisions a node inside the independent `monitor.db` using Monitor-Probe's own DB layer
        /// and returns `(probe_node_id, agent_probe_token)`.
        pub fn provision_node(&self, name: &str) -> anyhow::Result<(String, String)> {
            let trimmed = name.trim();
            let node_name = if trimmed.is_empty() { "node" } else { trimmed };
            let node: db::Node = serde_json::from_value(serde_json::json!({
                "name": node_name,
                "public": true
            }))?;
            let token = auth::random_token();
            let id = self.app.db.create_node(&node, &token)?;
            api::invalidate_snapshot(&self.app);
            Ok((id.to_string(), token))
        }

        /// Fetches an existing node's Monitor-Probe token for unified `node-agent --probe-token`.
        pub fn node_token(&self, id: i64) -> anyhow::Result<Option<String>> {
            Ok(self.app.db.node(id)?.map(|n| n.token))
        }

        /// Returns the standalone agent endpoints (`/api/agent/ws`, `/api/agent/echo`, `/api/agent/register`)
        /// without monitor-hub's frontend fallback, safe to merge at panel-server's root router.
        pub fn agent_routes(&self) -> axum::Router {
            axum::Router::new()
                .route("/api/agent/ws", axum::routing::get(agent_ws::handler))
                .route("/api/agent/echo", axum::routing::get(agent_ws::echo))
                .route("/api/agent/register", axum::routing::post(api::agent_register))
                .with_state(self.app.clone())
        }

        /// Handles an incoming `monitor-agent` / `node-agent --probe-token` WebSocket directly in-process.
        pub async fn agent_ws(
            &self,
            ws: axum::extract::ws::WebSocketUpgrade,
            peer: std::net::SocketAddr,
            headers: axum::http::HeaderMap,
        ) -> axum::response::Response {
            agent_ws::handler(
                axum::extract::State(self.app.clone()),
                axum::extract::ConnectInfo(peer),
                headers,
                ws,
            )
            .await
        }

        /// Lists installed Monitor-Probe status themes (including builtin default and external themes).
        pub fn list_themes(&self) -> anyhow::Result<Vec<frontend::Theme>> {
            let mut themes = frontend::themes(&self.app)?;
            for theme in &mut themes {
                theme.preview = frontend::preview(&self.app.themes, &theme.short).is_some();
            }
            Ok(themes)
        }

        pub async fn theme_preview(&self, short: &str) -> axum::response::Response {
            api::theme_preview(
                api::Admin,
                axum::extract::State(self.app.clone()),
                axum::extract::Path(short.to_string()),
            )
            .await
        }

        pub fn theme_config(&self, short: &str) -> anyhow::Result<serde_json::Value> {
            if !frontend::valid_short(short) {
                anyhow::bail!("invalid theme identifier");
            }
            let raw = self
                .app
                .db
                .lookup(&format!("theme_config:{short}"))?
                .unwrap_or_else(|| "{}".to_string());
            Ok(serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({})))
        }

        pub async fn save_theme_config(
            &self,
            short: &str,
            values: serde_json::Map<String, serde_json::Value>,
        ) -> axum::response::Response {
            api::save_theme_config(
                api::Admin,
                axum::extract::State(self.app.clone()),
                axum::extract::Path(short.to_string()),
                axum::Json(values),
            )
            .await
        }

        pub async fn install_theme(&self, url: &str) -> axum::response::Response {
            let Ok(repo) = serde_json::from_value(serde_json::json!({ "url": url })) else {
                return (
                    axum::http::StatusCode::BAD_REQUEST,
                    axum::Json(serde_json::json!({ "error": "invalid theme url" })),
                )
                    .into_response();
            };
            api::install_theme(
                api::Admin,
                axum::extract::State(self.app.clone()),
                axum::Json(repo),
            )
            .await
        }

        pub async fn update_theme(&self, short: &str) -> axum::response::Response {
            api::update_theme(
                api::Admin,
                axum::extract::State(self.app.clone()),
                axum::extract::Path(short.to_string()),
            )
            .await
        }

        pub async fn delete_theme(&self, short: &str) -> axum::response::Response {
            api::delete_theme(
                api::Admin,
                axum::extract::State(self.app.clone()),
                axum::extract::Path(short.to_string()),
            )
            .await
        }

        pub async fn upload_theme_archive(&self, bytes: Vec<u8>) -> anyhow::Result<frontend::Theme> {
            let themes_dir = self.app.themes.clone();
            tokio::task::spawn_blocking(move || {
                frontend::install(&themes_dir, std::io::Cursor::new(bytes), None)
            })
            .await?
        }

        pub fn settings_json(&self) -> serde_json::Value {
            serde_json::json!({
                "public_page": self.app.public_page(),
                "site_name": self.app.db.get("site_name").unwrap_or_default(),
                "theme": self.app.db.get("theme").unwrap_or_default(),
                "retention_days": self.app.db.retention_days().to_string(),
                "timezone": self.app.db.get("timezone").unwrap_or_default(),
                "timezone_system": zone::Zone::system_name(),
                "github_proxy": self.app.db.get("github_proxy").unwrap_or_default(),
            })
        }

        pub async fn save_settings(
            &self,
            headers: axum::http::HeaderMap,
            body: serde_json::Value,
        ) -> axum::response::Response {
            api::save_settings(
                api::Admin,
                axum::extract::State(self.app.clone()),
                headers,
                axum::Json(body),
            )
            .await
        }
    }
}

pub use embed_impl::EmbeddedMonitor;
