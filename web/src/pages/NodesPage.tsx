import React, { useEffect, useMemo, useState } from 'react';
import {
  Activity,
  ArrowUpCircle,
  Check,
  Copy,
  FileText,
  KeyRound,
  Pencil,
  Plus,
  RefreshCw,
  RotateCw,
  Server,
  Terminal,
  Trash2,
  Wifi,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
import { copyText, formatBytes, formatTime } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { regionFlag, regionName } from '../lib/regions';
import { cn } from '../lib/utils';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import { Drawer, Modal } from '../components/ui/dialog';
import { Input, Select } from '../components/ui/input';
import { RegionSelect } from '../components/region-select';
import { TagMultiSelect } from '../components/tag-select';
import { toast } from '../components/ui/toast';
import {
  EmptyHint,
  FilterPills,
  ListGroup,
  ListRow,
  PageHeader,
  PageShell,
  PageToolbar,
  PaginationBar,
  ViewModeSwitch,
} from '../components/page-kit';

export function NodesPage() {
  const { t } = useI18n();
  const [items, setItems] = useState<any[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [probeNodes, setProbeNodes] = useState<any[]>([]);
  const [tagOptions, setTagOptions] = useState<any[]>([]);
  const [search, setSearch] = useState('');
  const [statusFilter, setStatusFilter] = useState<'all' | 'online' | 'offline'>('all');
  const [viewMode, setViewMode] = useState<'cards' | 'list'>('cards');
  const [showAdd, setShowAdd] = useState(false);
  const [editNode, setEditNode] = useState<any>(null);
  const [selected, setSelected] = useState<any>(null);
  const [installCmd, setInstallCmd] = useState('');
  const [copiedCmd, setCopiedCmd] = useState(false);
  const [logKernel, setLogKernel] = useState('sing-box');
  const [logText, setLogText] = useState('');
  const [opBusy, setOpBusy] = useState(false);
  const [sniRules, setSniRules] = useState<any[]>([]);
  const [latencyLogs, setLatencyLogs] = useState<any[]>([]);
  const [nodeActiveIps, setNodeActiveIps] = useState<any[]>([]);
  const [probeBusy, setProbeBusy] = useState(false);
  const [probeResult, setProbeResult] = useState<any>(null);
  const [showProbeSync, setShowProbeSync] = useState(false);
  const [probeSyncBusy, setProbeSyncBusy] = useState(false);
  const [probeSyncResult, setProbeSyncResult] = useState<any>(null);
  const [probeSyncForm, setProbeSyncForm] = useState({
    probe_url: '',
    password: '',
    auto_sync: false,
  });
  const [sniForm, setSniForm] = useState({
    id: '',
    listen_port: 443,
    sni_pattern: '*.example.com',
    target_host: '127.0.0.1',
    target_port: 8443,
    is_default: false,
  });

  function resetSniForm() {
    setSniForm({
      id: '',
      listen_port: 443,
      sni_pattern: '*.example.com',
      target_host: '127.0.0.1',
      target_port: 8443,
      is_default: false,
    });
  }

  function editSniRule(rule: any) {
    setSniForm({
      id: rule.id,
      listen_port: Number(rule.listen_port),
      sni_pattern: rule.sni_pattern || '',
      target_host: rule.target_host || '127.0.0.1',
      target_port: Number(rule.target_port),
      is_default: Boolean(rule.is_default),
    });
  }

  async function loadSniRules(nodeId: string) {
    try {
      const [sniRes, latRes, ipRes] = await Promise.all([
        apiFetch<{ items: any[] }>(`/sni-mux?node_id=${encodeURIComponent(nodeId)}`),
        apiFetch<{ items: any[] }>(`/nodes/${encodeURIComponent(nodeId)}/latency-logs`).catch(() => ({ items: [] })),
        apiFetch<{ items: any[] }>(`/nodes/${encodeURIComponent(nodeId)}/active-ips`).catch(() => ({ items: [] })),
      ]);
      setSniRules(sniRes.items || []);
      setLatencyLogs(latRes.items || []);
      setNodeActiveIps(ipRes.items || []);
    } catch {
      setSniRules([]);
    }
  }

  async function probeServicesNow(nodeId: string) {
    setProbeBusy(true);
    try {
      const res = await apiFetch<any>(`/nodes/${encodeURIComponent(nodeId)}/probe-services`, {
        method: 'POST',
      });
      setProbeResult(res);
      toast.success(t('可用性与自定义延迟探测完成'));
      loadSniRules(nodeId);
    } catch (err: any) {
      toast.error(err.message || t('探测失败'));
    } finally {
      setProbeBusy(false);
    }
  }

  useEffect(() => {
    if (selected?.node?.id) {
      setProbeResult(null);
      loadSniRules(selected.node.id);
    }
  }, [selected?.node?.id]);

  const [form, setForm] = useState({
    name: '',
    region_code: 'HK',
    flag_emoji: regionFlag('HK'),
    public_host: '',
    probe_token: '',
    tags: [] as string[],
    billing_cycle: 'monthly',
    price_cents: 500,
    currency: 'USD',
    traffic_limit_gb: 0,
    traffic_reset_day: 1,
  });

  async function load(targetPage = page, targetPageSize = pageSize, targetQ = search) {
    const qs = new URLSearchParams({
      page: String(targetPage),
      page_size: String(targetPageSize),
    });
    if (targetQ.trim()) qs.set('q', targetQ.trim());
    const [res, tagRes] = await Promise.all([
      apiFetch<{ items: any[]; total?: number; probe_nodes?: any[] }>(`/nodes?${qs.toString()}`),
      apiFetch<{ items: any[] }>('/tags').catch(() => ({ items: [] })),
    ]);
    setItems(res.items || []);
    setTotal(res.total ?? (res.items || []).length);
    setProbeNodes(Array.isArray(res.probe_nodes) ? res.probe_nodes : []);
    setTagOptions(tagRes.items || []);
    if (selected) {
      const updated = (res.items || []).find((x) => x.node.id === selected.node.id);
      if (updated) setSelected(updated);
    }
  }

  async function openProbeSyncModal() {
    setProbeSyncResult(null);
    setShowProbeSync(true);
    try {
      const s = await apiFetch<Record<string, any>>('/settings');
      setProbeSyncForm({
        probe_url: String(s.probe_sync_url || ''),
        password: String(s.probe_sync_password || ''),
        auto_sync: Boolean(s.probe_sync_auto),
      });
    } catch {
      // keep defaults
    }
  }

  async function handleProbeSync(e: React.FormEvent) {
    e.preventDefault();
    setProbeSyncBusy(true);
    try {
      const res = await apiFetch<any>('/nodes/sync-probe', {
        method: 'POST',
        body: JSON.stringify({
          probe_url: probeSyncForm.probe_url,
          password: probeSyncForm.password,
          auto_sync: probeSyncForm.auto_sync,
          save_settings: true,
        }),
      });
      setProbeSyncResult(res);
      toast.success(
        t('同步完成：共发现 {total} 个探针节点，新增 {created} 个，更新 {updated} 个', {
          total: res.total_probe_nodes ?? 0,
          created: res.created_count ?? 0,
          updated: res.updated_count ?? 0,
        })
      );
      await load();
    } catch (err: any) {
      toast.error(err.message || t('同步极简探针节点失败'));
    } finally {
      setProbeSyncBusy(false);
    }
  }

  useEffect(() => {
    load(page, pageSize, search);
  }, [page, pageSize, search]);

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    try {
      const res = await apiFetch('/nodes', {
        method: 'POST',
        body: JSON.stringify({
          ...form,
          probe_token: form.probe_token || null,
          tags: form.tags,
          traffic_limit_bytes: Math.round(Number(form.traffic_limit_gb || 0) * 1024 * 1024 * 1024),
          traffic_reset_day: Number(form.traffic_reset_day || 0) > 0 ? Number(form.traffic_reset_day) : null,
        }),
      });
      setInstallCmd(res.install_command || '');
      setShowAdd(false);
      toast.success(t('节点已创建，请复制非 root 安装指令'));
      await load();
    } catch (err: any) {
      toast.error(err.message || t('创建节点失败'));
    }
  }

  async function handleUpdate(e: React.FormEvent) {
    e.preventDefault();
    if (!editNode) return;
    try {
      await apiFetch(`/nodes/${editNode.id}`, {
        method: 'PUT',
        body: JSON.stringify({
          name: editNode.name,
          region_code: editNode.region_code,
          flag_emoji: editNode.flag_emoji,
          public_host: editNode.public_host,
          probe_node_id: editNode.probe_node_id || null,
          tags: Array.isArray(editNode.tags) ? editNode.tags : [],
          billing_cycle: editNode.billing_cycle || 'monthly',
          price_cents: Number(editNode.price_cents || 0),
          currency: editNode.currency || 'USD',
          traffic_limit_bytes: Math.round(Number(editNode.traffic_limit_gb || 0) * 1024 * 1024 * 1024),
          traffic_reset_day: Number(editNode.traffic_reset_day || 0) > 0 ? Number(editNode.traffic_reset_day) : null,
        }),
      });
      setEditNode(null);
      toast.success(t('节点信息已保存'));
      await load();
    } catch (err: any) {
      toast.error(err.message || t('更新失败'));
    }
  }

  async function handleSync(id: string) {
    try {
      await apiFetch(`/nodes/${id}/sync`, { method: 'POST' });
      toast.success(t('已触发配置同步'));
      await load();
    } catch (err: any) {
      toast.error(err.message || t('同步失败'));
    }
  }

  async function handleDelete(id: string) {
    if (!confirm(t('确认删除该节点及其下的入站/转发配置？'))) return;
    try {
      await apiFetch(`/nodes/${id}`, { method: 'DELETE' });
      setSelected(null);
      toast.success(t('节点已删除'));
      await load();
    } catch (err: any) {
      toast.error(err.message || t('删除失败'));
    }
  }

  async function handleRotateToken(id: string) {
    try {
      const res = await apiFetch<{
        agent_token: string;
        install_command?: string;
      }>(`/nodes/${id}/rotate-token`, { method: 'POST' });
      setInstallCmd(
        res.install_command ||
          t('新的 Agent Token（仅显示一次）：{token}', { token: res.agent_token })
      );
      toast.success(t('Agent Token 已轮换'));
    } catch (err: any) {
      toast.error(err.message || t('轮换失败'));
    }
  }

  async function toggleKernel(nodeId: string, k: any) {
    try {
      await apiFetch(`/nodes/${nodeId}/kernels`, {
        method: 'PUT',
        body: JSON.stringify({
          kernel_type: k.kernel_type,
          desired_version: k.desired_version,
          enabled: !k.enabled,
        }),
      });
      toast.success(
        k.enabled
          ? t('{kernel} 已停用，等待配置下发', { kernel: k.kernel_type })
          : t('{kernel} 已启用，等待配置下发', { kernel: k.kernel_type })
      );
      await load();
    } catch (err: any) {
      toast.error(err.message || t('切换内核失败'));
    }
  }

  async function runNodeOp(
    nodeId: string,
    op: string,
    params: Record<string, any> = {}
  ) {
    setOpBusy(true);
    try {
      const res = await apiFetch<{ ok: boolean; output: string }>(
        `/nodes/${nodeId}/op`,
        {
          method: 'POST',
          body: JSON.stringify({ op, params }),
        }
      );
      if (op === 'fetch_logs') {
        setLogText(res.output || '(empty log)');
      } else {
        setLogText(`[${op}] ${res.ok ? 'OK' : 'ERR'}: ${res.output}`);
        toast.info(res.ok ? t('指令已执行') : t('指令返回异常'));
        await load();
      }
    } catch (e: any) {
      setLogText(t('操作失败: {msg}', { msg: e.message }));
      toast.error(e.message || t('远程操作失败'));
    } finally {
      setOpBusy(false);
    }
  }

  const probeById = useMemo(() => {
    const map: Record<string, any> = {};
    for (const p of probeNodes) {
      if (p?.id !== undefined && p?.id !== null) {
        map[String(p.id)] = p;
      }
    }
    return map;
  }, [probeNodes]);

  const counts = useMemo(() => {
    const online = items.filter((i) => i.node.status === 'online').length;
    return { all: items.length, online, offline: items.length - online };
  }, [items]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return items.filter((item) => {
      const n = item.node;
      if (statusFilter === 'online' && n.status !== 'online') return false;
      if (statusFilter === 'offline' && n.status === 'online') return false;
      if (!q) return true;
      return (
        n.name?.toLowerCase().includes(q) ||
        n.public_host?.toLowerCase().includes(q) ||
        n.region_code?.toLowerCase().includes(q) ||
        regionName(n.region_code).toLowerCase().includes(q) ||
        (n.tags || []).some((t: string) => t.toLowerCase().includes(q))
      );
    });
  }, [items, search, statusFilter]);

  return (
    <PageShell>
      <PageHeader
        title={t('节点与探针')}
        subtitle={t('单一非 root Rust Agent 同时承载探针监控、多内核编排与端口转发')}
        count={items.length}
        actions={
          <div className="flex items-center gap-2">
            <Button variant="outline" size="sm" onClick={openProbeSyncModal}>
              <Activity className="h-3.5 w-3.5" />
              <span>{t('同步探针节点')}</span>
            </Button>
            <Button variant="outline" size="sm" onClick={() => load()}>
              <RefreshCw className="h-3.5 w-3.5" />
              <span>{t('刷新')}</span>
            </Button>
          </div>
        }
      />

      {installCmd && (
        <div className="rounded-xl border border-divider bg-content1 p-4 space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2 text-xs font-semibold text-foreground">
              <Terminal className="h-4 w-4 text-success" />
              <span>{t('节点安装指令 / 凭证（仅展示一次，请妥善保存）')}</span>
            </div>
            <div className="flex items-center gap-1.5">
              <Button
                size="xs"
                variant="default"
                onClick={async () => {
                  if (await copyText(installCmd)) {
                    setCopiedCmd(true);
                    toast.success(t('已复制到剪贴板'));
                    setTimeout(() => setCopiedCmd(false), 1800);
                  }
                }}
              >
                {copiedCmd ? (
                  <Check className="h-3.5 w-3.5" />
                ) : (
                  <Copy className="h-3.5 w-3.5" />
                )}
                <span>{copiedCmd ? t('已复制') : t('复制指令')}</span>
              </Button>
              <Button
                size="xs"
                variant="ghost"
                onClick={() => setInstallCmd('')}
              >
                {t('关闭')}
              </Button>
            </div>
          </div>
          <pre className="overflow-x-auto rounded-lg border border-divider/70 bg-background p-3 font-mono text-xs text-success-600 dark:text-success-400">
            {installCmd}
          </pre>
        </div>
      )}

      <PageToolbar
        search={search}
        onSearchChange={(val) => {
          setSearch(val);
          setPage(1);
        }}
        searchPlaceholder={t('搜索节点名、域名或标签...')}
        left={
          <FilterPills
            active={statusFilter}
            onChange={setStatusFilter}
            items={[
              { id: 'all', label: t('全部'), count: counts.all },
              { id: 'online', label: t('在线'), count: counts.online },
              { id: 'offline', label: t('离线'), count: counts.offline },
            ]}
          />
        }
        right={<ViewModeSwitch mode={viewMode} onChange={setViewMode} />}
        primaryAction={
          <Button size="sm" onClick={() => setShowAdd(true)}>
            <Plus className="h-3.5 w-3.5" />
            <span>{t('添加节点')}</span>
          </Button>
        }
      />

      {filtered.length === 0 ? (
        <EmptyHint
          icon={<Server className="h-4 w-4" />}
          title={items.length === 0 ? t('暂无节点') : t('没有匹配的节点')}
          description={
            items.length === 0
              ? t('点击右上角「添加节点」生成非 root 一键安装脚本')
              : t('请尝试修改搜索关键词或筛选条件')
          }
          action={
            items.length === 0 && (
              <Button size="sm" onClick={() => setShowAdd(true)}>
                <Plus className="h-3.5 w-3.5" />
                <span>{t('添加节点')}</span>
              </Button>
            )
          }
        />
      ) : viewMode === 'list' ? (
        <ListGroup title={t('节点列表')} count={filtered.length}>
          {filtered.map((item) => {
            const n = item.node;
            const online = n.status === 'online';
            const sys = item.live?.system_metrics;
            const memPct = sys?.mem_total_bytes
              ? Math.round((sys.mem_used_bytes / sys.mem_total_bytes) * 100)
              : null;
            const ipTotal = Object.values(item.live?.active_ips || {}).reduce(
              (acc: number, v: any) => acc + Number(v || 0),
              0
            );
            return (
              <ListRow
                key={n.id}
                status={n.last_error ? 'danger' : online ? 'success' : 'muted'}
                title={
                  <span>
                    {n.flag_emoji ? `${n.flag_emoji} ` : ''}
                    {n.name}
                  </span>
                }
                badges={
                  <>
                    <Chip color={online ? 'success' : 'default'} size="sm">
                      {online ? t('在线') : n.status}
                    </Chip>
                    {ipTotal > 0 && (
                      <Chip color="secondary" size="sm">
                        {ipTotal} IP
                      </Chip>
                    )}
                    {item.kernels
                      .filter((k: any) => k.enabled)
                      .map((k: any) => (
                        <Chip
                          key={k.kernel_type}
                          color={
                            k.running_status === 'running'
                              ? 'success'
                              : 'default'
                          }
                          size="sm"
                        >
                          {k.kernel_type}
                        </Chip>
                      ))}
                  </>
                }
                meta={
                  <>
                    <span className="font-mono">{n.public_host}</span>
                    {sys && (
                      <span className="font-mono">
                        CPU {sys.cpu_percent.toFixed(1)}% · MEM {memPct ?? 0}%
                      </span>
                    )}
                    {n.last_error && (
                      <span className="text-danger">{n.last_error}</span>
                    )}
                  </>
                }
                right={
                  <>
                    <Button
                      size="xs"
                      variant="ghost"
                      onClick={() =>
                        setEditNode({
                          ...n,
                          flag_emoji: regionFlag(n.region_code) || n.flag_emoji,
                          traffic_limit_gb:
                            n.traffic_limit_bytes > 0
                              ? Math.round((n.traffic_limit_bytes / (1024 * 1024 * 1024)) * 100) / 100
                              : 0,
                          traffic_reset_day: n.traffic_reset_day ?? 0,
                        })
                      }
                      title={t('编辑')}
                    >
                      <Pencil className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="xs"
                      variant="ghost"
                      onClick={() => handleSync(n.id)}
                    >
                      {t('同步')}
                    </Button>
                    <Button
                      size="xs"
                      variant="outline"
                      onClick={() => {
                        setLogText('');
                        setSelected(item);
                      }}
                    >
                      {t('详情')}
                    </Button>
                  </>
                }
              />
            );
          })}
        </ListGroup>
      ) : (
        <div className="grid gap-3.5 md:grid-cols-2 xl:grid-cols-3">
          {filtered.map((item) => {
            const n = item.node;
            const online = n.status === 'online';
            const pNode = n.probe_node_id ? probeById[String(n.probe_node_id)] : undefined;
            const pOnline = Boolean(pNode?.online);
            const sys = item.live?.system_metrics;
            const cpuPct = sys
              ? Math.min(100, sys.cpu_percent)
              : pNode?.metrics?.cpu !== undefined
              ? Math.min(100, Number(pNode.metrics.cpu))
              : 0;
            const hasCpu = Boolean(sys) || pNode?.metrics?.cpu !== undefined;
            const memPct = sys?.mem_total_bytes
              ? Math.round((sys.mem_used_bytes / sys.mem_total_bytes) * 100)
              : pNode?.mem_total && pNode?.metrics?.mem_used !== undefined
              ? Math.round((Number(pNode.metrics.mem_used) / Number(pNode.mem_total)) * 100)
              : 0;
            const hasMem =
              Boolean(sys?.mem_total_bytes) ||
              (Boolean(pNode?.mem_total) && pNode?.metrics?.mem_used !== undefined);
            const ipTotal = Object.values(item.live?.active_ips || {}).reduce(
              (acc: number, v: any) => acc + Number(v || 0),
              0
            );

            return (
              <div
                key={n.id}
                className="flex flex-col justify-between rounded-xl border border-divider/80 bg-content1 p-4 transition-colors hover:border-default-300"
              >
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        <span
                          className={cn(
                            'h-2 w-2 shrink-0 rounded-full',
                            n.last_error
                              ? 'bg-danger'
                              : online
                              ? 'bg-success'
                              : 'bg-default-300'
                          )}
                        />
                        {n.flag_emoji && (
                          <span className="text-sm">{n.flag_emoji}</span>
                        )}
                        <span className="truncate text-sm font-semibold text-foreground">
                          {n.name}
                        </span>
                      </div>
                      <div className="mt-0.5 truncate pl-4 font-mono text-[11px] text-default-400">
                        {n.public_host}
                      </div>
                    </div>

                    <div className="flex shrink-0 items-center gap-1">
                      {ipTotal > 0 && (
                        <Chip color="secondary" size="sm">
                          {ipTotal} IP
                        </Chip>
                      )}
                      {!online && pOnline && (
                        <Chip color="primary" size="sm">
                          {t('探针在线')}
                        </Chip>
                      )}
                      <Chip
                        color={
                          online
                            ? 'success'
                            : n.status === 'offline'
                            ? 'default'
                            : 'warning'
                        }
                        size="sm"
                      >
                        {online ? t('在线') : n.status}
                      </Chip>
                    </div>
                  </div>

                  {/* Thin resource meters (flyx-style) */}
                  <div className="mt-4 grid grid-cols-2 gap-3">
                    <div className="space-y-1">
                      <div className="flex items-center justify-between text-[11px] text-default-500">
                        <span>CPU</span>
                        <span className="font-mono tabular-nums text-foreground">
                          {hasCpu ? `${cpuPct.toFixed(1)}%` : '--'}
                        </span>
                      </div>
                      <div className="h-1 w-full overflow-hidden rounded-full bg-default-200 dark:bg-default-100">
                        <div
                          className="h-full rounded-full bg-foreground/70 transition-all"
                          style={{ width: `${hasCpu ? cpuPct : 0}%` }}
                        />
                      </div>
                    </div>

                    <div className="space-y-1">
                      <div className="flex items-center justify-between text-[11px] text-default-500">
                        <span>{t('内存')}</span>
                        <span className="font-mono tabular-nums text-foreground">
                          {hasMem ? `${memPct}%` : '--'}
                        </span>
                      </div>
                      <div className="h-1 w-full overflow-hidden rounded-full bg-default-200 dark:bg-default-100">
                        <div
                          className="h-full rounded-full bg-foreground/70 transition-all"
                          style={{ width: `${hasMem ? memPct : 0}%` }}
                        />
                      </div>
                    </div>
                  </div>

                  {n.traffic_limit_bytes > 0 && (() => {
                    const nodeUsed = (n.traffic_used_up || 0) + (n.traffic_used_down || 0);
                    const pct = Math.min(100, Math.round((nodeUsed / n.traffic_limit_bytes) * 100));
                    const capped = nodeUsed >= n.traffic_limit_bytes;
                    return (
                      <div className="mt-2.5 space-y-1">
                        <div className="flex items-center justify-between text-[11px] text-default-500">
                          <span>
                            {t('节点月流量')}
                            {capped ? ` (${t('已达上限')})` : ''}
                          </span>
                          <span className={cn('font-mono tabular-nums', capped ? 'text-danger font-medium' : 'text-foreground')}>
                            {formatBytes(nodeUsed)} / {formatBytes(n.traffic_limit_bytes)}
                          </span>
                        </div>
                        <div className="h-1 w-full overflow-hidden rounded-full bg-default-200 dark:bg-default-100">
                          <div
                            className={cn(
                              'h-full rounded-full transition-all',
                              capped ? 'bg-danger' : pct >= 85 ? 'bg-warning' : 'bg-primary'
                            )}
                            style={{ width: `${pct}%` }}
                          />
                        </div>
                      </div>
                    );
                  })()}

                  <div className="mt-3 flex flex-wrap gap-1.5">
                    {(n.tags || []).map((t: string) => (
                      <Chip key={t} color="default" size="sm">
                        #{t}
                      </Chip>
                    ))}
                    {item.kernels
                      .filter((k: any) => k.enabled)
                      .map((k: any) => (
                        <Chip
                          key={k.kernel_type}
                          color={
                            k.running_status === 'running'
                              ? 'success'
                              : 'warning'
                          }
                          size="sm"
                        >
                          {k.kernel_type} {k.active_version || k.desired_version}
                        </Chip>
                      ))}
                  </div>

                  {n.last_error && (
                    <div className="mt-3 rounded-lg border border-danger/25 bg-danger/10 px-2.5 py-1.5 text-[11px] text-danger-600 dark:text-danger-400">
                      {n.last_error}
                    </div>
                  )}
                </div>

                <div className="mt-4 flex items-center justify-between border-t border-divider/60 pt-3">
                  <span className="font-mono text-[11px] text-default-400">
                    {n.price_cents > 0
                      ? `${n.currency} ${(n.price_cents / 100).toFixed(2)}/${
                          n.billing_cycle
                        }`
                      : t('自用节点')}
                  </span>
                  <div className="flex items-center gap-1">
                    <Button
                      size="xs"
                      variant="ghost"
                      onClick={() =>
                        setEditNode({
                          ...n,
                          flag_emoji: regionFlag(n.region_code) || n.flag_emoji,
                          traffic_limit_gb:
                            n.traffic_limit_bytes > 0
                              ? Math.round((n.traffic_limit_bytes / (1024 * 1024 * 1024)) * 100) / 100
                              : 0,
                          traffic_reset_day: n.traffic_reset_day ?? 0,
                        })
                      }
                      title={t('编辑节点')}
                    >
                      <Pencil className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="xs"
                      variant="ghost"
                      onClick={() => handleSync(n.id)}
                    >
                      {t('同步')}
                    </Button>
                    <Button
                      size="xs"
                      variant="outline"
                      onClick={() => {
                        setLogText('');
                        setSelected(item);
                      }}
                    >
                      {t('详情')}
                    </Button>
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}

      <PaginationBar
        page={page}
        pageSize={pageSize}
        total={total}
        onPageChange={setPage}
        onPageSizeChange={(ps) => {
          setPageSize(ps);
          setPage(1);
        }}
      />

      {/* Add Node Modal */}
      <Modal
        open={showAdd}
        onClose={() => setShowAdd(false)}
        title={t('添加新节点')}
        description={t('生成非 root systemd 安装命令并自动关联探针')}
        onSubmit={handleCreate}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowAdd(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('创建并生成安装脚本')}</Button>
          </>
        }
      >
        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('节点名称')}
            placeholder="HK-BGP-01"
            value={form.name}
            onChange={(e) => setForm({ ...form, name: e.target.value })}
            required
          />
          <Input
            label={t('对外连接域名 / IP')}
            placeholder="hk1.example.com"
            value={form.public_host}
            onChange={(e) => setForm({ ...form, public_host: e.target.value })}
            required
          />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <RegionSelect
            value={form.region_code}
            onChange={(region_code, flag_emoji) =>
              setForm({ ...form, region_code, flag_emoji })
            }
            required
          />
          <Input
            label={t('月费用 (分)')}
            type="number"
            value={form.price_cents}
            onChange={(e) =>
              setForm({ ...form, price_cents: Number(e.target.value) })
            }
          />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('节点月流量上限 GB (0=不限，超限自动暂停代理)')}
            type="number"
            min={0}
            step="any"
            value={form.traffic_limit_gb}
            onChange={(e) =>
              setForm({ ...form, traffic_limit_gb: Number(e.target.value) })
            }
          />
          <Input
            label={t('节点流量重置日 (1-28, 0=不重置)')}
            type="number"
            min={0}
            max={28}
            value={form.traffic_reset_day}
            onChange={(e) =>
              setForm({ ...form, traffic_reset_day: Number(e.target.value) })
            }
          />
        </div>
        <TagMultiSelect
          label={t('分组标签（用于套餐权限过滤）')}
          tags={tagOptions}
          value={form.tags}
          onChange={(tags) => setForm({ ...form, tags })}
        />
        <Input
          label={t('monitor-probe Token（可选；已在设置配好密码则自动创建）')}
          value={form.probe_token}
          onChange={(e) => setForm({ ...form, probe_token: e.target.value })}
          placeholder={t('留空则自动注册或仅运行主控探针')}
        />
      </Modal>

      {/* Edit Node Modal */}
      <Modal
        open={!!editNode}
        onClose={() => setEditNode(null)}
        title={t('编辑节点信息')}
        onSubmit={handleUpdate}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setEditNode(null)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('保存修改')}</Button>
          </>
        }
      >
        {editNode && (
          <>
            <div className="grid grid-cols-2 gap-3">
              <Input
                label={t('节点名称')}
                value={editNode.name}
                onChange={(e) =>
                  setEditNode({ ...editNode, name: e.target.value })
                }
                required
              />
              <Input
                label={t('对外域名 / IP')}
                value={editNode.public_host}
                onChange={(e) =>
                  setEditNode({ ...editNode, public_host: e.target.value })
                }
                required
              />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <RegionSelect
                value={editNode.region_code}
                onChange={(region_code, flag_emoji) =>
                  setEditNode({ ...editNode, region_code, flag_emoji })
                }
                required
              />
              <Input
                label={t('月费用 (分)')}
                type="number"
                value={editNode.price_cents}
                onChange={(e) =>
                  setEditNode({
                    ...editNode,
                    price_cents: Number(e.target.value),
                  })
                }
              />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <Input
                label={t('节点月流量上限 GB (0=不限，超限自动暂停代理)')}
                type="number"
                min={0}
                step="any"
                value={editNode.traffic_limit_gb ?? 0}
                onChange={(e) =>
                  setEditNode({
                    ...editNode,
                    traffic_limit_gb: Number(e.target.value),
                  })
                }
              />
              <Input
                label={t('节点流量重置日 (1-28, 0=不重置)')}
                type="number"
                min={0}
                max={28}
                value={editNode.traffic_reset_day ?? 0}
                onChange={(e) =>
                  setEditNode({
                    ...editNode,
                    traffic_reset_day: Number(e.target.value),
                  })
                }
              />
            </div>
            {editNode.traffic_limit_bytes > 0 && (
              <div className="flex items-center justify-between rounded-lg border border-divider bg-default-50/40 px-3 py-2 text-xs">
                <span className="text-default-600">
                  {t('当前周期已用：{used}', {
                    used: formatBytes(
                      (editNode.traffic_used_up || 0) +
                        (editNode.traffic_used_down || 0)
                    ),
                  })}
                </span>
                <Button
                  type="button"
                  size="xs"
                  variant="outline"
                  onClick={async () => {
                    await apiFetch(`/nodes/${editNode.id}/reset-traffic`, {
                      method: 'POST',
                    });
                    setEditNode({
                      ...editNode,
                      traffic_used_up: 0,
                      traffic_used_down: 0,
                    });
                    toast.success(t('节点周期流量已清零'));
                    load();
                  }}
                >
                  {t('清零节点流量')}
                </Button>
              </div>
            )}
            <TagMultiSelect
              label={t('分组标签')}
              tags={tagOptions}
              value={Array.isArray(editNode.tags) ? editNode.tags : []}
              onChange={(tags) => setEditNode({ ...editNode, tags })}
            />
          </>
        )}
      </Modal>

      {/* Probe Sync Modal */}
      <Modal
        open={showProbeSync}
        onClose={() => setShowProbeSync(false)}
        title={t('从极简探针同步节点')}
        description={t('自动拉取内置或外部 Monitor-Probe（极简探针）的节点名称、地区、IP、计费周期与到期时间')}
        onSubmit={handleProbeSync}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowProbeSync(false)}
            >
              {t('关闭')}
            </Button>
            <Button type="submit" disabled={probeSyncBusy}>
              <RefreshCw className={cn('h-3.5 w-3.5', probeSyncBusy && 'animate-spin')} />
              <span>{probeSyncBusy ? t('同步中...') : t('保存并立即同步')}</span>
            </Button>
          </>
        }
      >
        <Input
          label={t('极简探针面板地址（留空则直接读取内置探针引擎）')}
          placeholder={t('留空使用内置探针，或填 https://probe.example.com')}
          value={probeSyncForm.probe_url}
          onChange={(e) =>
            setProbeSyncForm({ ...probeSyncForm, probe_url: e.target.value })
          }
        />
        <Input
          label={t('探针管理员密码（内置探针无需密码；仅同步外部探针时需要）')}
          type="password"
          placeholder={t('内置探针留空即可')}
          value={probeSyncForm.password}
          onChange={(e) =>
            setProbeSyncForm({ ...probeSyncForm, password: e.target.value })
          }
        />
        <label className="flex items-center gap-2 text-xs text-default-700 cursor-pointer">
          <input
            type="checkbox"
            checked={probeSyncForm.auto_sync}
            onChange={(e) =>
              setProbeSyncForm({ ...probeSyncForm, auto_sync: e.target.checked })
            }
          />
          <span>{t('开启后台自动同步（每 5 分钟自动拉取极简探针的新增与变更节点）')}</span>
        </label>

        {probeSyncResult && (
          <div className="space-y-2 rounded-lg border border-divider/70 bg-default-50/40 p-3 text-xs">
            <div className="font-medium text-foreground">
              {t('同步完成：探针共 {total} 个节点 · 新增 {created} · 更新 {updated}', {
                total: probeSyncResult.total_probe_nodes ?? 0,
                created: probeSyncResult.created_count ?? 0,
                updated: probeSyncResult.updated_count ?? 0,
              })}
            </div>
            {(probeSyncResult.created_nodes || []).length > 0 && (
              <div className="space-y-2 pt-1">
                <div className="text-[11px] text-default-500">
                  {t('新同步节点如需托管代理内核，可直接在目标机器执行以下安装命令：')}
                </div>
                {(probeSyncResult.created_nodes || []).map((cn: any) => (
                  <div
                    key={cn.id}
                    className="space-y-1 rounded border border-divider/60 bg-background p-2"
                  >
                    <div className="flex items-center justify-between">
                      <span className="font-medium text-foreground">
                        {cn.name} ({cn.public_host})
                      </span>
                      <Button
                        type="button"
                        size="xs"
                        variant="outline"
                        onClick={async () => {
                          if (await copyText(cn.install_command)) {
                            toast.success(t('已复制 {name} 安装指令', { name: cn.name }));
                          }
                        }}
                      >
                        <Copy className="h-3 w-3" />
                        <span>{t('复制指令')}</span>
                      </Button>
                    </div>
                    {cn.needs_host && (
                      <div className="text-[11px] text-warning-600 dark:text-warning-400">
                        {t('提示：匿名探针未返回 IP，请在节点列表里编辑填入真实域名或 IP。')}
                      </div>
                    )}
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </Modal>

      {/* Node Detail Drawer */}
      <Drawer
        open={!!selected}
        onClose={() => setSelected(null)}
        title={selected ? `${selected.node.flag_emoji || ''} ${selected.node.name}` : ''}
        description={selected ? selected.node.public_host : undefined}
        footer={
          selected && (
            <>
              <div className="flex flex-wrap gap-2">
                <Button
                  size="sm"
                  variant="outline"
                  onClick={() => handleRotateToken(selected.node.id)}
                >
                  <KeyRound className="h-3.5 w-3.5" />
                  <span>{t('轮换 Token')}</span>
                </Button>
                <Button
                  size="sm"
                  variant="outline"
                  disabled={opBusy}
                  onClick={() => {
                    if (confirm(t('确认通知该节点在线升级并重启 Agent 进程？'))) {
                      runNodeOp(selected.node.id, 'upgrade_agent', {});
                    }
                  }}
                >
                  <ArrowUpCircle className="h-3.5 w-3.5" />
                  <span>{t('在线升级 Agent')}</span>
                </Button>
              </div>
              <Button
                size="sm"
                variant="danger"
                onClick={() => handleDelete(selected.node.id)}
              >
                <Trash2 className="h-3.5 w-3.5" />
                <span>{t('删除节点')}</span>
              </Button>
            </>
          )
        }
      >
        {selected && (
          <div className="space-y-5">
            <div className="grid grid-cols-2 gap-3 text-xs">
              <div className="rounded-lg border border-divider/70 bg-default-50/40 p-3">
                <div className="text-default-500">{t('Agent 版本 / 架构')}</div>
                <div className="mt-1 font-mono font-medium text-foreground">
                  {selected.node.agent_version || t('未连接')} ·{' '}
                  {selected.live?.arch || 'linux'}
                </div>
              </div>
              <div className="rounded-lg border border-divider/70 bg-default-50/40 p-3">
                <div className="text-default-500">{t('最近心跳')}</div>
                <div className="mt-1 font-medium text-foreground">
                  {formatTime(selected.node.last_seen_at)}
                </div>
              </div>
              <div className="rounded-lg border border-divider/70 bg-default-50/40 p-3">
                <div className="text-default-500">{t('已应用配置版本')}</div>
                <div className="mt-1 truncate font-mono text-foreground">
                  {selected.node.applied_revision || '--'}
                </div>
              </div>
              <div className="rounded-lg border border-divider/70 bg-default-50/40 p-3">
                <div className="text-default-500">{t('内存 / 总量')}</div>
                <div className="mt-1 font-mono font-medium text-foreground">
                  {selected.live?.system_metrics
                    ? `${formatBytes(
                        selected.live.system_metrics.mem_used_bytes
                      )} / ${formatBytes(
                        selected.live.system_metrics.mem_total_bytes
                      )}`
                    : '--'}
                </div>
              </div>
            </div>

            {selected.live?.active_ip_lists &&
              Object.keys(selected.live.active_ip_lists).length > 0 && (
                <div className="space-y-2">
                  <h4 className="text-xs font-semibold text-foreground">
                    {t('实时活跃客户端 IP')}
                  </h4>
                  <div className="divide-y divide-divider/60 rounded-lg border border-divider/70 bg-default-50/30 text-xs">
                    {Object.entries(selected.live.active_ip_lists).map(
                      ([utag, ips]: [string, any]) => (
                        <div
                          key={utag}
                          className="flex items-center justify-between gap-3 px-3 py-2"
                        >
                          <span className="font-mono font-medium text-foreground">
                            {utag}
                          </span>
                          <span className="font-mono text-default-500">
                            {Array.isArray(ips) ? ips.join(', ') : ''}
                          </span>
                        </div>
                      )
                    )}
                  </div>
                </div>
              )}

            <div className="space-y-2">
              <h4 className="text-xs font-semibold text-foreground">
                {t('托管代理内核')}
              </h4>
              <div className="divide-y divide-divider/60 rounded-lg border border-divider/70">
                {selected.kernels.map((k: any) => (
                  <div
                    key={k.kernel_type}
                    className="flex items-center justify-between px-3 py-2.5 text-sm"
                  >
                    <div>
                      <span className="text-xs font-semibold text-foreground">
                        {k.kernel_type}
                      </span>
                      <span className="ml-2 font-mono text-[11px] text-default-400">
                        v{k.desired_version}
                      </span>
                    </div>
                    <div className="flex items-center gap-2">
                      <Chip
                        color={
                          k.running_status === 'running' ? 'success' : 'default'
                        }
                        size="sm"
                      >
                        {k.running_status}
                      </Chip>
                      <Button
                        size="xs"
                        variant="ghost"
                        disabled={opBusy}
                        onClick={() =>
                          runNodeOp(selected.node.id, 'restart_kernel', {
                            kernel: k.kernel_type,
                          })
                        }
                        title={t('重启该内核')}
                      >
                        <RotateCw className="h-3.5 w-3.5" />
                      </Button>
                      <Button
                        size="xs"
                        variant="outline"
                        onClick={() => toggleKernel(selected.node.id, k)}
                      >
                        {k.enabled ? t('停用') : t('启用')}
                      </Button>
                    </div>
                  </div>
                ))}
              </div>
            </div>

            <div className="space-y-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h4 className="text-xs font-semibold text-foreground">
                  {t('远程日志与运维')}
                </h4>
                <div className="flex items-center gap-2">
                  <Select
                    value={logKernel}
                    onChange={(e) => setLogKernel(e.target.value)}
                    className="h-8 text-xs w-32"
                  >
                    <option value="sing-box">sing-box</option>
                    <option value="xray">xray</option>
                    <option value="snell">snell</option>
                    <option value="mieru">mieru</option>
                  </Select>
                  <Button
                    size="xs"
                    variant="outline"
                    disabled={opBusy}
                    onClick={() =>
                      runNodeOp(selected.node.id, 'fetch_logs', {
                        kernel: logKernel,
                        lines: 120,
                      })
                    }
                  >
                    <FileText className="h-3.5 w-3.5" />
                    <span>{t('拉取日志')}</span>
                  </Button>
                </div>
              </div>
              {logText && (
                <pre className="max-h-56 overflow-auto rounded-lg border border-divider/70 bg-background p-3 font-mono text-[11px] text-default-700 desktop-scrollbar">
                  {logText}
                </pre>
              )}
            </div>

            {/* 443 TCP SNI Multiplexing */}
            <div className="space-y-2.5 border-t border-divider/70 pt-4">
              <div className="flex items-center justify-between">
                <div>
                  <h4 className="text-xs font-semibold text-foreground">
                    {t('443 端口 TCP SNI 复用分流')}
                  </h4>
                  <p className="text-[11px] text-default-500">
                    {t('共享公网 443 端口，按 TLS ClientHello SNI 无缝路由至本地不同内核端口')}
                  </p>
                </div>
              </div>

              {sniRules.length > 0 && (
                <div className="divide-y divide-divider/60 rounded-lg border border-divider/70 text-xs">
                  {sniRules.map((r) => (
                    <div
                      key={r.id}
                      className="flex items-center justify-between gap-2 px-3 py-2"
                    >
                      <div className="min-w-0 font-mono">
                        <span className="font-semibold text-foreground">
                          :{r.listen_port} [{r.sni_pattern}]
                        </span>
                        <span className="mx-1.5 text-default-400">→</span>
                        <span className="text-default-600">
                          {r.target_host}:{r.target_port}
                        </span>
                        {r.is_default && (
                          <Chip color="secondary" size="sm" className="ml-2">
                            {t('默认回落')}
                          </Chip>
                        )}
                      </div>
                      <div className="flex items-center gap-1">
                        <Button
                          size="xs"
                          variant="ghost"
                          onClick={() => editSniRule(r)}
                          title={t('编辑 SNI 规则')}
                        >
                          <Pencil className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          size="xs"
                          variant="ghost"
                          className="text-default-400 hover:bg-danger/10 hover:text-danger"
                          onClick={async () => {
                            await apiFetch(`/sni-mux/${r.id}`, {
                              method: 'DELETE',
                            });
                            toast.success(t('SNI 分流规则已删除'));
                            if (sniForm.id === r.id) resetSniForm();
                            loadSniRules(selected.node.id);
                          }}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                      </div>
                    </div>
                  ))}
                </div>
              )}

              <div className="grid grid-cols-2 sm:grid-cols-6 gap-2 items-end rounded-lg border border-divider/60 bg-default-50/40 p-2.5">
                <Input
                  label={t('复用端口')}
                  type="number"
                  value={sniForm.listen_port}
                  onChange={(e) =>
                    setSniForm({
                      ...sniForm,
                      listen_port: Number(e.target.value),
                    })
                  }
                  className="h-8 text-xs"
                />
                <Input
                  label={t('SNI 匹配 (支持 *.)')}
                  value={sniForm.sni_pattern}
                  onChange={(e) =>
                    setSniForm({ ...sniForm, sni_pattern: e.target.value })
                  }
                  className="h-8 text-xs"
                />
                <Input
                  label={t('目标主机')}
                  value={sniForm.target_host}
                  onChange={(e) =>
                    setSniForm({ ...sniForm, target_host: e.target.value })
                  }
                  className="h-8 text-xs"
                />
                <Input
                  label={t('目标本地端口')}
                  type="number"
                  value={sniForm.target_port}
                  onChange={(e) =>
                    setSniForm({
                      ...sniForm,
                      target_port: Number(e.target.value),
                    })
                  }
                  className="h-8 text-xs"
                />
                <label className="flex items-center gap-1.5 pb-1.5 text-xs text-default-700 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={sniForm.is_default}
                    onChange={(e) =>
                      setSniForm({ ...sniForm, is_default: e.target.checked })
                    }
                  />
                  <span>{t('默认回落')}</span>
                </label>
                <div className="flex items-center gap-1">
                  <Button
                    type="button"
                    size="sm"
                    onClick={async () => {
                      try {
                        await apiFetch('/sni-mux', {
                          method: 'POST',
                          body: JSON.stringify({
                            node_id: selected.node.id,
                            ...sniForm,
                            id: sniForm.id || undefined,
                          }),
                        });
                        toast.success(
                          sniForm.id
                            ? t('SNI 复用规则已更新并同步')
                            : t('SNI 复用规则已保存并同步')
                        );
                        resetSniForm();
                        loadSniRules(selected.node.id);
                      } catch (err: any) {
                        toast.error(err.message || t('保存失败'));
                      }
                    }}
                  >
                    {sniForm.id ? (
                      <Pencil className="h-3.5 w-3.5" />
                    ) : (
                      <Plus className="h-3.5 w-3.5" />
                    )}
                    <span>{sniForm.id ? t('保存') : t('添加')}</span>
                  </Button>
                  {sniForm.id && (
                    <Button
                      type="button"
                      size="sm"
                      variant="ghost"
                      onClick={resetSniForm}
                    >
                      {t('取消')}
                    </Button>
                  )}
                </div>
              </div>
            </div>

            {/* Service Availability Probe & Latency History & Active IPs */}
            <div className="space-y-2.5 border-t border-divider/60 pt-4">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-1.5 text-xs font-medium text-foreground">
                  <Activity className="h-3.5 w-3.5 text-default-400" />
                  <span>{t('入站/转发可用性探测 & 延迟历史')}</span>
                </div>
                <Button
                  size="xs"
                  variant="outline"
                  disabled={probeBusy}
                  onClick={() => probeServicesNow(selected.node.id)}
                >
                  <RefreshCw className={cn('h-3 w-3', probeBusy && 'animate-spin')} />
                  <span>{probeBusy ? t('探测中...') : t('立即探活')}</span>
                </Button>
              </div>

              {probeResult && (
                <div className="space-y-1.5 rounded-lg border border-divider/70 bg-default-50/40 p-2.5 text-xs">
                  <div className="flex flex-wrap gap-1.5">
                    {(probeResult.inbounds || []).map((i: any) => (
                      <Chip key={i.id} color={i.ok ? 'success' : 'danger'} size="sm">
                        {t('入站 {tag}: {result}', { tag: i.tag, result: i.ok ? `${i.rtt_ms}ms` : t('不通') })}
                      </Chip>
                    ))}
                    {(probeResult.forwards || []).map((f: any) => (
                      <Chip key={f.id} color={f.ok ? 'success' : 'danger'} size="sm">
                        {t('转发 {name}: {result}', { name: f.name, result: f.ok ? `${f.rtt_ms}ms` : t('不通') })}
                      </Chip>
                    ))}
                    {(probeResult.custom_targets || []).map((c: any) => (
                      <Chip key={c.id || c.target} color={c.ok ? 'primary' : 'danger'} size="sm">
                        {c.name || c.target}: {c.ok ? `${c.rtt_ms}ms` : t('超时')}
                      </Chip>
                    ))}
                  </div>
                </div>
              )}

              {latencyLogs.length > 0 && (
                <div className="max-h-40 overflow-y-auto divide-y divide-divider/50 rounded-lg border border-divider/60 text-[11px] desktop-scrollbar">
                  {latencyLogs.slice(0, 15).map((l) => (
                    <div key={l.id} className="flex items-center justify-between px-3 py-1.5">
                      <div className="flex items-center gap-2 min-w-0">
                        <Chip color={l.ok ? 'success' : 'danger'} size="sm">
                          {l.scope}
                        </Chip>
                        <span className="truncate font-mono text-foreground">{l.target}</span>
                      </div>
                      <span className="shrink-0 font-mono text-default-400">
                        {l.ok ? `${l.rtt_ms}ms` : 'ERR'} · {formatTime(l.checked_at)}
                      </span>
                    </div>
                  ))}
                </div>
              )}

              <div className="space-y-1.5 pt-1">
                <div className="flex items-center gap-1.5 text-xs font-medium text-foreground">
                  <Wifi className="h-3.5 w-3.5 text-default-400" />
                  <span>{t('实时在线客户端 IP ({count})', { count: nodeActiveIps.reduce((a, b) => a + (b.count || 0), 0) })}</span>
                </div>
                {nodeActiveIps.length === 0 ? (
                  <div className="text-[11px] text-default-400">{t('当前暂无活跃连接 IP 上报')}</div>
                ) : (
                  <div className="space-y-1 rounded-lg border border-divider/60 bg-default-50/40 p-2.5 text-[11px]">
                    {nodeActiveIps.map((item: any) => (
                      <div key={item.user_tag} className="flex flex-wrap items-center gap-1.5">
                        <span className="font-mono font-medium text-foreground">
                          {item.user_tag}:
                        </span>
                        {(item.ips || []).map((ip: string) => (
                          <Chip key={ip} size="sm">{ip}</Chip>
                        ))}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          </div>
        )}
      </Drawer>
    </PageShell>
  );
}
