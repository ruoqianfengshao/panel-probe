use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeRow {
    pub id: String,
    pub name: String,
    pub region_code: String,
    pub flag_emoji: String,
    pub public_host: String,
    pub probe_node_id: Option<String>,
    pub tags: Vec<String>,
    pub billing_cycle: String,
    pub price_cents: i64,
    pub currency: String,
    pub expires_at: Option<i64>,
    pub traffic_reset_day: Option<i64>,
    #[serde(default)]
    pub traffic_limit_bytes: i64,
    #[serde(default)]
    pub traffic_used_up: i64,
    #[serde(default)]
    pub traffic_used_down: i64,
    #[serde(default)]
    pub traffic_reset_at: Option<i64>,
    pub status: String,
    pub agent_version: String,
    pub applied_revision: String,
    pub last_error: String,
    pub last_seen_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagRow {
    pub id: String,
    pub name: String,
    pub usage_count: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeKernelRow {
    pub node_id: String,
    pub kernel_type: String,
    pub desired_version: String,
    pub active_version: String,
    pub running_status: String,
    pub last_error: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CertificateView {
    pub id: String,
    pub domain: String,
    pub provider: String,
    pub has_cert: bool,
    pub expires_at: Option<i64>,
    pub auto_renew: bool,
    pub last_error: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct CertificateSecret {
    pub id: String,
    pub domain: String,
    pub provider: String,
    pub credentials_enc: Option<Vec<u8>>,
    pub cert_pem: String,
    pub key_pem_enc: Option<Vec<u8>>,
    pub expires_at: Option<i64>,
    pub auto_renew: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboundTemplateRow {
    pub id: String,
    pub name: String,
    pub kernel_type: String,
    pub protocol: String,
    pub default_port: i64,
    pub settings: serde_json::Value,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboundRow {
    pub id: String,
    pub node_id: String,
    pub template_id: Option<String>,
    pub tag: String,
    pub kernel_type: String,
    pub protocol: String,
    pub listen_port: i64,
    pub public_port: Option<i64>,
    pub cert_id: Option<String>,
    pub settings: serde_json::Value,
    pub override_json: serde_json::Value,
    pub accounting_mode: String,
    pub traffic_multiplier: f64,
    pub enabled: bool,
    #[serde(default)]
    pub hide_direct_in_sub: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeOutboundRow {
    pub id: String,
    pub node_id: String,
    pub tag: String,
    pub outbound_type: String,
    pub settings: serde_json::Value,
    pub routing_rules: serde_json::Value,
    pub enabled: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TunnelRow {
    pub id: String,
    pub name: String,
    pub tunnel_type: String,
    pub entry_node_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exit_node_ids: Vec<String>,
    pub protocol: String,
    pub engine: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cert_id: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sni: String,
    pub ws_path: String,
    pub insecure_skip_verify: bool,
    pub proxy_protocol: bool,
    pub traffic_multiplier: f64,
    pub billing_mode: String,
    pub port_range_start: i64,
    pub port_range_end: i64,
    pub blocked_ports: Vec<i64>,
    #[serde(default = "default_true_flag")]
    pub is_public: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_user_ids: Vec<String>,
    pub default_speed_limit_mbps: i64,
    pub enabled: bool,
    pub created_at: i64,
}

fn default_true_flag() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForwardRuleRow {
    pub id: String,
    pub name: String,
    pub node_id: String,
    pub owner_user_id: Option<String>,
    #[serde(default)]
    pub tunnel_id: Option<String>,
    #[serde(default)]
    pub exit_port: Option<i64>,
    pub engine: String,
    pub protocol: String,
    pub listen_port: i64,
    pub target_host: String,
    pub target_port: i64,
    pub target_inbound_id: Option<String>,
    pub tunnel_mode: String,
    pub tunnel_opts: serde_json::Value,
    pub sort_order: i64,
    pub up_bytes: i64,
    pub down_bytes: i64,
    pub enabled: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuotaPoolRow {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub node_ids: Vec<String>,
    pub traffic_limit_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuotaPoolInput {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub node_ids: Vec<String>,
    #[serde(default)]
    pub traffic_limit_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanRow {
    pub id: String,
    pub name: String,
    pub traffic_limit_bytes: i64,
    pub reset_day: Option<i64>,
    pub max_concurrent_ips: i64,
    pub allowed_tags: Vec<String>,
    pub allowed_inbound_ids: Vec<String>,
    pub default_template_id: Option<String>,
    #[serde(default)]
    pub sub_title: String,
    #[serde(default)]
    pub sub_show_userinfo: Option<bool>,
    #[serde(default)]
    pub sub_expire_notice: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quota_pools: Vec<QuotaPoolRow>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRow {
    pub id: String,
    pub username: String,
    pub role: String,
    pub github_id: Option<String>,
    pub plan_id: Option<String>,
    pub proxy_uuid: String,
    pub proxy_password: String,
    pub sub_token: String,
    pub sub_alias: String,
    pub sub_enabled: bool,
    pub sub_open_until: Option<i64>,
    pub temp_paused_until: Option<i64>,
    pub traffic_limit_bytes: Option<i64>,
    pub traffic_used_up: i64,
    pub traffic_used_down: i64,
    pub forward_limit_bytes: Option<i64>,
    pub forward_used_up: i64,
    pub forward_used_down: i64,
    pub max_forward_rules: i64,
    pub speed_limit_mbps: i64,
    pub traffic_reset_at: Option<i64>,
    pub expires_at: Option<i64>,
    pub max_concurrent_ips: Option<i64>,
    pub max_pull_ips: i64,
    pub blocked_ips: Vec<String>,
    pub totp_enabled: bool,
    pub sub_group: String,
    pub sub_tags: Vec<String>,
    pub sub_pinned: bool,
    pub sub_sort_order: i64,
    pub status: String,
    pub notes: String,
    #[serde(default)]
    pub tg_chat_id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quota_pools: Vec<QuotaPoolRow>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalSourceRow {
    pub id: String,
    pub name: String,
    pub source_type: String,
    pub source_url: String,
    pub manual_content: String,
    pub update_interval_min: i64,
    pub name_prefix: String,
    pub include_regex: String,
    pub exclude_regex: String,
    pub cached_nodes: serde_json::Value,
    pub last_error: String,
    pub last_synced_at: Option<i64>,
    pub enabled: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleProviderRow {
    pub id: String,
    pub name: String,
    pub format: String,
    pub behavior: String,
    pub upstream_url: String,
    pub use_gh_proxy: bool,
    pub local_file_path: String,
    pub etag: String,
    pub size_bytes: i64,
    pub last_error: String,
    pub last_fetched_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubTemplateRow {
    pub id: String,
    pub name: String,
    pub target_client: String,
    pub template_body: String,
    pub proxy_groups: serde_json::Value,
    pub rename_rules: serde_json::Value,
    pub is_default: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSubConfigRow {
    pub user_id: String,
    pub external_source_ids: Vec<String>,
    pub hidden_inbound_ids: Vec<String>,
    pub sub_template_id: Option<String>,
    #[serde(default)]
    pub sub_title: String,
    #[serde(default)]
    pub sub_show_userinfo: Option<bool>,
    #[serde(default)]
    pub sub_expire_notice: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrafficDailyRow {
    pub stat_date: String,
    pub user_id: String,
    pub node_id: String,
    pub inbound_id: String,
    pub uplink_bytes: i64,
    pub downlink_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogRow {
    pub id: i64,
    pub actor_id: String,
    pub action: String,
    pub target: String,
    pub detail: serde_json::Value,
    pub ip: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SniMuxRuleRow {
    pub id: String,
    pub node_id: String,
    pub listen_port: i64,
    pub sni_pattern: String,
    pub target_host: String,
    pub target_port: i64,
    pub is_default: bool,
    pub enabled: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubPullLogRow {
    pub id: i64,
    pub user_id: String,
    pub client: String,
    pub ip: String,
    pub user_agent: String,
    pub allowed: bool,
    pub reason: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPasskeyRow {
    pub id: String,
    pub user_id: String,
    pub credential_id: String,
    pub public_key_x: String,
    pub public_key_y: String,
    pub sign_count: i64,
    pub label: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FederationShareRow {
    pub id: String,
    pub name: String,
    pub direction: String, // "outbound" | "inbound"
    pub peer_url: String,
    pub allowed_node_ids: Vec<String>,
    pub quota_bytes: i64,
    pub used_bytes: i64,
    pub enabled: bool,
    pub notes: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeLatencyLogRow {
    pub id: i64,
    pub scope: String,
    pub ref_id: String,
    pub node_id: String,
    pub target: String,
    pub ok: bool,
    pub rtt_ms: i64,
    pub error: String,
    pub checked_at: i64,
}
