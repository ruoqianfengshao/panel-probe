use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Supported proxy kernels managed by `node-agent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KernelType {
    SingBox,
    Xray,
    Snell,
    Mieru,
}

impl KernelType {
    pub fn as_str(&self) -> &'static str {
        match self {
            KernelType::SingBox => "sing-box",
            KernelType::Xray => "xray",
            KernelType::Snell => "snell",
            KernelType::Mieru => "mieru",
        }
    }
}

/// Supported traffic forwarding engines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ForwardEngine {
    /// Userspace relay built into node-agent (or realm binary), works unprivileged.
    Userspace,
    /// Kernel nftables DNAT/masquerade, requires CAP_NET_ADMIN.
    Nftables,
}

/// Protocol versioned envelope exchanged over WSS /ws/control and HTTPS /api/agent/v1/sync.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope {
    pub v: u8,
    #[serde(rename = "type")]
    pub msg_type: String,
    pub req_id: String,
    pub payload: serde_json::Value,
}

impl Envelope {
    pub fn new(msg_type: impl Into<String>, req_id: impl Into<String>, payload: serde_json::Value) -> Self {
        Self {
            v: 1,
            msg_type: msg_type.into(),
            req_id: req_id.into(),
            payload,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelloPayload {
    pub agent_version: String,
    pub arch: String,
    pub os: String,
    pub hostname: String,
    pub installed_kernels: BTreeMap<String, String>,
    pub running_kernels: BTreeMap<String, String>,
    pub applied_revision: String,
    #[serde(default)]
    pub system_metrics: Option<BasicSystemMetrics>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BasicSystemMetrics {
    pub cpu_percent: f64,
    pub mem_used_bytes: u64,
    pub mem_total_bytes: u64,
    pub disk_used_bytes: u64,
    pub disk_total_bytes: u64,
    pub uptime_secs: u64,
    pub net_rx_bytes: u64,
    pub net_tx_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KernelSpec {
    #[serde(rename = "type")]
    pub kernel_type: KernelType,
    pub version: String,
    pub download_url: String,
    pub sha256: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CertBundle {
    pub cert_id: String,
    pub domain: String,
    pub cert_pem: String,
    pub key_pem: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TunnelForwardOpts {
    /// "direct" | "tls_client" | "tls_server" | "ws_client" | "ws_server" | "wss_client" | "wss_server" | "mtls_client" | "mtls_server"
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub sni: String,
    #[serde(default)]
    pub ws_path: String,
    #[serde(default)]
    pub cert_id: Option<String>,
    #[serde(default)]
    pub proxy_protocol: bool,
    #[serde(default)]
    pub insecure_skip_verify: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForwardRuleSpec {
    pub id: String,
    pub name: String,
    pub engine: ForwardEngine,
    pub protocol: String, // tcp | udp | tcp+udp
    pub listen_port: u16,
    pub target_host: String,
    pub target_port: u16,
    pub enabled: bool,
    #[serde(default)]
    pub tunnel_mode: String, // direct | tls | ws | wss | mtls
    #[serde(default)]
    pub tunnel_opts: TunnelForwardOpts,
    #[serde(default)]
    pub speed_limit_mbps: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SniMuxRuleSpec {
    pub id: String,
    pub listen_port: u16,
    pub sni_pattern: String, // supports exact host or wildcard "*.example.com" or "*" fallback
    pub target_host: String,
    pub target_port: u16,
    pub is_default: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConfigPayload {
    pub revision: String,
    pub kernels: Vec<KernelSpec>,
    pub certificates: Vec<CertBundle>,
    /// Pre-compiled config files keyed by kernel name (`sing-box`, `xray`, `snell`, `mieru`).
    pub configs: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub forward_rules: Vec<ForwardRuleSpec>,
    #[serde(default)]
    pub sni_mux_rules: Vec<SniMuxRuleSpec>,
    /// Local HTTP ports where kernels expose stats APIs for the agent to scrape.
    #[serde(default)]
    pub stats_endpoints: BTreeMap<String, String>,
    /// Per-user blocked source IPs (`kernel_user_tag -> [ip, ...]`) enforced on agents.
    #[serde(default)]
    pub blocked_user_ips: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotUserSpec {
    pub user_id: String,
    pub tag: String,
    pub uuid: String,
    pub flow: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotSyncUsersPayload {
    pub kernel: KernelType,
    pub inbound_tag: String,
    pub add_users: Vec<HotUserSpec>,
    pub remove_user_tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyResultPayload {
    pub revision: String,
    pub success: bool,
    pub kernel_statuses: BTreeMap<String, String>,
    pub error_msg: Option<String>,
    pub rolled_back_to: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrafficItem {
    pub inbound_id: String,
    /// `u_<id>` for per-user accounting, or `"__shared__"` for shared/forward rules.
    pub user_tag: String,
    pub up_bytes: u64,
    pub down_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrafficReportPayload {
    pub report_id: String,
    pub period_sec: u64,
    pub items: Vec<TrafficItem>,
    #[serde(default)]
    pub active_ips: BTreeMap<String, u32>,
    #[serde(default)]
    pub active_ip_lists: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub system_metrics: Option<BasicSystemMetrics>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrafficAckPayload {
    pub report_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecOpPayload {
    pub op: String, // restart_kernel | fetch_logs | upgrade_agent
    #[serde(default)]
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandResultPayload {
    pub ok: bool,
    pub output: String,
}

/// HTTPS Pull fallback request/response when WebSocket is unreachable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSyncRequest {
    pub hello: HelloPayload,
    #[serde(default)]
    pub traffic_report: Option<TrafficReportPayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSyncResponse {
    pub ack_report_id: Option<String>,
    pub sync_config: Option<SyncConfigPayload>,
    pub pending_ops: Vec<Envelope>,
}
