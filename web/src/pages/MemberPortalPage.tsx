import React, { useEffect, useState } from 'react';
import { QRCodeSVG } from 'qrcode.react';
import {
  ArrowUpDown,
  Check,
  Copy,
  ExternalLink,
  Pencil,
  Plus,
  Rss,
  Trash2,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
import { copyText, formatBytes, formatDateShort } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import { Modal } from '../components/ui/dialog';
import { Input, Select } from '../components/ui/input';
import { ProgressBar } from '../components/ui/primitives';
import { toast } from '../components/ui/toast';
import {
  BentoCard,
  EmptyHint,
  ListGroup,
  ListRow,
  MetricBar,
  MetricCell,
  PageHeader,
  PageShell,
} from '../components/page-kit';

export function MemberPortalPage({
  activeTab,
}: {
  activeTab: 'forwards' | 'subscription';
}) {
  const { t } = useI18n();
  const [data, setData] = useState<any>(null);
  const [tgInput, setTgInput] = useState('');
  const [savingTg, setSavingTg] = useState(false);
  const [showAdd, setShowAdd] = useState(false);
  const [copied, setCopied] = useState('');
  const [form, setForm] = useState({
    id: '',
    name: '',
    tunnel_id: '',
    node_id: '',
    protocol: 'tcp+udp',
    listen_port: 0,
    target_host: '',
    target_port: 443,
    tunnel_mode: 'direct',
  });

  async function load() {
    try {
      const res = await apiFetch('/portal/overview');
      setData(res);
      setTgInput(res?.user?.tg_chat_id || '');
      if (!form.tunnel_id && res.available_tunnels?.length) {
        setForm((f) => ({ ...f, tunnel_id: res.available_tunnels[0].id }));
      } else if (!form.node_id && res.available_nodes?.length) {
        setForm((f) => ({ ...f, node_id: res.available_nodes[0].id }));
      }
    } catch (err: any) {
      toast.error(err.message || t('加载用户门户数据失败'));
    }
  }

  useEffect(() => {
    load();
  }, []);

  if (!data) {
    return (
      <PageShell>
        <div className="py-16 text-center text-xs text-default-500">
          {t('正在加载门户数据...')}
        </div>
      </PageShell>
    );
  }

  const u = data.user;
  const subUsed = (u.traffic_used_up || 0) + (u.traffic_used_down || 0);
  const fwdUsed = (u.forward_used_up || 0) + (u.forward_used_down || 0);
  const subUrl = `${window.location.origin}/s/${u.sub_token}`;

  async function createForward(e: React.FormEvent) {
    e.preventDefault();
    try {
      await apiFetch('/portal/forwards', {
        method: 'POST',
        body: JSON.stringify({
          ...form,
          tunnel_id: form.tunnel_id || undefined,
          listen_port: Number(form.listen_port || 0),
          target_port: Number(form.target_port),
          tunnel_mode: form.tunnel_id ? 'direct' : form.tunnel_mode,
        }),
      });
      setShowAdd(false);
      toast.success(t('转发规则已创建并下发'));
      load();
    } catch (err: any) {
      toast.error(err.message || t('创建失败'));
    }
  }

  function openForward(rule?: any) {
    setForm({
      id: rule?.id || '',
      name: rule?.name || '',
      tunnel_id: rule?.tunnel_id || (rule ? '' : data?.available_tunnels?.[0]?.id || ''),
      node_id: rule?.node_id || data?.available_nodes?.[0]?.id || '',
      protocol: rule?.protocol || 'tcp+udp',
      listen_port: Number(rule?.listen_port ?? (data?.available_tunnels?.length ? 0 : 22001)),
      target_host: rule?.target_host || '',
      target_port: Number(rule?.target_port ?? 443),
      tunnel_mode: rule?.tunnel_mode || 'direct',
    });
    setShowAdd(true);
  }

  async function handleCopy(k: string, val: string) {
    if (await copyText(val)) {
      setCopied(k);
      toast.success(t('已复制'));
      setTimeout(() => setCopied(''), 1600);
    }
  }

  return (
    <PageShell>
      <PageHeader
        title={activeTab === 'forwards' ? t('我的中转转发') : t('我的订阅')}
        subtitle={t('账号：{username} · 到期：{expires}', {
          username: u.username,
          expires: formatDateShort(u.expires_at),
        })}
        badge={
          <Chip color={u.status === 'active' ? 'success' : 'danger'} variant="dot">
            {u.status}
          </Chip>
        }
        actions={
          activeTab === 'forwards' ? (
            <Button size="sm" onClick={() => openForward()}>
              <Plus className="h-3.5 w-3.5" />
              <span>{t('新建转发规则')}</span>
            </Button>
          ) : undefined
        }
      />

      <MetricBar cols={3}>
        <MetricCell
          label={t('订阅代理已用流量')}
          value={formatBytes(subUsed)}
          sub={t('上限 {limit}', {
            limit:
              u.traffic_limit_bytes > 0
                ? formatBytes(u.traffic_limit_bytes)
                : t('不限'),
          })}
        />
        <MetricCell
          label={t('独立转发隧道流量')}
          value={formatBytes(fwdUsed)}
          sub={t('独立上限 {limit}', {
            limit:
              u.forward_limit_bytes > 0
                ? formatBytes(u.forward_limit_bytes)
                : t('不限'),
          })}
        />
        <MetricCell
          label={t('我的转发规则数')}
          value={`${(data.forwards || []).length} / ${u.max_forward_rules ?? 5}`}
          sub={t('中转与订阅流量分开计量')}
        />
      </MetricBar>

      {Array.isArray(u.quota_pools) && u.quota_pools.length > 0 && (
        <BentoCard title={t('分节点流量配额池')} subtitle={t('单池耗尽仅暂停对应节点，其余节点继续可用')}>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            {u.quota_pools.map((pool: any) => (
              <div
                key={pool.id}
                className="rounded-lg border border-divider/70 bg-default-50/40 p-3"
              >
                <div className="flex items-center justify-between gap-2 text-xs">
                  <span className="truncate font-medium text-foreground">
                    {pool.name || (pool.node_names || []).join(' / ')}
                  </span>
                  <span className="shrink-0 font-mono text-[11px] text-default-500">
                    {formatBytes(pool.used_bytes)} / {formatBytes(pool.traffic_limit_bytes)}
                  </span>
                </div>
                {pool.name && (pool.node_names || []).length > 0 && (
                  <div className="mt-0.5 truncate text-[11px] text-default-400">
                    {pool.node_names.join(' · ')}
                  </div>
                )}
                <div className="mt-2">
                  <ProgressBar value={pool.used_bytes} max={pool.traffic_limit_bytes} />
                </div>
              </div>
            ))}
          </div>
        </BentoCard>
      )}

      {activeTab === 'forwards' ? (
        (data.forwards || []).length === 0 ? (
          <EmptyHint
            icon={<ArrowUpDown className="h-4 w-4" />}
            title={t('暂无个人转发规则')}
            description={t('点击右上角「新建转发规则」配置入口端口转发或 TLS 加密隧道')}
          />
        ) : (
          <ListGroup title={t('个人转发列表')} count={data.forwards.length}>
            {data.forwards.map((r: any) => {
              const node = (data.available_nodes || []).find(
                (n: any) => n.id === r.node_id
              );
              return (
                <ListRow
                  key={r.id}
                  status={r.enabled ? 'success' : 'muted'}
                  title={r.name}
                  badges={
                    <>
                      <Chip color="secondary" size="sm">
                        {r.tunnel_mode || 'direct'}
                      </Chip>
                      <Chip color="default" size="sm">
                        {r.protocol}
                      </Chip>
                    </>
                  }
                  meta={
                    <span className="font-mono">
                      {node?.public_host || r.node_id}:{r.listen_port} →{' '}
                      {r.target_host}:{r.target_port} · ↑
                      {formatBytes(r.up_bytes)} / ↓{formatBytes(r.down_bytes)}
                    </span>
                  }
                  right={
                    <div className="flex items-center gap-1">
                      <Button
                        size="xs"
                        variant="ghost"
                        onClick={() => openForward(r)}
                        title={t('编辑转发规则')}
                      >
                        <Pencil className="h-3.5 w-3.5" />
                      </Button>
                      <Button
                        size="xs"
                        variant="ghost"
                        className="text-default-400 hover:bg-danger/10 hover:text-danger"
                        onClick={async () => {
                          await apiFetch(`/portal/forwards/${r.id}`, {
                            method: 'DELETE',
                          });
                          toast.success(t('已删除'));
                          load();
                        }}
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </Button>
                    </div>
                  }
                />
              );
            })}
          </ListGroup>
        )
      ) : (
        <div className="space-y-4">
          {(() => {
            const nowSec = Math.floor(Date.now() / 1000);
            const isExhausted =
              u.status === 'exhausted' ||
              (u.traffic_limit_bytes > 0 && subUsed >= u.traffic_limit_bytes);
            const nearLimit =
              !isExhausted &&
              u.traffic_limit_bytes > 0 &&
              subUsed / u.traffic_limit_bytes >= 0.9;
            const isExpired =
              u.status === 'expired' ||
              (!!u.expires_at && u.expires_at > 0 && u.expires_at <= nowSec);
            const expDays =
              !isExpired && u.expires_at && u.expires_at > nowSec
                ? Math.ceil((u.expires_at - nowSec) / 86400)
                : null;
            const nearExpire = expDays !== null && expDays <= 15;
            if (!isExhausted && !nearLimit && !isExpired && !nearExpire) return null;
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

          {u.traffic_limit_bytes > 0 && (
            <BentoCard title={t('订阅流量配额进度')}>
              <ProgressBar value={subUsed} max={u.traffic_limit_bytes} />
            </BentoCard>
          )}

          <BentoCard
            title={t('多客户端订阅地址')}
            subtitle={t('自动识别 Mihomo / sing-box / Surge / Surfboard / Loon / Quantumult X / Stash / Egern')}
          >
            <div className="grid items-center gap-6 md:grid-cols-[1fr_160px]">
              <div className="space-y-3 min-w-0">
                <div className="flex items-center gap-2 rounded-lg border border-divider bg-background px-3 py-2">
                  <code className="flex-1 truncate font-mono text-xs text-foreground">
                    {subUrl}
                  </code>
                  <Button size="xs" onClick={() => handleCopy('main', subUrl)}>
                    {copied === 'main' ? (
                      <Check className="h-3.5 w-3.5" />
                    ) : (
                      <Copy className="h-3.5 w-3.5" />
                    )}
                    <span>{copied === 'main' ? t('已复制') : t('复制')}</span>
                  </Button>
                </div>
                <div className="flex flex-wrap gap-1.5">
                  <a
                    href={`clash://install-config?url=${encodeURIComponent(
                      `${subUrl}?client=mihomo`
                    )}`}
                    className="inline-flex h-8 items-center gap-1.5 rounded-md bg-primary px-3 text-xs font-medium text-primary-foreground"
                  >
                    <ExternalLink className="h-3.5 w-3.5" /> Clash / Stash
                  </a>
                  <a
                    href={`sing-box://import-remote-profile?url=${encodeURIComponent(
                      `${subUrl}?client=sing-box`
                    )}`}
                    className="inline-flex h-8 items-center gap-1.5 rounded-md border border-divider bg-content1 px-2.5 text-xs font-medium text-foreground hover:bg-default-100"
                  >
                    <ExternalLink className="h-3 w-3 text-default-400" /> sing-box
                  </a>
                  <a
                    href={`shadowrocket://add/sub://${btoa(unescape(encodeURIComponent(`${subUrl}?client=base64`)))}?remark=${encodeURIComponent(data?.user?.username || 'panel-probe')}`}
                    className="inline-flex h-8 items-center gap-1.5 rounded-md border border-divider bg-content1 px-2.5 text-xs font-medium text-foreground hover:bg-default-100"
                  >
                    <ExternalLink className="h-3 w-3 text-default-400" /> Shadowrocket
                  </a>
                  <a
                    href={`loon://import?sub=${encodeURIComponent(`${subUrl}?client=loon`)}`}
                    className="inline-flex h-8 items-center gap-1.5 rounded-md border border-divider bg-content1 px-2.5 text-xs font-medium text-foreground hover:bg-default-100"
                  >
                    <ExternalLink className="h-3 w-3 text-default-400" /> Loon
                  </a>
                  {[
                    { k: 'sing-box', label: 'sing-box' },
                    { k: 'surge', label: 'Surge' },
                    { k: 'surfboard', label: 'Surfboard' },
                    { k: 'loon', label: 'Loon' },
                    { k: 'quanx', label: 'Quantumult X' },
                    { k: 'egern', label: 'Egern' },
                    { k: 'base64', label: 'Base64' },
                  ].map((c) => (
                    <Button
                      key={c.k}
                      size="sm"
                      variant="outline"
                      onClick={() => handleCopy(c.k, `${subUrl}?client=${c.k}`)}
                    >
                      {copied === c.k ? t('已复制') : c.label}
                    </Button>
                  ))}
                </div>
              </div>
              <div className="flex flex-col items-center rounded-xl border border-divider bg-white p-3">
                <QRCodeSVG value={subUrl} size={130} />
              </div>
            </div>
          </BentoCard>

          <BentoCard
            title={t('Telegram 到期与流量提醒')}
            subtitle={t('填写你的 Telegram Chat ID（可向 @userinfobot 发消息获取），流量耗尽或临近到期时 Bot 将私信通知')}
          >
            <form
              onSubmit={async (e) => {
                e.preventDefault();
                setSavingTg(true);
                try {
                  const res = await apiFetch<{ ok: boolean; tg_chat_id: string }>('/portal/tg', {
                    method: 'POST',
                    body: JSON.stringify({ tg_chat_id: tgInput }),
                  });
                  setTgInput(res.tg_chat_id || '');
                  toast.success(t('Telegram 提醒已保存'));
                } catch (err: any) {
                  toast.error(err.message || t('保存失败'));
                } finally {
                  setSavingTg(false);
                }
              }}
              className="flex flex-col gap-2.5 sm:flex-row sm:items-end"
            >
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

          <ListGroup title={t('可用节点')} count={(data.sub_nodes || []).length}>
            {(data.sub_nodes || []).map((n: any, idx: number) => (
              <ListRow
                key={idx}
                status="success"
                title={n.name}
                badges={<Chip size="sm">{n.protocol.toUpperCase()}</Chip>}
                right={
                  <Button
                    size="xs"
                    variant="ghost"
                    onClick={() => handleCopy(`n-${idx}`, n.uri)}
                  >
                    {copied === `n-${idx}` ? t('已复制') : t('复制')}
                  </Button>
                }
              />
            ))}
          </ListGroup>
        </div>
      )}

      <Modal
        open={showAdd}
        onClose={() => setShowAdd(false)}
        title={form.id ? t('编辑个人转发规则') : t('新建个人转发规则')}
        onSubmit={createForward}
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
            <Button type="submit">{t('保存并下发')}</Button>
          </>
        }
      >
        <Input
          label={t('规则名称')}
          value={form.name}
          onChange={(e) => setForm({ ...form, name: e.target.value })}
          required
        />
        {(data.available_tunnels || []).length > 0 && (
          <Select
            label={t('转发隧道（推荐）')}
            value={form.tunnel_id}
            onChange={(e) => setForm({ ...form, tunnel_id: e.target.value })}
          >
            {(data.available_tunnels || []).map((tun: any) => (
              <option key={tun.id} value={tun.id}>
                {tun.name} ·{' '}
                {tun.tunnel_type === 'tunnel_forward'
                  ? t('加密隧道 ({proto})', { proto: tun.protocol.toUpperCase() })
                  : t('端口直转')}{' '}
                ({tun.traffic_multiplier}x)
              </option>
            ))}
            <option value="">{t('手动指定节点（高级）')}</option>
          </Select>
        )}
        {!form.tunnel_id && (
          <div className="grid grid-cols-2 gap-3">
            <Select
              label={t('入口节点')}
              value={form.node_id}
              onChange={(e) => setForm({ ...form, node_id: e.target.value })}
              required
            >
              {(data.available_nodes || []).map((n: any) => (
                <option key={n.id} value={n.id}>
                  {n.flag_emoji} {n.name} ({n.public_host})
                </option>
              ))}
            </Select>
            <Select
              label={t('隧道模式')}
              value={form.tunnel_mode}
              onChange={(e) => setForm({ ...form, tunnel_mode: e.target.value })}
            >
              <option value="direct">{t('直连转发 (Direct)')}</option>
              <option value="tls_client">{t('TLS 加密出口 (TLS Client)')}</option>
              <option value="ws_client">{t('WS 隧道 (WS Client)')}</option>
              <option value="wss_client">{t('WSS 加密隧道 (WSS Client)')}</option>
            </Select>
          </div>
        )}
        <div className="grid grid-cols-3 gap-3">
          <Input
            label={form.tunnel_id ? t('监听端口 (0=自动分配)') : t('监听端口 (1024-65535)')}
            type="number"
            min={form.tunnel_id ? 0 : 1024}
            max={65535}
            value={form.listen_port}
            onChange={(e) =>
              setForm({ ...form, listen_port: Number(e.target.value) })
            }
            required={!form.tunnel_id}
          />
          <Input
            label={t('目标地址')}
            value={form.target_host}
            onChange={(e) => setForm({ ...form, target_host: e.target.value })}
            required
          />
          <Input
            label={t('目标端口')}
            type="number"
            value={form.target_port}
            onChange={(e) =>
              setForm({ ...form, target_port: Number(e.target.value) })
            }
            required
          />
        </div>
      </Modal>
    </PageShell>
  );
}
