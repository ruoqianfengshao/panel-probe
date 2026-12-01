import React, { useEffect, useState } from 'react';
import { Server, Users, Activity, ArrowUpDown, ExternalLink, RefreshCw } from 'lucide-react';
import { apiFetch } from '../lib/api';
import { formatBytes } from '../lib/format';
import { Badge, Button, Card } from '../components/ui/primitives';

export function DashboardPage() {
  const [data, setData] = useState<any>(null);
  const [loading, setLoading] = useState(true);

  async function load() {
    setLoading(true);
    try {
      const res = await apiFetch('/overview');
      setData(res);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    load();
  }, []);

  if (!data) {
    return <div className="py-12 text-center text-sm text-zinc-400">正在加载总览数据...</div>;
  }

  const totalTraffic = (data.total_used_up || 0) + (data.total_used_down || 0);
  const chart: { date: string; up: number; down: number }[] = data.traffic_30d || [];
  const maxDay = Math.max(1, ...chart.map((d) => d.up + d.down));

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight">基础设施总览</h1>
          <p className="text-xs text-zinc-400">节点在线状态、多内核代理与 30 天全网流量趋势</p>
        </div>
        <div className="flex items-center gap-2">
          <a
            href="/status"
            target="_blank"
            rel="noreferrer"
            className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-800/80 px-3 py-1.5 text-xs font-medium hover:bg-zinc-700"
          >
            <ExternalLink className="h-3.5 w-3.5" /> 公开状态页
          </a>
          <Button size="sm" variant="secondary" onClick={load} disabled={loading}>
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} /> 刷新
          </Button>
        </div>
      </div>

      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <Card>
          <div className="flex items-center justify-between text-xs text-zinc-400">
            <span>节点在线</span>
            <Server className="h-4 w-4 text-indigo-400" />
          </div>
          <div className="mt-2 text-2xl font-bold">
            {data.nodes_online} <span className="text-sm font-normal text-zinc-500">/ {data.nodes_total}</span>
          </div>
          <div className="mt-2">
            <Badge tone={data.probe_connected ? 'emerald' : 'zinc'}>
              {data.probe_connected ? 'monitor-probe 已联动' : '独立探针心跳'}
            </Badge>
          </div>
        </Card>

        <Card>
          <div className="flex items-center justify-between text-xs text-zinc-400">
            <span>活跃车友</span>
            <Users className="h-4 w-4 text-emerald-400" />
          </div>
          <div className="mt-2 text-2xl font-bold">
            {data.members_active} <span className="text-sm font-normal text-zinc-500">/ {data.members_total}</span>
          </div>
          <p className="mt-2 text-xs text-zinc-500">统一身份凭证自动同步下发</p>
        </Card>

        <Card>
          <div className="flex items-center justify-between text-xs text-zinc-400">
            <span>累计已用流量</span>
            <Activity className="h-4 w-4 text-amber-400" />
          </div>
          <div className="mt-2 text-2xl font-bold">{formatBytes(totalTraffic)}</div>
          <p className="mt-2 text-xs text-zinc-500">
            上行 {formatBytes(data.total_used_up)} · 下行 {formatBytes(data.total_used_down)}
          </p>
        </Card>

        <Card>
          <div className="flex items-center justify-between text-xs text-zinc-400">
            <span>代理与转发规则</span>
            <ArrowUpDown className="h-4 w-4 text-sky-400" />
          </div>
          <div className="mt-2 text-2xl font-bold">
            {data.inbounds_count} <span className="text-sm font-normal text-zinc-500">入站 / {data.forwards_count} 转发</span>
          </div>
          <p className="mt-2 text-xs text-zinc-500">sing-box · Xray · Snell</p>
        </Card>
      </div>

      <Card>
        <div className="mb-4 flex items-center justify-between">
          <h2 className="text-sm font-semibold">30 天全网流量趋势</h2>
          <span className="text-xs text-zinc-400">按日聚合（上行 + 下行）</span>
        </div>
        {chart.length === 0 ? (
          <div className="py-12 text-center text-xs text-zinc-500">
            暂无流量统计记录，节点接入并产生流量后将自动绘制趋势图
          </div>
        ) : (
          <div className="flex h-44 items-end gap-1.5 pt-4">
            {chart.map((d) => {
              const total = d.up + d.down;
              const pct = Math.max(4, Math.round((total / maxDay) * 100));
              return (
                <div key={d.date} className="group relative flex flex-1 flex-col items-center gap-1">
                  <div className="pointer-events-none absolute -top-8 hidden rounded bg-zinc-800 px-2 py-0.5 text-[10px] whitespace-nowrap text-zinc-100 group-hover:block">
                    {d.date}: {formatBytes(total)}
                  </div>
                  <div
                    className="w-full rounded-t bg-indigo-500/80 transition hover:bg-indigo-400"
                    style={{ height: `${pct}%` }}
                  />
                  <span className="text-[9px] text-zinc-500">{d.date.slice(5)}</span>
                </div>
              );
            })}
          </div>
        )}
      </Card>
    </div>
  );
}
