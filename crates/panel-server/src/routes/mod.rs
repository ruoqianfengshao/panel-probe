pub mod admin_api;
pub mod public;

use axum::{
    routing::{any, delete, get, post, put},
    Router,
};
use tower_http::services::{ServeDir, ServeFile};

use crate::agent_hub::{agent_pull_sync_handler, control_ws_handler, probe_ws_proxy_handler};
use crate::AppState;

pub fn build_admin_api_router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(admin_api::login))
        .route("/auth/logout", post(admin_api::logout))
        .route("/auth/me", get(admin_api::me))
        .route("/auth/password", post(admin_api::change_password))
        .route("/overview", get(admin_api::overview))
        .route("/nodes", get(admin_api::list_nodes).post(admin_api::create_node))
        .route(
            "/nodes/{id}",
            put(admin_api::update_node).delete(admin_api::delete_node),
        )
        .route("/nodes/{id}/rotate-token", post(admin_api::rotate_node_token))
        .route("/nodes/{id}/sync", post(admin_api::sync_node_now))
        .route("/nodes/{id}/op", post(admin_api::exec_node_op))
        .route("/nodes/{id}/kernels", put(admin_api::update_node_kernel))
        .route("/backup", get(admin_api::download_db_backup))
        .route(
            "/certificates",
            get(admin_api::list_certificates).post(admin_api::upsert_certificate),
        )
        .route("/certificates/{id}/issue", post(admin_api::issue_certificate))
        .route("/certificates/{id}", delete(admin_api::delete_certificate))
        .route("/tools/reality-keypair", post(admin_api::gen_reality_keypair))
        .route("/inbound-templates", get(admin_api::list_inbound_templates))
        .route(
            "/inbounds",
            get(admin_api::list_inbounds).post(admin_api::create_inbound),
        )
        .route("/inbounds/batch-deploy", post(admin_api::batch_deploy_inbound))
        .route(
            "/inbounds/{id}",
            put(admin_api::update_inbound).delete(admin_api::delete_inbound),
        )
        .route(
            "/outbounds",
            get(admin_api::list_outbounds).post(admin_api::upsert_outbound),
        )
        .route("/outbounds/{id}", delete(admin_api::delete_outbound))
        .route(
            "/forwards",
            get(admin_api::list_forwards).post(admin_api::upsert_forward),
        )
        .route("/forwards/{id}", delete(admin_api::delete_forward))
        .route("/plans", get(admin_api::list_plans).post(admin_api::upsert_plan))
        .route("/plans/{id}", delete(admin_api::delete_plan))
        .route("/users", get(admin_api::list_users).post(admin_api::create_user))
        .route(
            "/users/{id}",
            put(admin_api::update_user).delete(admin_api::delete_user),
        )
        .route("/users/{id}/timed-sub", post(admin_api::open_timed_sub))
        .route("/users/{id}/reset-creds", post(admin_api::reset_user_creds))
        .route("/users/{id}/reset-traffic", post(admin_api::reset_user_traffic))
        .route(
            "/users/{id}/sub-config",
            get(admin_api::get_user_sub_config).put(admin_api::put_user_sub_config),
        )
        .route(
            "/external-sources",
            get(admin_api::list_external_sources).post(admin_api::upsert_external_source),
        )
        .route(
            "/external-sources/{id}/sync",
            post(admin_api::sync_external_source),
        )
        .route(
            "/external-sources/{id}",
            delete(admin_api::delete_external_source),
        )
        .route(
            "/rule-providers",
            get(admin_api::list_rule_providers).post(admin_api::upsert_rule_provider),
        )
        .route(
            "/rule-providers/{id}/sync",
            post(admin_api::sync_rule_provider_now),
        )
        .route(
            "/rule-providers/{id}",
            delete(admin_api::delete_rule_provider),
        )
        .route(
            "/sub-templates",
            get(admin_api::list_sub_templates).post(admin_api::upsert_sub_template),
        )
        .route(
            "/sub-templates/{id}",
            delete(admin_api::delete_sub_template),
        )
        .route("/subscriptions/preview", get(admin_api::preview_subscription))
        .route(
            "/settings",
            get(admin_api::get_settings).put(admin_api::put_settings),
        )
        .route("/notify/test", post(admin_api::test_notify))
        .route("/audit-logs", get(admin_api::list_audit_logs))
}

pub fn build_main_router(state: AppState, include_admin: bool) -> Router {
    let web_dir = state.config.web_dir.clone();
    let index_file = web_dir.join("index.html");
    let spa_service = ServeDir::new(&web_dir).not_found_service(ServeFile::new(index_file));

    let mut app = Router::new()
        // Public subscription & friend portal
        .route("/s/{token}", get(public::subscription_handler))
        .route("/api/portal/{token}", get(public::portal_info_handler))
        .route("/rules/{name}", get(public::serve_rule_provider))
        // Status page proxy to monitor-probe
        .route("/status", any(public::proxy_status_page))
        .route("/status/api/ws", get(public::proxy_status_ws))
        .route("/status/{*rest}", any(public::proxy_status_page))
        // Agent Gateway & Kernel asset distribution
        .route("/ws/control", get(control_ws_handler))
        .route("/ws/probe", get(probe_ws_proxy_handler))
        .route("/api/agent/v1/sync", post(agent_pull_sync_handler))
        .route(
            "/assets/kernels/{kernel}/{version}/{arch}",
            get(public::relay_kernel_binary),
        )
        .route(
            "/assets/agent/{filename}",
            get(public::serve_agent_binary),
        )
        .route(
            "/install-agent.sh",
            get(|| async {
                (
                    [(
                        axum::http::header::CONTENT_TYPE,
                        "text/x-shellscript; charset=utf-8",
                    )],
                    include_str!("../../../../deploy/install-agent.sh"),
                )
            }),
        );

    if include_admin {
        let prefix = state.config.admin_prefix.clone();
        let api_prefix = if prefix == "/admin" {
            "/api/admin".to_string()
        } else {
            format!("{prefix}/api")
        };
        app = app.nest(&api_prefix, build_admin_api_router());
        app.fallback_service(spa_service).with_state(state)
    } else {
        // Admin is bound on a separate isolated listener: only expose Vite static assets needed by /s/:token PortalPage
        let assets_dir = web_dir.join("assets");
        app.nest_service("/assets", ServeDir::new(assets_dir))
            .with_state(state)
    }
}

pub fn build_admin_only_router(state: AppState) -> Router {
    let web_dir = state.config.web_dir.clone();
    let index_file = web_dir.join("index.html");
    let spa_service = ServeDir::new(&web_dir).not_found_service(ServeFile::new(index_file));

    Router::new()
        .nest("/api/admin", build_admin_api_router())
        .fallback_service(spa_service)
        .with_state(state)
}
