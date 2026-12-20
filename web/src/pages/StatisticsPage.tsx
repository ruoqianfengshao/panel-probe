import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  BarChart3,
  Filter,
  Layers,
  RefreshCw,
  Server,
  Users,
  X,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
import { formatBytes } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { cn } from '../lib/utils';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import { Select } from '../components/ui/input';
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
  FilterPills,
  MetricCell,
  PageHeader,
  PageShell,
  PageTabs,
  PaginationBar,
} from '../components/page-kit';

type DimTab = 'nodes' | 'users' | 'inbounds';

function padDailySeries(
  raw: { date: string; up: number; down: number; total: number }[],
  days: number
) {
  const byDate = new Map(raw.map((d) => [d.date, d]));
  const pad = (n: number) => String(n).padStart(2, '0');
  const now = new Date();
  const todayStr = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(
    now.getDate()
  )}`;
  const latestRaw = raw[raw.length - 1]?.date || todayStr;
  const endStr = latestRaw > todayStr ? latestRaw : todayStr;
  const [ey, em, ed] = endStr.split('-').map(Number);
  const endDate = new Date(ey, (em || 1) - 1, ed || 1);

  const out: { date: string; up: number; down: number; total: number }[] = [];
  for (let i = days - 1; i >= 0; i--) {
    const dt = new Date(endDate);
    dt.setDate(endDate.getDate() - i);
    const key = `${dt.getFullYear()}-${pad(dt.getMonth() + 1)}-${pad(
      dt.getDate()
    )}`;
    const hit = byDate.get(key);
    out.push(hit || { date: key, up: 0, down: 0, total: 0 });
  }
  return out;
}

export function StatisticsPage() {
  const { t } = useI18n();
  const [days, setDays] = useState<7 | 30 | 90>(30);
  const [nodeFilter, setNodeFilter] = useState('');
  const [userFilter, setUserFilter] = useState('');
  const [dimTab, setDimTab] = useState<DimTab>('nodes');
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(15);
  const [loading, setLoading] = useState(false);
  const [stats, setStats] = useState<any>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const qs = new URLSearchParams({ days: String(days) });
      if (nodeFilter) qs.set('node_id', nodeFilter);
      if (userFilter) qs.set('user_id', userFilter);
      const res = await apiFetch<any>(`/statistics?${qs.toString()}`);
      setStats(res);
    } catch (err: any) {
      toast.error(err.message || t('加载流量统计失败'));
    } finally {
      setLoading(false);
    }
  }, [days, nodeFilter, userFilter, t]);

  useEffect(() => {
    load();
  }, [load]);

  const dailySeries = useMemo(() => {
    const raw = stats?.daily || [];
    return padDailySeries(raw, days);
  }, [stats, days]);

  const maxDay = useMemo(
    () => Math.max(1, ...dailySeries.map((d) => d.total)),
    [dailySeries]
  );

  const byNode: any[] = stats?.by_node || [];
  const byUser: any[] = stats?.by_user || [];
  const byInbound: any[] = stats?.by_inbound || [];

  const totalNodeTraffic = useMemo(
    () => Math.max(1, byNode.reduce((acc, r) => acc + (r.total_bytes || 0), 0)),
    [byNode]
  );
  const totalUserTraffic = useMemo(
    () => Math.max(1, byUser.reduce((acc, r) => acc + (r.period_total || 0), 0)),
    [byUser]
  );
  const totalInboundTraffic = useMemo(
    () => Math.max(1, byInbound.reduce((acc, r) => acc + (r.total_bytes || 0), 0)),
    [byInbound]
  );

  const activeRows =
    dimTab === 'nodes' ? byNode : dimTab === 'users' ? byUser : byInbound;
  const pagedRows = useMemo(() => {
    const start = (page - 1) * pageSize;
    return activeRows.slice(start, start + pageSize);
  }, [activeRows, page, pageSize]);

  const summary = stats?.summary || {};
  const labelStep = days <= 7 ? 1 : days <= 30 ? 5 : 15;

  return (
    <PageShell>
      <PageHeader
        title={t('流量统计')}
        subtitle={t('多维度分析节点负载、用户消耗与入站协议分布')}
        actions={
          <div className="flex flex-wrap items-center gap-2">
            <FilterPills
              active={String(days)}
              onChange={(v) => {
                setDays(Number(v) as 7 | 30 | 90);
                setPage(1);
              }}
              items={[
                { id: '7', label: t('近 7 天') },
                { id: '30', label: t('近 30 天') },
                { id: '90', label: t('近 90 天') },
              ]}
            />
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
          </div>
        }
      />

      {/* Filter Bar */}
      <div className="flex flex-wrap items-center gap-2.5">
        <div className="flex items-center gap-1.5 text-xs text-default-500">
          <Filter className="h-3.5 w-3.5" />
          <span>{t('维度筛选')}:</span>
        </div>
        <div className="w-48">
          <Select
            value={nodeFilter}
            onValueChange={(val) => {
              setNodeFilter(val);
              setPage(1);
            }}
            searchable
            clearable
            placeholder={t('全部节点')}
            options={[
              { value: '', label: t('全部节点') },
              ...byNode.map((n) => ({
                value: n.node_id,
                label: `${n.flag_emoji ? `${n.flag_emoji} ` : ''}${n.node_name}`,
              })),
            ]}
          />
        </div>

        <div className="w-44">
          <Select
            value={userFilter}
            onValueChange={(val) => {
              setUserFilter(val);
              setPage(1);
            }}
            searchable
            clearable
            placeholder={t('全部用户')}
            options={[
              { value: '', label: t('全部用户') },
              ...byUser.map((u) => ({
                value: u.user_id,
                label: u.username,
              })),
            ]}
          />
        </div>

        {(nodeFilter || userFilter) && (
          <Button
            size="xs"
            variant="ghost"
            onClick={() => {
              setNodeFilter('');
              setUserFilter('');
              setPage(1);
            }}
          >
            <X className="h-3.5 w-3.5" />
            <span>{t('清除筛选')}</span>
          </Button>
        )}
      </div>

      {/* KPI Strip */}
      <div className="grid grid-cols-2 gap-px overflow-hidden rounded-xl border border-divider/80 bg-divider/80 lg:grid-cols-4">
        <MetricCell
          label={t('{days} 天总流量', { days })}
          value={formatBytes(summary.total_bytes || 0)}
          sub={
            <span className="inline-flex items-center gap-2 font-mono">
              <span className="inline-flex items-center gap-0.5">
                <ArrowUp className="h-3 w-3 text-chart-up" />
                {formatBytes(summary.total_up || 0)}
              </span>
              <span className="inline-flex items-center gap-0.5">
                <ArrowDown className="h-3 w-3 text-chart-down" />
                {formatBytes(summary.total_down || 0)}
              </span>
            </span>
          }
        />
        <MetricCell
          label={t('日均流量')}
          value={formatBytes(summary.avg_daily_bytes || 0)}
          sub={t('统计窗口 {days} 天', { days })}
        />
        <MetricCell
          label={t('单日峰值')}
          value={formatBytes(summary.peak_bytes || 0)}
          sub={summary.peak_date ? t('发生于 {date}', { date: summary.peak_date }) : t('暂无峰值')}
          tone={(summary.peak_bytes || 0) > 0 ? 'success' : 'default'}
        />
        <MetricCell
          label={t('活跃节点 / 用户')}
          value={`${summary.active_nodes || 0} / ${summary.active_users || 0}`}
          sub={t('当前实时在线 {ips} IP', { ips: summary.online_ips ?? 0 })}
          tone={(summary.online_ips || 0) > 0 ? 'success' : 'default'}
        />
      </div>

      {/* Stacked Daily Trend */}
      <BentoCard
        title={t('{days} 天上行 / 下行流量趋势', { days })}
        subtitle={t('浅蓝为上行流量，深蓝为下行流量')}
        action={
          <div className="flex items-center gap-3 text-[11px] text-default-500">
            <span className="inline-flex items-center gap-1.5">
              <span className="h-2 w-2 rounded-xs bg-chart-up" />
              {t('上行')}
            </span>
            <span className="inline-flex items-center gap-1.5">
              <span className="h-2 w-2 rounded-xs bg-chart-down" />
              {t('下行')}
            </span>
            <span className="font-mono tabular-nums">
              {t('峰值 {val}', { val: formatBytes(maxDay) })}
            </span>
          </div>
        }
      >
        <div className="flex h-48 items-end gap-1 pt-6">
          {dailySeries.map((d, idx) => {
            const totalPct =
              d.total > 0 ? Math.max(4, Math.round((d.total / maxDay) * 100)) : 0;
            const upRatio = d.total > 0 ? Math.round((d.up / d.total) * 100) : 0;
            const downRatio = d.total > 0 ? 100 - upRatio : 0;
            const showLabel =
              idx === 0 ||
              idx === dailySeries.length - 1 ||
              (idx % labelStep === 0 && idx < dailySeries.length - 2);
            return (
              <div
                key={d.date}
                className="group relative flex flex-1 min-w-0 flex-col items-center gap-1.5"
              >
                <div className="pointer-events-none absolute -top-12 z-20 hidden whitespace-nowrap rounded-md border border-divider bg-content1 px-2.5 py-1.5 text-[10px] font-mono text-foreground shadow-lg group-hover:block">
                  <div className="font-semibold">{d.date}</div>
                  <div className="text-default-500">
                    ↑ {formatBytes(d.up)} · ↓ {formatBytes(d.down)} · {formatBytes(d.total)}
                  </div>
                </div>
                <div className="flex h-36 w-full items-end">
                  {d.total > 0 ? (
                    <div
                      className="flex w-full flex-col overflow-hidden rounded-t transition-opacity group-hover:opacity-90"
                      style={{ height: `${totalPct}%` }}
                    >
                      {upRatio > 0 && (
                        <div
                          className="w-full bg-chart-up"
                          style={{ height: `${upRatio}%` }}
                        />
                      )}
                      {downRatio > 0 && (
                        <div
                          className="w-full bg-chart-down"
                          style={{ height: `${downRatio}%` }}
                        />
                      )}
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
      </BentoCard>

      {/* Dimension Tabs */}
      <PageTabs<DimTab>
        active={dimTab}
        onChange={(next) => {
          setDimTab(next);
          setPage(1);
        }}
        items={[
          {
            id: 'nodes',
            label: t('节点流量明细'),
            count: byNode.length,
            icon: <Server className="h-3.5 w-3.5" />,
          },
          {
            id: 'users',
            label: t('用户流量明细'),
            count: byUser.length,
            icon: <Users className="h-3.5 w-3.5" />,
          },
          {
            id: 'inbounds',
            label: t('入站协议分布'),
            count: byInbound.length,
            icon: <Layers className="h-3.5 w-3.5" />,
          },
        ]}
      />

      {activeRows.length === 0 ? (
        <EmptyHint
          icon={<BarChart3 className="h-4 w-4" />}
          title={t('暂无统计数据')}
          description={t('所选时间窗口或筛选条件下尚未产生流量记录')}
        />
      ) : dimTab === 'nodes' ? (
        <BentoCard contentClassName="p-0 overflow-x-auto">
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>{t('节点')}</TableHead>
                <TableHead>{t('状态')}</TableHead>
                <TableHead>{t('区间上行')}</TableHead>
                <TableHead>{t('区间下行')}</TableHead>
                <TableHead>{t('区间总流量')}</TableHead>
                <TableHead>{t('占比')}</TableHead>
                <TableHead>{t('活跃用户 / 入站')}</TableHead>
                <TableHead>{t('在线 IP')}</TableHead>
                <TableHead>{t('端口转发累计')}</TableHead>
                <TableHead className="text-right">{t('操作')}</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {pagedRows.map((n) => {
                const share =
                  n.total_bytes > 0
                    ? Math.round((n.total_bytes / totalNodeTraffic) * 1000) / 10
                    : 0;
                return (
                  <TableRow key={n.node_id}>
                    <TableCell className="font-medium text-foreground">
                      <span className="inline-flex items-center gap-1.5">
                        {n.flag_emoji && <span>{n.flag_emoji}</span>}
                        <span>{n.node_name}</span>
                        {n.region_code && (
                          <span className="font-mono text-[10px] text-default-400">
                            {n.region_code}
                          </span>
                        )}
                      </span>
                    </TableCell>
                    <TableCell>
                      <Chip
                        size="sm"
                        color={n.status === 'online' ? 'success' : 'default'}
                      >
                        {n.status === 'online' ? t('在线') : t('离线')}
                      </Chip>
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums">
                      {formatBytes(n.uplink_bytes)}
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums">
                      {formatBytes(n.downlink_bytes)}
                    </TableCell>
                    <TableCell className="font-mono text-xs font-semibold tabular-nums">
                      {formatBytes(n.total_bytes)}
                    </TableCell>
                    <TableCell className="min-w-[110px]">
                      <div className="flex items-center gap-2">
                        <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-default-100">
                          <div
                            className="h-full rounded-full bg-chart-down"
                            style={{ width: `${Math.min(100, share)}%` }}
                          />
                        </div>
                        <span className="w-10 text-right font-mono text-[11px] tabular-nums text-default-500">
                          {share}%
                        </span>
                      </div>
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums text-default-600">
                      {n.active_users} / {n.active_inbounds}
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums">
                      <Chip
                        size="sm"
                        color={(n.online_ips || 0) > 0 ? 'success' : 'default'}
                      >
                        {n.online_ips ?? 0}
                      </Chip>
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums text-default-500">
                      {formatBytes(n.forward_total_bytes)}
                    </TableCell>
                    <TableCell className="text-right">
                      <Button
                        size="xs"
                        variant="ghost"
                        onClick={() => {
                          setNodeFilter(
                            nodeFilter === n.node_id ? '' : n.node_id
                          );
                          setPage(1);
                        }}
                      >
                        {nodeFilter === n.node_id ? t('取消钻取') : t('钻取')}
                      </Button>
                    </TableCell>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
        </BentoCard>
      ) : dimTab === 'users' ? (
        <BentoCard contentClassName="p-0 overflow-x-auto">
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>{t('用户')}</TableHead>
                <TableHead>{t('套餐 / 状态')}</TableHead>
                <TableHead>{t('区间上行')}</TableHead>
                <TableHead>{t('区间下行')}</TableHead>
                <TableHead>{t('区间总流量')}</TableHead>
                <TableHead>{t('占比')}</TableHead>
                <TableHead>{t('累计总流量 / 配额')}</TableHead>
                <TableHead>{t('转发累计')}</TableHead>
                <TableHead>{t('在线 IP')}</TableHead>
                <TableHead>{t('活跃节点')}</TableHead>
                <TableHead className="text-right">{t('操作')}</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {pagedRows.map((u) => {
                const share =
                  u.period_total > 0
                    ? Math.round((u.period_total / totalUserTraffic) * 1000) / 10
                    : 0;
                const quotaPct =
                  u.traffic_limit_bytes > 0
                    ? Math.min(
                        100,
                        Math.round((u.lifetime_total / u.traffic_limit_bytes) * 100)
                      )
                    : 0;
                return (
                  <TableRow key={u.user_id}>
                    <TableCell className="font-medium text-foreground">
                      {u.username}
                    </TableCell>
                    <TableCell>
                      <div className="flex items-center gap-1.5">
                        {u.plan_name && (
                          <Chip size="sm" variant="flat" color="secondary">
                            {u.plan_name}
                          </Chip>
                        )}
                        <Chip
                          size="sm"
                          color={u.status === 'active' ? 'success' : 'warning'}
                        >
                          {u.status}
                        </Chip>
                      </div>
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums">
                      {formatBytes(u.period_up)}
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums">
                      {formatBytes(u.period_down)}
                    </TableCell>
                    <TableCell className="font-mono text-xs font-semibold tabular-nums">
                      {formatBytes(u.period_total)}
                    </TableCell>
                    <TableCell className="min-w-[100px]">
                      <div className="flex items-center gap-2">
                        <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-default-100">
                          <div
                            className="h-full rounded-full bg-chart-down"
                            style={{ width: `${Math.min(100, share)}%` }}
                          />
                        </div>
                        <span className="w-10 text-right font-mono text-[11px] tabular-nums text-default-500">
                          {share}%
                        </span>
                      </div>
                    </TableCell>
                    <TableCell className="min-w-[140px]">
                      <div className="font-mono text-[11px] tabular-nums">
                        {formatBytes(u.lifetime_total)}
                        {u.traffic_limit_bytes > 0
                          ? ` / ${formatBytes(u.traffic_limit_bytes)}`
                          : ` / ∞`}
                      </div>
                      {u.traffic_limit_bytes > 0 && (
                        <div className="mt-1 h-1 w-full overflow-hidden rounded-full bg-default-100">
                          <div
                            className={cn(
                              'h-full rounded-full',
                              quotaPct >= 90 ? 'bg-danger' : 'bg-success'
                            )}
                            style={{ width: `${quotaPct}%` }}
                          />
                        </div>
                      )}
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums text-default-500">
                      {formatBytes(u.forward_used_total)}
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums">
                      <Chip
                        size="sm"
                        color={(u.online_ips || 0) > 0 ? 'success' : 'default'}
                      >
                        {u.online_ips ?? 0}
                      </Chip>
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums text-default-600">
                      {u.active_nodes}
                    </TableCell>
                    <TableCell className="text-right">
                      <Button
                        size="xs"
                        variant="ghost"
                        onClick={() => {
                          setUserFilter(
                            userFilter === u.user_id ? '' : u.user_id
                          );
                          setPage(1);
                        }}
                      >
                        {userFilter === u.user_id ? t('取消钻取') : t('钻取')}
                      </Button>
                    </TableCell>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
        </BentoCard>
      ) : (
        <BentoCard contentClassName="p-0 overflow-x-auto">
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>{t('入站 Tag')}</TableHead>
                <TableHead>{t('协议')}</TableHead>
                <TableHead>{t('所属节点')}</TableHead>
                <TableHead>{t('区间上行')}</TableHead>
                <TableHead>{t('区间下行')}</TableHead>
                <TableHead>{t('区间总流量')}</TableHead>
                <TableHead>{t('占比')}</TableHead>
                <TableHead>{t('活跃用户')}</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {pagedRows.map((inb) => {
                const share =
                  inb.total_bytes > 0
                    ? Math.round((inb.total_bytes / totalInboundTraffic) * 1000) / 10
                    : 0;
                return (
                  <TableRow key={`${inb.node_id}-${inb.inbound_id}`}>
                    <TableCell className="font-mono text-xs font-medium text-foreground">
                      {inb.tag}
                    </TableCell>
                    <TableCell>
                      <Chip size="sm" color="secondary" variant="flat">
                        {String(inb.protocol || 'unknown').toUpperCase()}
                      </Chip>
                    </TableCell>
                    <TableCell className="text-xs text-default-600">
                      {inb.node_name}
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums">
                      {formatBytes(inb.uplink_bytes)}
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums">
                      {formatBytes(inb.downlink_bytes)}
                    </TableCell>
                    <TableCell className="font-mono text-xs font-semibold tabular-nums">
                      {formatBytes(inb.total_bytes)}
                    </TableCell>
                    <TableCell className="min-w-[110px]">
                      <div className="flex items-center gap-2">
                        <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-default-100">
                          <div
                            className="h-full rounded-full bg-chart-down"
                            style={{ width: `${Math.min(100, share)}%` }}
                          />
                        </div>
                        <span className="w-10 text-right font-mono text-[11px] tabular-nums text-default-500">
                          {share}%
                        </span>
                      </div>
                    </TableCell>
                    <TableCell className="font-mono text-xs tabular-nums text-default-600">
                      {inb.active_users}
                    </TableCell>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
        </BentoCard>
      )}

      <PaginationBar
        page={page}
        pageSize={pageSize}
        total={activeRows.length}
        onPageChange={setPage}
        onPageSizeChange={(ps) => {
          setPageSize(ps);
          setPage(1);
        }}
        pageSizeOptions={[15, 30, 50, 100]}
      />
    </PageShell>
  );
}
