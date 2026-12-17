import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  ArrowDown,
  ArrowRight,
  ArrowUp,
  ArrowUpDown,
  CheckCircle2,
  Clock,
  Cpu,
  Database,
  ExternalLink,
  HardDrive,
  Layers,
  MemoryStick,
  Pause,
  Play,
  RefreshCw,
  Server,
  ShieldCheck,
  Sparkles,
  Users,
  Wifi,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
import {
  AUDIT_ACTION_META,
  formatAuditDetailText,
  parseAuditDetail,
  resolveAuditActor,
  resolveAuditTarget,
} from '../lib/audit-format';
import { useI18n } from '../lib/i18n';
import { formatBytes, formatDateShort, formatTime } from '../lib/format';
import { cn } from '../lib/utils';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import {
  BentoCard,
  EmptyHint,
  FilterPills,
  MetricBar,
  MetricCell,
  PageHeader,
  PageShell,
} from '../components/page-kit';
import type { NavKey } from '../App';

function formatUptime(secs?: number | null): string {
  if (!secs || secs <= 0) return '--';
  const days = Math.floor(secs / 86400);
  const hours = Math.floor((secs % 86400) / 3600);
  if (days > 0) return `${days}d ${hours}h`;
  const mins = Math.floor((secs % 3600) / 60);
  return `${hours}h ${mins}m`;
}

function usageColor(pct: number): string {
  if (pct >= 85) return 'text-danger';
  if (pct >= 65) return 'text-warning';
  return 'text-chart-down';
}

function usageBarBg(pct: number): string {
  if (pct >= 85) return 'bg-danger';
  if (pct >= 65) return 'bg-warning';
  return 'bg-chart-down';
}

/** 3x-ui inspired circular SVG vital gauge */
function VitalRing({
  percent,
  size = 54,
  stroke = 5,
  tone = 'auto',
}: {
  percent: number;
  size?: number;
  stroke?: number;
  tone?: 'auto' | 'primary' | 'success';
}) {
  const clamped = Math.max(0, Math.min(100, Number.isFinite(percent) ? percent : 0));
  const r = (size - stroke) / 2;
  const circ = 2 * Math.PI * r;
  const offset = circ - (clamped / 100) * circ;
  const colorClass =
    tone === 'primary'
      ? 'text-primary'
      : tone === 'success'
      ? 'text-success'
      : usageColor(clamped);

  return (
    <div
      className="relative inline-flex shrink-0 items-center justify-center"
      style={{ width: size, height: size }}
    >
      <svg width={size} height={size} className="-rotate-90">
        <circle
          cx={size / 2}
          cy={size / 2}
          r={r}
          fill="none"
          stroke="currentColor"
          strokeWidth={stroke}
          className="text-default-200/70 dark:text-default-100"
        />
        <circle
          cx={size / 2}
          cy={size / 2}
          r={r}
          fill="none"
          stroke="currentColor"
          strokeWidth={stroke}
          strokeDasharray={circ}
          strokeDashoffset={offset}
          strokeLinecap="round"
          className={cn('transition-[stroke-dashoffset] duration-500', colorClass)}
        />
      </svg>
      <span className="absolute font-mono text-[11px] font-semibold tabular-nums text-foreground">
        {Math.round(clamped)}%
      </span>
    </div>
  );
}

const PROTOCOL_PALETTE = [
  'bg-chart-1',
  'bg-chart-2',
  'bg-chart-3',
  'bg-chart-4',
  'bg-chart-5',
  'bg-chart-6',
];

export function DashboardPage({
  onNavigate,
}: {
  onNavigate?: (key: NavKey) => void;
}) {
  const { t } = useI18n();
  const [data, setData] = useState<any>(null);
  const [nodes, setNodes] = useState<any[]>([]);
  const [users, setUsers] = useState<any[]>([]);
  const [inbounds, setInbounds] = useState<any[]>([]);
  const [auditLogs, setAuditLogs] = useState<any[]>([]);
  const [loading, setLoading] = useState(true);
  const [autoRefresh, setAutoRefresh] = useState(true);
  const [chartDays, setChartDays] = useState<'7' | '14' | '30'>('30');
  const [lastUpdated, setLastUpdated] = useState<number>(0);

  const load = useCallback(async (silent = false) => {
    if (!silent) setLoading(true);
    try {
      const [ov, ns, us, inbs, aud] = await Promise.all([
        apiFetch('/overview'),
        apiFetch<{ items: any[] }>('/nodes').catch(() => ({ items: [] })),
        apiFetch<{ items: any[] }>('/users?page=1&page_size=200').catch(() => ({
          items: [],
        })),
        apiFetch<{ items: any[] }>('/inbounds?page=1&page_size=200').catch(() => ({
          items: [],
        })),
        apiFetch<{ items: any[] }>('/audit-logs?page=1&page_size=6').catch(() => ({
          items: [],
        })),
      ]);
      setData(ov);
      setNodes(ns.items || []);
      setUsers(us.items || []);
      setInbounds(inbs.items || []);
      setAuditLogs(aud.items || []);
      setLastUpdated(Date.now());
    } finally {
      if (!silent) setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  useEffect(() => {
    if (!autoRefresh) return;
    const timer = window.setInterval(() => {
      load(true);
    }, 30_000);
    return () => window.clearInterval(timer);
  }, [autoRefresh, load]);

  // 30d padded traffic series
  const fullChart = useMemo(() => {
    const rawChart: { date: string; up: number; down: number }[] =
      data?.traffic_30d || [];
    if (rawChart.length === 0) return [];
    const byDate = new Map(rawChart.map((d) => [d.date, d]));
    const pad = (n: number) => String(n).padStart(2, '0');
    const now = new Date();
    const todayStr = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(
      now.getDate()
    )}`;
    const latestRaw = rawChart[rawChart.length - 1]?.date || todayStr;
    const endStr = latestRaw > todayStr ? latestRaw : todayStr;
    const [ey, em, ed] = endStr.split('-').map(Number);
    const endDate = new Date(ey, (em || 1) - 1, ed || 1);

    const days: { date: string; up: number; down: number }[] = [];
    for (let i = 29; i >= 0; i--) {
      const dt = new Date(endDate);
      dt.setDate(endDate.getDate() - i);
      const key = `${dt.getFullYear()}-${pad(dt.getMonth() + 1)}-${pad(
        dt.getDate()
      )}`;
      const hit = byDate.get(key);
      days.push(
        hit
          ? { date: key, up: hit.up || 0, down: hit.down || 0 }
          : { date: key, up: 0, down: 0 }
      );
    }
    return days;
  }, [data]);

  const chart = useMemo(() => {
    const n = Number(chartDays);
    return fullChart.slice(-n);
  }, [fullChart, chartDays]);

  // Cluster-wide 3x-ui vital aggregates
  const clusterVitals = useMemo(() => {
    let cpuSum = 0;
    let cpuCount = 0;
    let peakCpu = 0;
    let peakCpuNode = '';
    let memUsed = 0;
    let memTotal = 0;
    let diskUsed = 0;
    let diskTotal = 0;
    let activeIps = 0;
    let kernelsEnabled = 0;
    let kernelsRunning = 0;

    for (const item of nodes) {
      const m = item.live?.system_metrics;
      if (m) {
        const cpu = Number(m.cpu_percent || 0);
        cpuSum += cpu;
        cpuCount += 1;
        if (cpu >= peakCpu) {
          peakCpu = cpu;
          peakCpuNode = item.node?.name || '';
        }
        memUsed += Number(m.mem_used_bytes || 0);
        memTotal += Number(m.mem_total_bytes || 0);
        diskUsed += Number(m.disk_used_bytes || 0);
        diskTotal += Number(m.disk_total_bytes || 0);
      }
      const ipMap = item.live?.active_ips || {};
      for (const v of Object.values(ipMap)) {
        activeIps += Number(v || 0);
      }
      for (const k of item.kernels || []) {
        if (k.enabled) {
          kernelsEnabled += 1;
          if (k.running_status === 'running') kernelsRunning += 1;
        }
      }
    }

    const avgCpu = cpuCount > 0 ? cpuSum / cpuCount : 0;
    const memPct = memTotal > 0 ? (memUsed / memTotal) * 100 : 0;
    const diskPct = diskTotal > 0 ? (diskUsed / diskTotal) * 100 : 0;
    const onlinePct =
      (data?.nodes_total || 0) > 0
        ? ((data?.nodes_online || 0) / data.nodes_total) * 100
        : 0;

    return {
      avgCpu,
      peakCpu,
      peakCpuNode,
      memUsed,
      memTotal,
      memPct,
      diskUsed,
      diskTotal,
      diskPct,
      onlinePct,
      activeIps,
      kernelsEnabled,
      kernelsRunning,
    };
  }, [nodes, data]);

  // MiaoMiaoWu X style smart alerts: offline, kernel error, expiring users, quota warnings
  const alerts = useMemo(() => {
    const nowSec = Math.floor(Date.now() / 1000);
    const offlineNodes = nodes.filter(
      (item) => (item.node?.status || 'offline') !== 'online'
    );
    const errorNodes = nodes.filter((item) => Boolean(item.node?.last_error));
    const expiringUsers = users.filter(
      (u) =>
        u.role !== 'admin' &&
        u.status === 'active' &&
        u.expires_at &&
        u.expires_at > nowSec &&
        u.expires_at - nowSec <= 7 * 86400
    );
    const highQuotaUsers = users.filter((u) => {
      if (u.role === 'admin' || u.status !== 'active') return false;
      const limit = Number(u.traffic_limit_bytes || 0);
      if (limit <= 0) return false;
      const used = Number(u.traffic_used_up || 0) + Number(u.traffic_used_down || 0);
      return used / limit >= 0.85;
    });
    return {
      offlineNodes,
      errorNodes,
      expiringUsers,
      highQuotaUsers,
      hasAny:
        offlineNodes.length > 0 ||
        errorNodes.length > 0 ||
        expiringUsers.length > 0 ||
        highQuotaUsers.length > 0,
    };
  }, [nodes, users]);

  // Top 5 users by traffic (MiaoMiaoWu X style)
  const topUsers = useMemo(() => {
    return [...users]
      .filter((u) => u.role !== 'admin')
      .map((u) => {
        const used =
          Number(u.traffic_used_up || 0) + Number(u.traffic_used_down || 0);
        const limit = Number(u.traffic_limit_bytes || 0);
        const pct = limit > 0 ? Math.min(100, (used / limit) * 100) : null;
        return { ...u, used, limit, pct };
      })
      .sort((a, b) => b.used - a.used)
      .slice(0, 5);
  }, [users]);

  // Protocol distribution across inbounds
  const protocolDist = useMemo(() => {
    const counts = new Map<string, number>();
    for (const inb of inbounds) {
      const proto = String(inb.protocol || 'other').toLowerCase();
      counts.set(proto, (counts.get(proto) || 0) + 1);
    }
    const total = Math.max(1, inbounds.length);
    return Array.from(counts.entries())
      .map(([protocol, count]) => ({
        protocol,
        count,
        pct: Math.round((count / total) * 100),
      }))
      .sort((a, b) => b.count - a.count);
  }, [inbounds]);

  // Lookup maps for human-readable audit log actors & targets
  const userNameMap = useMemo(() => {
    const m: Record<string, string> = {};
    for (const u of users) {
      if (u.id) m[u.id] = u.username || u.id;
    }
    return m;
  }, [users]);

  const nodeNameMap = useMemo(() => {
    const m: Record<string, string> = {};
    for (const item of nodes) {
      const n = item.node || item;
      if (n.id) m[n.id] = n.name || n.id;
    }
    return m;
  }, [nodes]);

  if (!data) {
    return (
      <PageShell>
        <div className="flex h-56 items-center justify-center text-xs text-default-500">
          {t('正在加载仪表盘数据...')}
        </div>
      </PageShell>
    );
  }

  const totalTraffic = (data.total_used_up || 0) + (data.total_used_down || 0);
  const maxDay = Math.max(1, ...chart.map((d) => d.up + d.down));
  const periodUp = chart.reduce((acc, d) => acc + d.up, 0);
  const periodDown = chart.reduce((acc, d) => acc + d.down, 0);
  const periodTotal = periodUp + periodDown;
  const periodAvg = chart.length > 0 ? Math.round(periodTotal / chart.length) : 0;
  const todayTraffic =
    fullChart.length > 0
      ? fullChart[fullChart.length - 1].up + fullChart[fullChart.length - 1].down
      : 0;
  const enabledInbounds = inbounds.filter((i) => i.enabled !== false).length;

  return (
    <PageShell>
      <PageHeader
        title={t('仪表盘')}
        subtitle={t('集群资源水位、实时流量趋势与车友配额健康总览')}
        badge={
          <div className="flex items-center gap-1.5">
            <Chip
              color={data.probe_connected ? 'success' : 'default'}
              variant="dot"
              size="sm"
            >
              {data.probe_connected ? t('monitor-probe 已联动') : t('内置探针心跳')}
            </Chip>
            {lastUpdated > 0 && (
              <span className="hidden sm:inline font-mono text-[11px] tabular-nums text-default-400">
                {new Date(lastUpdated).toLocaleTimeString([], {
                  hour: '2-digit',
                  minute: '2-digit',
                  second: '2-digit',
                })}
              </span>
            )}
          </div>
        }
        actions={
          <>
            <Button
              size="sm"
              variant="outline"
              onClick={() => setAutoRefresh((v) => !v)}
              title={t('每 30 秒自动刷新')}
            >
              {autoRefresh ? (
                <Pause className="h-3.5 w-3.5 text-success" />
              ) : (
                <Play className="h-3.5 w-3.5 text-default-400" />
              )}
              <span className="hidden sm:inline">
                {autoRefresh ? t('自动 30s') : t('已暂停')}
              </span>
            </Button>
            <a
              href="/status"
              target="_blank"
              rel="noreferrer"
              className="inline-flex h-8 items-center gap-1.5 rounded-md border border-divider bg-content1 px-3 text-xs font-medium text-foreground transition-colors hover:bg-default-100"
            >
              <ExternalLink className="h-3.5 w-3.5 text-default-400" />
              <span>{t('公开状态页')}</span>
            </a>
            <Button
              size="sm"
              variant="outline"
              onClick={() => load(false)}
              disabled={loading}
            >
              <RefreshCw
                className={cn('h-3.5 w-3.5', loading && 'animate-spin')}
              />
              <span>{t('刷新')}</span>
            </Button>
          </>
        }
      />

      {/* Smart Attention Banner (MiaoMiaoWu X style) */}
      {!alerts.hasAny ? (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-success/25 bg-success/[0.06] px-4 py-2.5">
          <div className="flex items-center gap-2.5">
            <CheckCircle2 className="h-4 w-4 shrink-0 text-success" />
            <span className="text-xs font-medium text-foreground">
              {t(
                '集群健康 · {online}/{total} 台节点在线 · {ips} 个活跃 IP · {inbounds} 条入站就绪',
                {
                  online: data.nodes_online,
                  total: data.nodes_total,
                  ips: clusterVitals.activeIps,
                  inbounds: data.inbounds_count,
                }
              )}
            </span>
          </div>
          {onNavigate && (
            <button
              type="button"
              onClick={() => onNavigate('nodes')}
              className="inline-flex items-center gap-1 text-xs font-medium text-default-600 hover:text-foreground cursor-pointer"
            >
              <span>{t('节点详情')}</span>
              <ArrowRight className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      ) : (
        <div className="overflow-hidden rounded-xl border border-warning/30 bg-warning/[0.06] divide-y divide-warning/20">
          {alerts.offlineNodes.length > 0 && (
            <div className="flex items-center justify-between gap-3 px-4 py-2.5">
              <div className="flex items-center gap-2.5 text-xs min-w-0">
                <AlertTriangle className="h-4 w-4 shrink-0 text-warning" />
                <span className="font-medium text-foreground shrink-0">
                  {t('{count} 台节点离线：', { count: alerts.offlineNodes.length })}
                </span>
                <span className="text-default-600 truncate">
                  {alerts.offlineNodes
                    .slice(0, 4)
                    .map((n) => n.node?.name)
                    .join('、')}
                  {alerts.offlineNodes.length > 4 ? t(' 等') : ''}
                </span>
              </div>
              {onNavigate && (
                <button
                  type="button"
                  onClick={() => onNavigate('nodes')}
                  className="shrink-0 inline-flex items-center gap-1 text-xs font-medium text-warning-700 dark:text-warning-400 hover:underline cursor-pointer"
                >
                  <span>{t('排查')}</span>
                  <ArrowRight className="h-3 w-3" />
                </button>
              )}
            </div>
          )}
          {alerts.errorNodes.length > 0 && (
            <div className="flex items-center justify-between gap-3 px-4 py-2.5">
              <div className="flex items-center gap-2.5 text-xs">
                <AlertTriangle className="h-4 w-4 shrink-0 text-danger" />
                <span className="font-medium text-foreground">
                  {t('{count} 台节点存在同步或内核告警', {
                    count: alerts.errorNodes.length,
                  })}
                </span>
              </div>
              {onNavigate && (
                <button
                  type="button"
                  onClick={() => onNavigate('nodes')}
                  className="shrink-0 inline-flex items-center gap-1 text-xs font-medium text-danger-600 dark:text-danger-400 hover:underline cursor-pointer"
                >
                  <span>{t('查看')}</span>
                  <ArrowRight className="h-3 w-3" />
                </button>
              )}
            </div>
          )}
          {alerts.highQuotaUsers.length > 0 && (
            <div className="flex items-center justify-between gap-3 px-4 py-2.5">
              <div className="flex items-center gap-2.5 text-xs min-w-0">
                <Activity className="h-4 w-4 shrink-0 text-warning" />
                <span className="font-medium text-foreground shrink-0">
                  {t('{count} 位车友流量已用超 85%：', {
                    count: alerts.highQuotaUsers.length,
                  })}
                </span>
                <span className="text-default-600 truncate">
                  {alerts.highQuotaUsers
                    .slice(0, 4)
                    .map((u) => u.username)
                    .join('、')}
                </span>
              </div>
              {onNavigate && (
                <button
                  type="button"
                  onClick={() => onNavigate('users')}
                  className="shrink-0 inline-flex items-center gap-1 text-xs font-medium text-warning-700 dark:text-warning-400 hover:underline cursor-pointer"
                >
                  <span>{t('管理车友')}</span>
                  <ArrowRight className="h-3 w-3" />
                </button>
              )}
            </div>
          )}
          {alerts.expiringUsers.length > 0 && (
            <div className="flex items-center justify-between gap-3 px-4 py-2.5">
              <div className="flex items-center gap-2.5 text-xs min-w-0">
                <Clock className="h-4 w-4 shrink-0 text-warning" />
                <span className="font-medium text-foreground shrink-0">
                  {t('{count} 位车友 7 天内到期：', {
                    count: alerts.expiringUsers.length,
                  })}
                </span>
                <span className="text-default-600 truncate">
                  {alerts.expiringUsers
                    .slice(0, 4)
                    .map((u) => u.username)
                    .join('、')}
                </span>
              </div>
              {onNavigate && (
                <button
                  type="button"
                  onClick={() => onNavigate('users')}
                  className="shrink-0 inline-flex items-center gap-1 text-xs font-medium text-warning-700 dark:text-warning-400 hover:underline cursor-pointer"
                >
                  <span>{t('续期')}</span>
                  <ArrowRight className="h-3 w-3" />
                </button>
              )}
            </div>
          )}
        </div>
      )}

      {/* 3x-ui Style Cluster Vital Ring Gauges */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <div className="flex items-center gap-3.5 rounded-xl border border-divider/80 bg-content1 px-4 py-3.5">
          <VitalRing percent={clusterVitals.avgCpu} />
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-1.5 text-xs font-medium text-default-500">
              <Cpu className="h-3.5 w-3.5 text-default-400" />
              <span>{t('集群平均 CPU')}</span>
            </div>
            <div className="mt-1 font-mono text-sm font-semibold tabular-nums text-foreground">
              {clusterVitals.avgCpu.toFixed(1)}%
            </div>
            <div className="mt-0.5 truncate text-[11px] text-default-400">
              {clusterVitals.peakCpuNode
                ? t('峰值 {val}% · {node}', {
                    val: clusterVitals.peakCpu.toFixed(0),
                    node: clusterVitals.peakCpuNode,
                  })
                : t('等待探针上报')}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-3.5 rounded-xl border border-divider/80 bg-content1 px-4 py-3.5">
          <VitalRing percent={clusterVitals.memPct} />
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-1.5 text-xs font-medium text-default-500">
              <MemoryStick className="h-3.5 w-3.5 text-default-400" />
              <span>{t('集群内存占用')}</span>
            </div>
            <div className="mt-1 font-mono text-sm font-semibold tabular-nums text-foreground">
              {clusterVitals.memTotal > 0
                ? formatBytes(clusterVitals.memUsed)
                : '--'}
            </div>
            <div className="mt-0.5 truncate font-mono text-[11px] text-default-400">
              {clusterVitals.memTotal > 0
                ? `/ ${formatBytes(clusterVitals.memTotal)}`
                : t('暂无内存数据')}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-3.5 rounded-xl border border-divider/80 bg-content1 px-4 py-3.5">
          <VitalRing percent={clusterVitals.diskPct} />
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-1.5 text-xs font-medium text-default-500">
              <HardDrive className="h-3.5 w-3.5 text-default-400" />
              <span>{t('磁盘与数据库')}</span>
            </div>
            <div className="mt-1 font-mono text-sm font-semibold tabular-nums text-foreground">
              {clusterVitals.diskTotal > 0
                ? `${formatBytes(clusterVitals.diskUsed)} / ${formatBytes(
                    clusterVitals.diskTotal
                  )}`
                : '--'}
            </div>
            <div className="mt-0.5 flex items-center gap-1 truncate font-mono text-[11px] text-default-400">
              <Database className="h-3 w-3 shrink-0" />
              <span>SQLite {formatBytes(data.db_size_bytes || 0)}</span>
            </div>
          </div>
        </div>

        <div className="flex items-center gap-3.5 rounded-xl border border-divider/80 bg-content1 px-4 py-3.5">
          <VitalRing
            percent={clusterVitals.onlinePct}
            tone={clusterVitals.onlinePct >= 99 ? 'success' : 'auto'}
          />
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-1.5 text-xs font-medium text-default-500">
              <ShieldCheck className="h-3.5 w-3.5 text-default-400" />
              <span>{t('节点与内核健康')}</span>
            </div>
            <div className="mt-1 font-mono text-sm font-semibold tabular-nums text-foreground">
              {data.nodes_online} / {data.nodes_total}{' '}
              <span className="text-xs font-normal text-default-400">
                {t('在线')}
              </span>
            </div>
            <div className="mt-0.5 truncate text-[11px] text-default-400">
              {t('运行内核 {run}/{total} · 活跃 IP {ips}', {
                run: clusterVitals.kernelsRunning,
                total: clusterVitals.kernelsEnabled,
                ips: clusterVitals.activeIps,
              })}
            </div>
          </div>
        </div>
      </div>

      {/* Business KPI Strip */}
      <MetricBar cols={4}>
        <MetricCell
          label={t('累计全网流量')}
          value={formatBytes(totalTraffic)}
          sub={
            <span className="inline-flex items-center gap-2 font-mono">
              <span className="inline-flex items-center gap-0.5">
                <ArrowUp className="h-3 w-3 text-chart-up" />
                {formatBytes(data.total_used_up)}
              </span>
              <span className="inline-flex items-center gap-0.5">
                <ArrowDown className="h-3 w-3 text-chart-down" />
                {formatBytes(data.total_used_down)}
              </span>
            </span>
          }
        />
        <MetricCell
          label={t('今日流量 / 区间峰值')}
          value={formatBytes(todayTraffic)}
          tone={todayTraffic > 0 ? 'success' : 'default'}
          sub={t('日均 {avg} · 峰值 {peak}', {
            avg: formatBytes(periodAvg),
            peak: formatBytes(maxDay),
          })}
        />
        <MetricCell
          label={t('活跃车友 / 在线 IP')}
          value={
            <>
              {data.members_active}
              <span className="ml-1 text-sm font-normal text-default-400">
                / {data.members_total}
              </span>
            </>
          }
          sub={t('当前全网在线 {ips} 个客户端 IP', {
            ips: clusterVitals.activeIps,
          })}
        />
        <MetricCell
          label={t('入站 / 端口转发')}
          value={
            <>
              {enabledInbounds}
              <span className="mx-1 text-sm font-normal text-default-400">/</span>
              {data.forwards_count}
            </>
          }
          sub={t('共 {total} 条入站 · 多内核统一调度', {
            total: data.inbounds_count,
          })}
        />
      </MetricBar>

      {/* Main 12-Col Bento Grid */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        {/* Left 8 Cols: Stacked Traffic Chart + Node Vital Matrix */}
        <div className="space-y-4 lg:col-span-8">
          <BentoCard
            title={t('全网流量趋势')}
            subtitle={t('区间总计 {total}（↑ {up} · ↓ {down}）', {
              total: formatBytes(periodTotal),
              up: formatBytes(periodUp),
              down: formatBytes(periodDown),
            })}
            action={
              <div className="flex items-center gap-2">
                <FilterPills
                  active={chartDays}
                  onChange={(v) => setChartDays(v as '7' | '14' | '30')}
                  items={[
                    { id: '7', label: '7D' },
                    { id: '14', label: '14D' },
                    { id: '30', label: '30D' },
                  ]}
                />
                {onNavigate && (
                  <Button
                    size="xs"
                    variant="ghost"
                    onClick={() => onNavigate('statistics')}
                  >
                    <span>{t('详细统计')}</span>
                    <ArrowRight className="h-3 w-3" />
                  </Button>
                )}
              </div>
            }
          >
            {chart.length === 0 ? (
              <EmptyHint
                icon={<Activity className="h-4 w-4" />}
                title={t('暂无流量统计')}
                description={t(
                  '节点接入并产生代理或转发流量后，此处将自动绘制趋势图'
                )}
                className="border-0 bg-transparent py-8"
              />
            ) : (
              <div>
                <div className="mb-2 flex items-center justify-end gap-4 text-[11px] text-default-500">
                  <span className="inline-flex items-center gap-1.5">
                    <span className="h-2 w-2 rounded-xs bg-chart-up" />
                    {t('上行')}
                  </span>
                  <span className="inline-flex items-center gap-1.5">
                    <span className="h-2 w-2 rounded-xs bg-chart-down" />
                    {t('下行')}
                  </span>
                </div>
                <div className="flex h-44 items-end gap-1 pt-6">
                  {chart.map((d, idx) => {
                    const total = d.up + d.down;
                    const totalPct =
                      total > 0
                        ? Math.max(4, Math.round((total / maxDay) * 100))
                        : 0;
                    const upRatio = total > 0 ? Math.round((d.up / total) * 100) : 0;
                    const step = chart.length <= 7 ? 1 : chart.length <= 14 ? 2 : 5;
                    const showLabel =
                      idx === 0 ||
                      idx === chart.length - 1 ||
                      (idx % step === 0 && idx < chart.length - 2);
                    return (
                      <div
                        key={d.date}
                        className="group relative flex flex-1 min-w-0 flex-col items-center gap-1.5"
                      >
                        <div className="pointer-events-none absolute -top-12 z-20 hidden whitespace-nowrap rounded-md border border-divider bg-content1 px-2.5 py-1.5 text-[10px] font-mono text-foreground shadow-lg group-hover:block">
                          <div className="font-semibold">{d.date}</div>
                          <div className="text-default-500">
                            ↑ {formatBytes(d.up)} · ↓ {formatBytes(d.down)}
                          </div>
                        </div>
                        <div className="flex h-36 w-full items-end">
                          {total > 0 ? (
                            <div
                              className="flex w-full flex-col overflow-hidden rounded-t transition-opacity group-hover:opacity-90"
                              style={{ height: `${totalPct}%` }}
                            >
                              <div
                                className="w-full bg-chart-up"
                                style={{ height: `${upRatio}%` }}
                              />
                              <div className="w-full flex-1 bg-chart-down" />
                            </div>
                          ) : (
                            <div className="h-[2px] w-full rounded-full bg-default-200/80 dark:bg-default-100" />
                          )}
                        </div>
                        <span className="h-3.5 whitespace-nowrap font-mono text-[9px] tabular-nums text-default-400">
                          {showLabel ? d.date.slice(5) : ''}
                        </span>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}
          </BentoCard>

          {/* 3x-ui Vital Tile Node Matrix */}
          <BentoCard
            title={t('节点实时监控矩阵')}
            subtitle={t('共 {count} 台受管服务器 · 点击卡片进入节点管理', {
              count: nodes.length,
            })}
            action={
              onNavigate && (
                <Button
                  size="xs"
                  variant="ghost"
                  onClick={() => onNavigate('nodes')}
                >
                  <span>{t('全部节点')}</span>
                  <ArrowRight className="h-3 w-3" />
                </Button>
              )
            }
            contentClassName="p-0"
          >
            {nodes.length === 0 ? (
              <EmptyHint
                icon={<Server className="h-4 w-4" />}
                title={t('尚未添加任何节点')}
                description={t('前往节点与探针页面生成一键非 root 安装命令')}
                className="border-0 bg-transparent py-8"
              />
            ) : (
              <div className="grid grid-cols-1 divide-y divide-divider/60 sm:grid-cols-2 sm:divide-y-0 sm:gap-px sm:bg-divider/60">
                {nodes.slice(0, 8).map((item) => {
                  const n = item.node;
                  const online = n.status === 'online';
                  const m = item.live?.system_metrics;
                  const cpuPct = m ? Math.min(100, Number(m.cpu_percent || 0)) : 0;
                  const memPct =
                    m && m.mem_total_bytes > 0
                      ? Math.min(
                          100,
                          Math.round((m.mem_used_bytes / m.mem_total_bytes) * 100)
                        )
                      : 0;
                  const diskPct =
                    m && m.disk_total_bytes > 0
                      ? Math.min(
                          100,
                          Math.round(
                            (m.disk_used_bytes / m.disk_total_bytes) * 100
                          )
                        )
                      : 0;
                  const ipCount = Object.values(
                    item.live?.active_ips || {}
                  ).reduce((a: number, v: any) => a + Number(v || 0), 0);
                  const enabledKernels = (item.kernels || []).filter(
                    (k: any) => k.enabled
                  );

                  return (
                    <div
                      key={n.id}
                      onClick={() => onNavigate?.('nodes')}
                      className="flex flex-col gap-2.5 bg-content1 p-4 transition-colors hover:bg-default-50/70 cursor-pointer"
                    >
                      <div className="flex items-start justify-between gap-2">
                        <div className="flex min-w-0 items-center gap-2">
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
                          <div className="min-w-0">
                            <div className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
                              {n.flag_emoji && <span>{n.flag_emoji}</span>}
                              <span className="truncate">{n.name}</span>
                              {n.region_code && (
                                <span className="font-mono text-[10px] font-normal text-default-400">
                                  {n.region_code}
                                </span>
                              )}
                            </div>
                            <div className="truncate font-mono text-[10px] text-default-400">
                              {n.public_host}
                            </div>
                          </div>
                        </div>
                        <div className="flex shrink-0 items-center gap-1.5">
                          {ipCount > 0 && (
                            <span className="inline-flex items-center gap-0.5 rounded bg-default-100 px-1.5 py-0.5 font-mono text-[10px] text-default-600">
                              <Wifi className="h-2.5 w-2.5 text-success" />
                              {ipCount}
                            </span>
                          )}
                          <span className="font-mono text-[10px] text-default-400">
                            {m ? formatUptime(m.uptime_secs) : online ? t('在线') : t('离线')}
                          </span>
                        </div>
                      </div>

                      {m ? (
                        <div className="grid grid-cols-3 gap-2">
                          {[
                            { label: 'CPU', pct: cpuPct },
                            { label: 'RAM', pct: memPct },
                            { label: 'DISK', pct: diskPct },
                          ].map((metric) => (
                            <div key={metric.label} className="space-y-1">
                              <div className="flex items-center justify-between font-mono text-[10px]">
                                <span className="text-default-400">
                                  {metric.label}
                                </span>
                                <span className="tabular-nums text-default-600">
                                  {Math.round(metric.pct)}%
                                </span>
                              </div>
                              <div className="h-1.5 w-full overflow-hidden rounded-full bg-default-100">
                                <div
                                  className={cn(
                                    'h-full rounded-full transition-all',
                                    usageBarBg(metric.pct)
                                  )}
                                  style={{ width: `${metric.pct}%` }}
                                />
                              </div>
                            </div>
                          ))}
                        </div>
                      ) : (
                        <div className="text-[11px] text-default-400">
                          {n.last_error || t('等待探针心跳上报资源指标')}
                        </div>
                      )}

                      <div className="flex flex-wrap items-center justify-between gap-1.5 pt-0.5">
                        <div className="flex flex-wrap items-center gap-1">
                          {enabledKernels.length > 0 ? (
                            enabledKernels.map((k: any) => (
                              <span
                                key={k.kernel_type}
                                className={cn(
                                  'inline-flex items-center gap-1 rounded border px-1.5 py-0.5 font-mono text-[10px]',
                                  k.running_status === 'running'
                                    ? 'border-success/25 bg-success/[0.06] text-success'
                                    : 'border-divider bg-default-50 text-default-500'
                                )}
                              >
                                <span
                                  className={cn(
                                    'h-1.5 w-1.5 rounded-full',
                                    k.running_status === 'running'
                                      ? 'bg-success'
                                      : 'bg-default-400'
                                  )}
                                />
                                {k.kernel_type}
                              </span>
                            ))
                          ) : (
                            <span className="text-[10px] text-default-400">
                              {t('纯转发 / 未启用代理内核')}
                            </span>
                          )}
                        </div>
                        {n.agent_version && (
                          <span className="font-mono text-[10px] text-default-400">
                            {n.agent_version}
                          </span>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </BentoCard>
        </div>

        {/* Right 4 Cols: Top Users Leaderboard + Protocol Dist + Quick Actions & Audit */}
        <div className="space-y-4 lg:col-span-4">
          {/* MiaoMiaoWu X Style Top Users Quota Card */}
          <BentoCard
            title={t('车友流量排行 Top 5')}
            subtitle={t('累计已用与套餐配额进度')}
            action={
              onNavigate && (
                <Button
                  size="xs"
                  variant="ghost"
                  onClick={() => onNavigate('users')}
                >
                  <span>{t('车友管理')}</span>
                  <ArrowRight className="h-3 w-3" />
                </Button>
              )
            }
          >
            {topUsers.length === 0 ? (
              <EmptyHint
                icon={<Users className="h-4 w-4" />}
                title={t('暂无车友数据')}
                description={t('创建车友账号后将在此展示配额消耗排行')}
                className="border-0 bg-transparent py-6"
              />
            ) : (
              <div className="space-y-3">
                {topUsers.map((u, idx) => {
                  const barPct = u.pct ?? 0;
                  return (
                    <div
                      key={u.id}
                      onClick={() => onNavigate?.('users')}
                      className="group space-y-1.5 cursor-pointer"
                    >
                      <div className="flex items-center justify-between gap-2 text-xs">
                        <div className="flex min-w-0 items-center gap-2">
                          <span className="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded bg-default-100 font-mono text-[10px] font-semibold text-default-500">
                            {idx + 1}
                          </span>
                          <span className="truncate font-medium text-foreground group-hover:text-primary transition-colors">
                            {u.username}
                          </span>
                          {u.expires_at && (
                            <span className="hidden xl:inline font-mono text-[10px] text-default-400">
                              {formatDateShort(u.expires_at)}
                            </span>
                          )}
                        </div>
                        <span className="shrink-0 font-mono text-[11px] tabular-nums text-default-600">
                          {formatBytes(u.used)}
                          {u.limit > 0 && (
                            <span className="text-default-400">
                              {' '}
                              / {formatBytes(u.limit)}
                            </span>
                          )}
                        </span>
                      </div>
                      <div className="h-1.5 w-full overflow-hidden rounded-full bg-default-100">
                        <div
                          className={cn(
                            'h-full rounded-full transition-all',
                            u.pct !== null ? usageBarBg(u.pct) : 'bg-chart-down/70'
                          )}
                          style={{
                            width: `${
                              u.pct !== null
                                ? Math.max(3, Math.round(barPct))
                                : u.used > 0
                                ? 25
                                : 0
                            }%`,
                          }}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </BentoCard>

          {/* Protocol Distribution */}
          <BentoCard
            title={t('入站协议分布')}
            subtitle={t('共 {count} 条入站配置', { count: inbounds.length })}
            action={
              onNavigate && (
                <Button
                  size="xs"
                  variant="ghost"
                  onClick={() => onNavigate('proxies')}
                >
                  <span>{t('出入站')}</span>
                  <ArrowRight className="h-3 w-3" />
                </Button>
              )
            }
          >
            {protocolDist.length === 0 ? (
              <div className="py-4 text-center text-xs text-default-400">
                {t('尚未配置任何入站协议')}
              </div>
            ) : (
              <div className="space-y-3">
                <div className="flex h-2.5 w-full overflow-hidden rounded-full bg-default-100 gap-0.5">
                  {protocolDist.map((item, idx) => (
                    <div
                      key={item.protocol}
                      className={cn(
                        'h-full first:rounded-l-full last:rounded-r-full',
                        PROTOCOL_PALETTE[idx % PROTOCOL_PALETTE.length]
                      )}
                      style={{ width: `${Math.max(4, item.pct)}%` }}
                      title={`${item.protocol}: ${item.count}`}
                    />
                  ))}
                </div>
                <div className="grid grid-cols-2 gap-x-3 gap-y-1.5">
                  {protocolDist.map((item, idx) => (
                    <div
                      key={item.protocol}
                      className="flex items-center justify-between gap-2 text-xs"
                    >
                      <span className="inline-flex min-w-0 items-center gap-1.5">
                        <span
                          className={cn(
                            'h-2 w-2 shrink-0 rounded-full',
                            PROTOCOL_PALETTE[idx % PROTOCOL_PALETTE.length]
                          )}
                        />
                        <span className="truncate font-mono text-[11px] text-default-600">
                          {item.protocol}
                        </span>
                      </span>
                      <span className="shrink-0 font-mono text-[11px] tabular-nums text-default-400">
                        {item.count} ({item.pct}%)
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </BentoCard>

          {/* Compact Quick Actions */}
          <BentoCard title={t('快捷入口')} subtitle={t('直达高频管理操作')}>
            <div className="grid grid-cols-2 gap-2">
              {[
                { key: 'nodes' as NavKey, icon: Server, title: '新增节点' },
                { key: 'proxies' as NavKey, icon: Layers, title: '部署入站' },
                { key: 'forwards' as NavKey, icon: ArrowUpDown, title: '端口转发' },
                { key: 'users' as NavKey, icon: Users, title: '车友配额' },
                { key: 'subscriptions' as NavKey, icon: Sparkles, title: '订阅工坊' },
                { key: 'settings_basic' as NavKey, icon: Database, title: '备份设置' },
              ].map((item) => {
                const Icon = item.icon;
                return (
                  <button
                    key={item.key}
                    type="button"
                    onClick={() => onNavigate?.(item.key)}
                    className="flex items-center gap-2 rounded-lg border border-divider/70 bg-default-50/40 px-3 py-2 text-left text-xs font-medium text-foreground transition-colors hover:border-default-300 hover:bg-default-100/60 cursor-pointer"
                  >
                    <Icon className="h-3.5 w-3.5 shrink-0 text-primary" />
                    <span className="truncate">{t(item.title)}</span>
                  </button>
                );
              })}
            </div>
          </BentoCard>

          {/* Recent Audit Activity */}
          <BentoCard
            title={t('最近操作动态')}
            action={
              onNavigate && (
                <Button
                  size="xs"
                  variant="ghost"
                  onClick={() => onNavigate('audit')}
                >
                  <span>{t('全部日志')}</span>
                  <ArrowRight className="h-3 w-3" />
                </Button>
              )
            }
            contentClassName="p-0"
          >
            {auditLogs.length === 0 ? (
              <div className="px-4 py-6 text-center text-xs text-default-400">
                {t('暂无操作记录')}
              </div>
            ) : (
              <div className="divide-y divide-divider/60">
                {auditLogs.slice(0, 5).map((log) => {
                  const meta = AUDIT_ACTION_META[log.action];
                  const actionLabel = meta ? t(meta.label) : String(log.action || '');
                  const actionColor = meta?.color || 'secondary';
                  const actorName = resolveAuditActor(
                    log.actor_id || log.actor,
                    userNameMap,
                    t
                  );
                  const targetName = resolveAuditTarget(
                    log.target,
                    nodeNameMap,
                    userNameMap,
                    t
                  );
                  const detailText = formatAuditDetailText(
                    log.action,
                    parseAuditDetail(log.detail),
                    t
                  );
                  return (
                    <div
                      key={log.id}
                      onClick={() => onNavigate?.('audit')}
                      className="flex flex-col gap-1 px-4 py-2.5 transition-colors hover:bg-default-50/60 cursor-pointer"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex min-w-0 items-center gap-1.5">
                          <Chip color={actionColor} size="sm">
                            {actionLabel}
                          </Chip>
                          {targetName && (
                            <span className="truncate text-xs font-medium text-foreground">
                              {targetName}
                            </span>
                          )}
                        </div>
                        <span className="shrink-0 font-mono text-[10px] text-default-400">
                          {formatTime(log.created_at)}
                        </span>
                      </div>
                      <div className="flex items-center justify-between gap-2 text-[11px] text-default-500">
                        <span className="truncate">
                          {detailText || t('操作人：{actor}', { actor: actorName })}
                        </span>
                        {detailText && (
                          <span className="shrink-0 font-mono text-[10px] text-default-400">
                            {actorName}
                          </span>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </BentoCard>
        </div>
      </div>
    </PageShell>
  );
}
