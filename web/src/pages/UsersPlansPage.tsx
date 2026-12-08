import React, { useEffect, useMemo, useState } from 'react';
import {
  Activity,
  Clock,
  Copy,
  KeyRound,
  Layers,
  Pencil,
  Pin,
  Plus,
  RotateCcw,
  ShieldBan,
  Sliders,
  Trash2,
  Users,
  Wifi,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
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
} from '../components/page-kit';

export function UsersPlansPage() {
  const [tab, setTab] = useState<'users' | 'plans'>('users');
  const [search, setSearch] = useState('');
  const [groupFilter, setGroupFilter] = useState('all');
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [users, setUsers] = useState<any[]>([]);
  const [plans, setPlans] = useState<any[]>([]);
  const [templates, setTemplates] = useState<any[]>([]);
  const [extSources, setExtSources] = useState<any[]>([]);
  const [inbounds, setInbounds] = useState<any[]>([]);

  const [pullLogUser, setPullLogUser] = useState<any>(null);
  const [pullLogs, setPullLogs] = useState<any[]>([]);
  const [activeIpUser, setActiveIpUser] = useState<any>(null);
  const [activeIpData, setActiveIpData] = useState<{
    active_ips: any[];
    blocked_ips: string[];
  }>({ active_ips: [], blocked_ips: [] });

  const [subCfgUser, setSubCfgUser] = useState<any>(null);
  const [subCfgForm, setSubCfgForm] = useState<{
    external_source_ids: string[];
    hidden_inbound_ids: string[];
    sub_template_id: string;
    sub_group: string;
    sub_tags_str: string;
    sub_pinned: boolean;
    max_pull_ips: number;
    forward_limit_gb: string;
    max_forward_rules: number;
    sub_alias: string;
    speed_limit_mbps: number;
  }>({
    external_source_ids: [],
    hidden_inbound_ids: [],
    sub_template_id: '',
    sub_group: '',
    sub_tags_str: '',
    sub_pinned: false,
    max_pull_ips: 0,
    forward_limit_gb: '',
    max_forward_rules: 5,
    sub_alias: '',
    speed_limit_mbps: 0,
  });

  const [showUser, setShowUser] = useState(false);
  const [uForm, setUForm] = useState({
    username: '',
    password: '',
    plan_id: 'plan-friends-default',
    traffic_gb: '',
    days: 30,
    max_concurrent_ips: '',
    max_pull_ips: 0,
    forward_limit_gb: '',
    max_forward_rules: 5,
    sub_group: '',
    sub_tags_str: '',
    sub_alias: '',
    speed_limit_mbps: 0,
    sub_enabled: true,
    notes: '',
  });

  const [showPlan, setShowPlan] = useState(false);
  const [pForm, setPForm] = useState({
    id: '',
    name: '',
    traffic_gb: 200,
    reset_day: 1,
    max_concurrent_ips: 5,
    allowed_tags: '',
    allowed_inbound_ids: [] as string[],
    default_template_id: 'sub-tpl-mihomo-default',
  });

  async function load() {
    const [uRes, pRes, tRes, eRes, iRes] = await Promise.all([
      apiFetch<{ items: any[] }>('/users'),
      apiFetch<{ items: any[] }>('/plans'),
      apiFetch<{ items: any[] }>('/sub-templates'),
      apiFetch<{ items: any[] }>('/external-sources'),
      apiFetch<{ items: any[] }>('/inbounds'),
    ]);
    setUsers(uRes.items || []);
    setPlans(pRes.items || []);
    setTemplates(tRes.items || []);
    setExtSources(eRes.items || []);
    setInbounds(iRes.items || []);
  }

  useEffect(() => {
    load();
  }, []);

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
      toast.success(block ? `已封禁 IP ${ip}` : `已解封 IP ${ip}`);
      load();
    } catch (err: any) {
      toast.error(err.message || '操作失败');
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
        sub_tags_str: (u.sub_tags || []).join(', '),
        sub_pinned: Boolean(u.sub_pinned),
        max_pull_ips: u.max_pull_ips ?? 0,
        forward_limit_gb: u.forward_limit_bytes
          ? String(Math.round(u.forward_limit_bytes / (1024 * 1024 * 1024)))
          : '',
        max_forward_rules: u.max_forward_rules ?? 5,
        sub_alias: u.sub_alias || '',
        speed_limit_mbps: u.speed_limit_mbps ?? 0,
      });
      setSubCfgUser(u);
    } catch (err: any) {
      toast.error(err.message || '加载用户配置失败');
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
          }),
        }),
        apiFetch(`/users/${subCfgUser.id}/sub-meta`, {
          method: 'PUT',
          body: JSON.stringify({
            sub_group: subCfgForm.sub_group,
            sub_tags: subCfgForm.sub_tags_str
              .split(',')
              .map((s) => s.trim())
              .filter(Boolean),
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
            plan_id: subCfgUser.plan_id,
            sub_enabled: subCfgUser.sub_enabled,
            sub_open_until: subCfgUser.sub_open_until,
            traffic_limit_bytes: subCfgUser.traffic_limit_bytes,
            expires_at: subCfgUser.expires_at,
            max_concurrent_ips: subCfgUser.max_concurrent_ips,
            status: subCfgUser.status,
            notes: subCfgUser.notes,
            sub_alias: subCfgForm.sub_alias,
            speed_limit_mbps: Number(subCfgForm.speed_limit_mbps || 0),
          }),
        }),
      ]);
      setSubCfgUser(null);
      toast.success('混编与配额微调已保存');
      load();
    } catch (err: any) {
      toast.error(err.message || '保存失败');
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
          sub_tags: uForm.sub_tags_str
            .split(',')
            .map((s) => s.trim())
            .filter(Boolean),
          sub_alias: uForm.sub_alias || undefined,
          speed_limit_mbps: Number(uForm.speed_limit_mbps || 0),
          notes: uForm.notes,
        }),
      });
      setShowUser(false);
      setUForm({ ...uForm, username: '', password: '', notes: '' });
      toast.success('账号已创建并同步全网节点');
      await load();
    } catch (err: any) {
      toast.error(err.message || '创建失败');
    }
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
          allowed_tags: pForm.allowed_tags
            .split(',')
            .map((s) => s.trim())
            .filter(Boolean),
          allowed_inbound_ids: pForm.allowed_inbound_ids,
          default_template_id: pForm.default_template_id || null,
        }),
      });
      setShowPlan(false);
      toast.success(pForm.id ? '套餐规则已更新' : '套餐规则已保存');
      await load();
    } catch (err: any) {
      toast.error(err.message || '保存套餐失败');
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
    toast.success(u.sub_enabled ? '已锁定该账号订阅拉取' : '已解锁订阅常开');
    await load();
  }

  async function open10Mins(u: any) {
    await apiFetch(`/users/${u.id}/timed-sub`, {
      method: 'POST',
      body: JSON.stringify({ minutes: 10 }),
    });
    toast.success('已临时开放订阅 10 分钟');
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
      toast.success(`批量操作已生效 (${res.affected} 个账号)`);
      setSelectedIds([]);
      load();
    } catch (err: any) {
      toast.error(err.message || '批量操作失败');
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
        title="车友与套餐"
        subtitle="支持成员登录门户、订阅分组/置顶/克隆、24h 拉取 IP 上限审计与批量续期管理"
      />

      <PageTabs
        active={tab}
        onChange={setTab}
        items={[
          {
            id: 'users',
            label: '成员账号',
            count: users.length,
            icon: <Users className="h-3.5 w-3.5" />,
          },
          {
            id: 'plans',
            label: '套餐规则',
            count: plans.length,
            icon: <Layers className="h-3.5 w-3.5" />,
          },
        ]}
      />

      <PageToolbar
        search={search}
        onSearchChange={setSearch}
        searchPlaceholder={
          tab === 'users' ? '搜索用户名、标签或备注...' : '搜索套餐名或标签...'
        }
        left={
          tab === 'users' &&
          groupsList.length > 0 && (
            <FilterPills
              active={groupFilter}
              onChange={setGroupFilter}
              items={[
                { id: 'all', label: '全部分组', count: users.length },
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
            <Button size="sm" onClick={() => setShowUser(true)}>
              <Plus className="h-3.5 w-3.5" />
              <span>新增车友</span>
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
                  allowed_tags: '',
                  allowed_inbound_ids: [],
                  default_template_id:
                    templates[0]?.id || 'sub-tpl-mihomo-default',
                });
                setShowPlan(true);
              }}
            >
              <Plus className="h-3.5 w-3.5" />
              <span>新增套餐</span>
            </Button>
          )
        }
      />

      {tab === 'users' && selectedIds.length > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-divider bg-content1 px-4 py-2.5 text-xs shadow-sm">
          <span className="font-medium text-foreground">
            已选中 {selectedIds.length} 个成员账号
          </span>
          <div className="flex flex-wrap items-center gap-1.5">
            <Button size="xs" variant="outline" onClick={() => runBatch('enable')}>
              启用
            </Button>
            <Button size="xs" variant="outline" onClick={() => runBatch('disable')}>
              禁用
            </Button>
            <Button
              size="xs"
              variant="outline"
              onClick={() => runBatch('renew_days', 30)}
            >
              续期 30 天
            </Button>
            <Button
              size="xs"
              variant="outline"
              onClick={() => runBatch('reset_traffic')}
            >
              清零流量
            </Button>
            <Button
              size="xs"
              variant="outline"
              onClick={() => {
                const g = prompt('输入要批量设置的分组成员名称（留空则清除分组）：');
                if (g !== null) runBatch('set_group', g);
              }}
            >
              设分组
            </Button>
            <Button
              size="xs"
              variant="ghost"
              onClick={() => setSelectedIds([])}
            >
              取消选择
            </Button>
          </div>
        </div>
      )}

      {tab === 'users' &&
        (filteredUsers.length === 0 ? (
          <EmptyHint
            icon={<Users className="h-4 w-4" />}
            title="暂无成员账号"
            description="点击右上角「新增车友」生成独立身份凭证与专属自助订阅页"
          />
        ) : (
          <div className="grid gap-4 md:grid-cols-2">
            {filteredUsers.map((u) => {
              const p = planById(u.plan_id);
              const limit =
                u.traffic_limit_bytes ?? p?.traffic_limit_bytes ?? 0;
              const used =
                (u.traffic_used_up || 0) + (u.traffic_used_down || 0);
              const subUrl = `${window.location.origin}/s/${u.sub_token}`;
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
                          <div className="mt-1 text-xs text-default-500">
                            套餐：{p?.name || '自定义'} · 到期：
                            {formatDateShort(u.expires_at)}
                            {u.max_pull_ips > 0
                              ? ` · 24h拉取≤${u.max_pull_ips}IP`
                              : ''}
                          </div>
                        </div>
                      </div>

                      <div className="flex shrink-0 items-center gap-1">
                        <Button
                          size="xs"
                          variant="ghost"
                          onClick={() => openActiveIps(u)}
                          title="实时在线 IP 与封禁管理"
                        >
                          <Wifi className="h-3.5 w-3.5" />
                        </Button>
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
                          title={u.sub_pinned ? '取消置顶' : '置顶'}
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
                          title="24h 订阅拉取 IP 审计"
                        >
                          <Activity className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          size="xs"
                          variant="ghost"
                          onClick={() => openSubConfig(u)}
                          title="混编、分组与配额微调"
                        >
                          <Sliders className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          size="xs"
                          variant="outline"
                          onClick={async () => {
                            if (await copyText(subUrl)) {
                              toast.success(`已复制 ${u.username} 的订阅页链接`);
                            }
                          }}
                        >
                          <Copy className="h-3 w-3" />
                          <span>订阅</span>
                        </Button>
                      </div>
                    </div>

                    <div className="space-y-1.5">
                      <div className="flex justify-between font-mono text-[11px] tabular-nums text-default-500">
                        <span>已用 {formatBytes(used)}</span>
                        <span>
                          上限 {limit > 0 ? formatBytes(limit) : '不限'}
                        </span>
                      </div>
                      {limit > 0 && <ProgressBar value={used} max={limit} />}
                    </div>

                    <div className="flex flex-wrap items-center justify-between gap-2 border-t border-divider/60 pt-3">
                      <Chip
                        color={
                          u.sub_enabled || timedOpen ? 'success' : 'warning'
                        }
                        size="sm"
                      >
                        {u.sub_enabled
                          ? '订阅常开'
                          : timedOpen
                          ? `限时开至 ${formatTime(u.sub_open_until)}`
                          : '订阅已锁'}
                      </Chip>

                      <div className="flex flex-wrap items-center gap-1">
                        <Button
                          size="xs"
                          variant="ghost"
                          onClick={() => toggleSubLock(u)}
                        >
                          {u.sub_enabled ? '锁定' : '解锁'}
                        </Button>
                        {!u.sub_enabled && (
                          <Button
                            size="xs"
                            variant="outline"
                            onClick={() => open10Mins(u)}
                          >
                            <Clock className="h-3 w-3" />
                            <span>开10分钟</span>
                          </Button>
                        )}
                        <Button
                          size="xs"
                          variant="ghost"
                          title="一键克隆成员配置"
                          onClick={async () => {
                            await apiFetch(`/users/${u.id}/clone`, {
                              method: 'POST',
                            });
                            toast.success('已克隆成员账号');
                            load();
                          }}
                        >
                          <Copy className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          size="xs"
                          variant="ghost"
                          title="清零流量"
                          onClick={async () => {
                            await apiFetch(`/users/${u.id}/reset-traffic`, {
                              method: 'POST',
                            });
                            toast.success('已清零流量统计');
                            load();
                          }}
                        >
                          <RotateCcw className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          size="xs"
                          variant="ghost"
                          title="全网吊销并重置凭据"
                          onClick={async () => {
                            if (
                              !confirm(
                                '确认重置该用户的 UUID/密码和订阅 Token？旧订阅将立即失效。'
                              )
                            )
                              return;
                            await apiFetch(`/users/${u.id}/reset-creds`, {
                              method: 'POST',
                            });
                            toast.success('凭证已全网重置');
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
                              if (!confirm(`确认删除 ${u.username}？`)) return;
                              await apiFetch(`/users/${u.id}`, {
                                method: 'DELETE',
                              });
                              toast.success('账号已删除');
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
            title="暂无套餐规则"
            description="创建套餐以统一限制月流量配额、并发 IP 数和可访问节点标签"
          />
        ) : (
          <div className="grid gap-4 md:grid-cols-2">
            {filteredPlans.map((p) => (
              <BentoCard
                key={p.id}
                title={p.name}
                subtitle={`月配额：${
                  p.traffic_limit_bytes > 0
                    ? formatBytes(p.traffic_limit_bytes)
                    : '不限'
                }`}
                action={
                  <div className="flex items-center gap-1">
                    <Button
                      size="xs"
                      variant="ghost"
                      title="编辑套餐"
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
                          allowed_tags: (p.allowed_tags || []).join(', '),
                          allowed_inbound_ids: p.allowed_inbound_ids || [],
                          default_template_id:
                            p.default_template_id ||
                            templates[0]?.id ||
                            'sub-tpl-mihomo-default',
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
                        toast.success('套餐已删除');
                        load();
                      }}
                    >
                      删除
                    </Button>
                  </div>
                }
              >
                <div className="grid grid-cols-3 gap-2 text-xs">
                  <div className="rounded-lg border border-divider/60 bg-default-50/40 p-2.5">
                    <div className="text-[11px] text-default-500">自动重置日</div>
                    <div className="mt-0.5 font-medium text-foreground">
                      {p.reset_day ? `每月 ${p.reset_day} 日` : '不自动重置'}
                    </div>
                  </div>
                  <div className="rounded-lg border border-divider/60 bg-default-50/40 p-2.5">
                    <div className="text-[11px] text-default-500">并发 IP 上限</div>
                    <div className="mt-0.5 font-mono font-medium text-foreground">
                      {p.max_concurrent_ips || '不限'}
                    </div>
                  </div>
                  <div className="rounded-lg border border-divider/60 bg-default-50/40 p-2.5">
                    <div className="text-[11px] text-default-500">允许范围</div>
                    <div className="mt-0.5 truncate font-medium text-foreground">
                      {p.allowed_tags.length || (p.allowed_inbound_ids || []).length
                        ? [
                            ...(p.allowed_tags || []),
                            ...((p.allowed_inbound_ids || []).length
                              ? [`${p.allowed_inbound_ids.length} 个入站`]
                              : []),
                          ].join(', ')
                        : '全部节点'}
                    </div>
                  </div>
                </div>
              </BentoCard>
            ))}
          </div>
        ))}

      {/* Create User Modal */}
      <Modal
        open={showUser}
        onClose={() => setShowUser(false)}
        title="新增朋友账号"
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
              取消
            </Button>
            <Button type="submit">创建账号并同步全网节点</Button>
          </>
        }
      >
        <div className="grid grid-cols-3 gap-3">
          <Input
            label="昵称 / 用户名"
            placeholder="zhangsan"
            value={uForm.username}
            onChange={(e) => setUForm({ ...uForm, username: e.target.value })}
            required
          />
          <Input
            label="门户登录密码（可选 ≥6位）"
            type="password"
            placeholder="不填则仅免登录链接访问"
            value={uForm.password}
            onChange={(e) => setUForm({ ...uForm, password: e.target.value })}
          />
          <Select
            label="绑定套餐"
            value={uForm.plan_id}
            onChange={(e) => setUForm({ ...uForm, plan_id: e.target.value })}
          >
            <option value="">不绑套餐（全节点）</option>
            {plans.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </Select>
        </div>
        <div className="grid grid-cols-3 gap-3">
          <Input
            label="代理配额 GB (留空继承)"
            type="number"
            value={uForm.traffic_gb}
            onChange={(e) =>
              setUForm({ ...uForm, traffic_gb: e.target.value })
            }
          />
          <Input
            label="有效天数 (0=永久)"
            type="number"
            value={uForm.days}
            onChange={(e) =>
              setUForm({ ...uForm, days: Number(e.target.value) })
            }
          />
          <Input
            label="节点并发 IP 上限"
            type="number"
            value={uForm.max_concurrent_ips}
            onChange={(e) =>
              setUForm({ ...uForm, max_concurrent_ips: e.target.value })
            }
          />
        </div>
        <div className="grid grid-cols-3 gap-3">
          <Input
            label="独立中转配额 GB (可选)"
            type="number"
            value={uForm.forward_limit_gb}
            onChange={(e) =>
              setUForm({ ...uForm, forward_limit_gb: e.target.value })
            }
          />
          <Input
            label="个人最大转发规则数"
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
            label="24h 拉取订阅 IP 上限 (0=不限)"
            type="number"
            value={uForm.max_pull_ips}
            onChange={(e) =>
              setUForm({ ...uForm, max_pull_ips: Number(e.target.value) })
            }
          />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <Input
            label="订阅分组名称（可选）"
            placeholder="家人 / 专线车队"
            value={uForm.sub_group}
            onChange={(e) => setUForm({ ...uForm, sub_group: e.target.value })}
          />
          <Input
            label="自定义标签（逗号分隔）"
            value={uForm.sub_tags_str}
            onChange={(e) =>
              setUForm({ ...uForm, sub_tags_str: e.target.value })
            }
          />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <Input
            label="订阅短链别名（可选，如 /s/alice）"
            placeholder="alice"
            value={uForm.sub_alias}
            onChange={(e) => setUForm({ ...uForm, sub_alias: e.target.value })}
          />
          <Input
            label="限速标记 Mbps (0=不限，内核单户暂预留)"
            type="number"
            min={0}
            value={uForm.speed_limit_mbps}
            onChange={(e) =>
              setUForm({ ...uForm, speed_limit_mbps: Number(e.target.value) })
            }
          />
        </div>
        <Input
          label="备注"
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
          <span>创建后允许直接拉取订阅</span>
        </label>
      </Modal>

      {/* Create / Edit Plan Modal */}
      <Modal
        open={showPlan}
        onClose={() => setShowPlan(false)}
        title={pForm.id ? '编辑套餐规则' : '新增套餐模板'}
        onSubmit={savePlan}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowPlan(false)}
            >
              取消
            </Button>
            <Button type="submit">{pForm.id ? '保存修改' : '保存套餐'}</Button>
          </>
        }
      >
        <Input
          label="套餐名称"
          placeholder="VIP 专线车队"
          value={pForm.name}
          onChange={(e) => setPForm({ ...pForm, name: e.target.value })}
          required
        />
        <div className="grid grid-cols-3 gap-3">
          <Input
            label="月流量上限 GB (0=不限)"
            type="number"
            value={pForm.traffic_gb}
            onChange={(e) =>
              setPForm({ ...pForm, traffic_gb: Number(e.target.value) })
            }
          />
          <Input
            label="重置日 (1-28, 0=不重置)"
            type="number"
            value={pForm.reset_day}
            onChange={(e) =>
              setPForm({ ...pForm, reset_day: Number(e.target.value) })
            }
          />
          <Input
            label="并发 IP 数 (0=不限)"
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
        <Input
          label="允许访问的节点 Tags（逗号分隔，留空表示全部）"
          placeholder="hk, direct"
          value={pForm.allowed_tags}
          onChange={(e) =>
            setPForm({ ...pForm, allowed_tags: e.target.value })
          }
        />
        {inbounds.length > 0 && (
          <div className="space-y-1.5">
            <span className="block text-xs font-medium text-default-600">
              允许访问的指定入站（可选，全部不选且 Tags 为空时默认全部）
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
          label="默认订阅模板"
          value={pForm.default_template_id}
          onChange={(e) =>
            setPForm({ ...pForm, default_template_id: e.target.value })
          }
        >
          <option value="">不指定</option>
          {templates.map((t) => (
            <option key={t.id} value={t.id}>
              {t.name} ({t.target_client})
            </option>
          ))}
        </Select>
      </Modal>

      {/* Per-user Sub Config & Quota Meta Modal */}
      <Modal
        open={!!subCfgUser}
        onClose={() => setSubCfgUser(null)}
        title={subCfgUser ? `混编与配额微调 · ${subCfgUser.username}` : ''}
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
              取消
            </Button>
            <Button type="submit">保存微调</Button>
          </>
        }
      >
        <div className="grid grid-cols-2 gap-3">
          <Select
            label="专属订阅模板（留空继承套餐）"
            value={subCfgForm.sub_template_id}
            onChange={(e) =>
              setSubCfgForm({ ...subCfgForm, sub_template_id: e.target.value })
            }
          >
            <option value="">继承套餐 / 默认</option>
            {templates.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name} ({t.target_client})
              </option>
            ))}
          </Select>
          <Input
            label="分组名 (sub_group)"
            value={subCfgForm.sub_group}
            onChange={(e) =>
              setSubCfgForm({ ...subCfgForm, sub_group: e.target.value })
            }
          />
        </div>

        <div className="grid grid-cols-3 gap-3">
          <Input
            label="24h 拉取 IP 上限"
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
            label="独立中转配额 GB"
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
            label="个人最大转发规则数"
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
            label="订阅短链别名 (/s/别名)"
            placeholder="如 alice"
            value={subCfgForm.sub_alias}
            onChange={(e) =>
              setSubCfgForm({ ...subCfgForm, sub_alias: e.target.value })
            }
          />
          <Input
            label="限速标记 Mbps (0=不限，内核单户暂预留)"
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

        <Input
          label="标签 (逗号分隔)"
          value={subCfgForm.sub_tags_str}
          onChange={(e) =>
            setSubCfgForm({ ...subCfgForm, sub_tags_str: e.target.value })
          }
        />

        <div className="space-y-1.5">
          <span className="block text-xs font-medium text-default-600">
            绑定外部订阅源（不勾则默认全开放）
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
            隐藏特定入站节点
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
          pullLogUser ? `24 小时订阅拉取审计 · ${pullLogUser.username}` : ''
        }
        description="用于排查链接是否被多人倒卖或超出拉取 IP 上限"
      >
        {pullLogs.length === 0 ? (
          <EmptyHint
            title="最近 24 小时暂无拉取记录"
            description="客户端更新订阅或触发限流时会自动记录在此"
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
                      {l.allowed ? '放行' : '拦截'}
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
          activeIpUser ? `实时在线 IP 会话 · ${activeIpUser.username}` : ''
        }
        description="汇总当前所有在线节点上报的活跃连接来源 IP，支持一键封禁/踢出"
      >
        <div className="space-y-4">
          <div className="space-y-2">
            <div className="text-xs font-medium text-foreground">
              当前在线连接 ({activeIpData.active_ips.length})
            </div>
            {activeIpData.active_ips.length === 0 ? (
              <EmptyHint
                title="暂无在线客户端连接"
                description="当用户设备通过代理节点产生连接后，节点 Agent 会实时上报客户端 IP"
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
                        <span>{isBlocked ? '解封' : '封禁'}</span>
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
                已封禁 IP 列表 ({activeIpData.blocked_ips.length})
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
                      解除
                    </button>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      </Drawer>
    </PageShell>
  );
}
