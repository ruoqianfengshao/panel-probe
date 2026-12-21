import React, { useEffect, useState } from 'react';
import { QRCodeSVG } from 'qrcode.react';
import {
  Activity,
  Check,
  Copy,
  ExternalLink,
  Lock,
  Shield,
  ShieldCheck,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
import {
  copyText,
  formatBytes,
  formatDateShort,
  formatTime,
} from '../lib/format';
import { useI18n } from '../lib/i18n';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import { Input } from '../components/ui/input';
import { toast } from '../components/ui/toast';
import { ProgressBar } from '../components/ui/primitives';
import { BentoCard, EmptyHint, ListGroup, ListRow } from '../components/page-kit';

interface PortalData {
  username: string;
  sub_title?: string;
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
  sub_notice_days?: number;
  tg_chat_id?: string;
  quota_pools?: {
    id: string;
    name: string;
    node_ids: string[];
    node_names: string[];
    used_bytes: number;
    traffic_limit_bytes: number;
    exhausted: boolean;
  }[];
  nodes: { name: string; protocol: string; uri: string }[];
}

export function PortalPage({ token }: { token: string }) {
  const { t } = useI18n();
  const [data, setData] = useState<PortalData | null>(null);
  const [err, setErr] = useState('');
  const [copiedKey, setCopiedKey] = useState('');
  const [tgInput, setTgInput] = useState('');
  const [savingTg, setSavingTg] = useState(false);

  useEffect(() => {
    apiFetch<PortalData>(`/api/portal/${token}`, {}, true)
      .then((res) => {
        setData(res);
        setTgInput(res.tg_chat_id || '');
      })
      .catch((e) => setErr(e.message || t('订阅不存在或已失效')));
  }, [token]);

  async function saveTg(e: React.FormEvent) {
    e.preventDefault();
    setSavingTg(true);
    try {
      const res = await apiFetch<{ ok: boolean; tg_chat_id: string }>(
        `/api/portal/${encodeURIComponent(token)}/tg`,
        { method: 'POST', body: JSON.stringify({ tg_chat_id: tgInput }) },
        true
      );
      setTgInput(res.tg_chat_id || '');
      toast.success(t('Telegram 提醒已保存'));
    } catch (err: any) {
      toast.error(err.message || t('保存失败'));
    } finally {
      setSavingTg(false);
    }
  }

  async function handleCopy(key: string, value: string) {
    if (await copyText(value)) {
      setCopiedKey(key);
      setTimeout(() => setCopiedKey(''), 1800);
    }
  }

  if (err) {
    return (
      <div className="admin-canvas flex min-h-screen items-center justify-center p-4">
        <div className="w-full max-w-md rounded-xl border border-divider bg-content1 p-8 text-center">
          <div className="mx-auto mb-3 flex h-10 w-10 items-center justify-center rounded-full bg-danger/10 text-danger">
            <Lock className="h-5 w-5" />
          </div>
          <h2 className="text-base font-semibold text-foreground">{t('无法访问订阅页')}</h2>
          <p className="mt-1.5 text-xs text-default-500">{err}</p>
        </div>
      </div>
    );
  }

  if (!data) {
    return (
      <div className="admin-canvas flex min-h-screen items-center justify-center text-xs text-default-500">
        {t('正在加载专属订阅信息...')}
      </div>
    );
  }

  const totalUsed = data.traffic_used_up + data.traffic_used_down;
  const subMihomo = `${data.sub_url}?client=mihomo`;
  const subSingbox = `${data.sub_url}?client=sing-box`;
  const subBase64 = `${data.sub_url}?client=base64`;

  return (
    <div className="admin-canvas min-h-screen px-4 py-8 text-foreground">
      <div className="mx-auto max-w-3xl space-y-5">
        {/* Header */}
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-primary text-primary-foreground">
              <Shield className="h-5 w-5" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h1 className="text-lg font-semibold tracking-tight text-foreground">
                  {t('{username} 的订阅通行证', { username: data.username })}
                </h1>
                <Chip
                  color={data.status === 'active' ? 'success' : 'danger'}
                  variant="dot"
                >
                  {data.status === 'active' ? t('正常可用') : data.status}
                </Chip>
              </div>
              <p className="mt-0.5 text-xs text-default-500">
                {t('当前套餐：{plan}', { plan: data.plan_name })}
              </p>
            </div>
          </div>

          <a
            href="/status"
            target="_blank"
            rel="noreferrer"
            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-divider bg-content1 px-3 text-xs font-medium text-default-600 transition-colors hover:text-foreground"
          >
            <Activity className="h-3.5 w-3.5" />
            <span>{t('节点实时状态')}</span>
          </a>
        </div>

        {/* Traffic Quota Card */}
        <BentoCard>
          <div className="flex flex-wrap items-end justify-between gap-3">
            <div>
              <div className="text-[11px] font-medium text-default-500">
                {t('本月已用流量')}
              </div>
              <div className="mt-1 flex items-baseline gap-2">
                <span className="font-mono text-2xl font-semibold tabular-nums text-foreground">
                  {formatBytes(totalUsed)}
                </span>
                <span className="font-mono text-xs text-default-400">
                  / {data.traffic_limit_bytes > 0 ? formatBytes(data.traffic_limit_bytes) : t('不限量')}
                </span>
              </div>
            </div>

            <div className="space-y-0.5 text-right text-xs text-default-500">
              <div>{t('有效期：{expires}', { expires: formatDateShort(data.expires_at) })}</div>
              {data.reset_day && <div>{t('每月 {day} 日重置周期', { day: data.reset_day })}</div>}
            </div>
          </div>

          {data.traffic_limit_bytes > 0 && (
            <div className="mt-4">
              <ProgressBar value={totalUsed} max={data.traffic_limit_bytes} />
            </div>
          )}

          {Array.isArray(data.quota_pools) && data.quota_pools.length > 0 && (
            <div className="mt-4 space-y-2.5 border-t border-divider/60 pt-3">
              <div className="text-[11px] font-medium text-default-500">
                {t('分节点流量配额池')}
              </div>
              <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                {data.quota_pools.map((pool) => (
                  <div
                    key={pool.id}
                    className="rounded-lg border border-divider/70 bg-default-50/40 p-2.5"
                  >
                    <div className="flex items-center justify-between gap-2 text-xs">
                      <span className="truncate font-medium text-foreground">
                        {pool.name || pool.node_names.join(' / ')}
                      </span>
                      <span className="shrink-0 font-mono text-[11px] text-default-500">
                        {formatBytes(pool.used_bytes)} / {formatBytes(pool.traffic_limit_bytes)}
                      </span>
                    </div>
                    {pool.name && pool.node_names.length > 0 && (
                      <div className="mt-0.5 truncate text-[10px] text-default-400">
                        {pool.node_names.join(' · ')}
                      </div>
                    )}
                    <div className="mt-1.5">
                      <ProgressBar value={pool.used_bytes} max={pool.traffic_limit_bytes} />
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          <div className="mt-4 flex flex-wrap items-center justify-between gap-2 border-t border-divider/60 pt-3 text-xs text-default-500">
            <span className="font-mono">
              ↑ {formatBytes(data.traffic_used_up)} · ↓{' '}
              {formatBytes(data.traffic_used_down)}
            </span>
            <span className="inline-flex items-center gap-1.5">
              <ShieldCheck
                className={
                  data.pull_allowed ? 'h-3.5 w-3.5 text-success' : 'h-3.5 w-3.5 text-warning'
                }
              />
              {data.pull_allowed
                ? data.sub_open_until
                  ? t('订阅限时开放至 {time}', { time: formatTime(data.sub_open_until) })
                  : t('订阅拉取已开放')
                : t('订阅更新已锁定（联系管理员临时开放）')}
            </span>
          </div>
        </BentoCard>

        {/* Alert Banner when exhausted / near limit / expiring */}
        {(() => {
          const noticeDays = data.sub_notice_days ?? 15;
          const nowSec = Math.floor(Date.now() / 1000);
          const usedTotal = (data.traffic_used_up || 0) + (data.traffic_used_down || 0);
          const isExhausted =
            data.status === 'exhausted' ||
            (data.traffic_limit_bytes > 0 && usedTotal >= data.traffic_limit_bytes);
          const nearLimit =
            !isExhausted &&
            data.traffic_limit_bytes > 0 &&
            usedTotal / data.traffic_limit_bytes >= 0.9;
          const isExpired =
            data.status === 'expired' ||
            (!!data.expires_at && data.expires_at > 0 && data.expires_at <= nowSec);
          const expDays =
            !isExpired && data.expires_at && data.expires_at > nowSec
              ? Math.ceil((data.expires_at - nowSec) / 86400)
              : null;
          const nearExpire = expDays !== null && expDays <= noticeDays;

          if (!isExhausted && !nearLimit && !isExpired && !nearExpire) {
            return null;
          }
          const isDanger = isExhausted || isExpired;
          const msgs: string[] = [];
          if (isExhausted) msgs.push(t('流量已耗尽，请联系管理员续费或重置流量'));
          else if (nearLimit) msgs.push(t('流量已使用超过 90%，请注意余量'));
          if (isExpired) msgs.push(t('套餐已到期，请联系管理员续期'));
          else if (nearExpire && expDays !== null) {
            msgs.push(t('套餐将于 {days} 天后到期，请及时续期', { days: expDays }));
          }

          return (
            <div
              className={`rounded-xl border px-4 py-3 text-xs font-medium ${
                isDanger
                  ? 'border-danger/40 bg-danger/10 text-danger'
                  : 'border-warning/40 bg-warning/10 text-warning-700 dark:text-warning-400'
              }`}
            >
              {msgs.join(' · ')}
            </div>
          );
        })()}

        {/* Subscription Link & QR */}
        <BentoCard
          title={t('自适应订阅地址')}
          subtitle={t('自动识别 Clash Verge / Mihomo / sing-box / Shadowrocket / Surge 客户端格式')}
        >
          <div className="grid items-center gap-6 md:grid-cols-[1fr_168px]">
            <div className="space-y-3.5 min-w-0">
              <div className="flex items-center gap-2 rounded-lg border border-divider bg-background px-3 py-2">
                <code className="flex-1 truncate font-mono text-xs text-foreground">
                  {data.sub_url}
                </code>
                <Button
                  size="xs"
                  variant="default"
                  onClick={() => handleCopy('main', data.sub_url)}
                >
                  {copiedKey === 'main' ? (
                    <Check className="h-3.5 w-3.5" />
                  ) : (
                    <Copy className="h-3.5 w-3.5" />
                  )}
                  <span>{copiedKey === 'main' ? t('已复制') : t('复制')}</span>
                </Button>
              </div>

              <div className="space-y-2">
                <div className="text-[11px] font-medium text-default-500">
                  {t('一键唤起客户端导入 (Deep Links)')}
                </div>
                <div className="flex flex-wrap gap-1.5">
                  <a
                    href={`clash://install-config?url=${encodeURIComponent(subMihomo)}`}
                    className="inline-flex h-8 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-medium text-primary-foreground transition-colors hover:bg-primary/90"
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    <span>Clash / Mihomo</span>
                  </a>
                  <a
                    href={`sing-box://import-remote-profile?url=${encodeURIComponent(subSingbox)}#${encodeURIComponent(data.username)}`}
                    className="inline-flex h-8 items-center gap-1.5 rounded-md border border-divider bg-content1 px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-default-100"
                  >
                    <ExternalLink className="h-3 w-3 text-default-400" />
                    <span>sing-box</span>
                  </a>
                  <a
                    href={`shadowrocket://add/sub://${btoa(unescape(encodeURIComponent(subBase64)))}?remark=${encodeURIComponent(data.sub_title || data.username)}`}
                    className="inline-flex h-8 items-center gap-1.5 rounded-md border border-divider bg-content1 px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-default-100"
                  >
                    <ExternalLink className="h-3 w-3 text-default-400" />
                    <span>Shadowrocket</span>
                  </a>
                  <a
                    href={`loon://import?sub=${encodeURIComponent(`${data.sub_url}?client=loon`)}`}
                    className="inline-flex h-8 items-center gap-1.5 rounded-md border border-divider bg-content1 px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-default-100"
                  >
                    <ExternalLink className="h-3 w-3 text-default-400" />
                    <span>Loon</span>
                  </a>
                  <a
                    href={`quantumult-x:///add-resource?remote-resource=${encodeURIComponent(JSON.stringify({ server_remote: [`${data.sub_url}?client=quanx, tag=${data.username}`] }))}`}
                    className="inline-flex h-8 items-center gap-1.5 rounded-md border border-divider bg-content1 px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-default-100"
                  >
                    <ExternalLink className="h-3 w-3 text-default-400" />
                    <span>Quantumult X</span>
                  </a>
                  <a
                    href={`egern://import?url=${encodeURIComponent(`${data.sub_url}?client=egern`)}`}
                    className="inline-flex h-8 items-center gap-1.5 rounded-md border border-divider bg-content1 px-2.5 text-xs font-medium text-foreground transition-colors hover:bg-default-100"
                  >
                    <ExternalLink className="h-3 w-3 text-default-400" />
                    <span>Egern</span>
                  </a>
                </div>
              </div>

              <div className="space-y-1.5">
                <div className="text-[11px] font-medium text-default-500">
                  {t('按客户端复制专用订阅链接')}
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {[
                    { k: 'sb', label: 'sing-box', url: subSingbox },
                    { k: 'surge', label: 'Surge', url: `${data.sub_url}?client=surge` },
                    { k: 'surfboard', label: 'Surfboard', url: `${data.sub_url}?client=surfboard` },
                    { k: 'loon', label: 'Loon', url: `${data.sub_url}?client=loon` },
                    { k: 'qx', label: 'Quantumult X', url: `${data.sub_url}?client=quanx` },
                    { k: 'stash', label: 'Stash', url: `${data.sub_url}?client=stash` },
                    { k: 'egern', label: 'Egern', url: `${data.sub_url}?client=egern` },
                    { k: 'b64', label: 'Base64', url: subBase64 },
                  ].map((item) => (
                    <Button
                      key={item.k}
                      size="sm"
                      variant="outline"
                      onClick={() => handleCopy(item.k, item.url)}
                    >
                      {copiedKey === item.k ? t('已复制') : item.label}
                    </Button>
                  ))}
                </div>
              </div>
            </div>

            <div className="flex flex-col items-center justify-center rounded-xl border border-divider bg-white p-3">
              <QRCodeSVG value={data.sub_url} size={136} />
              <span className="mt-2 text-[11px] font-medium text-zinc-600">
                {t('扫码导入订阅')}
              </span>
            </div>
          </div>
        </BentoCard>

        {/* Self-service Telegram Alert Binding */}
        <BentoCard
          title={t('Telegram 到期与流量提醒')}
          subtitle={t('填写你的 Telegram Chat ID（可向 @userinfobot 发消息获取），流量耗尽或临近到期时 Bot 将私信通知')}
        >
          <form onSubmit={saveTg} className="flex flex-col gap-2.5 sm:flex-row sm:items-end">
            <div className="flex-1">
              <Input
                label={t('Telegram Chat ID')}
                placeholder="123456789"
                value={tgInput}
                onChange={(e) => setTgInput(e.target.value)}
              />
            </div>
            <Button type="submit" size="sm" disabled={savingTg}>
              {savingTg ? t('保存中...') : t('保存提醒设置')}
            </Button>
          </form>
        </BentoCard>

        {/* Nodes List */}
        <ListGroup title={t('可用节点')} count={data.nodes.length}>
          {data.nodes.length === 0 ? (
            <EmptyHint
              title={t('暂无分配节点')}
              description={t('当前套餐暂未关联可用入站节点')}
              className="border-0 bg-transparent py-8"
            />
          ) : (
            data.nodes.map((n, i) => (
              <ListRow
                key={i}
                status="success"
                title={n.name}
                badges={
                  <Chip color="default" size="sm">
                    {n.protocol.toUpperCase()}
                  </Chip>
                }
                right={
                  <Button
                    size="xs"
                    variant="ghost"
                    onClick={() => handleCopy(`n-${i}`, n.uri)}
                  >
                    {copiedKey === `n-${i}` ? t('已复制') : t('复制链接')}
                  </Button>
                }
              />
            ))
          )}
        </ListGroup>
      </div>
    </div>
  );
}
