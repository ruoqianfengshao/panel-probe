import React, { useCallback, useEffect, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  ExternalLink,
  RefreshCw,
  Server,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
import { useI18n } from '../lib/i18n';
import { formatBytes } from '../lib/format';
import { cn } from '../lib/utils';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import {
  BentoCard,
  EmptyHint,
  ListRow,
  MetricBar,
  MetricCell,
  PageHeader,
  PageShell,
} from '../components/page-kit';
import type { NavKey } from '../App';

export function DashboardPage({
  onNavigate,
}: {
  onNavigate?: (key: NavKey) => void;
}) {
  const { t } = useI18n();
  const [data, setData] = useState<any>(null);
  const [nodes, setNodes] = useState<any[]>([]);
  const [loading, setLoading] = useState(true);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const [ov, ns] = await Promise.all([
        apiFetch('/overview'),
        apiFetch<{ items: any[] }>('/nodes').catch(() => ({ items: [] })),
      ]);
      setData(ov);
      setNodes(ns.items || []);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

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
  const rawChart: { date: string; up: number; down: number }[] =
    data.traffic_30d || [];
  const chart = (() => {
    if (rawChart.length === 0) return [];
    const byDate = new Map(rawChart.map((d) => [d.date, d]));
    const pad = (n: number) => String(n).padStart(2, '0');
    const now = new Date();
    const todayStr = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
    const latestRaw = rawChart[rawChart.length - 1]?.date || todayStr;
    const endStr = latestRaw > todayStr ? latestRaw : todayStr;
    const [ey, em, ed] = endStr.split('-').map(Number);
    const endDate = new Date(ey, (em || 1) - 1, ed || 1);

    const days: { date: string; up: number; down: number }[] = [];
    for (let i = 29; i >= 0; i--) {
      const dt = new Date(endDate);
      dt.setDate(endDate.getDate() - i);
      const key = `${dt.getFullYear()}-${pad(dt.getMonth() + 1)}-${pad(dt.getDate())}`;
      const hit = byDate.get(key);
      days.push(hit ? { date: key, up: hit.up, down: hit.down } : { date: key, up: 0, down: 0 });
    }
    return days;
  })();
  const maxDay = Math.max(1, ...chart.map((d) => d.up + d.down));

  const offlineNodes = nodes.filter(
    (item) => (item.node?.status || 'offline') !== 'online'
  );
  const errorNodes = nodes.filter((item) => Boolean(item.node?.last_error));
  const hasIssues = offlineNodes.length > 0 || errorNodes.length > 0;

  return (
    <PageShell>
      <PageHeader
        title={t('仪表盘')}
        subtitle={t('集群在线状态、节点负载与全网流量趋势')}
        badge={
          <Chip
            color={data.probe_connected ? 'success' : 'default'}
            variant="dot"
            size="sm"
          >
            {data.probe_connected ? t('monitor-probe 已联动') : t('内置探针心跳')}
          </Chip>
        }
        actions={
          <>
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
              onClick={load}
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

      {/* Cluster Health Banner (flyx-style) */}
      {!hasIssues ? (
        <div className="flex items-center justify-between gap-3 rounded-xl border border-success/25 bg-success/[0.06] px-4 py-3">
          <div className="flex items-center gap-2.5">
            <CheckCircle2 className="h-4 w-4 shrink-0 text-success" />
            <span className="text-xs font-medium text-foreground">
              {t('一切正常 · {online}/{total} 台节点在线运行，{inbounds} 条入站配置就绪', {
                online: data.nodes_online,
                total: data.nodes_total,
                inbounds: data.inbounds_count,
              })}
            </span>
          </div>
          {onNavigate && (
            <button
              type="button"
              onClick={() => onNavigate('nodes')}
              className="inline-flex items-center gap-1 text-xs font-medium text-default-600 hover:text-foreground cursor-pointer"
            >
              <span>{t('管理节点')}</span>
              <ArrowRight className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      ) : (
        <div className="overflow-hidden rounded-xl border border-warning/30 bg-warning/[0.06] divide-y divide-warning/20">
          {offlineNodes.length > 0 && (
            <div className="flex items-center justify-between gap-3 px-4 py-2.5">
              <div className="flex items-center gap-2.5 text-xs">
                <AlertTriangle className="h-4 w-4 shrink-0 text-warning" />
                <span className="font-medium text-foreground">
                  {t('{count} 台节点当前离线：', { count: offlineNodes.length })}
                </span>
                <span className="text-default-600 truncate max-w-md">
                  {offlineNodes
                    .slice(0, 4)
                    .map((n) => n.node?.name)
                    .join('、')}
                  {offlineNodes.length > 4 ? t(' 等') : ''}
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
          {errorNodes.length > 0 && (
            <div className="flex items-center justify-between gap-3 px-4 py-2.5">
              <div className="flex items-center gap-2.5 text-xs">
                <AlertTriangle className="h-4 w-4 shrink-0 text-danger" />
                <span className="font-medium text-foreground">
                  {t('{count} 台节点存在同步或内核告警', { count: errorNodes.length })}
                </span>
              </div>
              {onNavigate && (
                <button
                  type="button"
                  onClick={() => onNavigate('nodes')}
                  className="shrink-0 inline-flex items-center gap-1 text-xs font-medium text-danger-600 dark:text-danger-400 hover:underline cursor-pointer"
                >
                  <span>{t('查看详情')}</span>
                  <ArrowRight className="h-3 w-3" />
                </button>
              )}
            </div>
          )}
        </div>
      )}

      {/* Unified 4-Cell Metric Bar */}
      <MetricBar cols={4}>
        <MetricCell
          label={t('节点在线')}
          value={
            <>
              {data.nodes_online}
              <span className="ml-1 text-sm font-normal text-default-400">
                / {data.nodes_total}
              </span>
            </>
          }
          tone={data.nodes_online > 0 ? 'success' : 'default'}
          sub={
            data.probe_connected
              ? t('联动 {count} 个探针', {
                  count: Array.isArray(data.probe_nodes)
                    ? data.probe_nodes.length
                    : data.probe_nodes ?? 0,
                })
              : t('直连 Agent 心跳')
          }
        />
        <MetricCell
          label={t('活跃车友')}
          value={
            <>
              {data.members_active}
              <span className="ml-1 text-sm font-normal text-default-400">
                / {data.members_total}
              </span>
            </>
          }
          sub={t('统一凭证跨内核下发')}
        />
        <MetricCell
          label={t('累计已用流量')}
          value={formatBytes(totalTraffic)}
          sub={`↑ ${formatBytes(data.total_used_up)} · ↓ ${formatBytes(
            data.total_used_down
          )}`}
        />
        <MetricCell
          label={t('入站与转发')}
          value={
            <>
              {data.inbounds_count}
              <span className="mx-1 text-sm font-normal text-default-400">/</span>
              {data.forwards_count}
            </>
          }
          sub="sing-box · Xray · Snell"
        />
      </MetricBar>

      {/* 12-Col Bento Grid */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        {/* Left: Traffic Chart + Quick Node Grid */}
        <div className="space-y-4 lg:col-span-7">
          <BentoCard
            title={t('30 天全网流量趋势')}
            subtitle={t('每日上行 + 下行总流量')}
            action={
              <span className="font-mono text-[11px] tabular-nums text-default-500">
                {t('峰值 {val}', { val: formatBytes(maxDay) })}
              </span>
            }
          >
            {chart.length === 0 ? (
              <EmptyHint
                icon={<Activity className="h-4 w-4" />}
                title={t('暂无流量统计')}
                description={t('节点接入并产生代理或转发流量后，此处将自动绘制最近 30 天趋势图')}
                className="border-0 bg-transparent py-8"
              />
            ) : (
              <div className="flex h-44 items-end gap-1 pt-6">
                {chart.map((d, idx) => {
                  const total = d.up + d.down;
                  const pct =
                    total > 0 ? Math.max(4, Math.round((total / maxDay) * 100)) : 0;
                  const showLabel =
                    idx === 0 ||
                    idx === chart.length - 1 ||
                    (idx % 5 === 0 && idx < chart.length - 3);
                  return (
                    <div
                      key={d.date}
                      className="group relative flex flex-1 min-w-0 flex-col items-center gap-1.5"
                    >
                      <div className="pointer-events-none absolute -top-9 z-10 hidden whitespace-nowrap rounded-md border border-divider bg-content1 px-2 py-1 text-[10px] font-mono text-foreground shadow-md group-hover:block">
                        {d.date} · {formatBytes(total)}
                      </div>
                      <div className="flex h-36 w-full items-end">
                        {total > 0 ? (
                          <div
                            className="w-full rounded-t bg-foreground/75 transition-all group-hover:bg-foreground dark:bg-primary/80 dark:group-hover:bg-primary"
                            style={{ height: `${pct}%` }}
                          />
                        ) : (
                          <div className="h-[2px] w-full rounded-full bg-default-200/80 transition-colors group-hover:bg-default-400 dark:bg-default-100" />
                        )}
                      </div>
                      <span className="h-3.5 whitespace-nowrap font-mono text-[9px] tabular-nums text-default-400">
                        {showLabel ? d.date.slice(5) : ''}
                      </span>
                    </div>
                  );
                })}
              </div>
            )}
          </BentoCard>

          <BentoCard
            title={t('节点实时快照')}
            subtitle={t('共 {count} 台受管服务器', { count: nodes.length })}
            action={
              onNavigate && (
                <Button
                  size="xs"
                  variant="ghost"
                  onClick={() => onNavigate('nodes')}
                >
                  <span>{t('查看全部')}</span>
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
                  const memPct =
                    m && m.mem_total_bytes > 0
                      ? Math.round((m.mem_used_bytes / m.mem_total_bytes) * 100)
                      : null;
                  return (
                    <div
                      key={n.id}
                      onClick={() => onNavigate?.('nodes')}
                      className="flex items-center justify-between gap-3 bg-content1 px-4 py-3 transition-colors hover:bg-default-50/70 cursor-pointer"
                    >
                      <div className="flex min-w-0 items-center gap-2.5">
                        <span
                          className={cn(
                            'h-2 w-2 shrink-0 rounded-full',
                            online ? 'bg-success' : 'bg-default-300'
                          )}
                        />
                        <div className="min-w-0">
                          <div className="flex items-center gap-1.5 text-xs font-medium text-foreground">
                            {n.flag_emoji && <span>{n.flag_emoji}</span>}
                            <span className="truncate">{n.name}</span>
                          </div>
                          <div className="truncate font-mono text-[10px] text-default-400">
                            {n.public_host}
                          </div>
                        </div>
                      </div>
                      <div className="shrink-0 text-right font-mono text-[11px] tabular-nums text-default-500">
                        {m ? (
                          <>
                            <div>CPU {m.cpu_percent.toFixed(0)}%</div>
                            <div className="text-[10px] text-default-400">
                              MEM {memPct ?? 0}%
                            </div>
                          </>
                        ) : (
                          <span className="text-[10px] text-default-400">
                            {online ? t('在线') : t('离线')}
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

        {/* Right: Quick Nav & Kernel Summary */}
        <div className="space-y-4 lg:col-span-5">
          <BentoCard title={t('常用操作')} subtitle={t('快速直达核心管理模块')}>
            <div className="grid grid-cols-2 gap-2">
              {[
                { key: 'nodes' as NavKey, title: '新增受管节点', desc: '获取非 root 安装命令' },
                { key: 'proxies' as NavKey, title: '批量部署入站', desc: '向多节点下发协议模板' },
                { key: 'forwards' as NavKey, title: '配置端口转发', desc: '中转入口与多跳出站' },
                { key: 'users' as NavKey, title: '管理车友凭证', desc: '配额限制与限时开放' },
                { key: 'subscriptions' as NavKey, title: '混编订阅工坊', desc: '分流规则与链式代理组' },
                { key: 'settings_basic' as NavKey, title: '域名与备份', desc: '入口域名与 SQLite 热备份' },
              ].map((item) => (
                <button
                  key={item.key}
                  type="button"
                  onClick={() => onNavigate?.(item.key)}
                  className="flex flex-col items-start rounded-lg border border-divider/70 bg-default-50/40 p-3 text-left transition-colors hover:border-default-300 hover:bg-default-100/60 cursor-pointer"
                >
                  <span className="text-xs font-medium text-foreground">
                    {t(item.title)}
                  </span>
                  <span className="mt-0.5 text-[11px] text-default-500">
                    {t(item.desc)}
                  </span>
                </button>
              ))}
            </div>
          </BentoCard>

          <BentoCard
            title={t('异常与内核状态')}
            subtitle={t('实时检查配置同步与内核进程')}
            contentClassName="p-0"
          >
            {nodes.length === 0 ? (
              <div className="px-4 py-8 text-center text-xs text-default-400">
                {t('暂无节点数据')}
              </div>
            ) : (
              <div className="divide-y divide-divider/60">
                {nodes.slice(0, 6).map((item) => {
                  const n = item.node;
                  const kernels: any[] = item.kernels || [];
                  const enabledKernels = kernels.filter((k) => k.enabled);
                  const status =
                    n.last_error
                      ? 'danger'
                      : n.status === 'online'
                      ? 'success'
                      : 'muted';
                  return (
                    <ListRow
                      key={n.id}
                      status={status}
                      title={
                        <span className="text-xs">
                          {n.flag_emoji ? `${n.flag_emoji} ` : ''}
                          {n.name}
                        </span>
                      }
                      meta={
                        n.last_error ? (
                          <span className="text-danger truncate max-w-[220px]">
                            {n.last_error}
                          </span>
                        ) : (
                          <span>
                            Revision #{n.applied_revision ?? 0} ·{' '}
                            {enabledKernels.length > 0
                              ? enabledKernels
                                  .map((k) => `${k.kernel_type}(${k.running_status})`)
                                  .join(', ')
                              : t('未启用内核')}
                          </span>
                        )
                      }
                      right={
                        <Chip
                          color={n.status === 'online' ? 'success' : 'default'}
                          size="sm"
                        >
                          {n.status === 'online' ? t('在线') : t('离线')}
                        </Chip>
                      }
                      onClick={() => onNavigate?.('nodes')}
                    />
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
