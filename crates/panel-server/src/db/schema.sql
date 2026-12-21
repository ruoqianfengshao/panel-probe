PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;

CREATE TABLE IF NOT EXISTS system_settings (
    key                 TEXT PRIMARY KEY,
    value_json          TEXT NOT NULL,
    updated_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS nodes (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    region_code         TEXT NOT NULL DEFAULT '',
    flag_emoji          TEXT NOT NULL DEFAULT '',
    public_host         TEXT NOT NULL,
    agent_token_hash    TEXT NOT NULL UNIQUE,
    probe_node_id       TEXT,
    tags_json           TEXT NOT NULL DEFAULT '[]',
    billing_cycle       TEXT NOT NULL DEFAULT 'monthly',
    price_cents         INTEGER NOT NULL DEFAULT 0,
    currency            TEXT NOT NULL DEFAULT 'USD',
    expires_at          INTEGER,
    traffic_reset_day   INTEGER,
    traffic_limit_bytes INTEGER NOT NULL DEFAULT 0,
    traffic_used_up     INTEGER NOT NULL DEFAULT 0,
    traffic_used_down   INTEGER NOT NULL DEFAULT 0,
    traffic_reset_at    INTEGER,
    status              TEXT NOT NULL DEFAULT 'pending',
    agent_version       TEXT NOT NULL DEFAULT '',
    applied_revision    TEXT NOT NULL DEFAULT '',
    last_error          TEXT NOT NULL DEFAULT '',
    last_seen_at        INTEGER,
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS node_kernels (
    node_id             TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    kernel_type         TEXT NOT NULL,
    desired_version     TEXT NOT NULL,
    active_version      TEXT NOT NULL DEFAULT '',
    running_status      TEXT NOT NULL DEFAULT 'stopped',
    last_error          TEXT NOT NULL DEFAULT '',
    enabled             INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (node_id, kernel_type)
);

CREATE TABLE IF NOT EXISTS certificates (
    id                  TEXT PRIMARY KEY,
    domain              TEXT NOT NULL UNIQUE,
    provider            TEXT NOT NULL,
    credentials_enc     BLOB,
    cert_pem            TEXT NOT NULL DEFAULT '',
    key_pem_enc         BLOB,
    expires_at          INTEGER,
    auto_renew          INTEGER NOT NULL DEFAULT 1,
    last_error          TEXT NOT NULL DEFAULT '',
    updated_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS inbound_templates (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    kernel_type         TEXT NOT NULL,
    protocol            TEXT NOT NULL,
    default_port        INTEGER NOT NULL DEFAULT 443,
    settings_json       TEXT NOT NULL,
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS inbounds (
    id                  TEXT PRIMARY KEY,
    node_id             TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    template_id         TEXT REFERENCES inbound_templates(id) ON DELETE SET NULL,
    tag                 TEXT NOT NULL,
    kernel_type         TEXT NOT NULL,
    protocol            TEXT NOT NULL,
    listen_port         INTEGER NOT NULL,
    public_port         INTEGER,
    cert_id             TEXT REFERENCES certificates(id) ON DELETE SET NULL,
    settings_json       TEXT NOT NULL,
    override_json       TEXT NOT NULL DEFAULT '{}',
    accounting_mode     TEXT NOT NULL DEFAULT 'per_user',
    traffic_multiplier  REAL NOT NULL DEFAULT 1.0,
    enabled             INTEGER NOT NULL DEFAULT 1,
    hide_direct_in_sub  INTEGER NOT NULL DEFAULT 0,
    created_at          INTEGER NOT NULL,
    UNIQUE (node_id, tag)
);

CREATE TABLE IF NOT EXISTS node_outbounds (
    id                  TEXT PRIMARY KEY,
    node_id             TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    tag                 TEXT NOT NULL,
    outbound_type       TEXT NOT NULL,
    settings_json       TEXT NOT NULL,
    routing_rules_json  TEXT NOT NULL DEFAULT '[]',
    enabled             INTEGER NOT NULL DEFAULT 1,
    created_at          INTEGER NOT NULL,
    UNIQUE (node_id, tag)
);

CREATE TABLE IF NOT EXISTS tunnels (
    id                       TEXT PRIMARY KEY,
    name                     TEXT NOT NULL,
    tunnel_type              TEXT NOT NULL DEFAULT 'port_forward',
    protocol                 TEXT NOT NULL DEFAULT 'direct',
    engine                   TEXT NOT NULL DEFAULT 'userspace',
    cert_id                  TEXT REFERENCES certificates(id) ON DELETE SET NULL,
    sni                      TEXT NOT NULL DEFAULT '',
    ws_path                  TEXT NOT NULL DEFAULT '/tunnel',
    insecure_skip_verify     INTEGER NOT NULL DEFAULT 1,
    proxy_protocol           INTEGER NOT NULL DEFAULT 0,
    traffic_multiplier       REAL NOT NULL DEFAULT 1.0,
    billing_mode             TEXT NOT NULL DEFAULT 'both',
    port_range_start         INTEGER NOT NULL DEFAULT 10000,
    port_range_end           INTEGER NOT NULL DEFAULT 60000,
    blocked_ports_json       TEXT NOT NULL DEFAULT '[22,80,443,3306,6379]',
    default_speed_limit_mbps INTEGER NOT NULL DEFAULT 0,
    is_public                INTEGER NOT NULL DEFAULT 1,
    enabled                  INTEGER NOT NULL DEFAULT 1,
    created_at               INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS tunnel_nodes (
    tunnel_id   TEXT NOT NULL REFERENCES tunnels(id) ON DELETE CASCADE,
    node_id     TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    role        TEXT NOT NULL CHECK (role IN ('entry', 'exit')),
    sort_order  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (tunnel_id, node_id, role)
);

CREATE TABLE IF NOT EXISTS user_tunnels (
    user_id          TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    tunnel_id        TEXT NOT NULL REFERENCES tunnels(id) ON DELETE CASCADE,
    speed_limit_mbps INTEGER NOT NULL DEFAULT 0,
    max_rules        INTEGER NOT NULL DEFAULT 0,
    created_at       INTEGER NOT NULL,
    PRIMARY KEY (user_id, tunnel_id)
);

CREATE TABLE IF NOT EXISTS forward_rules (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    node_id             TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    owner_user_id       TEXT REFERENCES users(id) ON DELETE SET NULL,
    tunnel_id           TEXT REFERENCES tunnels(id) ON DELETE SET NULL,
    exit_port           INTEGER,
    engine              TEXT NOT NULL DEFAULT 'userspace',
    protocol            TEXT NOT NULL DEFAULT 'tcp+udp',
    listen_port         INTEGER NOT NULL,
    target_host         TEXT NOT NULL,
    target_port         INTEGER NOT NULL,
    target_inbound_id   TEXT REFERENCES inbounds(id) ON DELETE SET NULL,
    tunnel_mode         TEXT NOT NULL DEFAULT 'direct',
    tunnel_opts_json    TEXT NOT NULL DEFAULT '{}',
    sort_order          INTEGER NOT NULL DEFAULT 0,
    up_bytes            INTEGER NOT NULL DEFAULT 0,
    down_bytes          INTEGER NOT NULL DEFAULT 0,
    enabled             INTEGER NOT NULL DEFAULT 1,
    created_at          INTEGER NOT NULL,
    UNIQUE (node_id, listen_port, protocol)
);

CREATE TABLE IF NOT EXISTS plans (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    traffic_limit_bytes INTEGER NOT NULL DEFAULT 0,
    reset_day           INTEGER,
    max_concurrent_ips  INTEGER NOT NULL DEFAULT 0,
    allowed_tags_json   TEXT NOT NULL DEFAULT '[]',
    allowed_inbound_ids TEXT NOT NULL DEFAULT '[]',
    default_template_id TEXT REFERENCES sub_templates(id) ON DELETE SET NULL,
    sub_title           TEXT NOT NULL DEFAULT '',
    sub_show_userinfo   INTEGER,
    sub_expire_notice   INTEGER,
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS plan_inbounds (
    plan_id     TEXT NOT NULL REFERENCES plans(id) ON DELETE CASCADE,
    inbound_id  TEXT NOT NULL REFERENCES inbounds(id) ON DELETE CASCADE,
    PRIMARY KEY (plan_id, inbound_id)
);

CREATE TABLE IF NOT EXISTS quota_pools (
    id                  TEXT PRIMARY KEY,
    plan_id             TEXT REFERENCES plans(id) ON DELETE CASCADE,
    user_id             TEXT REFERENCES users(id) ON DELETE CASCADE,
    name                TEXT NOT NULL DEFAULT '',
    traffic_limit_bytes INTEGER NOT NULL DEFAULT 0,
    sort_order          INTEGER NOT NULL DEFAULT 0,
    created_at          INTEGER NOT NULL,
    CHECK ((plan_id IS NOT NULL AND user_id IS NULL) OR (plan_id IS NULL AND user_id IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS quota_pool_nodes (
    pool_id             TEXT NOT NULL REFERENCES quota_pools(id) ON DELETE CASCADE,
    node_id             TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    PRIMARY KEY (pool_id, node_id)
);

CREATE TABLE IF NOT EXISTS user_node_usage (
    user_id             TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    node_id             TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    used_up             INTEGER NOT NULL DEFAULT 0,
    used_down           INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, node_id)
);

CREATE TABLE IF NOT EXISTS users (
    id                  TEXT PRIMARY KEY,
    username            TEXT NOT NULL UNIQUE,
    role                TEXT NOT NULL DEFAULT 'member',
    password_hash       TEXT,
    github_id           TEXT,
    plan_id             TEXT REFERENCES plans(id) ON DELETE SET NULL,
    proxy_uuid          TEXT NOT NULL UNIQUE,
    proxy_password      TEXT NOT NULL,
    sub_token           TEXT NOT NULL UNIQUE,
    sub_alias           TEXT NOT NULL DEFAULT '',
    sub_enabled         INTEGER NOT NULL DEFAULT 1,
    sub_open_until      INTEGER,
    temp_paused_until   INTEGER,
    traffic_limit_bytes INTEGER,
    traffic_used_up     INTEGER NOT NULL DEFAULT 0,
    traffic_used_down   INTEGER NOT NULL DEFAULT 0,
    forward_limit_bytes INTEGER,
    forward_used_up     INTEGER NOT NULL DEFAULT 0,
    forward_used_down   INTEGER NOT NULL DEFAULT 0,
    max_forward_rules   INTEGER NOT NULL DEFAULT 5,
    speed_limit_mbps    INTEGER NOT NULL DEFAULT 0,
    traffic_reset_at    INTEGER,
    expires_at          INTEGER,
    max_concurrent_ips  INTEGER,
    max_pull_ips        INTEGER NOT NULL DEFAULT 0,
    blocked_ips_json    TEXT NOT NULL DEFAULT '[]',
    totp_secret_enc     TEXT NOT NULL DEFAULT '',
    totp_enabled        INTEGER NOT NULL DEFAULT 0,
    sub_group           TEXT NOT NULL DEFAULT '',
    sub_tags_json       TEXT NOT NULL DEFAULT '[]',
    sub_pinned          INTEGER NOT NULL DEFAULT 0,
    sub_sort_order      INTEGER NOT NULL DEFAULT 0,
    status              TEXT NOT NULL DEFAULT 'active',
    notes               TEXT NOT NULL DEFAULT '',
    tg_chat_id          TEXT NOT NULL DEFAULT '',
    last_expiry_notified_at INTEGER,
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    id                  TEXT PRIMARY KEY,
    user_id             TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash          TEXT NOT NULL UNIQUE,
    ip                  TEXT NOT NULL DEFAULT '',
    user_agent          TEXT NOT NULL DEFAULT '',
    expires_at          INTEGER NOT NULL,
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS external_sources (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    source_type         TEXT NOT NULL,
    source_url          TEXT NOT NULL DEFAULT '',
    manual_content      TEXT NOT NULL DEFAULT '',
    update_interval_min INTEGER NOT NULL DEFAULT 360,
    name_prefix         TEXT NOT NULL DEFAULT '',
    include_regex       TEXT NOT NULL DEFAULT '',
    exclude_regex       TEXT NOT NULL DEFAULT '',
    cached_nodes_json   TEXT NOT NULL DEFAULT '[]',
    last_error          TEXT NOT NULL DEFAULT '',
    last_synced_at      INTEGER,
    enabled             INTEGER NOT NULL DEFAULT 1,
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS rule_providers (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL UNIQUE,
    format              TEXT NOT NULL DEFAULT 'yaml',
    behavior            TEXT NOT NULL DEFAULT 'classical',
    upstream_url        TEXT NOT NULL,
    use_gh_proxy        INTEGER NOT NULL DEFAULT 1,
    local_file_path     TEXT NOT NULL DEFAULT '',
    etag                TEXT NOT NULL DEFAULT '',
    size_bytes          INTEGER NOT NULL DEFAULT 0,
    last_error          TEXT NOT NULL DEFAULT '',
    last_fetched_at     INTEGER,
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sub_templates (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    target_client       TEXT NOT NULL,
    template_body       TEXT NOT NULL,
    proxy_groups_json   TEXT NOT NULL DEFAULT '[]',
    rename_rules_json   TEXT NOT NULL DEFAULT '[]',
    is_default          INTEGER NOT NULL DEFAULT 0,
    updated_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS user_sub_configs (
    user_id             TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    external_source_ids TEXT NOT NULL DEFAULT '[]',
    hidden_inbound_ids  TEXT NOT NULL DEFAULT '[]',
    sub_template_id     TEXT REFERENCES sub_templates(id) ON DELETE SET NULL,
    sub_title           TEXT NOT NULL DEFAULT '',
    sub_show_userinfo   INTEGER,
    sub_expire_notice   INTEGER
);

CREATE TABLE IF NOT EXISTS user_external_sources (
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    source_id   TEXT NOT NULL REFERENCES external_sources(id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, source_id)
);

CREATE TABLE IF NOT EXISTS user_hidden_inbounds (
    user_id     TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    inbound_id  TEXT NOT NULL REFERENCES inbounds(id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, inbound_id)
);

CREATE TABLE IF NOT EXISTS traffic_daily_stats (
    stat_date           TEXT NOT NULL,
    user_id             TEXT NOT NULL,
    node_id             TEXT NOT NULL,
    inbound_id          TEXT NOT NULL,
    uplink_bytes        INTEGER NOT NULL DEFAULT 0,
    downlink_bytes      INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (stat_date, user_id, node_id, inbound_id)
);

CREATE TABLE IF NOT EXISTS audit_logs (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    actor_id            TEXT NOT NULL,
    action              TEXT NOT NULL,
    target              TEXT NOT NULL,
    detail_json         TEXT NOT NULL DEFAULT '{}',
    ip                  TEXT NOT NULL DEFAULT '',
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sni_mux_rules (
    id                  TEXT PRIMARY KEY,
    node_id             TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    listen_port         INTEGER NOT NULL DEFAULT 443,
    sni_pattern         TEXT NOT NULL,
    target_host         TEXT NOT NULL DEFAULT '127.0.0.1',
    target_port         INTEGER NOT NULL,
    is_default          INTEGER NOT NULL DEFAULT 0,
    enabled             INTEGER NOT NULL DEFAULT 1,
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sub_pull_logs (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id             TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    client              TEXT NOT NULL DEFAULT '',
    ip                  TEXT NOT NULL DEFAULT '',
    user_agent          TEXT NOT NULL DEFAULT '',
    allowed             INTEGER NOT NULL DEFAULT 1,
    reason              TEXT NOT NULL DEFAULT '',
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS user_passkeys (
    id                  TEXT PRIMARY KEY,
    user_id             TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    credential_id       TEXT NOT NULL UNIQUE,
    public_key_x        TEXT NOT NULL,
    public_key_y        TEXT NOT NULL,
    sign_count          INTEGER NOT NULL DEFAULT 0,
    label               TEXT NOT NULL DEFAULT 'Passkey',
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS federation_shares (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    direction           TEXT NOT NULL DEFAULT 'outbound',
    peer_url            TEXT NOT NULL DEFAULT '',
    token_hash          TEXT NOT NULL DEFAULT '',
    secret_token        TEXT NOT NULL DEFAULT '',
    allowed_node_ids    TEXT NOT NULL DEFAULT '[]',
    quota_bytes         INTEGER NOT NULL DEFAULT 0,
    used_bytes          INTEGER NOT NULL DEFAULT 0,
    enabled             INTEGER NOT NULL DEFAULT 1,
    notes               TEXT NOT NULL DEFAULT '',
    created_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS federation_nodes (
    share_id    TEXT NOT NULL REFERENCES federation_shares(id) ON DELETE CASCADE,
    node_id     TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    PRIMARY KEY (share_id, node_id)
);

CREATE TABLE IF NOT EXISTS probe_latency_logs (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    scope               TEXT NOT NULL,
    ref_id              TEXT NOT NULL DEFAULT '',
    node_id             TEXT NOT NULL DEFAULT '',
    target              TEXT NOT NULL,
    ok                  INTEGER NOT NULL DEFAULT 1,
    rtt_ms              INTEGER NOT NULL DEFAULT 0,
    error               TEXT NOT NULL DEFAULT '',
    checked_at          INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS tags (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL COLLATE NOCASE UNIQUE,
    created_at          INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_inbounds_node ON inbounds(node_id);
CREATE INDEX IF NOT EXISTS idx_outbounds_node ON node_outbounds(node_id);
CREATE INDEX IF NOT EXISTS idx_forwards_node ON forward_rules(node_id);
CREATE INDEX IF NOT EXISTS idx_tunnel_nodes_node ON tunnel_nodes(node_id);
CREATE INDEX IF NOT EXISTS idx_user_tunnels_tunnel ON user_tunnels(tunnel_id);
CREATE INDEX IF NOT EXISTS idx_users_plan ON users(plan_id);
CREATE INDEX IF NOT EXISTS idx_users_sub_token ON users(sub_token);
CREATE INDEX IF NOT EXISTS idx_traffic_date ON traffic_daily_stats(stat_date);
CREATE INDEX IF NOT EXISTS idx_audit_created ON audit_logs(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_pull_logs_user_ts ON sub_pull_logs(user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_sni_mux_node ON sni_mux_rules(node_id);
CREATE INDEX IF NOT EXISTS idx_probe_latency_ts ON probe_latency_logs(node_id, checked_at DESC);
CREATE INDEX IF NOT EXISTS idx_quota_pools_plan ON quota_pools(plan_id);
CREATE INDEX IF NOT EXISTS idx_quota_pools_user ON quota_pools(user_id);
CREATE INDEX IF NOT EXISTS idx_quota_pool_nodes_node ON quota_pool_nodes(node_id);
