// In-memory mock API for the standalone GitHub Pages Demo Site (VITE_DEMO_MODE=true).
// All mutations stay in browser memory and reset on refresh or via the floating demo switcher.

export type DemoRole = 'admin' | 'member';

const STORAGE_ROLE_KEY = 'pp-demo-role';

export function isDemoMode(): boolean {
  return import.meta.env.VITE_DEMO_MODE === 'true';
}

export function getDemoRole(): DemoRole {
  try {
    const saved = localStorage.getItem(STORAGE_ROLE_KEY);
    if (saved === 'member' || saved === 'admin') return saved;
  } catch {
    // ignore
  }
  return 'admin';
}

export function setDemoRole(role: DemoRole) {
  try {
    localStorage.setItem(STORAGE_ROLE_KEY, role);
  } catch {
    // ignore
  }
}

const GB = 1024 * 1024 * 1024;
const nowSec = () => Math.floor(Date.now() / 1000);
let idSeq = 100;
const nextId = (prefix: string) => `${prefix}-${++idSeq}`;

function buildDailyTraffic(days: number) {
  const pad = (n: number) => String(n).padStart(2, '0');
  const today = new Date();
  const list: { date: string; up: number; down: number; total: number }[] = [];
  for (let i = days - 1; i >= 0; i--) {
    const d = new Date(today);
    d.setDate(today.getDate() - i);
    const key = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
    const wave = Math.sin(i * 0.45) * 0.35 + 0.85;
    const up = Math.round((8.2 + (i % 5) * 2.1) * wave * GB);
    const down = Math.round((46.5 + (i % 7) * 9.4) * wave * GB);
    list.push({ date: key, up, down, total: up + down });
  }
  return list;
}

interface DemoState {
  loggedIn: boolean;
  tags: any[];
  nodes: any[];
  sniMux: any[];
  inbounds: any[];
  outbounds: any[];
  certificates: any[];
  tunnels: any[];
  forwards: any[];
  plans: any[];
  users: any[];
  subTemplates: any[];
  externalSources: any[];
  ruleProviders: any[];
  federations: any[];
  auditLogs: any[];
  subPullLogs: any[];
  passkeys: any[];
  settings: Record<string, any>;
  totpEnabled: boolean;
}

function createInitialState(): DemoState {
  const now = nowSec();
  return {
    loggedIn: true,
    totpEnabled: false,
    tags: [
      { id: 'tag-1', name: 'IEPL', color: 'emerald', description: '低延迟专线入口' },
      { id: 'tag-2', name: 'BGP', color: 'blue', description: '多线优化 BGP' },
      { id: 'tag-3', name: '家宽', color: 'violet', description: '流媒体原生解锁' },
      { id: 'tag-4', name: '中转', color: 'amber', description: '转发入口节点' },
    ],
    nodes: [
      {
        node: {
          id: 'node-hk-1',
          name: '香港 BGP 01',
          public_host: 'hk1.demo.panel-probe.dev',
          region_code: 'HK',
          flag_emoji: '🇭🇰',
          tags: ['BGP', 'IEPL'],
          status: 'online',
          agent_version: 'v0.1.24',
          applied_revision: 'rev-20261216-01',
          last_seen_at: now - 4,
          price_cents: 4500,
          currency: 'CNY',
          last_error: null,
        },
        live: {
          system_metrics: {
            cpu_percent: 18.4,
            mem_used_bytes: 1.42 * GB,
            mem_total_bytes: 4 * GB,
            disk_used_bytes: 18.6 * GB,
            disk_total_bytes: 60 * GB,
            uptime_secs: 1_824_300,
            net_rx_bytes: 184 * GB,
            net_tx_bytes: 221 * GB,
          },
          active_ips: { alice: 2, bob: 1, charlie: 2 },
        },
        kernels: [
          { kernel_type: 'sing-box', enabled: true, running_status: 'running', active_version: '1.11.4', desired_version: '1.11.4' },
          { kernel_type: 'xray', enabled: true, running_status: 'running', active_version: '25.3.6', desired_version: '25.3.6' },
          { kernel_type: 'snell', enabled: false, running_status: 'stopped', active_version: '4.0.1', desired_version: '4.0.1' },
        ],
      },
      {
        node: {
          id: 'node-jp-1',
          name: '东京 IIJ 01',
          public_host: 'jp1.demo.panel-probe.dev',
          region_code: 'JP',
          flag_emoji: '🇯🇵',
          tags: ['BGP'],
          status: 'online',
          agent_version: 'v0.1.24',
          applied_revision: 'rev-20261216-01',
          last_seen_at: now - 7,
          price_cents: 3800,
          currency: 'CNY',
          last_error: null,
        },
        live: {
          system_metrics: {
            cpu_percent: 24.7,
            mem_used_bytes: 1.95 * GB,
            mem_total_bytes: 4 * GB,
            disk_used_bytes: 24.2 * GB,
            disk_total_bytes: 80 * GB,
            uptime_secs: 2_610_400,
            net_rx_bytes: 286 * GB,
            net_tx_bytes: 312 * GB,
          },
          active_ips: { alice: 1, dave: 2 },
        },
        kernels: [
          { kernel_type: 'sing-box', enabled: true, running_status: 'running', active_version: '1.11.4', desired_version: '1.11.4' },
          { kernel_type: 'xray', enabled: true, running_status: 'running', active_version: '25.3.6', desired_version: '25.3.6' },
        ],
      },
      {
        node: {
          id: 'node-sg-1',
          name: '新加坡 AWS 01',
          public_host: 'sg1.demo.panel-probe.dev',
          region_code: 'SG',
          flag_emoji: '🇸🇬',
          tags: ['BGP', '家宽'],
          status: 'online',
          agent_version: 'v0.1.24',
          applied_revision: 'rev-20261216-01',
          last_seen_at: now - 5,
          price_cents: 4200,
          currency: 'CNY',
          last_error: null,
        },
        live: {
          system_metrics: {
            cpu_percent: 12.1,
            mem_used_bytes: 0.98 * GB,
            mem_total_bytes: 2 * GB,
            disk_used_bytes: 11.4 * GB,
            disk_total_bytes: 40 * GB,
            uptime_secs: 942_100,
            net_rx_bytes: 98 * GB,
            net_tx_bytes: 113 * GB,
          },
          active_ips: { bob: 2 },
        },
        kernels: [
          { kernel_type: 'sing-box', enabled: true, running_status: 'running', active_version: '1.11.4', desired_version: '1.11.4' },
          { kernel_type: 'xray', enabled: false, running_status: 'stopped', active_version: '25.3.6', desired_version: '25.3.6' },
        ],
      },
      {
        node: {
          id: 'node-us-1',
          name: '圣何塞 Oracle ARM',
          public_host: 'us1.demo.panel-probe.dev',
          region_code: 'US',
          flag_emoji: '🇺🇸',
          tags: ['家宽'],
          status: 'online',
          agent_version: 'v0.1.24',
          applied_revision: 'rev-20261216-01',
          last_seen_at: now - 3,
          price_cents: 0,
          currency: 'CNY',
          last_error: null,
        },
        live: {
          system_metrics: {
            cpu_percent: 9.6,
            mem_used_bytes: 3.1 * GB,
            mem_total_bytes: 24 * GB,
            disk_used_bytes: 32.5 * GB,
            disk_total_bytes: 200 * GB,
            uptime_secs: 4_120_800,
            net_rx_bytes: 152 * GB,
            net_tx_bytes: 174 * GB,
          },
          active_ips: { alice: 1, charlie: 1 },
        },
        kernels: [
          { kernel_type: 'sing-box', enabled: true, running_status: 'running', active_version: '1.11.4', desired_version: '1.11.4' },
          { kernel_type: 'xray', enabled: true, running_status: 'running', active_version: '25.3.6', desired_version: '25.3.6' },
        ],
      },
      {
        node: {
          id: 'node-cn-1',
          name: '深港入口中转 01',
          public_host: 'sz-entry.demo.panel-probe.dev',
          region_code: 'CN',
          flag_emoji: '🇨🇳',
          tags: ['中转', 'IEPL'],
          status: 'online',
          agent_version: 'v0.1.24',
          applied_revision: 'rev-20261216-01',
          last_seen_at: now - 6,
          price_cents: 6800,
          currency: 'CNY',
          last_error: null,
        },
        live: {
          system_metrics: {
            cpu_percent: 31.2,
            mem_used_bytes: 0.72 * GB,
            mem_total_bytes: 2 * GB,
            disk_used_bytes: 9.8 * GB,
            disk_total_bytes: 40 * GB,
            uptime_secs: 1_512_000,
            net_rx_bytes: 421 * GB,
            net_tx_bytes: 419 * GB,
          },
          active_ips: {},
        },
        kernels: [
          { kernel_type: 'sing-box', enabled: false, running_status: 'stopped', active_version: '1.11.4', desired_version: '1.11.4' },
        ],
      },
    ],
    sniMux: [
      {
        id: 'sni-1',
        node_id: 'node-hk-1',
        listen_port: 443,
        sni_pattern: 'hk1.demo.panel-probe.dev',
        target_host: '127.0.0.1',
        target_port: 8443,
        is_default: false,
      },
      {
        id: 'sni-2',
        node_id: 'node-hk-1',
        listen_port: 443,
        sni_pattern: '*.cloudflare.com',
        target_host: '127.0.0.1',
        target_port: 9443,
        is_default: true,
      },
    ],
    certificates: [
      {
        id: 'cert-1',
        domain: '*.demo.panel-probe.dev',
        provider: 'cloudflare',
        status: 'valid',
        expires_at: now + 72 * 86400,
        updated_at: now - 18 * 86400,
      },
      {
        id: 'cert-2',
        domain: 'hk1.demo.panel-probe.dev',
        provider: 'manual',
        status: 'valid',
        expires_at: now + 45 * 86400,
        updated_at: now - 45 * 86400,
      },
    ],
    inbounds: [
      {
        id: 'inb-1',
        node_id: 'node-hk-1',
        tag: '香港 BGP · Reality',
        kernel: 'xray',
        protocol: 'vless-reality',
        listen_port: 443,
        public_port: null,
        traffic_multiplier: 1.0,
        enabled: true,
        hide_direct_in_sub: false,
        settings_json: JSON.stringify({
          dest: 'www.microsoft.com:443',
          server_names: ['www.microsoft.com'],
          short_id: 'a1b2c3d4',
          flow: 'xtls-rprx-vision',
        }),
      },
      {
        id: 'inb-2',
        node_id: 'node-jp-1',
        tag: '东京 IIJ · Hysteria2',
        kernel: 'sing-box',
        protocol: 'hysteria2',
        listen_port: 8443,
        public_port: null,
        traffic_multiplier: 1.0,
        enabled: true,
        hide_direct_in_sub: false,
        cert_id: 'cert-1',
        settings_json: JSON.stringify({ up_mbps: 200, down_mbps: 500 }),
      },
      {
        id: 'inb-3',
        node_id: 'node-sg-1',
        tag: '新加坡 AWS · SS2022',
        kernel: 'sing-box',
        protocol: 'shadowsocks-2022',
        listen_port: 20443,
        public_port: null,
        traffic_multiplier: 1.0,
        enabled: true,
        hide_direct_in_sub: false,
        settings_json: JSON.stringify({ method: '2022-blake3-aes-128-gcm' }),
      },
      {
        id: 'inb-4',
        node_id: 'node-us-1',
        tag: '圣何塞 ARM · AnyTLS',
        kernel: 'sing-box',
        protocol: 'anytls',
        listen_port: 443,
        public_port: null,
        traffic_multiplier: 0.5,
        enabled: true,
        hide_direct_in_sub: false,
        cert_id: 'cert-1',
        settings_json: JSON.stringify({}),
      },
      {
        id: 'inb-5',
        node_id: 'node-hk-1',
        tag: '香港落地 · SS2022',
        kernel: 'xray',
        protocol: 'shadowsocks-2022',
        listen_port: 30443,
        public_port: null,
        traffic_multiplier: 1.5,
        enabled: true,
        hide_direct_in_sub: true,
        settings_json: JSON.stringify({ method: '2022-blake3-aes-128-gcm' }),
      },
    ],
    outbounds: [
      {
        id: 'out-1',
        node_id: 'node-hk-1',
        tag: 'us-residential-exit',
        kernel: 'sing-box',
        protocol: 'socks',
        server: '198.51.100.24',
        server_port: 1080,
        enabled: true,
        health_status: 'ok',
        health_rtt_ms: 142,
        health_checked_at: now - 320,
        settings_json: JSON.stringify({ server: '198.51.100.24', server_port: 1080 }),
      },
      {
        id: 'out-2',
        node_id: 'node-jp-1',
        tag: 'jp-warp-unlock',
        kernel: 'sing-box',
        protocol: 'wireguard',
        server: 'engage.cloudflareclient.com',
        server_port: 2408,
        enabled: true,
        health_status: 'ok',
        health_rtt_ms: 14,
        health_checked_at: now - 210,
        settings_json: JSON.stringify({ mtu: 1280 }),
      },
    ],
    tunnels: [
      {
        id: 'tun-iepl-hk',
        name: '深港 IEPL 加密隧道',
        tunnel_type: 'tunnel_forward',
        entry_node_ids: ['node-cn-1'],
        exit_node_ids: ['node-hk-1'],
        protocol: 'tls',
        engine: 'userspace',
        cert_id: 'cert-1',
        sni: 'hk1.demo.panel-probe.dev',
        ws_path: '/tunnel',
        insecure_skip_verify: true,
        proxy_protocol: false,
        traffic_multiplier: 1.5,
        billing_mode: 'both',
        port_range_start: 20000,
        port_range_end: 40000,
        blocked_ports: [22, 80, 443, 3306, 6379],
        is_public: false,
        allowed_user_ids: ['user-alice'],
        default_speed_limit_mbps: 300,
        enabled: true,
        created_at: now - 10 * 86400,
      },
      {
        id: 'tun-direct-hk',
        name: '深港入口直连转发',
        tunnel_type: 'port_forward',
        entry_node_ids: ['node-cn-1'],
        exit_node_ids: [],
        protocol: 'direct',
        engine: 'userspace',
        cert_id: null,
        sni: '',
        ws_path: '/tunnel',
        insecure_skip_verify: true,
        proxy_protocol: false,
        traffic_multiplier: 1.0,
        billing_mode: 'down_only',
        port_range_start: 10000,
        port_range_end: 60000,
        blocked_ports: [22, 80, 443, 3306, 6379],
        default_speed_limit_mbps: 0,
        enabled: true,
        created_at: now - 12 * 86400,
      },
    ],
    forwards: [
      {
        id: 'fwd-1',
        name: '深港 IEPL → 香港落地',
        node_id: 'node-cn-1',
        tunnel_id: 'tun-iepl-hk',
        exit_port: 24001,
        engine: 'userspace',
        protocol: 'tcp+udp',
        listen_port: 20001,
        target_host: '127.0.0.1',
        target_port: 30443,
        target_inbound_id: 'inb-5',
        tunnel_mode: 'tls_client',
        enabled: true,
        up_bytes: 42.3 * GB,
        down_bytes: 318.6 * GB,
        used_up: 42.3 * GB,
        used_down: 318.6 * GB,
        sort_order: 1,
      },
      {
        id: 'fwd-2',
        name: '深港 IEPL → 东京 IIJ',
        node_id: 'node-cn-1',
        engine: 'nftables',
        protocol: 'tcp+udp',
        listen_port: 20002,
        target_host: 'jp1.demo.panel-probe.dev',
        target_port: 8443,
        target_inbound_id: 'inb-2',
        tunnel_mode: 'direct',
        enabled: true,
        used_up: 18.7 * GB,
        used_down: 164.2 * GB,
        sort_order: 2,
      },
      {
        id: 'fwd-3',
        name: 'Alice 个人游戏转发',
        node_id: 'node-cn-1',
        owner_user_id: 'user-alice',
        engine: 'userspace',
        protocol: 'tcp+udp',
        listen_port: 22001,
        target_host: 'jp1.demo.panel-probe.dev',
        target_port: 8443,
        tunnel_mode: 'direct',
        enabled: true,
        used_up: 4.1 * GB,
        used_down: 26.8 * GB,
        sort_order: 3,
      },
    ],
    plans: [
      {
        id: 'plan-std',
        name: '标准车友套餐',
        traffic_limit_bytes: 500 * GB,
        reset_day: 1,
        max_concurrent_ips: 4,
        allowed_inbound_ids: ['inb-1', 'inb-2', 'inb-3', 'inb-4', 'inb-5'],
      },
      {
        id: 'plan-pro',
        name: '旗舰专线套餐',
        traffic_limit_bytes: 2000 * GB,
        reset_day: 1,
        max_concurrent_ips: 8,
        allowed_inbound_ids: ['inb-1', 'inb-2', 'inb-3', 'inb-4', 'inb-5'],
      },
    ],
    users: [
      {
        id: 'user-alice',
        username: 'alice',
        role: 'member',
        plan_id: 'plan-pro',
        status: 'active',
        sub_token: 'demo-alice-token',
        sub_alias: 'alice',
        sub_title: 'Panel-Probe Demo',
        sub_enabled: true,
        sub_show_userinfo: true,
        traffic_used_up: 38.4 * GB,
        traffic_used_down: 312.5 * GB,
        traffic_limit_bytes: 2000 * GB,
        forward_used_up: 4.1 * GB,
        forward_used_down: 26.8 * GB,
        forward_limit_bytes: 200 * GB,
        max_concurrent_ips: 8,
        max_forward_rules: 5,
        max_pull_ips: 10,
        speed_limit_mbps: 0,
        expires_at: now + 180 * 86400,
        created_at: now - 90 * 86400,
        tg_chat_id: '100861234',
        tags: ['IEPL'],
        sub_template_id: 'tpl-clash',
        external_source_ids: ['ext-1'],
        hidden_inbound_ids: [],
      },
      {
        id: 'user-bob',
        username: 'bob',
        role: 'member',
        plan_id: 'plan-std',
        status: 'active',
        sub_token: 'demo-bob-token',
        sub_alias: 'bob',
        sub_title: '',
        sub_enabled: true,
        sub_show_userinfo: true,
        traffic_used_up: 19.2 * GB,
        traffic_used_down: 184.7 * GB,
        traffic_limit_bytes: 500 * GB,
        forward_used_up: 0,
        forward_used_down: 0,
        forward_limit_bytes: null,
        max_concurrent_ips: 4,
        max_forward_rules: 3,
        max_pull_ips: 6,
        speed_limit_mbps: 300,
        expires_at: now + 45 * 86400,
        created_at: now - 60 * 86400,
        tg_chat_id: '',
        tags: ['BGP'],
        sub_template_id: 'tpl-clash',
        external_source_ids: [],
        hidden_inbound_ids: [],
      },
      {
        id: 'user-charlie',
        username: 'charlie',
        role: 'member',
        plan_id: 'plan-std',
        status: 'active',
        sub_token: 'demo-charlie-token',
        sub_alias: 'charlie',
        sub_title: '',
        sub_enabled: true,
        sub_show_userinfo: true,
        traffic_used_up: 11.8 * GB,
        traffic_used_down: 96.3 * GB,
        traffic_limit_bytes: 500 * GB,
        forward_used_up: 0,
        forward_used_down: 0,
        forward_limit_bytes: null,
        max_concurrent_ips: 4,
        max_forward_rules: 2,
        max_pull_ips: 6,
        speed_limit_mbps: 0,
        expires_at: now + 12 * 86400,
        created_at: now - 30 * 86400,
        tg_chat_id: '',
        tags: [],
        sub_template_id: 'tpl-clash',
        external_source_ids: [],
        hidden_inbound_ids: [],
      },
    ],
    subTemplates: [
      {
        id: 'tpl-clash',
        name: 'Clash Meta 精简分流模板',
        format: 'clash',
        is_default: true,
        updated_at: now - 86400,
        body: JSON.stringify({
          groups: [
            { name: '🚀 节点选择', type: 'select', proxies: ['♻️ 自动选择', '🇭🇰 香港节点', '🇯🇵 东京节点', 'DIRECT'] },
            { name: '♻️ 自动选择', type: 'url-test', url: 'https://www.gstatic.com/generate_204', interval: 300, filter: '.*' },
            { name: '🇭🇰 香港节点', type: 'url-test', url: 'https://www.gstatic.com/generate_204', interval: 300, filter: '香港|HK' },
            { name: '🇯🇵 东京节点', type: 'url-test', url: 'https://www.gstatic.com/generate_204', interval: 300, filter: '东京|JP' },
            { name: '🤖 AI 服务', type: 'select', proxies: ['🇯🇵 东京节点', '🚀 节点选择'] },
          ],
          rules: [
            'RULE-SET,openai,🤖 AI 服务',
            'RULE-SET,cn-direct,DIRECT',
            'GEOIP,CN,DIRECT',
            'MATCH,🚀 节点选择',
          ],
        }),
      },
    ],
    externalSources: [
      {
        id: 'ext-1',
        name: '备用机场订阅 (Demo)',
        url: 'https://sub.example.com/api/v1/client/subscribe?token=demo',
        update_interval_min: 360,
        enabled: true,
        node_count: 14,
        last_synced_at: now - 1800,
        include_regex: '',
        exclude_regex: '过期|剩余|官网',
      },
    ],
    ruleProviders: [
      {
        id: 'rp-1',
        name: 'openai',
        url: 'https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/meta/geo/geosite/openai.yaml',
        behavior: 'domain',
        use_gh_proxy: true,
        rule_count: 48,
        last_synced_at: now - 3600,
      },
      {
        id: 'rp-2',
        name: 'cn-direct',
        url: 'https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/meta/geo/geosite/cn.yaml',
        behavior: 'domain',
        use_gh_proxy: true,
        rule_count: 42180,
        last_synced_at: now - 3600,
      },
    ],
    federations: [
      {
        id: 'fed-1',
        name: '友站香港互联共享',
        direction: 'outbound',
        peer_url: 'https://peer.demo.panel-probe.dev',
        share_token: 'fed-demo-token-8829a1',
        quota_bytes: 500 * GB,
        used_bytes: 128.4 * GB,
        allowed_node_ids: ['node-hk-1', 'node-jp-1'],
        enabled: true,
        created_at: now - 15 * 86400,
      },
    ],
    auditLogs: [
      { id: 'aud-1', created_at: now - 120, actor_id: 'user-alice', action: 'sub_fetch', target: 'user-alice', detail: { ua: 'clash-verge/v2.2.3' } },
      { id: 'aud-2', created_at: now - 900, actor_id: 'admin', action: 'node_op', target: 'node-hk-1', detail: { op: 'restart_kernel' } },
      { id: 'aud-3', created_at: now - 3600, actor_id: 'admin', action: 'login', target: 'admin', detail: { role: 'admin' } },
      { id: 'aud-4', created_at: now - 7200, actor_id: 'admin', action: 'update_settings', target: 'system_settings', detail: {} },
      { id: 'aud-5', created_at: now - 14400, actor_id: 'admin', action: 'create_user', target: 'user-charlie', detail: {} },
    ],
    subPullLogs: [
      { id: 'pull-1', created_at: now - 300, user_id: 'user-alice', client_ip: '203.0.113.18', user_agent: 'clash-verge/v2.2.3', format: 'clash', status: 'ok' },
      { id: 'pull-2', created_at: now - 1800, user_id: 'user-bob', client_ip: '198.51.100.42', user_agent: 'Shadowrocket/2490', format: 'shadowrocket', status: 'ok' },
      { id: 'pull-3', created_at: now - 4200, user_id: 'user-charlie', client_ip: '192.0.2.77', user_agent: 'sing-box/1.11.4', format: 'sing-box', status: 'ok' },
    ],
    passkeys: [
      { id: 'pk-1', name: 'MacBook Pro Touch ID', created_at: now - 20 * 86400, last_used_at: now - 600 },
    ],
    settings: {
      app_name: 'Panel-Probe',
      app_subtitle: 'multi-core admin · Demo',
      app_favicon: '',
      hide_footer_brand: false,
      sub_title: 'Panel-Probe Demo',
      sub_show_userinfo: true,
      sub_notice_enabled: true,
      sub_notice_days: 15,
      alert_offline_sec: 120,
      ip_exceed_action: 'alert_only',
      ip_temp_pause_minutes: 15,
      monitor_retention_days: 30,
      tg_bot_token: '',
      tg_chat_id: '',
      latency_targets: [
        { name: 'Cloudflare', host: '1.1.1.1', port: 443 },
        { name: 'Google', host: 'www.google.com', port: 443 },
      ],
    },
  };
}

let state: DemoState = createInitialState();

export function resetDemoState() {
  state = createInitialState();
}

function parseBody(options?: RequestInit): any {
  if (!options?.body) return {};
  if (typeof options.body === 'string') {
    try {
      return JSON.parse(options.body);
    } catch {
      return {};
    }
  }
  return {};
}

function paginate<T>(items: T[], params: URLSearchParams) {
  const page = Math.max(1, Number(params.get('page') || 1));
  const pageSize = Math.max(1, Number(params.get('page_size') || 100));
  const start = (page - 1) * pageSize;
  return {
    items: items.slice(start, start + pageSize),
    total: items.length,
    page,
    page_size: pageSize,
  };
}

function buildPortalNodes() {
  return state.inbounds
    .filter((i) => i.enabled && !i.hide_direct_in_sub)
    .map((i) => {
      const node = state.nodes.find((n) => n.node.id === i.node_id)?.node;
      const host = node?.public_host || 'demo.panel-probe.dev';
      const port = i.public_port || i.listen_port;
      return {
        name: i.tag,
        protocol: i.protocol,
        uri: `${i.protocol.split('-')[0]}://demo-uuid-1234@${host}:${port}#${encodeURIComponent(i.tag)}`,
      };
    });
}

export async function demoApiFetch<T = any>(
  rawPath: string,
  options: RequestInit = {},
  _absolute = false
): Promise<T> {
  // Small delay for realistic feel without sluggishness
  await new Promise((r) => setTimeout(r, 40));

  const method = (options.method || 'GET').toUpperCase();
  const body = parseBody(options);
  const [pathname, queryStr = ''] = rawPath.split('?');
  const params = new URLSearchParams(queryStr);
  const path = pathname.replace(/^\/api\/admin/, '');
  const role = getDemoRole();

  // Public site info
  if (path === '/api/site-info') {
    return {
      app_name: state.settings.app_name || 'Panel-Probe',
      app_subtitle: state.settings.app_subtitle || 'multi-core admin · Demo',
      app_favicon: state.settings.app_favicon || '',
      hide_footer_brand: Boolean(state.settings.hide_footer_brand),
      github_login_enabled: false,
      disable_password_login: false,
      captcha_enabled: false,
      turnstile_site_key: '',
    } as T;
  }

  // Public Portal (/api/portal/:token)
  const portalMatch = path.match(/^\/api\/portal\/([^/]+)(\/tg)?$/);
  if (portalMatch) {
    const token = decodeURIComponent(portalMatch[1]);
    const isTg = Boolean(portalMatch[2]);
    const user =
      state.users.find((u) => u.sub_token === token || u.sub_alias === token) ||
      state.users[0];
    if (isTg && method === 'POST') {
      user.tg_chat_id = String(body.tg_chat_id || '').trim();
      return { ok: true, tg_chat_id: user.tg_chat_id } as T;
    }
    const plan = state.plans.find((p) => p.id === user.plan_id);
    return {
      username: user.username,
      sub_title: user.sub_title || state.settings.sub_title || 'Panel-Probe Demo',
      status: user.status,
      plan_name: plan?.name || '旗舰专线套餐',
      traffic_used_up: user.traffic_used_up,
      traffic_used_down: user.traffic_used_down,
      traffic_limit_bytes: user.traffic_limit_bytes,
      reset_day: plan?.reset_day ?? 1,
      expires_at: user.expires_at,
      pull_allowed: true,
      sub_open_until: null,
      sub_url: `${window.location.origin}${window.location.pathname}#/s/${user.sub_token}`,
      sub_notice_days: state.settings.sub_notice_days ?? 15,
      tg_chat_id: user.tg_chat_id || '',
      quota_pools: [
        {
          id: 'demo-pool-hk',
          name: '香港专线节点池',
          node_ids: ['node-hk'],
          node_names: ['🇭🇰 HK-BGP-01'],
          used_bytes: Math.round(18.4 * 1024 * 1024 * 1024),
          traffic_limit_bytes: 50 * 1024 * 1024 * 1024,
          exhausted: false,
        },
        {
          id: 'demo-pool-std',
          name: '日美通用节点池',
          node_ids: ['node-jp', 'node-us'],
          node_names: ['🇯🇵 JP-TYO-02', '🇺🇸 US-SJC-01'],
          used_bytes: Math.round(46.2 * 1024 * 1024 * 1024),
          traffic_limit_bytes: 150 * 1024 * 1024 * 1024,
          exhausted: false,
        },
      ],
      nodes: buildPortalNodes(),
    } as T;
  }

  // Auth
  if (path === '/auth/me') {
    if (!state.loggedIn) {
      throw new Error('UNAUTHORIZED');
    }
    if (role === 'member') {
      return {
        user_id: 'user-alice',
        username: 'alice',
        role: 'member',
        totp_enabled: state.totpEnabled,
        github_login: null,
      } as T;
    }
    return {
      user_id: 'admin-1',
      username: 'admin',
      role: 'admin',
      totp_enabled: state.totpEnabled,
      github_login: 'ruoqianfengshao',
    } as T;
  }
  if (path === '/auth/login' && method === 'POST') {
    state.loggedIn = true;
    return {
      ok: true,
      user_id: role === 'member' ? 'user-alice' : 'admin-1',
      username: role === 'member' ? 'alice' : 'admin',
      role,
    } as T;
  }
  if (path === '/auth/logout' && method === 'POST') {
    state.loggedIn = false;
    return { ok: true } as T;
  }
  if (path === '/auth/passkeys') {
    return { items: state.passkeys } as T;
  }
  if (path.startsWith('/auth/passkeys/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.passkeys = state.passkeys.filter((p) => p.id !== id);
    return { ok: true } as T;
  }
  if (path === '/auth/totp/setup' || path === '/auth/totp/init') {
    return {
      secret: 'JBSWY3DPEHPK3PXP',
      otpauth_uri: 'otpauth://totp/Panel-Probe:admin?secret=JBSWY3DPEHPK3PXP&issuer=Panel-Probe',
    } as T;
  }
  if (path === '/auth/totp/enable' && method === 'POST') {
    state.totpEnabled = true;
    return { ok: true } as T;
  }
  if (path === '/auth/totp/disable' && method === 'POST') {
    state.totpEnabled = false;
    return { ok: true } as T;
  }
  if (path === '/auth/password' || path === '/auth/github/unbind') {
    return { ok: true } as T;
  }

  // Member Portal (/portal/*)
  if (path === '/portal/overview') {
    const user = state.users[0];
    return {
      user,
      forwards: state.forwards.filter((f) => f.owner_user_id === user.id),
      available_nodes: state.nodes.map((n) => n.node),
      available_tunnels: state.tunnels.filter((t) => t.enabled),
      sub_nodes: buildPortalNodes(),
    } as T;
  }
  if (path === '/portal/forwards' && method === 'POST') {
    const user = state.users[0];
    if (body.id) {
      state.forwards = state.forwards.map((f) =>
        f.id === body.id ? { ...f, ...body } : f
      );
    } else {
      state.forwards.push({
        id: nextId('fwd'),
        owner_user_id: user.id,
        engine: 'userspace',
        enabled: true,
        used_up: 0,
        used_down: 0,
        sort_order: state.forwards.length + 1,
        ...body,
      });
    }
    return { ok: true } as T;
  }
  if (path.startsWith('/portal/forwards/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.forwards = state.forwards.filter((f) => f.id !== id);
    return { ok: true } as T;
  }
  if (path === '/portal/tg' && method === 'POST') {
    state.users[0].tg_chat_id = String(body.tg_chat_id || '').trim();
    return { ok: true, tg_chat_id: state.users[0].tg_chat_id } as T;
  }

  // Overview
  if (path === '/overview') {
    const online = state.nodes.filter((n) => n.node.status === 'online').length;
    const totalUp = state.users.reduce((a, u) => a + (u.traffic_used_up || 0), 0);
    const totalDown = state.users.reduce((a, u) => a + (u.traffic_used_down || 0), 0);
    return {
      nodes_total: state.nodes.length,
      nodes_online: online,
      members_total: state.users.length,
      members_active: state.users.filter((u) => u.status === 'active').length,
      inbounds_count: state.inbounds.length,
      forwards_count: state.forwards.length,
      total_used_up: totalUp,
      total_used_down: totalDown,
      probe_connected: true,
      probe_nodes: state.nodes.length,
      db_size_bytes: 4_820_992,
      traffic_30d: buildDailyTraffic(30),
    } as T;
  }

  // Statistics
  if (path === '/statistics') {
    const days = Number(params.get('days') || 30);
    const daily = buildDailyTraffic(days);
    const totalUp = daily.reduce((a, d) => a + d.up, 0);
    const totalDown = daily.reduce((a, d) => a + d.down, 0);
    const peak = daily.reduce((best, d) => (d.total > best.total ? d : best), daily[0]);
    return {
      summary: {
        total_up: totalUp,
        total_down: totalDown,
        total_bytes: totalUp + totalDown,
        avg_daily_bytes: Math.round((totalUp + totalDown) / Math.max(1, daily.length)),
        peak_bytes: peak?.total || 0,
        peak_date: peak?.date || '',
        active_nodes: state.nodes.filter((n) => n.node.status === 'online').length,
        active_users: state.users.filter((u) => u.status === 'active').length,
        online_ips: 8,
      },
      daily,
      by_node: state.nodes.map((item, idx) => {
        const up = Math.round((totalUp * (5 - idx)) / 15);
        const down = Math.round((totalDown * (5 - idx)) / 15);
        const onlineIps = Object.values(item.live?.active_ips || {}).reduce(
          (a: number, v: any) => a + Number(v || 0),
          0
        );
        return {
          node_id: item.node.id,
          node_name: item.node.name,
          region_code: item.node.region_code,
          flag_emoji: item.node.flag_emoji,
          status: item.node.status,
          uplink_bytes: up,
          downlink_bytes: down,
          total_bytes: up + down,
          active_users: 2 + (idx % 3),
          active_inbounds: state.inbounds.filter((i) => i.node_id === item.node.id).length,
          online_ips: onlineIps,
          forward_total_bytes: state.forwards
            .filter((f) => f.node_id === item.node.id)
            .reduce((a, f) => a + (f.used_up || 0) + (f.used_down || 0), 0),
        };
      }),
      by_user: state.users.map((u, idx) => {
        const plan = state.plans.find((p) => p.id === u.plan_id);
        return {
          user_id: u.id,
          username: u.username,
          plan_name: plan?.name || '-',
          status: u.status,
          period_up: u.traffic_used_up,
          period_down: u.traffic_used_down,
          period_total: u.traffic_used_up + u.traffic_used_down,
          lifetime_total: u.traffic_used_up + u.traffic_used_down,
          traffic_limit_bytes: u.traffic_limit_bytes,
          forward_used_total: (u.forward_used_up || 0) + (u.forward_used_down || 0),
          online_ips: Math.max(0, 3 - idx),
          active_nodes: 3,
        };
      }),
      by_inbound: state.inbounds.map((inb, idx) => {
        const node = state.nodes.find((n) => n.node.id === inb.node_id)?.node;
        const up = Math.round((totalUp * (5 - (idx % 4))) / 18);
        const down = Math.round((totalDown * (5 - (idx % 4))) / 18);
        return {
          inbound_id: inb.id,
          tag: inb.tag,
          protocol: inb.protocol,
          kernel: inb.kernel,
          node_name: node?.name || '-',
          uplink_bytes: up,
          downlink_bytes: down,
          total_bytes: up + down,
          active_users: 2 + (idx % 2),
        };
      }),
    } as T;
  }

  // Tags
  if (path === '/tags') {
    if (method === 'POST') {
      if (body.id) {
        state.tags = state.tags.map((t) => (t.id === body.id ? { ...t, ...body } : t));
      } else {
        state.tags.push({ id: nextId('tag'), color: 'blue', ...body });
      }
      return { ok: true } as T;
    }
    return { items: state.tags } as T;
  }
  if (path.startsWith('/tags/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.tags = state.tags.filter((t) => t.id !== id);
    return { ok: true } as T;
  }

  // Nodes
  if (path === '/nodes') {
    if (method === 'POST') {
      const id = nextId('node');
      const newNode = {
        node: {
          id,
          name: body.name || '新演示节点',
          public_host: body.public_host || 'new.demo.panel-probe.dev',
          region_code: body.region_code || 'US',
          flag_emoji: body.flag_emoji || '🇺🇸',
          tags: body.tags || [],
          status: 'online',
          agent_version: 'v0.1.24',
          applied_revision: 'rev-demo',
          last_seen_at: nowSec(),
          price_cents: Number(body.price_cents || 0),
          currency: body.currency || 'CNY',
          last_error: null,
        },
        live: {
          system_metrics: {
            cpu_percent: 6.2,
            mem_used_bytes: 0.5 * GB,
            mem_total_bytes: 2 * GB,
            disk_used_bytes: 8 * GB,
            disk_total_bytes: 40 * GB,
            uptime_secs: 3600,
            net_rx_bytes: 1.2 * GB,
            net_tx_bytes: 1.4 * GB,
          },
          active_ips: {},
        },
        kernels: [
          { kernel_type: 'sing-box', enabled: true, running_status: 'running', active_version: '1.11.4', desired_version: '1.11.4' },
        ],
      };
      state.nodes.push(newNode);
      return {
        ok: true,
        node: newNode.node,
        install_cmd: `curl -fsSL https://demo.panel-probe.dev/install-agent.sh | sudo bash -s -- --server https://demo.panel-probe.dev --token demo-token-${id}`,
      } as T;
    }
    const q = (params.get('q') || '').toLowerCase();
    const filtered = q
      ? state.nodes.filter(
          (n) =>
            n.node.name.toLowerCase().includes(q) ||
            n.node.public_host.toLowerCase().includes(q)
        )
      : state.nodes;
    return { ...paginate(filtered, params), probe_nodes: [] } as T;
  }
  if (path === '/nodes/sync-probe' && method === 'POST') {
    return { ok: true, synced: state.nodes.length, created: 0, updated: state.nodes.length } as T;
  }
  const nodeSubMatch = path.match(/^\/nodes\/([^/]+)(?:\/(.+))?$/);
  if (nodeSubMatch) {
    const nodeId = decodeURIComponent(nodeSubMatch[1]);
    const sub = nodeSubMatch[2] || '';
    if (!sub && method === 'PUT') {
      state.nodes = state.nodes.map((n) =>
        n.node.id === nodeId ? { ...n, node: { ...n.node, ...body } } : n
      );
      return { ok: true } as T;
    }
    if (!sub && method === 'DELETE') {
      state.nodes = state.nodes.filter((n) => n.node.id !== nodeId);
      return { ok: true } as T;
    }
    if (sub === 'sync') return { ok: true } as T;
    if (sub === 'rotate-token') {
      return {
        ok: true,
        install_cmd: `curl -fsSL https://demo.panel-probe.dev/install-agent.sh | sudo bash -s -- --server https://demo.panel-probe.dev --token demo-rotated-${Date.now()}`,
      } as T;
    }
    if (sub === 'kernels') {
      state.nodes = state.nodes.map((n) => {
        if (n.node.id !== nodeId) return n;
        const kernels = (n.kernels || []).map((k: any) =>
          k.kernel_type === (body.kernel_type || body.kernel)
            ? {
                ...k,
                enabled: body.enabled,
                running_status: body.enabled ? 'running' : 'stopped',
              }
            : k
        );
        return { ...n, kernels };
      });
      return { ok: true } as T;
    }
    if (sub === 'exec' || sub === 'op') {
      return {
        ok: true,
        output: `[demo] ${body.action || 'exec'} executed successfully on ${nodeId}\n2026-12-16 17:00:01 INFO sing-box started (demo log)\n2026-12-16 17:00:05 INFO inbound/vless listening on :443`,
      } as T;
    }
    if (sub === 'latency-logs') {
      return {
        items: [
          { target_name: 'Cloudflare', host: '1.1.1.1', rtt_ms: 12.4, ok: true, checked_at: nowSec() - 60 },
          { target_name: 'Google', host: 'www.google.com', rtt_ms: 18.7, ok: true, checked_at: nowSec() - 60 },
        ],
      } as T;
    }
    if (sub === 'active-ips') {
      return {
        items: [
          { user_tag: 'alice', ips: ['203.0.113.18', '203.0.113.22'] },
          { user_tag: 'bob', ips: ['198.51.100.42'] },
        ],
      } as T;
    }
    if (sub === 'probe-services') {
      return {
        ok: true,
        results: [
          { service: 'Netflix', status: 'unlocked', region: 'HK' },
          { service: 'OpenAI / ChatGPT', status: 'unlocked', region: 'HK' },
          { service: 'YouTube Premium', status: 'unlocked', region: 'HK' },
        ],
      } as T;
    }
  }

  // SNI Mux
  if (path === '/sni-mux') {
    if (method === 'POST') {
      if (body.id) {
        state.sniMux = state.sniMux.map((r) => (r.id === body.id ? { ...r, ...body } : r));
      } else {
        state.sniMux.push({ id: nextId('sni'), ...body });
      }
      return { ok: true } as T;
    }
    const nodeId = params.get('node_id');
    const items = nodeId ? state.sniMux.filter((r) => r.node_id === nodeId) : state.sniMux;
    return { items } as T;
  }
  if (path.startsWith('/sni-mux/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.sniMux = state.sniMux.filter((r) => r.id !== id);
    return { ok: true } as T;
  }

  // Inbound Templates
  if (path === '/inbound-templates') {
    return {
      items: [
        { id: 'vless-reality', name: 'VLESS + Reality (Xray)', kernel: 'xray', protocol: 'vless-reality', default_port: 443 },
        { id: 'hysteria2', name: 'Hysteria2 (sing-box)', kernel: 'sing-box', protocol: 'hysteria2', default_port: 8443 },
        { id: 'shadowsocks-2022', name: 'Shadowsocks 2022', kernel: 'sing-box', protocol: 'shadowsocks-2022', default_port: 20443 },
        { id: 'anytls', name: 'AnyTLS (sing-box)', kernel: 'sing-box', protocol: 'anytls', default_port: 443 },
      ],
    } as T;
  }

  // Inbounds
  if (path === '/inbounds') {
    if (method === 'POST') {
      state.inbounds.push({ id: nextId('inb'), enabled: true, ...body });
      return { ok: true } as T;
    }
    const q = (params.get('q') || '').toLowerCase();
    const filtered = q
      ? state.inbounds.filter((i) => (i.tag || '').toLowerCase().includes(q) || (i.protocol || '').toLowerCase().includes(q))
      : state.inbounds;
    return paginate(filtered, params) as T;
  }
  if (path === '/inbounds/batch-deploy' && method === 'POST') {
    for (const nid of body.node_ids || []) {
      state.inbounds.push({
        id: nextId('inb'),
        node_id: nid,
        tag: `${body.template_id || 'inbound'}-${nid}`,
        kernel: 'sing-box',
        protocol: body.template_id || 'hysteria2',
        listen_port: Number(body.port_override || 8443),
        traffic_multiplier: 1.0,
        enabled: true,
        settings_json: '{}',
      });
    }
    return { ok: true } as T;
  }
  if (path === '/inbounds/reality-keypair' || path === '/reality-keypair') {
    return {
      private_key: 'DEMO_PRIVATE_KEY_xxxxxxxxxxxxxxxxxxxxxxxxxxx',
      public_key: 'DEMO_PUBLIC_KEY_yyyyyyyyyyyyyyyyyyyyyyyyyyyy',
      short_id: 'a1b2c3d4',
    } as T;
  }
  if (path.startsWith('/inbounds/')) {
    const id = path.split('/').pop();
    if (method === 'PUT') {
      state.inbounds = state.inbounds.map((i) => (i.id === id ? { ...i, ...body } : i));
      return { ok: true } as T;
    }
    if (method === 'DELETE') {
      state.inbounds = state.inbounds.filter((i) => i.id !== id);
      return { ok: true } as T;
    }
  }

  // Outbounds
  if (path === '/outbounds') {
    if (method === 'POST') {
      if (body.id) {
        state.outbounds = state.outbounds.map((o) => (o.id === body.id ? { ...o, ...body } : o));
      } else {
        state.outbounds.push({ id: nextId('out'), enabled: true, health_status: 'ok', health_rtt_ms: 48, ...body });
      }
      return { ok: true } as T;
    }
    return paginate(state.outbounds, params) as T;
  }
  if (path.match(/^\/outbounds\/[^/]+\/test$/)) {
    return { ok: true, rtt_ms: 36, output: 'HTTP 204 via Clash API (demo)' } as T;
  }
  if (path.startsWith('/outbounds/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.outbounds = state.outbounds.filter((o) => o.id !== id);
    return { ok: true } as T;
  }

  // Certificates
  if (path === '/certificates') {
    if (method === 'POST') {
      if (body.id) {
        state.certificates = state.certificates.map((c) => (c.id === body.id ? { ...c, ...body } : c));
      } else {
        state.certificates.push({
          id: nextId('cert'),
          status: 'valid',
          expires_at: nowSec() + 90 * 86400,
          updated_at: nowSec(),
          ...body,
        });
      }
      return { ok: true } as T;
    }
    return paginate(state.certificates, params) as T;
  }
  if (path.match(/^\/certificates\/[^/]+\/issue$/)) {
    return { ok: true } as T;
  }
  if (path.startsWith('/certificates/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.certificates = state.certificates.filter((c) => c.id !== id);
    return { ok: true } as T;
  }

  // Tunnels
  if (path === '/tunnels') {
    if (method === 'POST') {
      if (body.id) {
        state.tunnels = state.tunnels.map((t) => (t.id === body.id ? { ...t, ...body } : t));
      } else {
        state.tunnels.push({
          id: nextId('tun'),
          enabled: true,
          created_at: nowSec(),
          ...body,
        });
      }
      return { ok: true } as T;
    }
    const q = (params.get('q') || '').toLowerCase();
    const filtered = q
      ? state.tunnels.filter((t) => (t.name || '').toLowerCase().includes(q))
      : state.tunnels;
    return paginate(filtered, params) as T;
  }
  if (path.startsWith('/tunnels/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.tunnels = state.tunnels.filter((t) => t.id !== id);
    return { ok: true } as T;
  }

  // Forwards
  if (path === '/forwards') {
    if (method === 'POST') {
      if (body.id) {
        state.forwards = state.forwards.map((f) => (f.id === body.id ? { ...f, ...body } : f));
      } else {
        state.forwards.push({
          id: nextId('fwd'),
          enabled: true,
          used_up: 0,
          used_down: 0,
          sort_order: state.forwards.length + 1,
          ...body,
        });
      }
      return { ok: true } as T;
    }
    const q = (params.get('q') || '').toLowerCase();
    const filtered = q
      ? state.forwards.filter((f) => (f.name || '').toLowerCase().includes(q))
      : state.forwards;
    return paginate(filtered, params) as T;
  }
  if (path === '/forwards/reorder') return { ok: true } as T;
  if (path === '/forwards/batch-import') return { ok: true, created: 1 } as T;
  if (path.match(/^\/forwards\/[^/]+\/diagnose$/)) {
    return { ok: true, output: 'TCP connect ok · RTT 8.4ms · target reachable (demo)' } as T;
  }
  if (path.startsWith('/forwards/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.forwards = state.forwards.filter((f) => f.id !== id);
    return { ok: true } as T;
  }

  // Plans
  if (path === '/plans') {
    if (method === 'POST') {
      if (body.id) {
        state.plans = state.plans.map((p) => (p.id === body.id ? { ...p, ...body } : p));
      } else {
        state.plans.push({ id: nextId('plan'), ...body });
      }
      return { ok: true } as T;
    }
    return paginate(state.plans, params) as T;
  }
  if (path.startsWith('/plans/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.plans = state.plans.filter((p) => p.id !== id);
    return { ok: true } as T;
  }

  // Users
  if (path === '/users') {
    if (method === 'POST') {
      const id = nextId('user');
      state.users.push({
        id,
        role: 'member',
        status: 'active',
        sub_token: `demo-${id}`,
        sub_alias: body.sub_alias || body.username,
        sub_enabled: true,
        sub_show_userinfo: true,
        traffic_used_up: 0,
        traffic_used_down: 0,
        forward_used_up: 0,
        forward_used_down: 0,
        created_at: nowSec(),
        ...body,
      });
      return { ok: true } as T;
    }
    const q = (params.get('q') || '').toLowerCase();
    const filtered = q
      ? state.users.filter((u) => (u.username || '').toLowerCase().includes(q))
      : state.users;
    const enriched = filtered.map((u, idx) => ({
      ...u,
      active_ip_count: Math.max(0, 3 - idx),
    }));
    return paginate(enriched, params) as T;
  }
  if (path === '/users/batch-action' && method === 'POST') {
    return { ok: true, affected: (body.user_ids || []).length } as T;
  }
  const userMatch = path.match(/^\/users\/([^/]+)(?:\/(.+))?$/);
  if (userMatch) {
    const uid = decodeURIComponent(userMatch[1]);
    const sub = userMatch[2] || '';
    const user = state.users.find((u) => u.id === uid);
    if (!sub && method === 'PUT' && user) {
      Object.assign(user, body);
      return { ok: true } as T;
    }
    if (!sub && method === 'DELETE') {
      state.users = state.users.filter((u) => u.id !== uid);
      return { ok: true } as T;
    }
    if (sub === 'sub-config') {
      if (method === 'PUT' && user) {
        Object.assign(user, body);
        return { ok: true } as T;
      }
      return {
        sub_template_id: user?.sub_template_id || 'tpl-clash',
        external_source_ids: user?.external_source_ids || [],
        hidden_inbound_ids: user?.hidden_inbound_ids || [],
      } as T;
    }
    if (sub === 'sub-meta' && user) {
      Object.assign(user, body);
      return { ok: true } as T;
    }
    if (sub === 'reset-traffic' && user) {
      user.traffic_used_up = 0;
      user.traffic_used_down = 0;
      return { ok: true } as T;
    }
    if (sub === 'reset-creds' && user) {
      user.sub_token = `demo-reset-${Date.now()}`;
      return { ok: true } as T;
    }
    if (sub === 'clone' && user) {
      const id = nextId('user');
      state.users.push({ ...user, id, username: `${user.username}_copy`, sub_token: `demo-${id}` });
      return { ok: true } as T;
    }
    if (sub === 'timed-sub') return { ok: true } as T;
    if (sub === 'active-ips') {
      return {
        active_ips: [{ node_name: '香港 BGP 01', ip: '203.0.113.18', last_seen_at: nowSec() - 15 }],
        blocked_ips: [],
      } as T;
    }
    if (sub === 'kick-ip') return { blocked_ips: [] } as T;
    if (sub === 'pull-logs') {
      return { items: state.subPullLogs.filter((l) => l.user_id === uid) } as T;
    }
  }

  // Subscriptions: templates / external sources / rule providers
  if (path === '/sub-templates') {
    if (method === 'POST') {
      if (body.id) {
        state.subTemplates = state.subTemplates.map((t) => (t.id === body.id ? { ...t, ...body, updated_at: nowSec() } : t));
      } else {
        state.subTemplates.push({ id: nextId('tpl'), updated_at: nowSec(), ...body });
      }
      return { ok: true } as T;
    }
    return paginate(state.subTemplates, params) as T;
  }
  if (path === '/sub-templates/import-url') {
    return { ok: true, name: 'Imported Template (Demo)', body: state.subTemplates[0]?.body || '{}' } as T;
  }
  if (path.startsWith('/sub-templates/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.subTemplates = state.subTemplates.filter((t) => t.id !== id);
    return { ok: true } as T;
  }
  if (path === '/external-sources') {
    if (method === 'POST') {
      if (body.id) {
        state.externalSources = state.externalSources.map((s) => (s.id === body.id ? { ...s, ...body } : s));
      } else {
        state.externalSources.push({ id: nextId('ext'), node_count: 8, last_synced_at: nowSec(), ...body });
      }
      return { ok: true } as T;
    }
    return paginate(state.externalSources, params) as T;
  }
  if (path === '/external-sources/regex-test') {
    return { ok: true, matched: ['🇭🇰 香港 01', '🇯🇵 东京 01'], excluded: ['剩余流量：120GB'] } as T;
  }
  if (path.match(/^\/external-sources\/[^/]+\/sync$/)) return { ok: true, node_count: 14 } as T;
  if (path.startsWith('/external-sources/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.externalSources = state.externalSources.filter((s) => s.id !== id);
    return { ok: true } as T;
  }
  if (path === '/rule-providers') {
    if (method === 'POST') {
      if (body.id) {
        state.ruleProviders = state.ruleProviders.map((r) => (r.id === body.id ? { ...r, ...body } : r));
      } else {
        state.ruleProviders.push({ id: nextId('rp'), rule_count: 120, last_synced_at: nowSec(), ...body });
      }
      return { ok: true } as T;
    }
    return paginate(state.ruleProviders, params) as T;
  }
  if (path.match(/^\/rule-providers\/[^/]+\/sync$/)) return { ok: true } as T;
  if (path.startsWith('/rule-providers/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.ruleProviders = state.ruleProviders.filter((r) => r.id !== id);
    return { ok: true } as T;
  }
  if (path === '/sub/preview' || path.startsWith('/subscriptions/preview')) {
    return {
      content: `# Panel-Probe Demo Subscription Preview\nproxies:\n  - name: "香港 BGP · Reality"\n    type: vless\n    server: hk1.demo.panel-probe.dev\n    port: 443\n  - name: "东京 IIJ · Hysteria2"\n    type: hysteria2\n    server: jp1.demo.panel-probe.dev\n    port: 8443\n`,
    } as T;
  }

  // Federation
  if (path === '/federation') {
    if (method === 'POST') {
      if (body.id) {
        state.federations = state.federations.map((f) => (f.id === body.id ? { ...f, ...body } : f));
      } else {
        const share_token = `fed-demo-${Date.now()}`;
        state.federations.push({ id: nextId('fed'), share_token, used_bytes: 0, enabled: true, created_at: nowSec(), ...body });
        return { ok: true, share_token } as T;
      }
      return { ok: true } as T;
    }
    return paginate(state.federations, params) as T;
  }
  if (path.match(/^\/federation\/[^/]+\/fetch$/)) {
    return { ok: true, nodes: buildPortalNodes() } as T;
  }
  if (path.startsWith('/federation/') && method === 'DELETE') {
    const id = path.split('/').pop();
    state.federations = state.federations.filter((f) => f.id !== id);
    return { ok: true } as T;
  }

  // Audit & Sub Pull Logs
  if (path === '/audit-logs') {
    return {
      ...paginate(state.auditLogs, params),
      available_actions: Array.from(new Set(state.auditLogs.map((l) => l.action))),
      available_actors: Array.from(new Set(state.auditLogs.map((l) => l.actor))),
    } as T;
  }
  if (path === '/sub-pull-logs') {
    return {
      ...paginate(state.subPullLogs, params),
      available_users: Array.from(new Set(state.subPullLogs.map((l) => l.user_id))),
    } as T;
  }

  // Settings & Backup & Notify
  if (path === '/settings') {
    if (method === 'PUT' || method === 'POST') {
      state.settings = { ...state.settings, ...body };
      return { ok: true } as T;
    }
    return { ...state.settings } as T;
  }
  if (path === '/notify/test') return { ok: true } as T;
  if (path === '/backup/json') {
    return {
      exported_at: new Date().toISOString(),
      demo: true,
      nodes: state.nodes.map((n) => n.node),
      inbounds: state.inbounds,
      forwards: state.forwards,
      users: state.users,
      plans: state.plans,
    } as T;
  }
  if (path.startsWith('/backup/')) {
    return { ok: true, message: 'Demo mode: simulated backup operation' } as T;
  }

  // Default fallback
  return { ok: true, items: [] } as T;
}
