import React, { useEffect, useMemo, useState } from 'react';
import { QRCodeSVG } from 'qrcode.react';
import {
  Activity,
  Clock,
  Copy,
  Download,
  ExternalLink,
  FileCode,
  KeyRound,
  Layers,
  Pencil,
  Pin,
  Plus,
  QrCode,
  RotateCcw,
  ShieldBan,
  Sliders,
  Trash2,
  Users,
  Wifi,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
import {
  QuotaPoolsEditor,
  QuotaPoolDraft,
  NodeOption,
  poolsToDrafts,
  draftsToPayload,
} from '../components/QuotaPoolsEditor';
import { useI18n } from '../lib/i18n';
import {
  copyText,
  formatBytes,
  formatDateShort,
  formatTime,
} from '../lib/format';
import { cn } from '../lib/utils';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import { Drawer, Modal } from '../components/ui/dialog';
import { Input, Select } from '../components/ui/input';
import { ProgressBar } from '../components/ui/primitives';
import { toast } from '../components/ui/toast';
import {
  BentoCard,
  EmptyHint,
  FilterPills,
  PageHeader,
  PageShell,
  PageTabs,
  PageToolbar,
  PaginationBar,
} from '../components/page-kit';
import { TagMultiSelect } from '../components/tag-select';

function generateSecurePassword(length = 14): string {
  const upper = 'ABCDEFGHJKLMNPQRSTUVWXYZ';
  const lower = 'abcdefghijkmnopqrstuvwxyz';
  const digits = '23456789';
  const symbols = '!@#$%&*';
  const all = upper + lower + digits + symbols;
  const pick = (charset: string) => {
    const arr = new Uint32Array(1);
    if (typeof crypto !== 'undefined' && crypto.getRandomValues) {
      crypto.getRandomValues(arr);
      return charset[arr[0] % charset.length];
    }
    return charset[Math.floor(Math.random() * charset.length)];
  };
  const chars = [pick(upper), pick(lower), pick(digits), pick(symbols)];
  for (let i = chars.length; i < length; i++) {
    chars.push(pick(all));
  }
  for (let i = chars.length - 1; i > 0; i--) {
    const arr = new Uint32Array(1);
    let j = Math.floor(Math.random() * (i + 1));
    if (typeof crypto !== 'undefined' && crypto.getRandomValues) {
      crypto.getRandomValues(arr);
      j = arr[0] % (i + 1);
    }
    [chars[i], chars[j]] = [chars[j], chars[i]];
  }
  return chars.join('');
}

export function UsersPlansPage() {
  const { t } = useI18n();
  const [tab, setTab] = useState<'users' | 'plans'>('users');
  const [search, setSearch] = useState('');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [usersTotal, setUsersTotal] = useState(0);
  const [plansTotal, setPlansTotal] = useState(0);
  const [groupFilter, setGroupFilter] = useState('all');
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [users, setUsers] = useState<any[]>([]);
  const [plans, setPlans] = useState<any[]>([]);
  const [templates, setTemplates] = useState<any[]>([]);
  const [extSources, setExtSources] = useState<any[]>([]);
  const [inbounds, setInbounds] = useState<any[]>([]);
  const [nodes, setNodes] = useState<NodeOption[]>([]);
  const [tagOptions, setTagOptions] = useState<any[]>([]);

  const [pullLogUser, setPullLogUser] = useState<any>(null);
  const [pullLogs, setPullLogs] = useState<any[]>([]);
  const [activeIpUser, setActiveIpUser] = useState<any>(null);
  const [activeIpData, setActiveIpData] = useState<{
    active_ips: any[];
    blocked_ips: string[];
  }>({ active_ips: [], blocked_ips: [] });

  const [shareUser, setShareUser] = useState<any>(null);
  const [shareSubTitle, setShareSubTitle] = useState<string>('');
  const [shareClient, setShareClient] = useState<string>('sing-box');
  const [shareQrTarget, setShareQrTarget] = useState<{ label: string; value: string }>({
    label: t('订阅页链接'),
    value: '',
  });
  const [sharePreview, setSharePreview] = useState<{
    loading: boolean;
    content: string;
    nodeCount: number;
  }>({ loading: false, content: '', nodeCount: 0 });
  const [shareNodes, setShareNodes] = useState<any[]>([]);
  const [shareNodesLoading, setShareNodesLoading] = useState(false);

  const [subCfgUser, setSubCfgUser] = useState<any>(null);
  const [subCfgForm, setSubCfgForm] = useState<{
    external_source_ids: string[];
    hidden_inbound_ids: string[];
    sub_template_id: string;
    sub_group: string;
    sub_tags: string[];
    sub_pinned: boolean;
    max_pull_ips: number;
    forward_limit_gb: string;
    max_forward_rules: number;
    sub_alias: string;
    speed_limit_mbps: number;
    sub_title: string;
    sub_show_userinfo: '' | 'true' | 'false';
    sub_expire_notice: '' | 'true' | 'false';
    tg_chat_id: string;
    plan_id: string;
    traffic_gb: string;
    max_concurrent_ips: string;
    quota_pools: QuotaPoolDraft[];
  }>({
    external_source_ids: [],
    hidden_inbound_ids: [],
    sub_template_id: '',
    sub_group: '',
    sub_tags: [],
    sub_pinned: false,
    max_pull_ips: 0,
    forward_limit_gb: '',
    max_forward_rules: 5,
    sub_alias: '',
    speed_limit_mbps: 0,
    sub_title: '',
    sub_show_userinfo: '',
    sub_expire_notice: '',
    tg_chat_id: '',
    plan_id: '',
    traffic_gb: '',
    max_concurrent_ips: '',
    quota_pools: [],
  });

  const [showUser, setShowUser] = useState(false);
  const [uForm, setUForm] = useState(() => ({
    username: '',
    password: generateSecurePassword(),
    plan_id: 'plan-friends-default',
    traffic_gb: '',
    days: 30,
    max_concurrent_ips: '',
    max_pull_ips: 0,
    forward_limit_gb: '',
    max_forward_rules: 5,
    sub_group: '',
    sub_tags: [] as string[],
    sub_alias: '',
    speed_limit_mbps: 0,
    sub_enabled: true,
    notes: '',
  }));

  const [showPlan, setShowPlan] = useState(false);
  const [pForm, setPForm] = useState({
    id: '',
    name: '',
    traffic_gb: 200,
    reset_day: 1,
    max_concurrent_ips: 5,
    allowed_tags: [] as string[],
    allowed_inbound_ids: [] as string[],
    default_template_id: 'sub-tpl-mihomo-default',
    sub_title: '',
    sub_show_userinfo: '' as '' | 'true' | 'false',
    sub_expire_notice: '' as '' | 'true' | 'false',
    quota_pools: [] as QuotaPoolDraft[],
  });

  async function load(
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

    const [uRes, pRes, tRes, eRes, iRes, tagRes, nRes] = await Promise.all([
      apiFetch<{ items: any[]; total?: number }>(
        targetTab === 'users' ? `/users${qsStr}` : '/users'
      ),
      apiFetch<{ items: any[]; total?: number }>(
        targetTab === 'plans' ? `/plans${qsStr}` : '/plans'
      ),
      apiFetch<{ items: any[] }>('/sub-templates'),
      apiFetch<{ items: any[] }>('/external-sources'),
      apiFetch<{ items: any[] }>('/inbounds'),
      apiFetch<{ items: any[] }>('/tags').catch(() => ({ items: [] })),
      apiFetch<{ items: any[] }>('/nodes?page_size=200').catch(() => ({ items: [] })),
    ]);
    setUsers(uRes.items || []);
    setUsersTotal(uRes.total ?? (uRes.items || []).length);
    setPlans(pRes.items || []);
    setPlansTotal(pRes.total ?? (pRes.items || []).length);
    setTemplates(tRes.items || []);
    setExtSources(eRes.items || []);
    setInbounds(iRes.items || []);
    setTagOptions(tagRes.items || []);
    setNodes(
      (nRes.items || []).map((item: any) => {
        const n = item.node || item;
        return { id: n.id, name: n.name, flag_emoji: n.flag_emoji };
      })
    );
  }

  useEffect(() => {
    load(tab, page, pageSize, search);
  }, [tab, page, pageSize, search]);

  async function openActiveIps(u: any) {
    setActiveIpUser(u);
    try {
      const res = await apiFetch<{ active_ips: any[]; blocked_ips: string[] }>(
        `/users/${u.id}/active-ips`
      );
      setActiveIpData({
        active_ips: res.active_ips || [],
        blocked_ips: res.blocked_ips || [],
      });
    } catch {
      setActiveIpData({ active_ips: [], blocked_ips: [] });
    }
  }

  async function toggleBlockIp(ip: string, block: boolean) {
    if (!activeIpUser) return;
    try {
      const res = await apiFetch<{ blocked_ips: string[] }>(
        `/users/${activeIpUser.id}/kick-ip`,
        {
          method: 'POST',
          body: JSON.stringify({ ip, block }),
        }
      );
      setActiveIpData((prev) => ({ ...prev, blocked_ips: res.blocked_ips || [] }));
      toast.success(block ? t('已封禁 IP {ip}', { ip }) : t('已解封 IP {ip}', { ip }));
      load();
    } catch (err: any) {
      toast.error(err.message || t('操作失败'));
    }
  }

  async function openPullLogs(u: any) {
    setPullLogUser(u);
    try {
      const res = await apiFetch<{ items: any[] }>(
        `/sub-pull-logs?user_id=${encodeURIComponent(u.id)}`
      );
      setPullLogs(res.items || []);
    } catch {
      setPullLogs([]);
    }
  }

  async function openSubConfig(u: any) {
    try {
      const cfg = await apiFetch<any>(`/users/${u.id}/sub-config`);
      setSubCfgForm({
        external_source_ids: cfg.external_source_ids || [],
        hidden_inbound_ids: cfg.hidden_inbound_ids || [],
        sub_template_id: cfg.sub_template_id || '',
        sub_group: u.sub_group || '',
        sub_tags: u.sub_tags || [],
        sub_pinned: Boolean(u.sub_pinned),
        max_pull_ips: u.max_pull_ips ?? 0,
        forward_limit_gb: u.forward_limit_bytes
          ? String(Math.round(u.forward_limit_bytes / (1024 * 1024 * 1024)))
          : '',
        max_forward_rules: u.max_forward_rules ?? 5,
        sub_alias: u.sub_alias || '',
        speed_limit_mbps: u.speed_limit_mbps ?? 0,
        sub_title: cfg.sub_title || '',
        sub_show_userinfo:
          cfg.sub_show_userinfo === true
            ? 'true'
            : cfg.sub_show_userinfo === false
              ? 'false'
              : '',
        sub_expire_notice:
          cfg.sub_expire_notice === true
            ? 'true'
            : cfg.sub_expire_notice === false
              ? 'false'
              : '',
        tg_chat_id: u.tg_chat_id || '',
        plan_id: u.plan_id || '',
        traffic_gb:
          u.traffic_limit_bytes != null
            ? String(
                Math.round(
                  (u.traffic_limit_bytes / (1024 * 1024 * 1024)) * 100
                ) / 100
              )
            : '',
        max_concurrent_ips:
          u.max_concurrent_ips != null ? String(u.max_concurrent_ips) : '',
        quota_pools: poolsToDrafts(u.quota_pools),
      });
      setSubCfgUser(u);
    } catch (err: any) {
      toast.error(err.message || t('加载用户配置失败'));
    }
  }

  async function saveSubConfig(e: React.FormEvent) {
    e.preventDefault();
    if (!subCfgUser) return;
    try {
      await Promise.all([
        apiFetch(`/users/${subCfgUser.id}/sub-config`, {
          method: 'PUT',
          body: JSON.stringify({
            user_id: subCfgUser.id,
            external_source_ids: subCfgForm.external_source_ids,
            hidden_inbound_ids: subCfgForm.hidden_inbound_ids,
            sub_template_id: subCfgForm.sub_template_id || null,
            sub_title: subCfgForm.sub_title,
            sub_show_userinfo:
              subCfgForm.sub_show_userinfo === ''
                ? null
                : subCfgForm.sub_show_userinfo === 'true',
            sub_expire_notice:
              subCfgForm.sub_expire_notice === ''
                ? null
                : subCfgForm.sub_expire_notice === 'true',
          }),
        }),
        apiFetch(`/users/${subCfgUser.id}/sub-meta`, {
          method: 'PUT',
          body: JSON.stringify({
            sub_group: subCfgForm.sub_group,
            sub_tags: subCfgForm.sub_tags,
            sub_pinned: subCfgForm.sub_pinned,
            max_pull_ips: Number(subCfgForm.max_pull_ips || 0),
            forward_limit_bytes: subCfgForm.forward_limit_gb
              ? Math.round(
                  Number(subCfgForm.forward_limit_gb) * 1024 * 1024 * 1024
                )
              : null,
            max_forward_rules: Number(subCfgForm.max_forward_rules || 5),
          }),
        }),
        apiFetch(`/users/${subCfgUser.id}`, {
          method: 'PUT',
          body: JSON.stringify({
            plan_id: subCfgForm.plan_id || null,
            sub_enabled: subCfgUser.sub_enabled,
            sub_open_until: subCfgUser.sub_open_until,
            traffic_limit_bytes:
              subCfgForm.traffic_gb !== ''
                ? Math.round(
                    Number(subCfgForm.traffic_gb) * 1024 * 1024 * 1024
                  )
                : null,
            expires_at: subCfgUser.expires_at,
            max_concurrent_ips:
              subCfgForm.max_concurrent_ips !== ''
                ? Number(subCfgForm.max_concurrent_ips)
                : null,
            status: subCfgUser.status,
            notes: subCfgUser.notes,
            sub_alias: subCfgForm.sub_alias,
            speed_limit_mbps: Number(subCfgForm.speed_limit_mbps || 0),
            tg_chat_id: subCfgForm.tg_chat_id,
            quota_pools: draftsToPayload(subCfgForm.quota_pools),
          }),
        }),
      ]);
      setSubCfgUser(null);
      toast.success(t('混编与配额微调已保存'));
      load();
    } catch (err: any) {
      toast.error(err.message || t('保存失败'));
    }
  }

  async function createUser(e: React.FormEvent) {
    e.preventDefault();
    try {
      const expires_at =
        uForm.days > 0
          ? Math.floor(Date.now() / 1000) + uForm.days * 86400
          : null;
      await apiFetch('/users', {
        method: 'POST',
        body: JSON.stringify({
          username: uForm.username,
          password: uForm.password || undefined,
          plan_id: uForm.plan_id || null,
          sub_enabled: uForm.sub_enabled,
          traffic_limit_bytes: uForm.traffic_gb
            ? Math.round(Number(uForm.traffic_gb) * 1024 * 1024 * 1024)
            : null,
          expires_at,
          max_concurrent_ips: uForm.max_concurrent_ips
            ? Number(uForm.max_concurrent_ips)
            : null,
          max_pull_ips: Number(uForm.max_pull_ips || 0),
          forward_limit_bytes: uForm.forward_limit_gb
            ? Math.round(Number(uForm.forward_limit_gb) * 1024 * 1024 * 1024)
            : null,
          max_forward_rules: Number(uForm.max_forward_rules || 5),
          sub_group: uForm.sub_group || undefined,
          sub_tags: uForm.sub_tags,
          sub_alias: uForm.sub_alias || undefined,
          speed_limit_mbps: Number(uForm.speed_limit_mbps || 0),
          notes: uForm.notes,
        }),
      });
      setShowUser(false);
      setUForm({
        ...uForm,
        username: '',
        password: generateSecurePassword(),
        sub_tags: [],
        notes: '',
      });
      toast.success(t('账号已创建并同步全网节点'));
      await load();
    } catch (err: any) {
      toast.error(err.message || t('创建失败'));
    }
  }

  async function loadSharePreview(userId: string, client: string) {
    setSharePreview((prev) => ({ ...prev, loading: true }));
    try {
      const res = await apiFetch(
        `/subscriptions/preview?user_id=${encodeURIComponent(userId)}&client=${encodeURIComponent(client)}`
      );
      setSharePreview({
        loading: false,
        content: res.content || '',
        nodeCount: res.node_count || 0,
      });
    } catch (err: any) {
      setSharePreview({ loading: false, content: '', nodeCount: 0 });
      toast.error(err.message || t('加载离线配置失败'));
    }
  }

  function userSubUrl(u: any): string {
    const key = (u?.sub_alias || '').trim() || u?.sub_token || '';
    return `${window.location.origin}/s/${encodeURIComponent(key)}`;
  }

  async function openShareModal(u: any) {
    const baseSubUrl = userSubUrl(u);
    setShareUser(u);
    setShareSubTitle(u.username || '');
    setShareClient('sing-box');
    setShareQrTarget({ label: t('通用订阅页'), value: baseSubUrl });
    setShareNodes([]);
    setShareNodesLoading(true);
    loadSharePreview(u.id, 'sing-box');
    try {
      const portal = await apiFetch(
        `/api/portal/${encodeURIComponent(u.sub_token)}`,
        {},
        true
      );
      setShareNodes(portal.nodes || []);
      if (portal.sub_title) setShareSubTitle(portal.sub_title);
    } catch {
      setShareNodes([]);
    } finally {
      setShareNodesLoading(false);
    }
  }

  function downloadShareConfig(username: string, client: string, content: string) {
    const extMap: Record<string, string> = {
      'sing-box': 'json',
      mihomo: 'yaml',
      clash: 'yaml',
      stash: 'yaml',
      egern: 'yaml',
      surge: 'conf',
      surfboard: 'conf',
      loon: 'conf',
      quanx: 'conf',
      base64: 'txt',
    };
    const ext = extMap[client] || 'txt';
    const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `${username}-${client}.${ext}`;
    a.click();
    URL.revokeObjectURL(url);
  }

  async function savePlan(e: React.FormEvent) {
    e.preventDefault();
    try {
      await apiFetch('/plans', {
        method: 'POST',
        body: JSON.stringify({
          id: pForm.id || undefined,
          name: pForm.name,
          traffic_limit_bytes: Math.round(
            Number(pForm.traffic_gb) * 1024 * 1024 * 1024
          ),
          reset_day: pForm.reset_day > 0 ? Number(pForm.reset_day) : null,
          max_concurrent_ips: Number(pForm.max_concurrent_ips),
          allowed_tags: pForm.allowed_tags,
          allowed_inbound_ids: pForm.allowed_inbound_ids,
          default_template_id: pForm.default_template_id || null,
          sub_title: pForm.sub_title,
          sub_show_userinfo:
            pForm.sub_show_userinfo === ''
              ? null
              : pForm.sub_show_userinfo === 'true',
          sub_expire_notice:
            pForm.sub_expire_notice === ''
              ? null
              : pForm.sub_expire_notice === 'true',
          quota_pools: draftsToPayload(pForm.quota_pools),
        }),
      });
      setShowPlan(false);
      toast.success(pForm.id ? t('套餐规则已更新') : t('套餐规则已保存'));
      await load();
    } catch (err: any) {
      toast.error(err.message || t('保存套餐失败'));
    }
  }

  async function toggleSubLock(u: any) {
    await apiFetch(`/users/${u.id}`, {
      method: 'PUT',
      body: JSON.stringify({
        plan_id: u.plan_id,
        sub_enabled: !u.sub_enabled,
        sub_open_until: null,
        traffic_limit_bytes: u.traffic_limit_bytes,
        expires_at: u.expires_at,
        max_concurrent_ips: u.max_concurrent_ips,
        status: u.status,
        notes: u.notes,
      }),
    });
    toast.success(u.sub_enabled ? t('已锁定该账号订阅拉取') : t('已解锁订阅常开'));
    await load();
  }

  async function open10Mins(u: any) {
    await apiFetch(`/users/${u.id}/timed-sub`, {
      method: 'POST',
      body: JSON.stringify({ minutes: 10 }),
    });
    toast.success(t('已临时开放订阅 10 分钟'));
    await load();
  }

  async function runBatch(action: string, value: any = null) {
    if (selectedIds.length === 0) return;
    try {
      const res = await apiFetch<{ ok: boolean; affected: number }>(
        '/users/batch',
        {
          method: 'POST',
          body: JSON.stringify({
            user_ids: selectedIds,
            action,
            value,
          }),
        }
      );
      toast.success(t('批量操作已生效 ({count} 个账号)', { count: res.affected }));
      setSelectedIds([]);
      load();
    } catch (err: any) {
      toast.error(err.message || t('批量操作失败'));
    }
  }

  const planById = (id?: string | null) => plans.find((p) => p.id === id);

  const groupsList = useMemo(() => {
    const s = new Set<string>();
    users.forEach((u) => {
      if (u.sub_group) s.add(u.sub_group);
    });
    return Array.from(s);
  }, [users]);

  const q = search.trim().toLowerCase();
  const filteredUsers = useMemo(
    () =>
      users.filter((u) => {
        if (groupFilter !== 'all' && u.sub_group !== groupFilter) return false;
        if (!q) return true;
        return (
          u.username?.toLowerCase().includes(q) ||
          u.notes?.toLowerCase().includes(q) ||
          (u.sub_tags || []).some((t: string) => t.toLowerCase().includes(q))
        );
      }),
    [users, q, groupFilter]
  );

  const filteredPlans = useMemo(
    () =>
      plans.filter(
        (p) =>
          !q ||
          p.name?.toLowerCase().includes(q) ||
          (p.allowed_tags || []).some((t: string) =>
            t.toLowerCase().includes(q)
          )
      ),
    [plans, q]
  );

  return (
    <PageShell>
      <PageHeader
        title={t('车友与套餐')}
        subtitle={t('支持成员登录门户、订阅分组/置顶/克隆、24h 拉取 IP 上限审计与批量续期管理')}
      />

      <PageTabs
        active={tab}
        onChange={(nextTab) => {
          setTab(nextTab);
          setPage(1);
        }}
        items={[
          {
            id: 'users',
            label: t('成员账号'),
            count: usersTotal,
            icon: <Users className="h-3.5 w-3.5" />,
          },
          {
            id: 'plans',
            label: t('套餐规则'),
            count: plansTotal,
            icon: <Layers className="h-3.5 w-3.5" />,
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
          tab === 'users' ? t('搜索用户名、标签或备注...') : t('搜索套餐名或标签...')
        }
        left={
          tab === 'users' &&
          groupsList.length > 0 && (
            <FilterPills
              active={groupFilter}
              onChange={setGroupFilter}
              items={[
                { id: 'all', label: t('全部分组'), count: users.length },
                ...groupsList.map((g) => ({
                  id: g,
                  label: g,
                  count: users.filter((u) => u.sub_group === g).length,
                })),
              ]}
            />
          )
        }
        primaryAction={
          tab === 'users' ? (
            <Button
              size="sm"
              onClick={() => {
                setUForm((prev) => ({
                  ...prev,
                  password: prev.password || generateSecurePassword(),
                }));
                setShowUser(true);
              }}
            >
              <Plus className="h-3.5 w-3.5" />
              <span>{t('新增车友')}</span>
            </Button>
          ) : (
            <Button
              size="sm"
              onClick={() => {
                setPForm({
                  id: '',
                  name: '',
                  traffic_gb: 200,
                  reset_day: 1,
                  max_concurrent_ips: 5,
                  allowed_tags: [],
                  allowed_inbound_ids: [],
                  default_template_id:
                    templates[0]?.id || 'sub-tpl-mihomo-default',
                  sub_title: '',
                  sub_show_userinfo: '',
                  sub_expire_notice: '',
                  quota_pools: [],
                });
                setShowPlan(true);
              }}
            >
              <Plus className="h-3.5 w-3.5" />
              <span>{t('新增套餐')}</span>
            </Button>
          )
        }
      />

      {tab === 'users' && selectedIds.length > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-divider bg-content1 px-4 py-2.5 text-xs shadow-sm">
          <span className="font-medium text-foreground">
            {t('已选中 {count} 个成员账号', { count: selectedIds.length })}
          </span>
          <div className="flex flex-wrap items-center gap-1.5">
            <Button size="xs" variant="outline" onClick={() => runBatch('enable')}>
              {t('启用')}
            </Button>
            <Button size="xs" variant="outline" onClick={() => runBatch('disable')}>
              {t('禁用')}
            </Button>
            <Button
              size="xs"
              variant="outline"
              onClick={() => runBatch('renew_days', 30)}
            >
              {t('续期 30 天')}
            </Button>
            <Button
              size="xs"
              variant="outline"
              onClick={() => runBatch('reset_traffic')}
            >
              {t('清零流量')}
            </Button>
            <Button
              size="xs"
              variant="outline"
              onClick={() => {
                const g = prompt(t('输入要批量设置的分组成员名称（留空则清除分组）：'));
                if (g !== null) runBatch('set_group', g);
              }}
            >
              {t('设分组')}
            </Button>
            <Button
              size="xs"
              variant="ghost"
              onClick={() => setSelectedIds([])}
            >
              {t('取消选择')}
            </Button>
          </div>
        </div>
      )}

      {tab === 'users' &&
        (filteredUsers.length === 0 ? (
          <EmptyHint
            icon={<Users className="h-4 w-4" />}
            title={t('暂无成员账号')}
            description={t('点击右上角「新增车友」生成独立身份凭证与专属自助订阅页')}
          />
        ) : (
          <div className="grid gap-4 md:grid-cols-2">
            {filteredUsers.map((u) => {
              const p = planById(u.plan_id);
              const limit =
                u.traffic_limit_bytes ?? p?.traffic_limit_bytes ?? 0;
              const used =
                (u.traffic_used_up || 0) + (u.traffic_used_down || 0);
              const subUrl = userSubUrl(u);
              const nowSec = Math.floor(Date.now() / 1000);
              const timedOpen = u.sub_open_until && u.sub_open_until > nowSec;
              const checked = selectedIds.includes(u.id);

              return (
                <BentoCard key={u.id}>
                  <div className="space-y-3.5">
                    <div className="flex items-start justify-between gap-2">
                      <div className="flex items-start gap-2.5 min-w-0">
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={(e) =>
                            setSelectedIds((prev) =>
                              e.target.checked
                                ? [...prev, u.id]
                                : prev.filter((x) => x !== u.id)
                            )
                          }
                          className="mt-1 cursor-pointer"
                        />
                        <div className="min-w-0">
                          <div className="flex flex-wrap items-center gap-1.5">
                            {u.sub_pinned && (
                              <Pin className="h-3 w-3 text-warning shrink-0" />
                            )}
                            <span className="truncate text-sm font-semibold text-foreground">
                              {u.username}
                            </span>
                            <Chip
                              color={
                                u.role === 'admin' ? 'secondary' : 'default'
                              }
                              size="sm"
                            >
                              {u.role}
                            </Chip>
                            <Chip
                              color={
                                u.status === 'active'
                                  ? 'success'
                                  : u.status === 'temp_paused'
                                  ? 'warning'
                                  : 'danger'
                              }
                              variant="dot"
                              size="sm"
                            >
                              {u.status}
                            </Chip>
                            {u.sub_group && (
                              <Chip color="default" size="sm">
                                {u.sub_group}
                              </Chip>
                            )}
                            {u.sub_alias && (
                              <Chip color="primary" size="sm">
                                /s/{u.sub_alias}
                              </Chip>
                            )}
                            {u.speed_limit_mbps > 0 && (
                              <Chip color="warning" size="sm">
                                ≤{u.speed_limit_mbps}Mbps
                              </Chip>
                            )}
                          </div>
                        </div>
                      </div>

                      <div className="flex shrink-0 items-center gap-1">
                        {(() => {
                          const ipCount = Number(u.active_ip_count || 0);
                          const ipLim =
                            u.max_concurrent_ips ?? p?.max_concurrent_ips ?? 0;
                          const overLim = ipLim > 0 && ipCount >= ipLim;
                          return (
                            <Button
                              size="xs"
                              variant={ipCount > 0 ? 'outline' : 'ghost'}
                              onClick={() => openActiveIps(u)}
                              title={t('实时在线 IP 与封禁管理')}
                              className={cn(
                                'font-mono text-[11px] tabular-nums',
                                overLim
                                  ? 'border-danger/40 text-danger'
                                  : ipCount > 0
                                  ? 'border-success/35 text-success'
                                  : 'text-default-400'
                              )}
                            >
                              <Wifi className="h-3 w-3" />
                              <span>
                                {ipCount}
                                {ipLim > 0 ? `/${ipLim}` : ''}
                              </span>
                            </Button>
                          );
                        })()}
                        <Button
                          size="xs"
                          variant="ghost"
                          onClick={async () => {
                            await apiFetch(`/users/${u.id}/sub-meta`, {
                              method: 'PUT',
                              body: JSON.stringify({
                                sub_pinned: !u.sub_pinned,
                              }),
                            });
                            load();
                          }}
                          title={u.sub_pinned ? t('取消置顶') : t('置顶')}
                        >
                          <Pin
                            className={cn(
                              'h-3.5 w-3.5',
                              u.sub_pinned && 'text-warning'
                            )}
                          />
                        </Button>
                        <Button
                          size="xs"
                          variant="ghost"
                          onClick={() => openPullLogs(u)}
                          title={t('24h 订阅拉取 IP 审计')}
                        >
                          <Activity className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          size="xs"
                          variant="ghost"
                          onClick={() => openSubConfig(u)}
                          title={t('混编、分组与配额微调')}
                        >
                          <Sliders className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          size="xs"
                          variant="outline"
                          onClick={async () => {
                            if (await copyText(subUrl)) {
                              toast.success(t('已复制 {name} 的订阅页链接', { name: u.username }));
                            }
                          }}
                        >
                          <Copy className="h-3 w-3" />
                          <span>{t('订阅')}</span>
                        </Button>
                        <Button
                          size="xs"
                          variant="outline"
                          onClick={() => openShareModal(u)}
                          title={t('二维码、JSON/YAML 导出与单节点分享')}
                        >
                          <QrCode className="h-3 w-3" />
                          <span>{t('分享')}</span>
                        </Button>
                      </div>
                    </div>

                    <div className="text-xs text-default-500">
                      {t('套餐：{plan} · 到期：{date}', {
                        plan: p?.name || t('自定义'),
                        date: formatDateShort(u.expires_at),
                      })}
                      {u.max_pull_ips > 0
                        ? t(' · 24h拉取≤{count}IP', { count: u.max_pull_ips })
                        : ''}
                    </div>

                    <div className="space-y-1.5">
                      <div className="flex justify-between font-mono text-[11px] tabular-nums text-default-500">
                        <span>{t('已用 {used}', { used: formatBytes(used) })}</span>
                        <span>
                          {t('上限 {limit}', { limit: limit > 0 ? formatBytes(limit) : t('不限') })}
                        </span>
                      </div>
                      {limit > 0 && <ProgressBar value={used} max={limit} />}
                      {Array.isArray(u.quota_pool_usages) && u.quota_pool_usages.length > 0 && (
                        <div className="flex flex-wrap gap-1 pt-1">
                          {u.quota_pool_usages.map((pool: any) => (
                            <Chip
                              key={pool.id}
                              size="sm"
                              color={pool.exhausted ? 'danger' : 'default'}
                            >
                              {pool.name || `${(pool.node_ids || []).length}节点`}:{' '}
                              {formatBytes(pool.used_bytes)}/{formatBytes(pool.traffic_limit_bytes)}
                            </Chip>
                          ))}
                        </div>
                      )}
                    </div>

                    <div className="flex flex-wrap items-center justify-between gap-2 border-t border-divider/60 pt-3">
                      <Chip
                        color={
                          u.sub_enabled || timedOpen ? 'success' : 'warning'
                        }
                        size="sm"
                      >
                        {u.sub_enabled
                          ? t('订阅常开')
                          : timedOpen
                          ? t('限时开至 {time}', { time: formatTime(u.sub_open_until) })
                          : t('订阅已锁')}
                      </Chip>

                      <div className="flex flex-wrap items-center gap-1">
                        <Button
                          size="xs"
                          variant="ghost"
                          onClick={() => toggleSubLock(u)}
                        >
                          {u.sub_enabled ? t('锁定') : t('解锁')}
                        </Button>
                        {!u.sub_enabled && (
                          <Button
                            size="xs"
                            variant="outline"
                            onClick={() => open10Mins(u)}
                          >
                            <Clock className="h-3 w-3" />
                            <span>{t('开10分钟')}</span>
                          </Button>
                        )}
                        <Button
                          size="xs"
                          variant="ghost"
                          title={t('一键克隆成员配置')}
                          onClick={async () => {
                            await apiFetch(`/users/${u.id}/clone`, {
                              method: 'POST',
                            });
                            toast.success(t('已克隆成员账号'));
                            load();
                          }}
                        >
                          <Copy className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          size="xs"
                          variant="ghost"
                          title={t('清零流量')}
                          onClick={async () => {
                            await apiFetch(`/users/${u.id}/reset-traffic`, {
                              method: 'POST',
                            });
                            toast.success(t('已清零流量统计'));
                            load();
                          }}
                        >
                          <RotateCcw className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          size="xs"
                          variant="ghost"
                          title={t('全网吊销并重置凭据')}
                          onClick={async () => {
                            if (
                              !confirm(
                                t('确认重置该用户的 UUID/密码和订阅 Token？旧订阅将立即失效。')
                              )
                            )
                              return;
                            await apiFetch(`/users/${u.id}/reset-creds`, {
                              method: 'POST',
                            });
                            toast.success(t('凭证已全网重置'));
                            load();
                          }}
                        >
                          <KeyRound className="h-3.5 w-3.5" />
                        </Button>
                        {u.role !== 'admin' && (
                          <Button
                            size="xs"
                            variant="ghost"
                            className="text-default-400 hover:text-danger hover:bg-danger/10"
                            onClick={async () => {
                              if (!confirm(t('确认删除 {name}？', { name: u.username }))) return;
                              await apiFetch(`/users/${u.id}`, {
                                method: 'DELETE',
                              });
                              toast.success(t('账号已删除'));
                              load();
                            }}
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </Button>
                        )}
                      </div>
                    </div>
                  </div>
                </BentoCard>
              );
            })}
          </div>
        ))}

      {tab === 'plans' &&
        (filteredPlans.length === 0 ? (
          <EmptyHint
            icon={<Layers className="h-4 w-4" />}
            title={t('暂无套餐规则')}
            description={t('创建套餐以统一限制月流量配额、并发 IP 数和可访问节点标签')}
          />
        ) : (
          <div className="grid gap-4 md:grid-cols-2">
            {filteredPlans.map((p) => (
              <BentoCard
                key={p.id}
                title={p.name}
                subtitle={t('月配额：{quota}', {
                  quota:
                    p.traffic_limit_bytes > 0
                      ? formatBytes(p.traffic_limit_bytes)
                      : t('不限'),
                })}
                action={
                  <div className="flex items-center gap-1">
                    <Button
                      size="xs"
                      variant="ghost"
                      title={t('编辑套餐')}
                      onClick={() => {
                        setPForm({
                          id: p.id,
                          name: p.name || '',
                          traffic_gb:
                            p.traffic_limit_bytes > 0
                              ? Math.round(
                                  (p.traffic_limit_bytes /
                                    (1024 * 1024 * 1024)) *
                                    100
                                ) / 100
                              : 0,
                          reset_day: p.reset_day ?? 0,
                          max_concurrent_ips: p.max_concurrent_ips ?? 0,
                          allowed_tags: p.allowed_tags || [],
                          allowed_inbound_ids: p.allowed_inbound_ids || [],
                          default_template_id:
                            p.default_template_id ||
                            templates[0]?.id ||
                            'sub-tpl-mihomo-default',
                          sub_title: p.sub_title || '',
                          sub_show_userinfo:
                            p.sub_show_userinfo === true
                              ? 'true'
                              : p.sub_show_userinfo === false
                                ? 'false'
                                : '',
                          sub_expire_notice:
                            p.sub_expire_notice === true
                              ? 'true'
                              : p.sub_expire_notice === false
                                ? 'false'
                                : '',
                          quota_pools: poolsToDrafts(p.quota_pools),
                        });
                        setShowPlan(true);
                      }}
                    >
                      <Pencil className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="xs"
                      variant="danger"
                      onClick={async () => {
                        await apiFetch(`/plans/${p.id}`, { method: 'DELETE' });
                        toast.success(t('套餐已删除'));
                        load();
                      }}
                    >
                      {t('删除')}
                    </Button>
                  </div>
                }
              >
                <div className="grid grid-cols-3 gap-2 text-xs">
                  <div className="rounded-lg border border-divider/60 bg-default-50/40 p-2.5">
                    <div className="text-[11px] text-default-500">{t('自动重置日')}</div>
                    <div className="mt-0.5 font-medium text-foreground">
                      {p.reset_day ? t('每月 {day} 日', { day: p.reset_day }) : t('不自动重置')}
                    </div>
                  </div>
                  <div className="rounded-lg border border-divider/60 bg-default-50/40 p-2.5">
                    <div className="text-[11px] text-default-500">{t('并发 IP 上限')}</div>
                    <div className="mt-0.5 font-mono font-medium text-foreground">
                      {p.max_concurrent_ips || t('不限')}
                    </div>
                  </div>
                  <div className="rounded-lg border border-divider/60 bg-default-50/40 p-2.5">
                    <div className="text-[11px] text-default-500">{t('允许范围')}</div>
                    <div className="mt-0.5 truncate font-medium text-foreground">
                      {p.allowed_tags.length || (p.allowed_inbound_ids || []).length
                        ? [
                            ...(p.allowed_tags || []),
                            ...((p.allowed_inbound_ids || []).length
                              ? [t('{count} 个入站', { count: p.allowed_inbound_ids.length })]
                              : []),
                          ].join(', ')
                        : t('全部节点')}
                    </div>
                  </div>
                </div>
                {Array.isArray(p.quota_pools) && p.quota_pools.length > 0 && (
                  <div className="mt-2.5 flex flex-wrap gap-1.5 border-t border-divider/60 pt-2.5">
                    {p.quota_pools.map((pool: any) => (
                      <Chip key={pool.id} size="sm" color="secondary">
                        {pool.name || t('子配额池')} · {formatBytes(pool.traffic_limit_bytes)} (
                        {(pool.node_ids || []).length} {t('节点')})
                      </Chip>
                    ))}
                  </div>
                )}
              </BentoCard>
            ))}
          </div>
        ))}

      <PaginationBar
        page={page}
        pageSize={pageSize}
        total={tab === 'users' ? usersTotal : plansTotal}
        onPageChange={setPage}
        onPageSizeChange={(ps) => {
          setPageSize(ps);
          setPage(1);
        }}
      />

      {/* Create User Modal */}
      <Modal
        open={showUser}
        onClose={() => setShowUser(false)}
        title={t('新增朋友账号')}
        maxWidth="max-w-2xl"
        onSubmit={createUser}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowUser(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('创建账号并同步全网节点')}</Button>
          </>
        }
      >
        <div className="grid grid-cols-3 gap-3">
          <Input
            label={t('昵称 / 用户名')}
            placeholder="zhangsan"
            value={uForm.username}
            onChange={(e) => setUForm({ ...uForm, username: e.target.value })}
            required
          />
          <div className="space-y-1.5">
            <span className="block text-xs font-medium text-default-600">
              {t('门户登录密码（可选 ≥6位）')}
            </span>
            <div className="flex items-center gap-1.5">
              <Input
                type="text"
                className="font-mono text-xs"
                placeholder={t('不填则仅免登录链接访问')}
                value={uForm.password}
                onChange={(e) =>
                  setUForm({ ...uForm, password: e.target.value })
                }
              />
              <Button
                type="button"
                size="sm"
                variant="outline"
                className="h-9 shrink-0 px-2.5"
                title={t('重新生成安全密码')}
                onClick={() =>
                  setUForm({ ...uForm, password: generateSecurePassword() })
                }
              >
                <RotateCcw className="h-3.5 w-3.5" />
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                className="h-9 shrink-0 px-2.5"
                title={t('复制密码')}
                disabled={!uForm.password}
                onClick={async () => {
                  if (await copyText(uForm.password)) {
                    toast.success(t('密码已复制'));
                  }
                }}
              >
                <Copy className="h-3.5 w-3.5" />
              </Button>
            </div>
          </div>
          <Select
            label={t('绑定套餐')}
            value={uForm.plan_id}
            onChange={(e) => setUForm({ ...uForm, plan_id: e.target.value })}
          >
            <option value="">{t('不绑套餐（全节点）')}</option>
            {plans.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </Select>
        </div>
        <div className="grid grid-cols-3 gap-3">
          <Input
            label={t('代理配额 GB (留空继承)')}
            type="number"
            value={uForm.traffic_gb}
            onChange={(e) =>
              setUForm({ ...uForm, traffic_gb: e.target.value })
            }
          />
          <Input
            label={t('有效天数 (0=永久)')}
            type="number"
            value={uForm.days}
            onChange={(e) =>
              setUForm({ ...uForm, days: Number(e.target.value) })
            }
          />
          <Input
            label={t('节点并发 IP 上限')}
            type="number"
            value={uForm.max_concurrent_ips}
            onChange={(e) =>
              setUForm({ ...uForm, max_concurrent_ips: e.target.value })
            }
          />
        </div>
        <div className="grid grid-cols-3 gap-3">
          <Input
            label={t('独立中转配额 GB (可选)')}
            type="number"
            value={uForm.forward_limit_gb}
            onChange={(e) =>
              setUForm({ ...uForm, forward_limit_gb: e.target.value })
            }
          />
          <Input
            label={t('个人最大转发规则数')}
            type="number"
            value={uForm.max_forward_rules}
            onChange={(e) =>
              setUForm({
                ...uForm,
                max_forward_rules: Number(e.target.value),
              })
            }
          />
          <Input
            label={t('24h 拉取订阅 IP 上限 (0=不限)')}
            type="number"
            value={uForm.max_pull_ips}
            onChange={(e) =>
              setUForm({ ...uForm, max_pull_ips: Number(e.target.value) })
            }
          />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('订阅分组名称（可选）')}
            placeholder={t('家人 / 专线车队')}
            value={uForm.sub_group}
            onChange={(e) => setUForm({ ...uForm, sub_group: e.target.value })}
          />
          <TagMultiSelect
            label={t('自定义标签')}
            tags={tagOptions}
            value={uForm.sub_tags}
            onChange={(sub_tags) => setUForm({ ...uForm, sub_tags })}
          />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('订阅短链别名（可选，如 /s/alice）')}
            placeholder="alice"
            value={uForm.sub_alias}
            onChange={(e) => setUForm({ ...uForm, sub_alias: e.target.value })}
          />
          <Input
            label={t('限速标记 Mbps (0=不限，内核单户暂预留)')}
            type="number"
            min={0}
            value={uForm.speed_limit_mbps}
            onChange={(e) =>
              setUForm({ ...uForm, speed_limit_mbps: Number(e.target.value) })
            }
          />
        </div>
        <Input
          label={t('备注')}
          value={uForm.notes}
          onChange={(e) => setUForm({ ...uForm, notes: e.target.value })}
        />
        <label className="flex items-center gap-2 text-xs text-default-600 cursor-pointer">
          <input
            type="checkbox"
            checked={uForm.sub_enabled}
            onChange={(e) =>
              setUForm({ ...uForm, sub_enabled: e.target.checked })
            }
          />
          <span>{t('创建后允许直接拉取订阅')}</span>
        </label>
      </Modal>

      {/* Create / Edit Plan Modal */}
      <Modal
        open={showPlan}
        onClose={() => setShowPlan(false)}
        title={pForm.id ? t('编辑套餐规则') : t('新增套餐模板')}
        onSubmit={savePlan}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowPlan(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{pForm.id ? t('保存修改') : t('保存套餐')}</Button>
          </>
        }
      >
        <Input
          label={t('套餐名称')}
          placeholder={t('VIP 专线车队')}
          value={pForm.name}
          onChange={(e) => setPForm({ ...pForm, name: e.target.value })}
          required
        />
        <div className="grid grid-cols-3 gap-3">
          <Input
            label={t('月流量上限 GB (0=不限)')}
            type="number"
            value={pForm.traffic_gb}
            onChange={(e) =>
              setPForm({ ...pForm, traffic_gb: Number(e.target.value) })
            }
          />
          <Input
            label={t('重置日 (1-28, 0=不重置)')}
            type="number"
            value={pForm.reset_day}
            onChange={(e) =>
              setPForm({ ...pForm, reset_day: Number(e.target.value) })
            }
          />
          <Input
            label={t('并发 IP 数 (0=不限)')}
            type="number"
            value={pForm.max_concurrent_ips}
            onChange={(e) =>
              setPForm({
                ...pForm,
                max_concurrent_ips: Number(e.target.value),
              })
            }
          />
        </div>
        <TagMultiSelect
          label={t('允许访问的节点标签（留空表示全部）')}
          tags={tagOptions}
          value={pForm.allowed_tags}
          onChange={(allowed_tags) => setPForm({ ...pForm, allowed_tags })}
        />
        {inbounds.length > 0 && (
          <div className="space-y-1.5">
            <span className="block text-xs font-medium text-default-600">
              {t('允许访问的指定入站（可选，全部不选且 Tags 为空时默认全部）')}
            </span>
            <div className="max-h-32 space-y-1 overflow-y-auto rounded-lg border border-divider bg-background p-2.5">
              {inbounds.map((inb) => (
                <label
                  key={inb.id}
                  className="flex items-center gap-2 text-xs text-foreground cursor-pointer"
                >
                  <input
                    type="checkbox"
                    checked={pForm.allowed_inbound_ids.includes(inb.id)}
                    onChange={(e) => {
                      const next = e.target.checked
                        ? [...pForm.allowed_inbound_ids, inb.id]
                        : pForm.allowed_inbound_ids.filter((x) => x !== inb.id);
                      setPForm({ ...pForm, allowed_inbound_ids: next });
                    }}
                  />
                  <span>
                    {inb.tag} ({inb.protocol} · :{inb.listen_port})
                  </span>
                </label>
              ))}
            </div>
          </div>
        )}
        <Select
          label={t('默认订阅模板')}
          value={pForm.default_template_id}
          onChange={(e) =>
            setPForm({ ...pForm, default_template_id: e.target.value })
          }
        >
          <option value="">{t('不指定')}</option>
          {templates.map((t) => (
            <option key={t.id} value={t.id}>
              {t.name} ({t.target_client})
            </option>
          ))}
        </Select>
        <div className="grid grid-cols-3 gap-3">
          <Input
            label={t('套餐订阅名称（留空继承系统默认）')}
            placeholder={t('支持 {username} 变量')}
            value={pForm.sub_title}
            onChange={(e) => setPForm({ ...pForm, sub_title: e.target.value })}
          />
          <Select
            label={t('套餐展示流量与到期信息')}
            value={pForm.sub_show_userinfo}
            onChange={(e) =>
              setPForm({
                ...pForm,
                sub_show_userinfo: e.target.value as '' | 'true' | 'false',
              })
            }
          >
            <option value="">{t('继承系统默认')}</option>
            <option value="true">{t('展示')}</option>
            <option value="false">{t('隐藏')}</option>
          </Select>
          <Select
            label={t('订阅到期/耗尽提醒节点')}
            value={pForm.sub_expire_notice}
            onChange={(e) =>
              setPForm({
                ...pForm,
                sub_expire_notice: e.target.value as '' | 'true' | 'false',
              })
            }
          >
            <option value="">{t('继承系统默认')}</option>
            <option value="true">{t('开启')}</option>
            <option value="false">{t('关闭')}</option>
          </Select>
        </div>
        <QuotaPoolsEditor
          label={t('分节点流量子配额池（可选）')}
          hint={t('例：总配额 200 GB 中，给 A 节点单独设 50 GB，B+C 节点共享 150 GB；单池耗尽仅暂停对应节点')}
          nodes={nodes}
          value={pForm.quota_pools}
          onChange={(quota_pools) => setPForm({ ...pForm, quota_pools })}
        />
      </Modal>

      {/* Per-user Sub Config & Quota Meta Modal */}
      <Modal
        open={!!subCfgUser}
        onClose={() => setSubCfgUser(null)}
        title={subCfgUser ? t('混编与配额微调 · {name}', { name: subCfgUser.username }) : ''}
        maxWidth="max-w-2xl"
        onSubmit={saveSubConfig}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setSubCfgUser(null)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('保存微调')}</Button>
          </>
        }
      >
        <div className="grid grid-cols-3 gap-3">
          <Select
            label={t('绑定套餐')}
            value={subCfgForm.plan_id}
            onChange={(e) =>
              setSubCfgForm({ ...subCfgForm, plan_id: e.target.value })
            }
          >
            <option value="">{t('不绑套餐（全节点）')}</option>
            {plans.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </Select>
          <Input
            label={t('代理配额 GB (留空继承)')}
            type="number"
            value={subCfgForm.traffic_gb}
            onChange={(e) =>
              setSubCfgForm({ ...subCfgForm, traffic_gb: e.target.value })
            }
          />
          <Input
            label={t('节点并发 IP 上限')}
            type="number"
            value={subCfgForm.max_concurrent_ips}
            onChange={(e) =>
              setSubCfgForm({
                ...subCfgForm,
                max_concurrent_ips: e.target.value,
              })
            }
          />
        </div>

        <div className="grid grid-cols-2 gap-3">
          <Select
            label={t('专属订阅模板（留空继承套餐）')}
            value={subCfgForm.sub_template_id}
            onChange={(e) =>
              setSubCfgForm({ ...subCfgForm, sub_template_id: e.target.value })
            }
          >
            <option value="">{t('继承套餐 / 默认')}</option>
            {templates.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name} ({t.target_client})
              </option>
            ))}
          </Select>
          <Input
            label={t('分组名 (sub_group)')}
            value={subCfgForm.sub_group}
            onChange={(e) =>
              setSubCfgForm({ ...subCfgForm, sub_group: e.target.value })
            }
          />
        </div>

        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('专属订阅名称（留空继承套餐/系统）')}
            placeholder={t('支持 {username} 变量')}
            value={subCfgForm.sub_title}
            onChange={(e) =>
              setSubCfgForm({ ...subCfgForm, sub_title: e.target.value })
            }
          />
          <Select
            label={t('订阅展示流量与到期信息')}
            value={subCfgForm.sub_show_userinfo}
            onChange={(e) =>
              setSubCfgForm({
                ...subCfgForm,
                sub_show_userinfo: e.target.value as '' | 'true' | 'false',
              })
            }
          >
            <option value="">{t('继承套餐 / 系统默认')}</option>
            <option value="true">{t('强制展示')}</option>
            <option value="false">{t('强制隐藏')}</option>
          </Select>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <Select
            label={t('订阅到期/耗尽提醒节点')}
            value={subCfgForm.sub_expire_notice}
            onChange={(e) =>
              setSubCfgForm({
                ...subCfgForm,
                sub_expire_notice: e.target.value as '' | 'true' | 'false',
              })
            }
          >
            <option value="">{t('继承套餐 / 系统默认')}</option>
            <option value="true">{t('强制开启')}</option>
            <option value="false">{t('强制关闭')}</option>
          </Select>
          <Input
            label={t('用户 Telegram Chat ID（用于到期/耗尽私信提醒）')}
            placeholder="123456789"
            value={subCfgForm.tg_chat_id}
            onChange={(e) =>
              setSubCfgForm({ ...subCfgForm, tg_chat_id: e.target.value })
            }
          />
        </div>

        <div className="grid grid-cols-3 gap-3">
          <Input
            label={t('24h 拉取 IP 上限')}
            type="number"
            value={subCfgForm.max_pull_ips}
            onChange={(e) =>
              setSubCfgForm({
                ...subCfgForm,
                max_pull_ips: Number(e.target.value),
              })
            }
          />
          <Input
            label={t('独立中转配额 GB')}
            type="number"
            value={subCfgForm.forward_limit_gb}
            onChange={(e) =>
              setSubCfgForm({
                ...subCfgForm,
                forward_limit_gb: e.target.value,
              })
            }
          />
          <Input
            label={t('个人最大转发规则数')}
            type="number"
            value={subCfgForm.max_forward_rules}
            onChange={(e) =>
              setSubCfgForm({
                ...subCfgForm,
                max_forward_rules: Number(e.target.value),
              })
            }
          />
        </div>

        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('订阅短链别名 (/s/别名)')}
            placeholder={t('如 alice')}
            value={subCfgForm.sub_alias}
            onChange={(e) =>
              setSubCfgForm({ ...subCfgForm, sub_alias: e.target.value })
            }
          />
          <Input
            label={t('限速标记 Mbps (0=不限，内核单户暂预留)')}
            type="number"
            min={0}
            value={subCfgForm.speed_limit_mbps}
            onChange={(e) =>
              setSubCfgForm({
                ...subCfgForm,
                speed_limit_mbps: Number(e.target.value),
              })
            }
          />
        </div>

        <TagMultiSelect
          label={t('标签')}
          tags={tagOptions}
          value={subCfgForm.sub_tags}
          onChange={(sub_tags) => setSubCfgForm({ ...subCfgForm, sub_tags })}
        />

        <QuotaPoolsEditor
          label={t('个人分节点配额池覆盖（留空则继承套餐配额池）')}
          hint={t('配置后会覆盖所属套餐的分节点配额池，单池耗尽仅暂停该池内节点')}
          nodes={nodes}
          value={subCfgForm.quota_pools}
          onChange={(quota_pools) => setSubCfgForm({ ...subCfgForm, quota_pools })}
        />

        <div className="space-y-1.5">
          <span className="block text-xs font-medium text-default-600">
            {t('绑定外部订阅源（不勾则默认全开放）')}
          </span>
          <div className="max-h-28 space-y-1.5 overflow-y-auto rounded-lg border border-divider bg-background p-2.5">
            {extSources.map((s) => (
              <label
                key={s.id}
                className="flex items-center gap-2 text-xs text-foreground cursor-pointer"
              >
                <input
                  type="checkbox"
                  checked={subCfgForm.external_source_ids.includes(s.id)}
                  onChange={(e) => {
                    const ids = e.target.checked
                      ? [...subCfgForm.external_source_ids, s.id]
                      : subCfgForm.external_source_ids.filter((x) => x !== s.id);
                    setSubCfgForm({ ...subCfgForm, external_source_ids: ids });
                  }}
                />
                <span>{s.name}</span>
              </label>
            ))}
          </div>
        </div>

        <div className="space-y-1.5">
          <span className="block text-xs font-medium text-default-600">
            {t('隐藏特定入站节点')}
          </span>
          <div className="max-h-28 space-y-1.5 overflow-y-auto rounded-lg border border-divider bg-background p-2.5">
            {inbounds.map((i) => (
              <label
                key={i.id}
                className="flex items-center gap-2 text-xs text-foreground cursor-pointer"
              >
                <input
                  type="checkbox"
                  checked={subCfgForm.hidden_inbound_ids.includes(i.id)}
                  onChange={(e) => {
                    const ids = e.target.checked
                      ? [...subCfgForm.hidden_inbound_ids, i.id]
                      : subCfgForm.hidden_inbound_ids.filter((x) => x !== i.id);
                    setSubCfgForm({ ...subCfgForm, hidden_inbound_ids: ids });
                  }}
                />
                <span>
                  {i.tag} ({i.protocol}:{i.listen_port})
                </span>
              </label>
            ))}
          </div>
        </div>
      </Modal>

      {/* 24h Subscription Pull Audit Drawer */}
      <Drawer
        open={!!pullLogUser}
        onClose={() => setPullLogUser(null)}
        title={
          pullLogUser ? t('24 小时订阅拉取审计 · {name}', { name: pullLogUser.username }) : ''
        }
        description={t('用于排查链接是否被多人倒卖或超出拉取 IP 上限')}
      >
        {pullLogs.length === 0 ? (
          <EmptyHint
            title={t('最近 24 小时暂无拉取记录')}
            description={t('客户端更新订阅或触发限流时会自动记录在此')}
            className="border-0 bg-transparent py-10"
          />
        ) : (
          <div className="divide-y divide-divider/60 rounded-lg border border-divider text-xs">
            {pullLogs.map((l) => (
              <div
                key={l.id}
                className="flex items-center justify-between gap-3 px-3.5 py-2.5"
              >
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <Chip
                      color={l.allowed ? 'success' : 'danger'}
                      size="sm"
                    >
                      {l.allowed ? t('放行') : t('拦截')}
                    </Chip>
                    <span className="font-mono font-medium text-foreground">
                      {l.ip}
                    </span>
                    <Chip size="sm">{l.client || 'unknown'}</Chip>
                  </div>
                  <div className="mt-1 truncate text-[11px] text-default-400">
                    {l.reason !== 'ok' ? `${l.reason} · ` : ''}
                    {l.user_agent}
                  </div>
                </div>
                <span className="shrink-0 font-mono text-[11px] text-default-400">
                  {formatTime(l.created_at)}
                </span>
              </div>
            ))}
          </div>
        )}
      </Drawer>

      {/* Active Online Client IPs & Kick Drawer */}
      <Drawer
        open={!!activeIpUser}
        onClose={() => setActiveIpUser(null)}
        title={
          activeIpUser ? t('实时在线 IP 会话 · {name}', { name: activeIpUser.username }) : ''
        }
        description={t('汇总当前所有在线节点上报的活跃连接来源 IP，支持一键封禁/踢出')}
      >
        <div className="space-y-4">
          <div className="space-y-2">
            <div className="text-xs font-medium text-foreground">
              {t('当前在线连接 ({count})', { count: activeIpData.active_ips.length })}
            </div>
            {activeIpData.active_ips.length === 0 ? (
              <EmptyHint
                title={t('暂无在线客户端连接')}
                description={t('当用户设备通过代理节点产生连接后，节点 Agent 会实时上报客户端 IP')}
                className="border-0 bg-transparent py-8"
              />
            ) : (
              <div className="divide-y divide-divider/60 rounded-lg border border-divider text-xs">
                {activeIpData.active_ips.map((row, idx) => {
                  const isBlocked = activeIpData.blocked_ips.includes(row.ip);
                  return (
                    <div
                      key={`${row.node_id}-${row.ip}-${idx}`}
                      className="flex items-center justify-between gap-3 px-3.5 py-2.5"
                    >
                      <div className="flex items-center gap-2 min-w-0">
                        <Chip size="sm" color={isBlocked ? 'danger' : 'success'}>
                          {row.node_name}
                        </Chip>
                        <span className="font-mono font-medium text-foreground">
                          {row.ip}
                        </span>
                      </div>
                      <Button
                        size="xs"
                        variant={isBlocked ? 'outline' : 'danger'}
                        onClick={() => toggleBlockIp(row.ip, !isBlocked)}
                      >
                        <ShieldBan className="h-3 w-3" />
                        <span>{isBlocked ? t('解封') : t('封禁')}</span>
                      </Button>
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {activeIpData.blocked_ips.length > 0 && (
            <div className="space-y-2 border-t border-divider/60 pt-3">
              <div className="text-xs font-medium text-danger">
                {t('已封禁 IP 列表 ({count})', { count: activeIpData.blocked_ips.length })}
              </div>
              <div className="flex flex-wrap gap-1.5">
                {activeIpData.blocked_ips.map((ip) => (
                  <div
                    key={ip}
                    className="inline-flex items-center gap-1.5 rounded-md border border-danger/30 bg-danger/10 px-2.5 py-1 text-xs font-mono text-danger"
                  >
                    <span>{ip}</span>
                    <button
                      type="button"
                      onClick={() => toggleBlockIp(ip, false)}
                      className="underline cursor-pointer"
                    >
                      {t('解除')}
                    </button>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      </Drawer>

      {/* Admin Offline / QR / JSON / YAML Share Modal */}
      <Modal
        open={!!shareUser}
        onClose={() => setShareUser(null)}
        maxWidth="max-w-3xl"
        title={t('分享订阅 · {name}', { name: shareUser?.username || '' })}
        description={t('支持线下扫码、客户端专用链接、一键导入以及 JSON / YAML / Conf 离线配置导出')}
        footer={
          <Button variant="outline" onClick={() => setShareUser(null)}>
            {t('关闭')}
          </Button>
        }
      >
        {shareUser && (() => {
          const baseSubUrl = userSubUrl(shareUser);
          const effectiveRemark = shareSubTitle || shareUser.username;
          const clientLinks = [
            { k: 'portal', label: t('通用订阅页'), url: baseSubUrl },
            { k: 'mihomo', label: 'Mihomo / Clash', url: `${baseSubUrl}?client=mihomo` },
            { k: 'sing-box', label: 'sing-box (JSON)', url: `${baseSubUrl}?client=sing-box` },
            { k: 'surge', label: 'Surge', url: `${baseSubUrl}?client=surge` },
            { k: 'surfboard', label: 'Surfboard', url: `${baseSubUrl}?client=surfboard` },
            { k: 'loon', label: 'Loon', url: `${baseSubUrl}?client=loon` },
            { k: 'quanx', label: 'Quantumult X', url: `${baseSubUrl}?client=quanx` },
            { k: 'stash', label: 'Stash', url: `${baseSubUrl}?client=stash` },
            { k: 'egern', label: 'Egern', url: `${baseSubUrl}?client=egern` },
            { k: 'base64', label: 'Base64', url: `${baseSubUrl}?client=base64` },
          ];
          const qrValue = shareQrTarget.value || baseSubUrl;

          return (
            <div className="space-y-5">
              {/* Top: QR Code + Links */}
              <div className="grid gap-4 sm:grid-cols-[180px_1fr]">
                <div className="flex flex-col items-center justify-center rounded-xl border border-divider bg-white p-3">
                  <QRCodeSVG value={qrValue} size={144} />
                  <span className="mt-2 text-center text-[11px] font-medium text-zinc-700">
                    {shareQrTarget.label}
                  </span>
                </div>

                <div className="space-y-3 min-w-0">
                  <div>
                    <div className="mb-1.5 text-xs font-medium text-default-600">
                      {t('复制专用链接 / 切换二维码内容')}
                    </div>
                    <div className="flex flex-wrap gap-1.5">
                      {clientLinks.map((item) => (
                        <div
                          key={item.k}
                          className="inline-flex items-center rounded-md border border-divider bg-content1 overflow-hidden"
                        >
                          <button
                            type="button"
                            onClick={async () => {
                              if (await copyText(item.url)) {
                                toast.success(t('已复制 {label} 链接', { label: item.label }));
                              }
                            }}
                            className="px-2 py-1 text-xs font-medium text-foreground hover:bg-default-100 cursor-pointer"
                            title={t('复制链接')}
                          >
                            {item.label}
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              setShareQrTarget({ label: item.label, value: item.url })
                            }
                            className={cn(
                              'border-l border-divider px-1.5 py-1 text-default-500 hover:bg-default-100 cursor-pointer',
                              shareQrTarget.value === item.url &&
                                'bg-primary/10 text-primary'
                            )}
                            title={t('生成该链接的二维码')}
                          >
                            <QrCode className="h-3 w-3" />
                          </button>
                        </div>
                      ))}
                    </div>
                  </div>

                  <div>
                    <div className="mb-1.5 text-xs font-medium text-default-600">
                      {t('本机一键拉起客户端')}
                    </div>
                    <div className="flex flex-wrap gap-1.5">
                      <a
                        href={`clash://install-config?url=${encodeURIComponent(`${baseSubUrl}?client=mihomo`)}`}
                        className="inline-flex h-7 items-center gap-1 rounded-md border border-divider bg-content1 px-2.5 text-xs font-medium hover:bg-default-100"
                      >
                        <ExternalLink className="h-3 w-3 text-default-400" />
                        <span>Clash / Mihomo</span>
                      </a>
                      <a
                        href={`sing-box://import-remote-profile?url=${encodeURIComponent(`${baseSubUrl}?client=sing-box`)}#${encodeURIComponent(effectiveRemark)}`}
                        className="inline-flex h-7 items-center gap-1 rounded-md border border-divider bg-content1 px-2.5 text-xs font-medium hover:bg-default-100"
                      >
                        <ExternalLink className="h-3 w-3 text-default-400" />
                        <span>sing-box</span>
                      </a>
                      <a
                        href={`shadowrocket://add/sub://${btoa(unescape(encodeURIComponent(`${baseSubUrl}?client=base64`)))}?remark=${encodeURIComponent(effectiveRemark)}`}
                        className="inline-flex h-7 items-center gap-1 rounded-md border border-divider bg-content1 px-2.5 text-xs font-medium hover:bg-default-100"
                      >
                        <ExternalLink className="h-3 w-3 text-default-400" />
                        <span>Shadowrocket</span>
                      </a>
                      <a
                        href={`loon://import?sub=${encodeURIComponent(`${baseSubUrl}?client=loon`)}`}
                        className="inline-flex h-7 items-center gap-1 rounded-md border border-divider bg-content1 px-2.5 text-xs font-medium hover:bg-default-100"
                      >
                        <ExternalLink className="h-3 w-3 text-default-400" />
                        <span>Loon</span>
                      </a>
                    </div>
                  </div>
                </div>
              </div>

              {/* Middle: Offline Config Export (JSON / YAML / Conf / Base64) */}
              <div className="space-y-2 border-t border-divider/60 pt-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2 text-xs font-medium text-foreground">
                    <FileCode className="h-3.5 w-3.5 text-primary" />
                    <span>{t('离线配置导出（{count} 个节点）', { count: sharePreview.nodeCount })}</span>
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <Select
                      value={shareClient}
                      onChange={(e) => {
                        const next = e.target.value;
                        setShareClient(next);
                        loadSharePreview(shareUser.id, next);
                      }}
                      className="h-8 w-40 text-xs"
                    >
                      <option value="sing-box">sing-box (JSON)</option>
                      <option value="mihomo">Mihomo / Clash (YAML)</option>
                      <option value="surge">Surge (Conf)</option>
                      <option value="surfboard">Surfboard (Conf)</option>
                      <option value="loon">Loon (Conf)</option>
                      <option value="quanx">Quantumult X</option>
                      <option value="base64">{t('Base64 节点列表')}</option>
                    </Select>
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={sharePreview.loading || !sharePreview.content}
                      onClick={async () => {
                        if (await copyText(sharePreview.content)) {
                          toast.success(t('已复制 {client} 配置全文', { client: shareClient }));
                        }
                      }}
                    >
                      <Copy className="h-3.5 w-3.5" />
                      <span>{t('复制配置')}</span>
                    </Button>
                    <Button
                      size="sm"
                      variant="primary"
                      disabled={sharePreview.loading || !sharePreview.content}
                      onClick={() =>
                        downloadShareConfig(
                          shareUser.username,
                          shareClient,
                          sharePreview.content
                        )
                      }
                    >
                      <Download className="h-3.5 w-3.5" />
                      <span>{t('下载文件')}</span>
                    </Button>
                  </div>
                </div>
                <pre className="max-h-48 overflow-auto rounded-lg border border-divider bg-default-50/70 p-3 font-mono text-[11px] leading-relaxed text-foreground">
                  {sharePreview.loading
                    ? t('正在生成配置...')
                    : sharePreview.content || t('暂无可用配置内容')}
                </pre>
              </div>

              {/* Bottom: Single Node URIs & QR */}
              <div className="space-y-2 border-t border-divider/60 pt-4">
                <div className="text-xs font-medium text-foreground">
                  {t('单节点分享（{count} 个）', { count: shareNodes.length })}
                </div>
                {shareNodesLoading ? (
                  <div className="text-xs text-default-400">{t('正在加载节点...')}</div>
                ) : shareNodes.length === 0 ? (
                  <div className="text-xs text-default-400">{t('当前用户暂无分配可用节点')}</div>
                ) : (
                  <div className="max-h-44 divide-y divide-divider/60 overflow-y-auto rounded-lg border border-divider">
                    {shareNodes.map((n, idx) => (
                      <div
                        key={idx}
                        className="flex items-center justify-between gap-2 px-3 py-2 text-xs"
                      >
                        <div className="flex items-center gap-2 min-w-0">
                          <Chip size="sm" color="default">
                            {String(n.protocol || '').toUpperCase()}
                          </Chip>
                          <span className="truncate font-medium text-foreground">
                            {n.name}
                          </span>
                        </div>
                        <div className="flex shrink-0 items-center gap-1">
                          <Button
                            size="xs"
                            variant="ghost"
                            onClick={() =>
                              setShareQrTarget({
                                label: t('节点: {name}', { name: n.name }),
                                value: n.uri,
                              })
                            }
                            title={t('生成单节点二维码')}
                          >
                            <QrCode className="h-3 w-3" />
                            <span>{t('二维码')}</span>
                          </Button>
                          <Button
                            size="xs"
                            variant="outline"
                            onClick={async () => {
                              if (await copyText(n.uri)) {
                                toast.success(t('已复制节点 {name}', { name: n.name }));
                              }
                            }}
                          >
                            <Copy className="h-3 w-3" />
                            <span>{t('复制 URI')}</span>
                          </Button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          );
        })()}
      </Modal>
    </PageShell>
  );
}
