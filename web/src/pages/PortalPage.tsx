import React, { useEffect, useState } from 'react';
import { QRCodeSVG } from 'qrcode.react';
import { Copy, Check, ExternalLink, ShieldCheck, Activity, Sparkles } from 'lucide-react';
import { apiFetch } from '../lib/api';
import { copyText, formatBytes, formatDateShort, formatTime } from '../lib/format';
import { Badge, Button, Card, ProgressBar } from '../components/ui/primitives';

interface PortalData {
  username: string;
  status: string;
  plan_name: string;
  traffic_used_up: number;
  traffic_used_down: number;
  traffic_limit_bytes: number;
  reset_day?: number | null;
  expires_at?: number | null;
  pull_allowed: boolean;
  sub_open_until?: number | null;
  sub_url: string;
  nodes: { name: string; protocol: string; uri: string }[];
}

export function PortalPage({ token }: { token: string }) {
  const [data, setData] = useState<PortalData | null>(null);
  const [err, setErr] = useState('');
  const [copiedKey, setCopiedKey] = useState('');

  useEffect(() => {
    apiFetch<PortalData>(`/api/portal/${token}`, {}, true)
      .then(setData)
      .catch((e) => setErr(e.message || '订阅不存在或已失效'));
  }, [token]);

  async function handleCopy(key: string, value: string) {
    if (await copyText(value)) {
      setCopiedKey(key);
      setTimeout(() => setCopiedKey(''), 1800);
    }
  }

  if (err) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-zinc-950 p-4">
        <Card className="max-w-md text-center">
          <h2 className="text-lg font-semibold text-rose-400">无法访问订阅页</h2>
          <p className="mt-2 text-sm text-zinc-400">{err}</p>
        </Card>
      </div>
    );
  }

  if (!data) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-zinc-950 text-sm text-zinc-400">
        正在加载你的专属订阅信息...
      </div>
    );
  }

  const totalUsed = data.traffic_used_up + data.traffic_used_down;
  const subMihomo = `${data.sub_url}?client=mihomo`;
  const subSingbox = `${data.sub_url}?client=sing-box`;
  const subBase64 = `${data.sub_url}?client=base64`;

  return (
    <div className="min-h-screen bg-zinc-950 px-4 py-10 text-zinc-100">
      <div className="mx-auto max-w-3xl space-y-6">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-3">
            <div className="flex h-11 w-11 items-center justify-center rounded-xl bg-indigo-600/20 text-indigo-400">
              <Sparkles className="h-6 w-6" />
            </div>
            <div>
              <h1 className="text-xl font-bold">{data.username} 的专属节点通行证</h1>
              <p className="text-xs text-zinc-400">套餐：{data.plan_name}</p>
            </div>
          </div>
          <div className="flex items-center gap-2">
            <Badge tone={data.status === 'active' ? 'emerald' : 'rose'}>
              {data.status === 'active' ? '正常可用' : data.status}
            </Badge>
            <a
              href="/status"
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1 rounded-full border border-zinc-800 px-3 py-1 text-xs text-zinc-400 hover:text-zinc-100"
            >
              <Activity className="h-3.5 w-3.5" /> 节点状态页
            </a>
          </div>
        </div>

        <Card className="space-y-4">
          <div className="flex flex-wrap items-end justify-between gap-2">
            <div>
              <div className="text-xs text-zinc-400">本月已用流量</div>
              <div className="mt-1 text-2xl font-bold">
                {formatBytes(totalUsed)}
                <span className="ml-2 text-sm font-normal text-zinc-400">
                  / {data.traffic_limit_bytes > 0 ? formatBytes(data.traffic_limit_bytes) : '不限量'}
                </span>
              </div>
            </div>
            <div className="text-right text-xs text-zinc-400 space-y-1">
              <div>有效期：{formatDateShort(data.expires_at)}</div>
              {data.reset_day && <div>每月 {data.reset_day} 日自动清零</div>}
            </div>
          </div>

          {data.traffic_limit_bytes > 0 && (
            <ProgressBar value={totalUsed} max={data.traffic_limit_bytes} />
          )}

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-zinc-800 pt-3 text-xs text-zinc-400">
            <span>上行 {formatBytes(data.traffic_used_up)} · 下行 {formatBytes(data.traffic_used_down)}</span>
            <span className="inline-flex items-center gap-1">
              <ShieldCheck className="h-3.5 w-3.5 text-emerald-400" />
              {data.pull_allowed
                ? data.sub_open_until
                  ? `订阅限时开放至 ${formatTime(data.sub_open_until)}`
                  : '订阅拉取已开放'
                : '订阅拉取已锁定（请联系管理员临时开放更新）'}
            </span>
          </div>
        </Card>

        <Card className="grid gap-6 md:grid-cols-[1fr_180px] items-center">
          <div className="space-y-4">
            <div>
              <h2 className="text-sm font-semibold">自适应订阅链接（推荐直接复制）</h2>
              <p className="mt-1 text-xs text-zinc-400">
                同一个地址会自动识别 Clash Verge / Mihomo / sing-box / Shadowrocket / Surge 客户端格式。
              </p>
            </div>

            <div className="flex items-center gap-2 rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2">
              <code className="flex-1 truncate text-xs text-indigo-300">{data.sub_url}</code>
              <Button size="sm" onClick={() => handleCopy('main', data.sub_url)}>
                {copiedKey === 'main' ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                {copiedKey === 'main' ? '已复制' : '复制'}
              </Button>
            </div>

            <div className="flex flex-wrap gap-2">
              <a
                href={`clash://install-config?url=${encodeURIComponent(subMihomo)}`}
                className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-500"
              >
                <ExternalLink className="h-3.5 w-3.5" /> 一键导入 Clash / Mihomo
              </a>
              <Button size="sm" variant="secondary" onClick={() => handleCopy('sb', subSingbox)}>
                {copiedKey === 'sb' ? '已复制' : '复制 sing-box 链接'}
              </Button>
              <Button size="sm" variant="secondary" onClick={() => handleCopy('b64', subBase64)}>
                {copiedKey === 'b64' ? '已复制' : '复制 Base64 / 小火箭'}
              </Button>
            </div>
          </div>

          <div className="flex flex-col items-center justify-center rounded-xl bg-white p-3">
            <QRCodeSVG value={data.sub_url} size={140} />
            <span className="mt-2 text-[11px] font-medium text-zinc-700">客户端扫码订阅</span>
          </div>
        </Card>

        <Card>
          <h2 className="mb-3 text-sm font-semibold">可用节点列表（{data.nodes.length}）</h2>
          <div className="divide-y divide-zinc-800">
            {data.nodes.map((n, i) => (
              <div key={i} className="flex items-center justify-between py-2.5 text-sm">
                <div className="flex items-center gap-2">
                  <Badge tone="indigo">{n.protocol.toUpperCase()}</Badge>
                  <span>{n.name}</span>
                </div>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => handleCopy(`n-${i}`, n.uri)}
                >
                  {copiedKey === `n-${i}` ? '已复制' : '复制单节点'}
                </Button>
              </div>
            ))}
            {data.nodes.length === 0 && (
              <div className="py-6 text-center text-xs text-zinc-500">暂无分配节点</div>
            )}
          </div>
        </Card>
      </div>
    </div>
  );
}
