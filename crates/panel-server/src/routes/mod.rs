pub mod admin_api;
pub mod ext_api;
pub mod public;

use axum::{
    response::IntoResponse,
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
        .route("/auth/passkeys", get(ext_api::list_passkeys))
        .route("/auth/passkeys/{id}", delete(ext_api::delete_passkey))
        .route("/auth/passkey/register-options", post(ext_api::passkey_register_options))
        .route("/auth/passkey/register-verify", post(ext_api::passkey_register_verify))
        .route("/auth/passkey/login-options", post(ext_api::passkey_login_options))
        .route("/auth/passkey/login-verify", post(ext_api::passkey_login_verify))
        .route("/auth/github/start", get(ext_api::github_oauth_start))
        .route("/auth/github/callback", get(ext_api::github_oauth_callback))
        .route("/auth/github/unbind", post(ext_api::github_unbind))
        .route("/auth/totp/setup", post(ext_api::totp_setup))
        .route("/auth/totp/enable", post(ext_api::totp_enable))
        .route("/auth/totp/disable", post(ext_api::totp_disable))
        .route("/portal/overview", get(ext_api::portal_overview))
        .route("/portal/tg", post(ext_api::member_update_tg))
        .route(
            "/portal/forwards",
            post(ext_api::member_upsert_forward),
        )
        .route(
            "/portal/forwards/{id}",
            delete(ext_api::member_delete_forward),
        )
        .route("/overview", get(admin_api::overview))
        .route("/statistics", get(admin_api::get_statistics))
        .route("/nodes", get(admin_api::list_nodes).post(admin_api::create_node))
        .route("/nodes/sync-probe", post(admin_api::sync_probe_nodes))
        .route(
            "/nodes/{id}",
            put(admin_api::update_node).delete(admin_api::delete_node),
        )
        .route("/nodes/{id}/rotate-token", post(admin_api::rotate_node_token))
        .route("/nodes/{id}/sync", post(admin_api::sync_node_now))
        .route("/nodes/{id}/op", post(admin_api::exec_node_op))
        .route("/nodes/{id}/kernels", put(admin_api::update_node_kernel))
        .route("/nodes/{id}/reset-traffic", post(admin_api::reset_node_traffic))
        .route("/nodes/{id}/active-ips", get(ext_api::node_active_ips))
        .route("/nodes/{id}/probe-services", post(ext_api::probe_node_services_now))
        .route("/nodes/{id}/latency-logs", get(ext_api::list_node_latency_logs))
        .route("/backup", get(admin_api::download_db_backup))
        .route("/backup/json", get(ext_api::export_json_backup_handler))
        .route("/backup/import-json", post(ext_api::import_json_backup_handler))
        .route("/backup/gist/push", post(ext_api::push_gist_backup_handler))
        .route("/backup/gist/restore", post(ext_api::restore_gist_backup_handler))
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
        .route("/outbounds/{id}/test", post(admin_api::test_outbound))
        .route(
            "/tunnels",
            get(admin_api::list_tunnels).post(admin_api::upsert_tunnel),
        )
        .route("/tunnels/{id}", delete(admin_api::delete_tunnel))
        .route(
            "/forwards",
            get(admin_api::list_forwards).post(admin_api::upsert_forward),
        )
        .route("/forwards/reorder", post(ext_api::reorder_forwards))
        .route("/forwards/batch-import", post(ext_api::batch_import_forwards))
        .route("/forwards/{id}/diagnose", post(ext_api::diagnose_forward))
        .route("/forwards/{id}", delete(admin_api::delete_forward))
        .route(
            "/sni-mux",
            get(ext_api::list_sni_mux).post(ext_api::upsert_sni_mux),
        )
        .route("/sni-mux/{id}", delete(ext_api::delete_sni_mux))
        .route("/plans", get(admin_api::list_plans).post(admin_api::upsert_plan))
        .route("/plans/{id}", delete(admin_api::delete_plan))
        .route("/tags", get(admin_api::list_tags).post(admin_api::upsert_tag))
        .route("/tags/{id}", delete(admin_api::delete_tag))
        .route("/users", get(admin_api::list_users).post(admin_api::create_user))
        .route("/users/batch", post(ext_api::batch_users_action))
        .route(
            "/users/{id}",
            put(admin_api::update_user).delete(admin_api::delete_user),
        )
        .route("/users/{id}/timed-sub", post(admin_api::open_timed_sub))
        .route("/users/{id}/reset-creds", post(admin_api::reset_user_creds))
        .route("/users/{id}/reset-traffic", post(admin_api::reset_user_traffic))
        .route("/users/{id}/clone", post(ext_api::clone_user))
        .route("/users/{id}/sub-meta", put(ext_api::update_user_meta))
        .route("/users/{id}/active-ips", get(ext_api::user_active_ips))
        .route("/users/{id}/kick-ip", post(ext_api::kick_user_ip))
        .route("/sub-pull-logs", get(ext_api::list_sub_pull_logs))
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
            "/external-sources/{id}/probe",
            post(ext_api::probe_external_source_now),
        )
        .route(
            "/external-sources/regex-test",
            post(ext_api::test_external_source_regex),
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
            "/sub-templates/import-url",
            post(ext_api::import_sub_template_url),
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
        .route(
            "/federation",
            get(ext_api::list_federation).post(ext_api::upsert_federation),
        )
        .route("/federation/{id}/fetch", get(ext_api::fetch_federation_remote))
        .route("/federation/{id}", delete(ext_api::delete_federation))
        .route("/probe/settings", get(admin_api::probe_settings).put(admin_api::update_probe_settings))
        .route("/probe/themes", get(admin_api::probe_themes))
        .route("/probe/themes/install", post(admin_api::probe_install_theme))
        .route("/probe/themes/upload", post(admin_api::probe_upload_theme))
        .route("/probe/themes/{short}/preview", get(admin_api::probe_theme_preview))
        .route("/probe/themes/{short}/config", get(admin_api::probe_theme_config).put(admin_api::save_probe_theme_config))
        .route("/probe/themes/{short}/update", post(admin_api::probe_update_theme))
        .route("/probe/themes/{short}", delete(admin_api::probe_delete_theme))
}

pub fn build_main_router(state: AppState, include_admin: bool) -> Router {
    let web_dir = state.config.web_dir.clone();
    let index_file = web_dir.join("index.html");
    let spa_service = ServeDir::new(&web_dir).not_found_service(ServeFile::new(index_file));

    let mut app = Router::new()
        // Public subscription & friend portal
        .route("/s/{token}", get(public::subscription_handler))
        .route("/api/portal/{token}", get(public::portal_info_handler))
        .route("/api/portal/{token}/tg", post(public::portal_update_tg_handler))
        .route("/api/site-info", get(ext_api::site_info))
        .route("/.well-known/acme-challenge/{token}", get(public::acme_http01_challenge))
        .route("/api/federation/v1/nodes", get(ext_api::federation_gateway_nodes))
        .route("/rules/{name}", get(public::serve_rule_provider))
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

    let embedded = state.embedded_monitor.clone();
    let status_state = state.clone();
    if embedded.is_none() {
        app = app
            .route("/status", any(public::proxy_status_page))
            .route("/status/", any(public::proxy_status_page))
            .route("/status/api/ws", get(public::proxy_status_ws))
            .route("/status/{*rest}", any(public::proxy_status_page));
    }

    let mut router: Router = if include_admin {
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
    };

    if let Some(hub) = embedded {
        let status_svc = public::build_embedded_status_router(hub.clone(), status_state);
        router = router
            .nest("/status", status_svc.clone())
            .route(
                "/status/",
                any(move |mut req: axum::extract::Request| {
                    let svc = status_svc.clone();
                    async move {
                        *req.uri_mut() = axum::http::Uri::from_static("/");
                        tower::ServiceExt::oneshot(svc, req)
                            .await
                            .unwrap_or_else(|_| {
                                axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response()
                            })
                    }
                }),
            )
            .merge(hub.agent_routes());
    }
    router
}

pub fn build_admin_only_router(state: AppState) -> Router {
    let web_dir = state.config.web_dir.clone();
    let index_file = web_dir.join("index.html");
    let spa_service = ServeDir::new(&web_dir).not_found_service(ServeFile::new(index_file));

    Router::new()
        .route("/api/site-info", get(ext_api::site_info))
        .nest("/api/admin", build_admin_api_router())
        .fallback_service(spa_service)
        .with_state(state)
}
