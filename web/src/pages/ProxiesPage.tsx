import React, { useEffect, useMemo, useState } from 'react';
import {
  Activity,
  Globe,
  KeyRound,
  Layers,
  Pencil,
  Plus,
  ShieldCheck,
  Trash2,
  Wand2,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
import { formatDateShort, formatTime } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { cn } from '../lib/utils';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import { Modal } from '../components/ui/dialog';
import { Input, Select, Switch, Textarea } from '../components/ui/input';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '../components/ui/table';
import { toast } from '../components/ui/toast';
import {
  BentoCard,
  EmptyHint,
  PageHeader,
  PageShell,
  PageTabs,
  PageToolbar,
  PaginationBar,
} from '../components/page-kit';

function defaultOutboundSettings(kind: string) {
  if (kind === 'http') {
    return JSON.stringify(
      {
        server: '',
        port: 8080,
        username: '',
        password: '',
      },
      null,
      2
    );
  }
  if (kind === 'https') {
    return JSON.stringify(
      {
        server: '',
        port: 443,
        username: '',
        password: '',
        sni: '',
        skip_cert_verify: false,
        pinned_peer_cert_sha256: '',
      },
      null,
      2
    );
  }
  if (kind === 'socks') {
    return JSON.stringify(
      {
        server: '',
        port: 1080,
        username: '',
        password: '',
      },
      null,
      2
    );
  }
  if (kind === 'wireguard') {
    return JSON.stringify(
      {
        server: '',
        port: 51820,
        private_key: '',
        peer_public_key: '',
        preshared_key: '',
        local_address: ['10.0.0.2/32'],
        mtu: 1280,
      },
      null,
      2
    );
  }
  return JSON.stringify(
    {
      endpoint: 'engage.cloudflareclient.com',
      port: 2408,
      private_key: '',
      local_address: ['172.16.0.2/32'],
    },
    null,
    2
  );
}

const AI_PRESET_DOMAINS = [
  // OpenAI / ChatGPT / Sora
  'openai.com',
  'chatgpt.com',
  'oaistatic.com',
  'oaiusercontent.com',
  'ai.com',
  'sora.com',
  'openaiapi-site.azureedge.net',
  // Anthropic / Claude
  'anthropic.com',
  'claude.ai',
  'claudeusercontent.com',
  'clau.de',
  // Google Gemini / AI Studio / NotebookLM
  'gemini.google.com',
  'bard.google.com',
  'aistudio.google.com',
  'makersuite.google.com',
  'generativelanguage.googleapis.com',
  'alkalimakersuite-pa.clients6.google.com',
  'proactivebackend-pa.googleapis.com',
  'geller-pa.googleapis.com',
  'notebooklm.google',
  'notebooklm.google.com',
  'labs.google',
  'deepmind.com',
  'deepmind.google',
  'ai.google.dev',
  // xAI / Grok & Perplexity
  'x.ai',
  'grok.com',
  'perplexity.ai',
  'pplx.ai',
  // Meta / Poe / Copilot / Cursor / Midjourney / 常见 AI 工具
  'meta.ai',
  'poe.com',
  'midjourney.com',
  'cursor.com',
  'cursor.sh',
  'cursorapi.com',
  'windsurf.com',
  'codeium.com',
  'githubcopilot.com',
  'copilot.microsoft.com',
  'sydney.bing.com',
  'edgeservices.bing.com',
  'huggingface.co',
  'hf.co',
  'groq.com',
  'mistral.ai',
  'cohere.com',
  'character.ai',
  'civitai.com',
  'runwayml.com',
  'suno.com',
  'suno.ai',
  'elevenlabs.io',
  'replicate.com',
  'dify.ai',
  'manus.im',
];

const STREAMING_PRESET_DOMAINS = [
  // Netflix
  'netflix.com',
  'netflix.net',
  'nflxvideo.net',
  'nflximg.com',
  'nflximg.net',
  'nflxext.com',
  'nflxso.net',
  'fast.com',
  // Disney+ / Hulu / ESPN
  'disney.com',
  'disneyplus.com',
  'disney-plus.net',
  'dssott.com',
  'bamgrid.com',
  'disneystreaming.com',
  'hulu.com',
  'huluim.com',
  'hulustream.com',
  'espn.com',
  'espncdn.com',
  // YouTube / YouTube Premium
  'youtube.com',
  'youtu.be',
  'ytimg.com',
  'yt.be',
  'googlevideo.com',
  'ggpht.com',
  'youtubei.googleapis.com',
  'youtube-nocookie.com',
  'withyoutube.com',
  // Max (HBO) / Prime Video / Apple TV+ / Paramount+ / Peacock / Crunchyroll
  'max.com',
  'hbomax.com',
  'hbomaxcdn.com',
  'hbo.com',
  'warnermediacdn.com',
  'primevideo.com',
  'amazonvideo.com',
  'aiv-cdn.net',
  'aiv-delivery.net',
  'media-amazon.com',
  'pv-cdn.net',
  'tv.apple.com',
  'uts-api.itunes.apple.com',
  'paramountplus.com',
  'cbsivideo.com',
  'peacocktv.com',
  'crunchyroll.com',
  'vrv.co',
  // 日港台 & 音乐流媒体
  'abema.tv',
  'abema.io',
  'ameba.jp',
  'dmm.com',
  'dmm.co.jp',
  'dmm-extension.com',
  'unext.jp',
  'nxtv.jp',
  'nicovideo.jp',
  'nimg.jp',
  'tver.jp',
  'dazn.com',
  'dazn-api.com',
  'spotify.com',
  'scdn.co',
  'spotifycdn.com',
  'gamer.com.tw',
  'bahamut.com.tw',
];

const TIKTOK_PRESET_DOMAINS = [
  'tiktok.com',
  'tiktokv.com',
  'tiktokv.us',
  'tiktokcdn.com',
  'tiktokcdn-us.com',
  'tiktokcdn-eu.com',
  'tiktokw.us',
  'tiktokw.eu',
  'ttwstatic.com',
  'byteoversea.com',
  'ibytedtos.com',
  'ibyteimg.com',
  'ipstatp.com',
  'isnssdk.com',
  'muscdn.com',
  'musical.ly',
  'sgpstatp.com',
  'sgsnssdk.com',
  'tik-tokapi.com',
  'tiktok-row.net',
  'bytefcdn-oversea.com',
  'bytefcdn-ttpeu.com',
  'p16-tiktokcdn-com.akamaized.net',
];

const OUTBOUND_RULE_PRESETS: {
  label: string;
  field: string;
  vals: string[];
}[] = [
  {
    label: '+ AI 全家桶 (GPT/Claude/Gemini/Grok...)',
    field: 'domain_suffix',
    vals: AI_PRESET_DOMAINS,
  },
  {
    label: '+ 流媒体 (Netflix/Disney+/YT/日台...)',
    field: 'domain_suffix',
    vals: STREAMING_PRESET_DOMAINS,
  },
  {
    label: '+ TikTok 全套',
    field: 'domain_suffix',
    vals: TIKTOK_PRESET_DOMAINS,
  },
  {
    label: '+ 国内直连 (CN)',
    field: 'geosite',
    vals: ['cn', 'private'],
  },
  {
    label: '+ 广告拦截',
    field: 'geosite',
    vals: ['category-ads-all'],
  },
  {
    label: '+ 全部兜底流量',
    field: 'ip_cidr',
    vals: ['0.0.0.0/0', '::/0'],
  },
];

const HOME_LANDING_GROUPS: { field: string; vals: string[] }[] = [
  { field: 'domain_suffix', vals: AI_PRESET_DOMAINS },
  { field: 'domain_suffix', vals: STREAMING_PRESET_DOMAINS },
  { field: 'domain_suffix', vals: TIKTOK_PRESET_DOMAINS },
];

const DEFAULT_OUTBOUND_ROUTING_RULES = JSON.stringify(
  HOME_LANDING_GROUPS.map((g) => ({ [g.field]: g.vals })),
  null,
  2
);

function hasPresetRule(rows: any[], field: string, vals: string[]) {
  const expected = JSON.stringify({ [field]: vals });
  return rows.some((r) => JSON.stringify(r) === expected);
}

const OUTBOUND_PRESET_TAGS: {
  label: string;
  color: 'primary' | 'secondary' | 'success' | 'warning' | 'default';
  field: string;
  vals: string[];
}[] = [
  { label: 'AI 全家桶', color: 'primary', field: 'domain_suffix', vals: AI_PRESET_DOMAINS },
  { label: '流媒体', color: 'secondary', field: 'domain_suffix', vals: STREAMING_PRESET_DOMAINS },
  { label: 'TikTok', color: 'warning', field: 'domain_suffix', vals: TIKTOK_PRESET_DOMAINS },
  { label: '国内直连', color: 'success', field: 'geosite', vals: ['cn', 'private'] },
  { label: '广告拦截', color: 'default', field: 'geosite', vals: ['category-ads-all'] },
  { label: '全局兜底', color: 'warning', field: 'ip_cidr', vals: ['0.0.0.0/0', '::/0'] },
];

function getOutboundEndpoint(ob: any): string {
  const s = ob?.settings || {};
  const host = s.endpoint || s.server || (ob?.outbound_type === 'warp' ? 'engage.cloudflareclient.com' : '');
  if (!host) return '';
  const defaultPort =
    ob?.outbound_type === 'warp'
      ? 2408
      : ob?.outbound_type === 'wireguard'
      ? 51820
      : ob?.outbound_type === 'socks'
      ? 1080
      : ob?.outbound_type === 'https'
      ? 443
      : 8080;
  const port = s.port || s.server_port || defaultPort;
  return `${host}:${port}`;
}

function summarizeOutboundRules(rulesInput: any): {
  chips: { key: string; label: string; color: 'primary' | 'secondary' | 'success' | 'warning' | 'default' }[];
  totalRules: number;
  extraCount: number;
} {
  const rules: any[] = Array.isArray(rulesInput) ? rulesInput : [];
  const chips: { key: string; label: string; color: 'primary' | 'secondary' | 'success' | 'warning' | 'default' }[] = [];
  const matchedSignatures = new Set<string>();

  for (const preset of OUTBOUND_PRESET_TAGS) {
    if (hasPresetRule(rules, preset.field, preset.vals)) {
      chips.push({
        key: `preset-${preset.label}`,
        label: preset.label,
        color: preset.color,
      });
      matchedSignatures.add(JSON.stringify({ [preset.field]: preset.vals }));
    }
  }

  let extraCount = 0;
  const maxChips = 6;
  for (let i = 0; i < rules.length; i++) {
    const r = rules[i];
    const sig = JSON.stringify(r);
    if (matchedSignatures.has(sig)) continue;

    if (chips.length >= maxChips) {
      extraCount++;
      continue;
    }

    if (r && typeof r === 'object' && !Array.isArray(r)) {
      const entries = Object.entries(r);
      if (entries.length > 0) {
        const [field, val] = entries[0];
        let text = '';
        if (Array.isArray(val)) {
          text =
            val.length <= 2
              ? `${field}: ${val.join(', ')}`
              : `${field} (${val.length})`;
        } else {
          text = `${field}: ${String(val)}`;
        }
        if (entries.length > 1) {
          text += ` +${entries.length - 1}`;
        }
        chips.push({ key: `custom-${i}`, label: text, color: 'default' });
        continue;
      }
    }
    chips.push({ key: `custom-${i}`, label: `规则 #${i + 1}`, color: 'default' });
  }

  return { chips, totalRules: rules.length, extraCount };
}

function randomBase64Key(byteLen = 16): string {
  const bytes = new Uint8Array(byteLen);
  crypto.getRandomValues(bytes);
  let bin = '';
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin);
}

function protocolDefaultPreset(protocol: string): {
  settings: Record<string, any>;
  kernel?: string;
} {
  switch (protocol) {
    case 'vless-reality':
      return {
        settings: {
          server_name: 'www.tesla.com',
          flow: 'xtls-rprx-vision',
        },
      };
    case 'vless-xhttp':
      return {
        kernel: 'xray',
        settings: { path: '/xhttp', host: '', mode: 'auto' },
      };
    case 'vless-ws':
      return { settings: { path: '/ws', host: '' } };
    case 'vless-grpc':
      return { settings: { path: 'grpc' } };
    case 'hy2':
      return {
        settings: {
          up_mbps: 100,
          down_mbps: 100,
          obfs: '',
          obfs_password: '',
          masquerade: 'https://www.bing.com',
        },
      };
    case 'tuic':
      return { settings: { congestion_control: 'bbr' } };
    case 'ss2022':
      return {
        settings: {
          method: '2022-blake3-aes-128-gcm',
          server_password: randomBase64Key(16),
        },
      };
    case 'shadowtls':
      return {
        settings: {
          version: 3,
          handshake_server: 'www.microsoft.com',
          handshake_port: 443,
        },
      };
    case 'naive':
      return { settings: {} };
    case 'anytls':
      return { settings: {} };
    case 'trojan':
      return { settings: {} };
    case 'vmess':
      return { settings: { network: 'ws', path: '/vmess', host: '' } };
    case 'snell':
      return { kernel: 'snell', settings: { psk: randomBase64Key(16) } };
    case 'mieru':
      return {
        kernel: 'mieru',
        settings: {
          port_bindings: [{ port: 8443, protocol: 'TCP' }],
          mtu: 1400,
        },
      };
    default:
      return { settings: {} };
  }
}

export function ProxiesPage() {
  const { t } = useI18n();
  const [tab, setTab] = useState<'inbounds' | 'outbounds' | 'certs'>('inbounds');
  const [search, setSearch] = useState('');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [inboundsTotal, setInboundsTotal] = useState(0);
  const [outboundsTotal, setOutboundsTotal] = useState(0);
  const [certsTotal, setCertsTotal] = useState(0);
  const [testingObId, setTestingObId] = useState<string | null>(null);
  const [obTestUrl, setObTestUrl] = useState(
    'https://cp.cloudflare.com/generate_204'
  );
  const [obTestResults, setObTestResults] = useState<
    Record<string, { ok: boolean; output: string }>
  >({});
  const [nodes, setNodes] = useState<any[]>([]);
  const [templates, setTemplates] = useState<any[]>([]);
  const [inbounds, setInbounds] = useState<any[]>([]);
  const [outbounds, setOutbounds] = useState<any[]>([]);
  const [certs, setCerts] = useState<any[]>([]);

  const [showBatch, setShowBatch] = useState(false);
  const [batchForm, setBatchForm] = useState({
    template_id: '',
    port_override: 443,
    cert_id: '',
    node_ids: [] as string[],
  });

  const [showInbound, setShowInbound] = useState(false);
  const [inbForm, setInbForm] = useState({
    id: '',
    node_id: '',
    tag: 'vless-reality-443',
    kernel_type: 'sing-box',
    protocol: 'vless-reality',
    listen_port: 443,
    public_port: '',
    cert_id: '',
    traffic_multiplier: 1.0,
    hide_direct_in_sub: false,
    settings:
      '{\n  "server_name": "www.tesla.com",\n  "flow": "xtls-rprx-vision"\n}',
    override_json: '{}',
  });

  const [showCert, setShowCert] = useState(false);
  const [certForm, setCertForm] = useState({
    id: '',
    domain: '',
    provider: 'cloudflare',
    api_token: '',
    zone_id: '',
    access_key_id: '',
    access_key_secret: '',
    cert_pem: '',
    key_pem: '',
  });

  const [showOutbound, setShowOutbound] = useState(false);
  const [obImportText, setObImportText] = useState('');
  const [obRuleJsonMode, setObRuleJsonMode] = useState(false);
  const [ruleDraft, setRuleDraft] = useState({
    field: 'domain_suffix' as 'domain_suffix' | 'geosite' | 'geoip' | 'ip_cidr',
    value: '',
  });
  const [obForm, setObForm] = useState({
    id: '',
    node_id: '',
    tag: 'warp-out',
    outbound_type: 'warp',
    settings: defaultOutboundSettings('warp'),
    routing_rules: DEFAULT_OUTBOUND_ROUTING_RULES,
  });

  function importOutboundFromText(rawText: string) {
    const raw = rawText.trim();
    if (!raw) return;

    if (raw.includes('[Interface]') && raw.includes('[Peer]')) {
      let section = '';
      let privateKey = '';
      let peerPublicKey = '';
      let presharedKey = '';
      let endpoint = '';
      let mtu: number | undefined;
      let localAddress: string[] = [];

      for (const line of raw.split(/\r?\n/)) {
        const clean = line.split('#')[0].trim();
        if (!clean) continue;
        if (/^\[Interface\]$/i.test(clean)) {
          section = 'interface';
          continue;
        }
        if (/^\[Peer\]$/i.test(clean)) {
          section = 'peer';
          continue;
        }
        const eqIdx = clean.indexOf('=');
        if (eqIdx === -1) continue;
        const k = clean.slice(0, eqIdx).trim().toLowerCase();
        const v = clean.slice(eqIdx + 1).trim();
        if (section === 'interface' && k === 'privatekey') privateKey = v;
        if (section === 'interface' && k === 'address') {
          localAddress = v
            .split(',')
            .map((x) => x.trim())
            .filter(Boolean);
        }
        if (section === 'interface' && k === 'mtu') {
          const n = Number(v);
          if (Number.isFinite(n) && n > 0) mtu = n;
        }
        if (section === 'peer' && k === 'publickey') peerPublicKey = v;
        if (section === 'peer' && k === 'presharedkey') presharedKey = v;
        if (section === 'peer' && k === 'endpoint') endpoint = v;
      }

      if (!privateKey || !peerPublicKey || !endpoint) {
        toast.error(t('WireGuard 配置缺少 PrivateKey / PublicKey / Endpoint'));
        return;
      }
      let server = endpoint;
      let port = 51820;
      const ipv6Match = endpoint.match(/^\[([^\]]+)\]:(\d+)$/);
      if (ipv6Match) {
        server = ipv6Match[1];
        port = Number(ipv6Match[2]);
      } else {
        const lastColon = endpoint.lastIndexOf(':');
        if (lastColon > 0) {
          server = endpoint.slice(0, lastColon);
          port = Number(endpoint.slice(lastColon + 1)) || 51820;
        }
      }
      const nextSettings: Record<string, any> = {
        server,
        port,
        private_key: privateKey,
        peer_public_key: peerPublicKey,
        local_address: localAddress.length ? localAddress : ['10.0.0.2/32'],
      };
      if (presharedKey) nextSettings.preshared_key = presharedKey;
      if (mtu) nextSettings.mtu = mtu;

      setObForm((prev) => ({
        ...prev,
        outbound_type: 'wireguard',
        tag:
          !prev.tag || prev.tag === 'warp-out' ? 'wg-out' : prev.tag,
        settings: JSON.stringify(nextSettings, null, 2),
      }));
      setObImportText('');
      toast.success(t('已从 WireGuard 配置自动填充出站参数'));
      return;
    }

    try {
      const schemeMatch = raw.match(/^([a-zA-Z0-9+.-]+):\/\//);
      const scheme = schemeMatch ? schemeMatch[1].toLowerCase() : '';
      if (!['http', 'https', 'socks', 'socks5'].includes(scheme)) {
        toast.error(t('支持 http:// / https:// / socks5:// 链接或 WireGuard .conf'));
        return;
      }
      const u = new URL(
        scheme.startsWith('socks')
          ? raw.replace(/^socks5?:\/\//i, 'http://')
          : raw
      );
      const kind =
        scheme === 'https'
          ? 'https'
          : scheme === 'http'
          ? 'http'
          : 'socks';
      const port = u.port ? Number(u.port) : scheme === 'https' ? 443 : scheme === 'http' ? 80 : 1080;
      const sni = u.searchParams.get('sni') || '';
      const insecure =
        u.searchParams.get('insecure') === '1' ||
        u.searchParams.get('allowInsecure') === '1';

      const settingsObj: Record<string, any> = {
        server: u.hostname,
        port,
        username: decodeURIComponent(u.username || ''),
        password: decodeURIComponent(u.password || ''),
      };
      if (kind === 'https') {
        settingsObj.sni = sni;
        settingsObj.skip_cert_verify = insecure;
        settingsObj.pinned_peer_cert_sha256 = '';
      }

      const fragTag = u.hash ? decodeURIComponent(u.hash.slice(1)).trim() : '';
      setObForm((prev) => ({
        ...prev,
        outbound_type: kind,
        tag:
          fragTag ||
          (!prev.tag || prev.tag === 'warp-out'
            ? `urnetwork-${kind}`
            : prev.tag),
        settings: JSON.stringify(settingsObj, null, 2),
      }));
      setObImportText('');
      toast.success(
        t('已解析 {kind} 代理参数并填入', { kind: kind.toUpperCase() })
      );
    } catch {
      toast.error(t('无法解析代理链接，请检查格式如 https://user:pass@host:port'));
    }
  }

  function parseRuleRows(): any[] {
    try {
      const v = JSON.parse(obForm.routing_rules || '[]');
      return Array.isArray(v) ? v : [];
    } catch {
      return [];
    }
  }

  function toggleVisualRules(groups: { field: string; vals: string[] }[]) {
    let rows = parseRuleRows();
    const allPresent = groups.every(
      (g) => g.vals.length > 0 && hasPresetRule(rows, g.field, g.vals)
    );
    if (allPresent) {
      const dropKeys = new Set(
        groups.map((g) => JSON.stringify({ [g.field]: g.vals }))
      );
      rows = rows.filter((r) => !dropKeys.has(JSON.stringify(r)));
    } else {
      for (const g of groups) {
        if (g.vals.length === 0) continue;
        if (!hasPresetRule(rows, g.field, g.vals)) {
          rows.push({ [g.field]: g.vals });
        }
      }
    }
    setObForm({ ...obForm, routing_rules: JSON.stringify(rows, null, 2) });
  }

  function appendVisualRule(field: string, items: string[]) {
    if (items.length === 0) return;
    const rows = parseRuleRows();
    if (hasPresetRule(rows, field, items)) {
      toast.info(t('所选规则已存在'));
      return;
    }
    rows.push({ [field]: items });
    setObForm({ ...obForm, routing_rules: JSON.stringify(rows, null, 2) });
  }

  function removeVisualRule(idx: number) {
    const rows = parseRuleRows();
    rows.splice(idx, 1);
    setObForm({ ...obForm, routing_rules: JSON.stringify(rows, null, 2) });
  }

  async function loadAll(
    targetTab = tab,
    targetPage = page,
    targetPageSize = pageSize,
    targetQ = search
  ) {
    const qs = new URLSearchParams({
      page: String(targetPage),
      page_size: String(targetPageSize),
    });
    if (targetQ.trim()) qs.set('q', targetQ.trim());
    const qsStr = `?${qs.toString()}`;

    const [nRes, tRes, iRes, oRes, cRes] = await Promise.all([
      apiFetch<{ items: any[] }>('/nodes'),
      apiFetch<{ items: any[] }>('/inbound-templates'),
      apiFetch<{ items: any[]; total?: number }>(
        targetTab === 'inbounds' ? `/inbounds${qsStr}` : '/inbounds'
      ),
      apiFetch<{ items: any[]; total?: number }>(
        targetTab === 'outbounds' ? `/outbounds${qsStr}` : '/outbounds'
      ),
      apiFetch<{ items: any[]; total?: number }>(
        targetTab === 'certs' ? `/certificates${qsStr}` : '/certificates'
      ),
    ]);
    setNodes(nRes.items || []);
    setTemplates(tRes.items || []);
    setInbounds(iRes.items || []);
    setInboundsTotal(iRes.total ?? (iRes.items || []).length);
    setOutbounds(oRes.items || []);
    setOutboundsTotal(oRes.total ?? (oRes.items || []).length);
    setCerts(cRes.items || []);
    setCertsTotal(cRes.total ?? (cRes.items || []).length);
  }

  useEffect(() => {
    loadAll(tab, page, pageSize, search);
  }, [tab, page, pageSize, search]);

  async function testOutbound(ob: any) {
    setTestingObId(ob.id);
    try {
      const res = await apiFetch<{ ok: boolean; rtt_ms?: number; output: string }>(
        `/outbounds/${ob.id}/test`,
        {
          method: 'POST',
          body: JSON.stringify({ url: obTestUrl, timeout_ms: 5000 }),
        }
      );
      setObTestResults((prev) => ({ ...prev, [ob.id]: res }));
      if (res.ok) toast.success(res.output);
      else toast.error(res.output);
      await loadAll();
    } catch (err: any) {
      const msg = err.message || t('出站连通性测试失败');
      setObTestResults((prev) => ({
        ...prev,
        [ob.id]: { ok: false, output: msg },
      }));
      toast.error(msg);
    } finally {
      setTestingObId(null);
    }
  }

  async function submitBatch(e: React.FormEvent) {
    e.preventDefault();
    try {
      await apiFetch('/inbounds/batch-deploy', {
        method: 'POST',
        body: JSON.stringify({
          template_id: batchForm.template_id,
          node_ids: batchForm.node_ids,
          port_override: Number(batchForm.port_override),
          cert_id: batchForm.cert_id || null,
        }),
      });
      setShowBatch(false);
      toast.success(t('蓝图已批量下发至选中节点'));
      await loadAll();
    } catch (err: any) {
      toast.error(err.message || t('批量部署失败'));
    }
  }

  async function submitInbound(e: React.FormEvent) {
    e.preventDefault();
    try {
      const payload = {
        node_id: inbForm.node_id,
        tag: inbForm.tag,
        kernel_type: inbForm.kernel_type,
        protocol: inbForm.protocol,
        listen_port: Number(inbForm.listen_port),
        public_port: inbForm.public_port ? Number(inbForm.public_port) : null,
        cert_id: inbForm.cert_id || null,
        traffic_multiplier: Number(inbForm.traffic_multiplier),
        hide_direct_in_sub: Boolean(inbForm.hide_direct_in_sub),
        accounting_mode:
          inbForm.protocol === 'snell' ? 'shared_node' : 'per_user',
        settings: JSON.parse(inbForm.settings || '{}'),
        override_json: JSON.parse(inbForm.override_json || '{}'),
      };
      if (inbForm.id) {
        await apiFetch(`/inbounds/${inbForm.id}`, {
          method: 'PUT',
          body: JSON.stringify(payload),
        });
      } else {
        await apiFetch('/inbounds', {
          method: 'POST',
          body: JSON.stringify(payload),
        });
      }
      setShowInbound(false);
      toast.success(t('入站配置已保存并触发下发'));
      await loadAll();
    } catch (err: any) {
      toast.error(err.message || t('保存失败（请检查 JSON 格式）'));
    }
  }

  async function genRealityKeys() {
    try {
      const kp = await apiFetch<{
        private_key: string;
        public_key: string;
        short_id: string;
      }>('/tools/reality-keypair', { method: 'POST' });
      try {
        const cur = JSON.parse(inbForm.settings || '{}');
        cur.private_key = kp.private_key;
        cur.public_key = kp.public_key;
        cur.short_id = kp.short_id;
        setInbForm({ ...inbForm, settings: JSON.stringify(cur, null, 2) });
      } catch {
        setInbForm({ ...inbForm, settings: JSON.stringify(kp, null, 2) });
      }
      toast.success(t('已生成 Reality X25519 密钥对'));
    } catch (err: any) {
      toast.error(err.message || t('生成密钥失败'));
    }
  }

  async function submitCert(e: React.FormEvent) {
    e.preventDefault();
    try {
      const creds =
        certForm.provider === 'cloudflare'
          ? { api_token: certForm.api_token, zone_id: certForm.zone_id }
          : certForm.provider === 'alidns'
          ? {
              access_key_id: certForm.access_key_id,
              access_key_secret: certForm.access_key_secret,
            }
          : null;
      await apiFetch('/certificates', {
        method: 'POST',
        body: JSON.stringify({
          id: certForm.id || undefined,
          domain: certForm.domain,
          provider: certForm.provider,
          credentials: creds,
          cert_pem: certForm.provider === 'custom' ? certForm.cert_pem : '',
          key_pem: certForm.provider === 'custom' ? certForm.key_pem : '',
          auto_renew:
            certForm.provider === 'cloudflare' ||
            certForm.provider === 'alidns' ||
            certForm.provider === 'http01',
        }),
      });
      setShowCert(false);
      toast.success(t('证书配置已保存'));
      await loadAll();
    } catch (err: any) {
      toast.error(err.message || t('保存证书失败'));
    }
  }

  function openCert(c?: any) {
    setCertForm({
      id: c?.id || '',
      domain: c?.domain || '',
      provider: c?.provider || 'cloudflare',
      api_token: '',
      zone_id: '',
      access_key_id: '',
      access_key_secret: '',
      cert_pem: '',
      key_pem: '',
    });
    setShowCert(true);
  }

  async function submitOutbound(e: React.FormEvent) {
    e.preventDefault();
    try {
      await apiFetch('/outbounds', {
        method: 'POST',
        body: JSON.stringify({
          id: obForm.id || undefined,
          node_id: obForm.node_id,
          tag: obForm.tag,
          outbound_type: obForm.outbound_type,
          settings: JSON.parse(obForm.settings || '{}'),
          routing_rules: JSON.parse(obForm.routing_rules || '[]'),
        }),
      });
      setShowOutbound(false);
      toast.success(t('出站规则已保存并下发'));
      await loadAll();
    } catch (err: any) {
      toast.error(err.message || t('保存失败'));
    }
  }

  const nodeName = (id: string) =>
    nodes.find((n) => n.node.id === id)?.node.name || id;

  const q = search.trim().toLowerCase();
  const filteredInbounds = useMemo(
    () =>
      inbounds.filter(
        (i) =>
          !q ||
          nodeName(i.node_id).toLowerCase().includes(q) ||
          i.tag?.toLowerCase().includes(q) ||
          i.protocol?.toLowerCase().includes(q)
      ),
    [inbounds, nodes, q]
  );

  const filteredOutbounds = useMemo(
    () =>
      outbounds.filter(
        (o) =>
          !q ||
          nodeName(o.node_id).toLowerCase().includes(q) ||
          o.tag?.toLowerCase().includes(q) ||
          o.outbound_type?.toLowerCase().includes(q)
      ),
    [outbounds, nodes, q]
  );

  const filteredCerts = useMemo(
    () =>
      certs.filter(
        (c) =>
          !q ||
          c.domain?.toLowerCase().includes(q) ||
          c.provider?.toLowerCase().includes(q)
      ),
    [certs, q]
  );

  return (
    <PageShell>
      <PageHeader
        title={t('出入站与证书')}
        subtitle={t('统一编排 sing-box · Xray · Snell 入站、WARP 分流出口与 ACME 自动证书')}
        actions={
          <Button size="sm" variant="outline" onClick={() => setShowBatch(true)}>
            <Wand2 className="h-3.5 w-3.5" />
            <span>{t('蓝图批量部署')}</span>
          </Button>
        }
      />

      <PageTabs
        active={tab}
        onChange={(nextTab) => {
          setTab(nextTab);
          setPage(1);
        }}
        items={[
          {
            id: 'inbounds',
            label: t('代理入站'),
            count: inboundsTotal,
            icon: <Layers className="h-3.5 w-3.5" />,
          },
          {
            id: 'outbounds',
            label: t('出站与 WARP'),
            count: outboundsTotal,
            icon: <Globe className="h-3.5 w-3.5" />,
          },
          {
            id: 'certs',
            label: t('SSL/TLS 证书'),
            count: certsTotal,
            icon: <ShieldCheck className="h-3.5 w-3.5" />,
          },
        ]}
      />

      <PageToolbar
        search={search}
        onSearchChange={(val) => {
          setSearch(val);
          setPage(1);
        }}
        searchPlaceholder={
          tab === 'inbounds'
            ? t('搜索节点、Tag 或协议...')
            : tab === 'outbounds'
            ? t('搜索节点或出站 Tag...')
            : t('搜索证书域名或 DNS 提供方...')
        }
        left={
          tab === 'outbounds' ? (
            <div className="flex items-center gap-2 text-xs text-default-500">
              <span className="shrink-0">{t('测试目标')}:</span>
              <div className="w-40">
                <Select
                  size="sm"
                  value={obTestUrl}
                  onValueChange={setObTestUrl}
                  options={[
                    { value: 'https://cp.cloudflare.com/generate_204', label: 'Cloudflare 204' },
                    { value: 'https://www.google.com/generate_204', label: 'Google 204' },
                    { value: 'https://chatgpt.com', label: 'ChatGPT' },
                    { value: 'https://www.netflix.com', label: 'Netflix' },
                    { value: 'https://github.com', label: 'GitHub' },
                  ]}
                />
              </div>
            </div>
          ) : undefined
        }
        primaryAction={
          tab === 'inbounds' ? (
            <Button
              size="sm"
              onClick={() => {
                setInbForm({
                  id: '',
                  node_id: nodes[0]?.node.id || '',
                  tag: 'vless-reality-443',
                  kernel_type: 'sing-box',
                  protocol: 'vless-reality',
                  listen_port: 443,
                  public_port: '',
                  cert_id: '',
                  traffic_multiplier: 1.0,
                  hide_direct_in_sub: false,
                  settings:
                    '{\n  "server_name": "www.tesla.com",\n  "flow": "xtls-rprx-vision"\n}',
                  override_json: '{}',
                });
                setShowInbound(true);
              }}
            >
              <Plus className="h-3.5 w-3.5" />
              <span>{t('新建入站')}</span>
            </Button>
          ) : tab === 'outbounds' ? (
            <Button
              size="sm"
              onClick={() => {
                setObImportText('');
                setObForm({
                  id: '',
                  node_id: nodes[0]?.node.id || '',
                  tag: 'warp-out',
                  outbound_type: 'warp',
                  settings: defaultOutboundSettings('warp'),
                  routing_rules: DEFAULT_OUTBOUND_ROUTING_RULES,
                });
                setShowOutbound(true);
              }}
            >
              <Plus className="h-3.5 w-3.5" />
              <span>{t('新建出站')}</span>
            </Button>
          ) : (
            <Button size="sm" onClick={() => openCert()}>
              <Plus className="h-3.5 w-3.5" />
              <span>{t('添加证书')}</span>
            </Button>
          )
        }
      />

      {tab === 'inbounds' &&
        (filteredInbounds.length === 0 ? (
          <EmptyHint
            icon={<Layers className="h-4 w-4" />}
            title={t('暂无入站规则')}
            description={t('点击「蓝图批量部署」或右上角「新建入站」快速下发 Reality / Hysteria2')}
          />
        ) : (
          <BentoCard contentClassName="p-0">
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>{t('节点')}</TableHead>
                  <TableHead>Tag</TableHead>
                  <TableHead>{t('内核 / 协议')}</TableHead>
                  <TableHead>{t('监听 / 公网端口')}</TableHead>
                  <TableHead>{t('计费 / 倍率')}</TableHead>
                  <TableHead className="text-right">{t('操作')}</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {filteredInbounds.map((inb) => (
                  <TableRow key={inb.id}>
                    <TableCell className="font-medium">
                      {nodeName(inb.node_id)}
                    </TableCell>
                    <TableCell className="font-mono text-xs text-default-600">
                      {inb.tag}
                    </TableCell>
                    <TableCell>
                      <div className="flex flex-wrap items-center gap-1.5">
                        <Chip color="secondary" size="sm">
                          {inb.kernel_type}
                        </Chip>
                        <Chip color="default" size="sm">
                          {inb.protocol}
                        </Chip>
                      </div>
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums">
                      {inb.listen_port}
                      {inb.public_port ? ` → ${inb.public_port}` : ''}
                    </TableCell>
                    <TableCell className="text-xs text-default-500">
                      {inb.accounting_mode} · {inb.traffic_multiplier}x
                    </TableCell>
                    <TableCell className="text-right">
                      <div className="inline-flex items-center gap-1">
                        <Button
                          size="xs"
                          variant="ghost"
                          onClick={() => {
                            setInbForm({
                              id: inb.id,
                              node_id: inb.node_id,
                              tag: inb.tag,
                              kernel_type: inb.kernel_type,
                              protocol: inb.protocol,
                              listen_port: inb.listen_port,
                              public_port: inb.public_port
                                ? String(inb.public_port)
                                : '',
                              cert_id: inb.cert_id || '',
                              traffic_multiplier: inb.traffic_multiplier,
                              hide_direct_in_sub: Boolean(
                                inb.hide_direct_in_sub
                              ),
                              settings: JSON.stringify(inb.settings, null, 2),
                              override_json: JSON.stringify(
                                inb.override_json || {},
                                null,
                                2
                              ),
                            });
                            setShowInbound(true);
                          }}
                        >
                          <Pencil className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          size="xs"
                          variant="ghost"
                          className="text-default-400 hover:text-danger hover:bg-danger/10"
                          onClick={async () => {
                            await apiFetch(`/inbounds/${inb.id}`, {
                              method: 'DELETE',
                            });
                            toast.success(t('入站已删除'));
                            loadAll();
                          }}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                      </div>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </BentoCard>
        ))}

      {tab === 'outbounds' &&
        (filteredOutbounds.length === 0 ? (
          <EmptyHint
            icon={<Globe className="h-4 w-4" />}
            title={t('暂无出站 / WARP 分流规则')}
            description={t('支持为指定节点配置 Cloudflare WARP、WireGuard、前置 SOCKS5、HTTP 或 HTTPS（如 URnetwork）出站并按域名分流')}
          />
        ) : (
          <div className="grid gap-4 md:grid-cols-2">
            {filteredOutbounds.map((ob) => (
              <BentoCard
                key={ob.id}
                title={
                  <span className="flex flex-wrap items-center gap-2">
                    <Chip color="secondary" size="sm">
                      {ob.outbound_type.toUpperCase()}
                    </Chip>
                    <span>{ob.tag}</span>
                    {ob.health ? (
                      <Chip
                        color={ob.health.ok ? 'success' : 'danger'}
                        variant="dot"
                        size="sm"
                        title={
                          ob.health.ok
                            ? `${ob.health.target} · ${formatTime(ob.health.checked_at)}`
                            : ob.health.error
                        }
                      >
                        {ob.health.ok
                          ? t('连通 · {ms}ms', { ms: ob.health.rtt_ms || 1 })
                          : t('异常')}
                      </Chip>
                    ) : (
                      <Chip color="default" variant="dot" size="sm">
                        {t('待检测')}
                      </Chip>
                    )}
                  </span>
                }
                subtitle={t('所在节点：{name}', { name: nodeName(ob.node_id) })}
                action={
                  <div className="flex items-center gap-1">
                    <Button
                      size="xs"
                      variant="outline"
                      disabled={testingObId === ob.id}
                      onClick={() => testOutbound(ob)}
                      title={t('立即手动检测连通性')}
                    >
                      <Activity
                        className={cn(
                          'h-3.5 w-3.5',
                          testingObId === ob.id && 'animate-pulse text-primary'
                        )}
                      />
                      <span>
                        {testingObId === ob.id ? t('测试中') : t('测试')}
                      </span>
                    </Button>
                    <Button
                      size="xs"
                      variant="ghost"
                      onClick={() => {
                        setObImportText('');
                        setObForm({
                          id: ob.id,
                          node_id: ob.node_id,
                          tag: ob.tag,
                          outbound_type: ob.outbound_type,
                          settings: JSON.stringify(ob.settings || {}, null, 2),
                          routing_rules: JSON.stringify(
                            ob.routing_rules || [],
                            null,
                            2
                          ),
                        });
                        setShowOutbound(true);
                      }}
                    >
                      <Pencil className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="xs"
                      variant="danger"
                      onClick={async () => {
                        await apiFetch(`/outbounds/${ob.id}`, {
                          method: 'DELETE',
                        });
                        toast.success(t('出站规则已删除'));
                        loadAll();
                      }}
                    >
                      {t('删除')}
                    </Button>
                  </div>
                }
              >
                {(() => {
                  const endpoint = getOutboundEndpoint(ob);
                  const { chips, totalRules, extraCount } = summarizeOutboundRules(
                    ob.routing_rules
                  );
                  return (
                    <div className="space-y-2.5">
                      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-default-500">
                        <span className="font-mono truncate">
                          {endpoint ? `${t('出口')}：${endpoint}` : t('未配置出口地址')}
                        </span>
                        <span>
                          {totalRules > 0
                            ? t('共 {n} 条分流规则', { n: totalRules })
                            : t('暂无分流规则')}
                        </span>
                      </div>
                      {chips.length > 0 && (
                        <div className="flex flex-wrap gap-1.5">
                          {chips.map((c) => (
                            <Chip key={c.key} color={c.color} variant="flat" size="sm">
                              {t(c.label)}
                            </Chip>
                          ))}
                          {extraCount > 0 && (
                            <Chip color="default" variant="bordered" size="sm">
                              +{extraCount}
                            </Chip>
                          )}
                        </div>
                      )}
                      {(obTestResults[ob.id] || (ob.health && !ob.health.ok && ob.health.error)) && (
                        <div
                          className={cn(
                            'rounded-lg border px-2.5 py-1.5 font-mono text-[11px]',
                            (obTestResults[ob.id]?.ok ?? ob.health?.ok)
                              ? 'border-success/30 bg-success/10 text-success-700 dark:text-success-400'
                              : 'border-danger/30 bg-danger/10 text-danger-700 dark:text-danger-400'
                          )}
                        >
                          {obTestResults[ob.id]?.output || ob.health?.error}
                        </div>
                      )}
                    </div>
                  );
                })()}
              </BentoCard>
            ))}
          </div>
        ))}

      <PaginationBar
        page={page}
        pageSize={pageSize}
        total={
          tab === 'inbounds'
            ? inboundsTotal
            : tab === 'outbounds'
            ? outboundsTotal
            : certsTotal
        }
        onPageChange={setPage}
        onPageSizeChange={(ps) => {
          setPageSize(ps);
          setPage(1);
        }}
      />

      {tab === 'certs' &&
        (filteredCerts.length === 0 ? (
          <EmptyHint
            icon={<ShieldCheck className="h-4 w-4" />}
            title={t('暂无 SSL/TLS 证书')}
            description={t('支持 Cloudflare / AliDNS DNS-01 自动签发与续期、自签或上传 PEM 证书')}
          />
        ) : (
          <div className="grid gap-4 md:grid-cols-2">
            {filteredCerts.map((c) => (
              <BentoCard
                key={c.id}
                title={c.domain}
                subtitle={t('提供方：{provider} · 到期：{date}', {
                  provider: c.provider,
                  date: formatDateShort(c.expires_at),
                })}
                action={
                  <div className="flex items-center gap-1">
                    <Chip color={c.has_cert ? 'success' : 'warning'} size="sm">
                      {c.has_cert ? t('已签发') : t('待签发')}
                    </Chip>
                    <Button
                      size="xs"
                      variant="ghost"
                      onClick={() => openCert(c)}
                      title={t('编辑证书配置')}
                    >
                      <Pencil className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                }
              >
                <div className="space-y-3">
                  {c.last_error && (
                    <div className="rounded-lg border border-danger/25 bg-danger/10 p-2.5 text-xs text-danger-600 dark:text-danger-400">
                      {c.last_error}
                    </div>
                  )}
                  <div className="flex justify-end gap-2">
                    {c.provider !== 'custom' && (
                      <Button
                        size="xs"
                        variant="outline"
                        onClick={async () => {
                          try {
                            await apiFetch(`/certificates/${c.id}/issue`, {
                              method: 'POST',
                            });
                            toast.success(t('签发/续期任务已触发'));
                            loadAll();
                          } catch (err: any) {
                            toast.error(err.message || t('签发失败'));
                          }
                        }}
                      >
                        {t('立即签发 / 续期')}
                      </Button>
                    )}
                    <Button
                      size="xs"
                      variant="danger"
                      onClick={async () => {
                        await apiFetch(`/certificates/${c.id}`, {
                          method: 'DELETE',
                        });
                        toast.success(t('证书已删除'));
                        loadAll();
                      }}
                    >
                      {t('删除')}
                    </Button>
                  </div>
                </div>
              </BentoCard>
            ))}
          </div>
        ))}

      <PaginationBar
        page={page}
        pageSize={pageSize}
        total={
          tab === 'inbounds'
            ? inboundsTotal
            : tab === 'outbounds'
            ? outboundsTotal
            : certsTotal
        }
        onPageChange={setPage}
        onPageSizeChange={(ps) => {
          setPageSize(ps);
          setPage(1);
        }}
      />

      {/* Batch Deploy Modal */}
      <Modal
        open={showBatch}
        onClose={() => setShowBatch(false)}
        title={t('蓝图一键批量部署')}
        onSubmit={submitBatch}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowBatch(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('立即批量下发')}</Button>
          </>
        }
      >
        <Select
          label={t('选择入站蓝图')}
          value={batchForm.template_id}
          onChange={(e) =>
            setBatchForm({ ...batchForm, template_id: e.target.value })
          }
          required
        >
          <option value="">{t('-- 请选择 --')}</option>
          {templates.map((tpl) => (
            <option key={tpl.id} value={tpl.id}>
              {tpl.name} ({t('默认 {port}', { port: tpl.default_port })})
            </option>
          ))}
        </Select>
        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('监听端口')}
            type="number"
            value={batchForm.port_override}
            onChange={(e) =>
              setBatchForm({
                ...batchForm,
                port_override: Number(e.target.value),
              })
            }
          />
          <Select
            label={t('绑定证书（Reality 可留空）')}
            value={batchForm.cert_id}
            onChange={(e) =>
              setBatchForm({ ...batchForm, cert_id: e.target.value })
            }
          >
            <option value="">{t('无证书')}</option>
            {certs.map((c) => (
              <option key={c.id} value={c.id}>
                {c.domain}
              </option>
            ))}
          </Select>
        </div>
        <div className="space-y-1.5">
          <span className="block text-xs font-medium text-default-600">
            {t('选择目标节点')}
          </span>
          <div className="max-h-40 space-y-1.5 overflow-y-auto rounded-lg border border-divider bg-background p-3">
            {nodes.map((item) => (
              <label
                key={item.node.id}
                className="flex items-center gap-2 text-xs text-foreground cursor-pointer"
              >
                <input
                  type="checkbox"
                  checked={batchForm.node_ids.includes(item.node.id)}
                  onChange={(e) => {
                    const ids = e.target.checked
                      ? [...batchForm.node_ids, item.node.id]
                      : batchForm.node_ids.filter((x) => x !== item.node.id);
                    setBatchForm({ ...batchForm, node_ids: ids });
                  }}
                />
                <span>
                  {item.node.flag_emoji} {item.node.name} ({item.node.public_host})
                </span>
              </label>
            ))}
          </div>
        </div>
      </Modal>

      {/* Inbound Modal */}
      <Modal
        open={showInbound}
        onClose={() => setShowInbound(false)}
        title={inbForm.id ? t('编辑代理入站') : t('新建代理入站')}
        maxWidth="max-w-2xl"
        onSubmit={submitInbound}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowInbound(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('保存并下发')}</Button>
          </>
        }
      >
        <div className="grid grid-cols-2 gap-3">
          <Select
            label={t('目标节点')}
            value={inbForm.node_id}
            disabled={!!inbForm.id}
            onChange={(e) =>
              setInbForm({ ...inbForm, node_id: e.target.value })
            }
            required
          >
            <option value="">{t('-- 选择节点 --')}</option>
            {nodes.map((n) => (
              <option key={n.node.id} value={n.node.id}>
                {n.node.name}
              </option>
            ))}
          </Select>
          <Input
            label={t('入站 Tag')}
            value={inbForm.tag}
            onChange={(e) => setInbForm({ ...inbForm, tag: e.target.value })}
            required
          />
        </div>
        <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
          <Select
            label={t('内核')}
            value={inbForm.kernel_type}
            disabled={!!inbForm.id}
            onChange={(e) =>
              setInbForm({ ...inbForm, kernel_type: e.target.value })
            }
          >
            <option value="sing-box">sing-box</option>
            <option value="xray">xray</option>
            <option value="snell">snell</option>
            <option value="mieru">mieru (mita)</option>
          </Select>
          <Select
            label={t('协议')}
            value={inbForm.protocol}
            disabled={!!inbForm.id}
            onChange={(e) => {
              const nextProto = e.target.value;
              const preset = protocolDefaultPreset(nextProto);
              const isAutoTag =
                !inbForm.tag ||
                inbForm.tag === `${inbForm.protocol}-${inbForm.listen_port}`;
              setInbForm({
                ...inbForm,
                protocol: nextProto,
                kernel_type: preset.kernel ?? inbForm.kernel_type,
                tag: isAutoTag
                  ? `${nextProto}-${inbForm.listen_port}`
                  : inbForm.tag,
                settings: JSON.stringify(preset.settings, null, 2),
              });
            }}
          >
            <option value="vless-reality">VLESS Reality</option>
            <option value="vless-xhttp">VLESS xHTTP (Xray)</option>
            <option value="vless-ws">VLESS WebSocket</option>
            <option value="vless-grpc">VLESS gRPC</option>
            <option value="hy2">Hysteria 2</option>
            <option value="tuic">TUIC v5</option>
            <option value="ss2022">Shadowsocks 2022</option>
            <option value="shadowtls">ShadowTLS v3</option>
            <option value="naive">NaïveProxy</option>
            <option value="anytls">AnyTLS</option>
            <option value="trojan">Trojan</option>
            <option value="vmess">VMess</option>
            <option value="snell">Snell</option>
            <option value="mieru">Mieru</option>
          </Select>
          <Input
            label={t('监听端口')}
            type="number"
            value={inbForm.listen_port}
            onChange={(e) =>
              setInbForm({ ...inbForm, listen_port: Number(e.target.value) })
            }
          />
          <Input
            label={t('公网端口 (NAT可选)')}
            type="number"
            value={inbForm.public_port}
            onChange={(e) =>
              setInbForm({ ...inbForm, public_port: e.target.value })
            }
          />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <Select
            label={t('关联证书')}
            value={inbForm.cert_id}
            onChange={(e) =>
              setInbForm({ ...inbForm, cert_id: e.target.value })
            }
          >
            <option value="">{t('无需证书 (Reality / SS2022 / Mieru)')}</option>
            {certs.map((c) => (
              <option key={c.id} value={c.id}>
                {c.domain}
              </option>
            ))}
          </Select>
          <Input
            label={t('流量倍率')}
            type="number"
            step="0.1"
            value={inbForm.traffic_multiplier}
            onChange={(e) =>
              setInbForm({
                ...inbForm,
                traffic_multiplier: Number(e.target.value),
              })
            }
          />
        </div>

        <div className="rounded-lg border border-border/60 bg-muted/30 px-3 py-2">
          <Switch
            size="sm"
            checked={inbForm.hide_direct_in_sub}
            onCheckedChange={(checked) =>
              setInbForm({ ...inbForm, hide_direct_in_sub: checked })
            }
            label={t('仅作转发落地（订阅中隐藏直连节点）')}
          />
        </div>

        {/* Visual quick fields synced with settings JSON */}
        {(() => {
          let parsed: Record<string, any> = {};
          try {
            parsed = JSON.parse(inbForm.settings || '{}');
          } catch {
            parsed = {};
          }
          const patchSetting = (key: string, val: any) => {
            const next = { ...parsed, [key]: val };
            setInbForm({ ...inbForm, settings: JSON.stringify(next, null, 2) });
          };
          if (inbForm.protocol === 'hy2') {
            return (
              <div className="grid grid-cols-2 gap-3 rounded-lg border border-divider/70 bg-default-50/40 p-3">
                <Input
                  label={t('端口跳跃范围 (如 20000-25000)')}
                  placeholder="20000-25000"
                  value={parsed.port_range || ''}
                  onChange={(e) => patchSetting('port_range', e.target.value)}
                />
                <Input
                  label={t('Salamander 混淆密码 (留空不混淆)')}
                  value={parsed.obfs_password || ''}
                  onChange={(e) => patchSetting('obfs_password', e.target.value)}
                />
              </div>
            );
          }
          if (
            inbForm.protocol === 'vless-xhttp' ||
            inbForm.protocol === 'vless-ws' ||
            inbForm.protocol === 'vless-grpc'
          ) {
            return (
              <div className="grid grid-cols-3 gap-3 rounded-lg border border-divider/70 bg-default-50/40 p-3">
                <Input
                  label={t('伪装域名 SNI')}
                  value={parsed.server_name || ''}
                  onChange={(e) => patchSetting('server_name', e.target.value)}
                />
                <Input
                  label="Path / ServiceName"
                  placeholder="/xhttp"
                  value={parsed.path || ''}
                  onChange={(e) => patchSetting('path', e.target.value)}
                />
                <Input
                  label="xHTTP Mode"
                  placeholder="auto"
                  value={parsed.mode || 'auto'}
                  onChange={(e) => patchSetting('mode', e.target.value)}
                />
              </div>
            );
          }
          if (inbForm.protocol === 'shadowtls') {
            return (
              <div className="grid grid-cols-2 gap-3 rounded-lg border border-divider/70 bg-default-50/40 p-3">
                <Input
                  label={t('握手伪装站点 (handshake_server)')}
                  placeholder="www.icloud.com"
                  value={parsed.handshake_server || ''}
                  onChange={(e) => patchSetting('handshake_server', e.target.value)}
                />
                <Input
                  label={t('Detour 内联落地入站 Tag')}
                  placeholder="ss2022-in"
                  value={parsed.detour || ''}
                  onChange={(e) => patchSetting('detour', e.target.value)}
                />
              </div>
            );
          }
          if (inbForm.protocol === 'mieru') {
            return (
              <div className="grid grid-cols-2 gap-3 rounded-lg border border-divider/70 bg-default-50/40 p-3">
                <Select
                  label={t('传输协议')}
                  value={parsed.transport || 'TCP'}
                  onValueChange={(val) => patchSetting('transport', val)}
                  options={[
                    { value: 'TCP', label: 'TCP' },
                    { value: 'UDP', label: 'UDP' },
                  ]}
                />
                <Input
                  label="MTU"
                  type="number"
                  value={parsed.mtu ?? 1400}
                  onChange={(e) => patchSetting('mtu', Number(e.target.value))}
                />
              </div>
            );
          }
          return null;
        })()}

        <div className="space-y-1.5">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-default-600">
              {t('协议参数 JSON')}
            </span>
            {inbForm.protocol === 'vless-reality' && (
              <Button
                type="button"
                size="xs"
                variant="outline"
                onClick={genRealityKeys}
              >
                <KeyRound className="h-3.5 w-3.5" />
                <span>{t('生成 Reality X25519 密钥对')}</span>
              </Button>
            )}
          </div>
          <Textarea
            rows={5}
            value={inbForm.settings}
            onChange={(e) =>
              setInbForm({ ...inbForm, settings: e.target.value })
            }
          />
        </div>
        <Textarea
          label={t('高级覆盖逃生舱 override_json')}
          rows={3}
          value={inbForm.override_json}
          onChange={(e) =>
            setInbForm({ ...inbForm, override_json: e.target.value })
          }
        />
      </Modal>

      {/* Certificate Modal */}
      <Modal
        open={showCert}
        onClose={() => setShowCert(false)}
        title={certForm.id ? t('编辑 SSL/TLS 证书') : t('添加 SSL/TLS 证书')}
        onSubmit={submitCert}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowCert(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('保存证书配置')}</Button>
          </>
        }
      >
        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('域名（支持 *.example.com）')}
            value={certForm.domain}
            onChange={(e) =>
              setCertForm({ ...certForm, domain: e.target.value })
            }
            required
          />
          <Select
            label={t('签发方式')}
            value={certForm.provider}
            onChange={(e) =>
              setCertForm({ ...certForm, provider: e.target.value })
            }
          >
            <option value="cloudflare">Cloudflare DNS-01 (ACME)</option>
            <option value="alidns">AliDNS DNS-01 (ACME)</option>
            <option value="http01">{t("HTTP-01 自动签发 (Let's Encrypt 免 DNS API)")}</option>
            <option value="self_signed">{t('一键自签证书 (Hy2/测试)')}</option>
            <option value="custom">{t('自定义上传 PEM 证书')}</option>
          </Select>
        </div>
        {certForm.provider === 'http01' && (
          <div className="rounded-lg border border-primary/30 bg-primary/8 px-3 py-2.5 text-xs text-default-600 dark:text-default-300">
            {t('HTTP-01 模式无需 DNS API 密钥（不支持通配符域名）。签发前请确保域名 A/AAAA 记录指向主控面板，且 80 端口反代将')}
            <code className="mx-1 rounded bg-background px-1 font-mono">/.well-known/acme-challenge/</code>
            {t('转发至本面板。')}
          </div>
        )}
        {certForm.provider === 'cloudflare' && (
          <div className="grid grid-cols-2 gap-3">
            <Input
              label="Cloudflare API Token"
              value={certForm.api_token}
              onChange={(e) =>
                setCertForm({ ...certForm, api_token: e.target.value })
              }
              required={!certForm.id}
              hint={certForm.id ? t('留空则保留现有 Token') : undefined}
            />
            <Input
              label={t('Zone ID (可选，自动解析)')}
              value={certForm.zone_id}
              onChange={(e) =>
                setCertForm({ ...certForm, zone_id: e.target.value })
              }
            />
          </div>
        )}
        {certForm.provider === 'alidns' && (
          <div className="grid grid-cols-2 gap-3">
            <Input
              label="Aliyun AccessKeyId"
              value={certForm.access_key_id}
              onChange={(e) =>
                setCertForm({ ...certForm, access_key_id: e.target.value })
              }
              required={!certForm.id}
              hint={certForm.id ? t('留空则保留现有 Secret') : undefined}
            />
            <Input
              label="Aliyun AccessKeySecret"
              type="password"
              value={certForm.access_key_secret}
              onChange={(e) =>
                setCertForm({
                  ...certForm,
                  access_key_secret: e.target.value,
                })
              }
              required={!certForm.id}
            />
          </div>
        )}
        {certForm.provider === 'custom' && (
          <>
            <Textarea
              label={certForm.id ? t('证书链 PEM（留空保留现有）') : t('证书链 PEM (fullchain.pem)')}
              rows={4}
              value={certForm.cert_pem}
              onChange={(e) =>
                setCertForm({ ...certForm, cert_pem: e.target.value })
              }
              required={!certForm.id}
            />
            <Textarea
              label={certForm.id ? t('私钥 PEM（留空保留现有）') : t('私钥 PEM (privkey.pem，AEAD 加密存储)')}
              rows={4}
              value={certForm.key_pem}
              onChange={(e) =>
                setCertForm({ ...certForm, key_pem: e.target.value })
              }
              required={!certForm.id}
            />
          </>
        )}
      </Modal>

      {/* Outbound Modal */}
      <Modal
        open={showOutbound}
        onClose={() => setShowOutbound(false)}
        title={obForm.id ? t('编辑出站路由') : t('配置出站路由 / WARP')}
        maxWidth="max-w-2xl"
        onSubmit={submitOutbound}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowOutbound(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('保存并下发')}</Button>
          </>
        }
      >
        <div className="space-y-2 rounded-lg border border-divider/70 bg-default-50/40 p-3">
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs font-medium text-default-700">
              {t('快速导入代理链接 / WireGuard 配置（如 URnetwork 代理）')}
            </span>
            <Button
              type="button"
              size="xs"
              variant="outline"
              onClick={() => importOutboundFromText(obImportText)}
            >
              {t('解析填入')}
            </Button>
          </div>
          <Textarea
            rows={2}
            placeholder={t('粘贴 https://user:pass@host:port、http://...、socks5://... 或 WireGuard [Interface]/[Peer] 配置')}
            value={obImportText}
            onChange={(e) => setObImportText(e.target.value)}
          />
        </div>
        <div className="grid grid-cols-3 gap-3">
          <Select
            label={t('节点')}
            value={obForm.node_id}
            disabled={!!obForm.id}
            onChange={(e) => setObForm({ ...obForm, node_id: e.target.value })}
            required
          >
            <option value="">{t('-- 选择 --')}</option>
            {nodes.map((n) => (
              <option key={n.node.id} value={n.node.id}>
                {n.node.name}
              </option>
            ))}
          </Select>
          <Input
            label="Tag"
            value={obForm.tag}
            onChange={(e) => setObForm({ ...obForm, tag: e.target.value })}
            required
          />
          <Select
            label={t('出站类型')}
            value={obForm.outbound_type}
            onChange={(e) => {
              const nextType = e.target.value;
              setObForm({
                ...obForm,
                outbound_type: nextType,
                settings: defaultOutboundSettings(nextType),
              });
            }}
          >
            <option value="warp">Cloudflare WARP</option>
            <option value="wireguard">{t('WireGuard 通用')}</option>
            <option value="socks">{t('前置 SOCKS5')}</option>
            <option value="http">{t('前置 HTTP')}</option>
            <option value="https">{t('前置 HTTPS')}</option>
          </Select>
        </div>
        <Textarea
          label={t('出站配置 JSON')}
          rows={4}
          value={obForm.settings}
          onChange={(e) => setObForm({ ...obForm, settings: e.target.value })}
        />

        <div className="space-y-2.5 rounded-lg border border-divider/70 bg-default-50/40 p-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="text-xs font-medium text-foreground">
              {t('可视化分流路由规则 ({count} 条)', { count: parseRuleRows().length })}
            </span>
            <Button
              type="button"
              size="xs"
              variant="ghost"
              onClick={() => setObRuleJsonMode((v) => !v)}
            >
              {obRuleJsonMode ? t('切回可视化构造器') : t('查看 / 微调原始 JSON')}
            </Button>
          </div>

          {!obRuleJsonMode ? (
            (() => {
              const ruleRows = parseRuleRows();
              const homeComboActive = HOME_LANDING_GROUPS.every((g) =>
                hasPresetRule(ruleRows, g.field, g.vals)
              );
              const presetBtnClass = (active: boolean) =>
                cn(
                  'rounded-md border px-2 py-1 text-[11px] font-medium transition-colors cursor-pointer',
                  active
                    ? 'border-primary/60 bg-primary/15 text-primary hover:bg-primary/20'
                    : 'border-divider bg-content1 text-default-600 hover:border-foreground hover:text-foreground'
                );
              return (
                <>
                  <div className="flex flex-wrap gap-1.5">
                    <button
                      type="button"
                      onClick={() => toggleVisualRules(HOME_LANDING_GROUPS)}
                      className={presetBtnClass(homeComboActive)}
                    >
                      {t('+ AI + 流媒体 + TikTok（家宽全套）')}
                    </button>
                    {OUTBOUND_RULE_PRESETS.map((preset) => {
                      const active = hasPresetRule(
                        ruleRows,
                        preset.field,
                        preset.vals
                      );
                      return (
                        <button
                          key={preset.label}
                          type="button"
                          onClick={() =>
                            toggleVisualRules([
                              { field: preset.field, vals: preset.vals },
                            ])
                          }
                          className={presetBtnClass(active)}
                        >
                          {t(preset.label)}
                        </button>
                      );
                    })}
                  </div>

              <div className="grid grid-cols-1 gap-2 sm:grid-cols-4 items-end">
                <Select
                  label={t('匹配维度')}
                  value={ruleDraft.field}
                  onChange={(e) =>
                    setRuleDraft({
                      ...ruleDraft,
                      field: e.target.value as any,
                    })
                  }
                >
                  <option value="domain_suffix">{t('域名后缀 (domain_suffix)')}</option>
                  <option value="geosite">{t('GeoSite 集合')}</option>
                  <option value="geoip">{t('GeoIP 国家码')}</option>
                  <option value="ip_cidr">{t('IP CIDR 网段')}</option>
                </Select>
                <div className="sm:col-span-2">
                  <Input
                    label={t('匹配值（逗号分隔多个）')}
                    placeholder="openai.com, claude.ai"
                    value={ruleDraft.value}
                    onChange={(e) =>
                      setRuleDraft({ ...ruleDraft, value: e.target.value })
                    }
                  />
                </div>
                <Button
                  type="button"
                  size="md"
                  variant="outline"
                  onClick={() => {
                    const items = ruleDraft.value
                      .split(',')
                      .map((s) => s.trim())
                      .filter(Boolean);
                    if (!items.length) return;
                    appendVisualRule(ruleDraft.field, items);
                    setRuleDraft({ ...ruleDraft, value: '' });
                  }}
                >
                  <Plus className="h-3.5 w-3.5" />
                  <span>{t('添加规则')}</span>
                </Button>
              </div>

              {ruleRows.length > 0 && (
                <div className="max-h-36 space-y-1.5 overflow-y-auto desktop-scrollbar">
                  {ruleRows.map((r, idx) => (
                    <div
                      key={idx}
                      className="flex items-center justify-between gap-2 rounded-md border border-divider/60 bg-background px-2.5 py-1.5 text-xs"
                    >
                      <code className="truncate font-mono text-[11px] text-foreground">
                        {JSON.stringify(r)}
                      </code>
                      <button
                        type="button"
                        onClick={() => removeVisualRule(idx)}
                        className="shrink-0 text-default-400 hover:text-danger cursor-pointer"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  ))}
                </div>
              )}
                </>
              );
            })()
          ) : (
            <Textarea
              label={t('匹配分流规则 JSON Array')}
              rows={5}
              value={obForm.routing_rules}
              onChange={(e) =>
                setObForm({ ...obForm, routing_rules: e.target.value })
              }
            />
          )}
        </div>
      </Modal>
    </PageShell>
  );
}
