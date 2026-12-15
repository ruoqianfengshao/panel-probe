import React, { useState } from 'react';
import { Activity, Bell, Plus, Save, ShieldAlert, Trash2 } from 'lucide-react';
import { apiFetch } from '../lib/api';
import { useI18n } from '../lib/i18n';
import { useSystemSettings } from '../lib/settings';
import { cn } from '../lib/utils';
import { Button } from '../components/ui/button';
import { Input, Select, Switch } from '../components/ui/input';
import { toast } from '../components/ui/toast';
import { BentoCard, PageHeader, PageShell, PageTabs } from '../components/page-kit';

const CONFIG_SETTING_KEYS = [
  'alert_offline_sec',
  'ip_limit_action',
  'ip_temp_pause_minutes',
  'monitor_retention_days',
  'monitor_admin_password',
  'sub_filter_offline',
  'sub_title',
  'sub_show_userinfo',
  'sub_expire_notice',
  'sub_notice_days',
  'notify_enabled',
  'notify_events',
  'telegram_bot_token',
  'telegram_chat_id',
  'webhook_url',
  'latency_targets',
];

const NOTIFY_EVENT_OPTIONS = [
  { key: 'node_offline', label: '节点离线告警' },
  { key: 'ip_limit', label: '超并发 IP 触发' },
  { key: 'traffic_exhausted', label: '用户流量耗尽' },
  { key: 'plan_expiring', label: '套餐即将到期提醒' },
  { key: 'login_alert', label: '管理员登录通知' },
];

export function SettingsConfigPage() {
  const { t } = useI18n();
  const { settings, setSettings, saving, savePartial } = useSystemSettings();
  const [tab, setTab] = useState<'runtime' | 'notify' | 'probe'>('runtime');
  const [newTarget, setNewTarget] = useState({ name: '', host: '', port: 443 });

  const selectedEvents: string[] = (() => {
    const raw = String(settings.notify_events || '').trim();
    if (!raw) return NOTIFY_EVENT_OPTIONS.map((e) => e.key);
    return raw
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
  })();

  const latencyTargets: { id: string; name: string; host: string; port: number }[] =
    Array.isArray(settings.latency_targets) ? settings.latency_targets : [];

  function toggleNotifyEvent(key: string) {
    const exists = selectedEvents.includes(key);
    const next = exists
      ? selectedEvents.filter((k) => k !== key)
      : [...selectedEvents, key];
    setSettings({
      ...settings,
      notify_events:
        next.length === NOTIFY_EVENT_OPTIONS.length
          ? ''
          : next.join(',') || 'none',
    });
  }

  function addTarget() {
    const host = newTarget.host.trim();
    const name = newTarget.name.trim() || host;
    if (!host) return;
    const item = {
      id: `t-${Date.now().toString(36)}`,
      name,
      host,
      port: Number(newTarget.port) || 443,
    };
    setSettings({ ...settings, latency_targets: [...latencyTargets, item] });
    setNewTarget({ name: '', host: '', port: 443 });
  }

  function removeTarget(id: string) {
    setSettings({
      ...settings,
      latency_targets: latencyTargets.filter((t) => t.id !== id),
    });
  }

  function onSubmit(e: React.FormEvent) {
    e.preventDefault();
    savePartial(CONFIG_SETTING_KEYS, t('参数配置已保存'));
  }

  async function testNotify() {
    try {
      await apiFetch('/notify/test', { method: 'POST' });
      toast.success(t('测试通知已发送'));
    } catch (err: any) {
      toast.error(err.message || t('发送测试通知失败'));
    }
  }

  return (
    <PageShell>
      <PageHeader
        title={t('参数配置')}
        subtitle={t('配置并发 IP 惩戒、订阅离线/死节点过滤、自定义延迟探测目标及事件化告警通知')}
      />

      <PageTabs
        active={tab}
        onChange={setTab}
        items={[
          {
            id: 'runtime',
            label: t('风控与订阅'),
            icon: <ShieldAlert className="h-3.5 w-3.5" />,
          },
          {
            id: 'notify',
            label: t('告警通知'),
            icon: <Bell className="h-3.5 w-3.5" />,
          },
          {
            id: 'probe',
            label: t('延迟测速目标'),
            count: latencyTargets.length,
            icon: <Activity className="h-3.5 w-3.5" />,
          },
        ]}
      />

      <form onSubmit={onSubmit} className="space-y-4">
        {tab === 'runtime' && (
          <BentoCard
            title={
              <span className="inline-flex items-center gap-1.5">
                <ShieldAlert className="h-3.5 w-3.5 text-default-500" />
                <span>{t('风控、探针与订阅策略')}</span>
              </span>
            }
            subtitle={t('控制节点离线检测、超并发 IP 动作、数据清理周期与订阅输出过滤')}
          >
            <div className="space-y-3.5">
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <Input
                  label={t('离线告警 (秒)')}
                  type="number"
                  value={settings.alert_offline_sec ?? 120}
                  onChange={(e) =>
                    setSettings({
                      ...settings,
                      alert_offline_sec: Number(e.target.value),
                    })
                  }
                />
                <Select
                  label={t('超并发 IP 动作')}
                  value={settings.ip_limit_action || 'suspend'}
                  onChange={(e) =>
                    setSettings({ ...settings, ip_limit_action: e.target.value })
                  }
                >
                  <option value="suspend">{t('告警并禁用')}</option>
                  <option value="temp_pause">{t('临时暂停并恢复')}</option>
                  <option value="alert_only">{t('仅告警不踢人')}</option>
                </Select>
                <Input
                  label={t('暂停分钟数')}
                  type="number"
                  value={settings.ip_temp_pause_minutes ?? 15}
                  onChange={(e) =>
                    setSettings({
                      ...settings,
                      ip_temp_pause_minutes: Number(e.target.value),
                    })
                  }
                />
              </div>

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <Input
                  label={t('审计与探测日志保留 (天)')}
                  type="number"
                  min={1}
                  max={365}
                  value={settings.monitor_retention_days ?? 30}
                  onChange={(e) =>
                    setSettings({
                      ...settings,
                      monitor_retention_days: Number(e.target.value),
                    })
                  }
                />
                <Input
                  label={t('内置 monitor-probe 密码')}
                  type="password"
                  value={settings.monitor_admin_password || ''}
                  onChange={(e) =>
                    setSettings({
                      ...settings,
                      monitor_admin_password: e.target.value,
                    })
                  }
                />
              </div>

              <div className="flex items-center justify-between border-t border-divider/60 pt-3">
                <div>
                  <div className="text-xs font-medium text-foreground">
                    {t('订阅自动过滤离线 / 探活失败节点')}
                  </div>
                  <div className="text-[11px] text-default-400">
                    {t('同时剔除 Agent 离线的自建节点，以及真连探测失败 (`alive=false`) 的外部机场节点')}
                  </div>
                </div>
                <Switch
                  checked={Boolean(settings.sub_filter_offline)}
                  onCheckedChange={(v) =>
                    setSettings({ ...settings, sub_filter_offline: v })
                  }
                />
              </div>

              <div className="border-t border-divider/60 pt-3">
                <Input
                  label={t('订阅显示名称（Content-Disposition / profile-title）')}
                  placeholder={settings.app_name || 'Panel-Probe'}
                  value={settings.sub_title || ''}
                  onChange={(e) =>
                    setSettings({ ...settings, sub_title: e.target.value })
                  }
                />
                <div className="mt-1 text-[11px] text-default-400">
                  {t('留空则使用面板品牌名称；支持 {username} 变量（如：我的节点-{username}）')}
                </div>
              </div>

              <div className="flex items-center justify-between border-t border-divider/60 pt-3">
                <div>
                  <div className="text-xs font-medium text-foreground">
                    {t('在订阅中展示用户流量与到期信息')}
                  </div>
                  <div className="text-[11px] text-default-400">
                    {t('关闭后订阅响应不再下发 subscription-userinfo 请求头，客户端将隐藏已用/剩余流量及到期时间')}
                  </div>
                </div>
                <Switch
                  checked={settings.sub_show_userinfo !== false}
                  onCheckedChange={(v) =>
                    setSettings({ ...settings, sub_show_userinfo: v })
                  }
                />
              </div>

              <div className="flex flex-col gap-3 border-t border-divider/60 pt-3 sm:flex-row sm:items-center sm:justify-between">
                <div>
                  <div className="text-xs font-medium text-foreground">
                    {t('流量耗尽 / 临近到期时在订阅内注入提醒节点')}
                  </div>
                  <div className="text-[11px] text-default-400">
                    {t('支持在套餐或用户级单独覆盖；到期前或流量≥90%时置顶提示，耗尽/已到期时仅下发提醒节点（自动排除测速组）')}
                  </div>
                </div>
                <div className="flex items-center gap-3 shrink-0">
                  <div className="w-28">
                    <Input
                      label={t('提前提醒天数')}
                      type="number"
                      min={1}
                      max={90}
                      value={settings.sub_notice_days ?? 15}
                      onChange={(e) =>
                        setSettings({
                          ...settings,
                          sub_notice_days: Number(e.target.value),
                        })
                      }
                    />
                  </div>
                  <Switch
                    checked={settings.sub_expire_notice !== false}
                    onCheckedChange={(v) =>
                      setSettings({ ...settings, sub_expire_notice: v })
                    }
                  />
                </div>
              </div>

              <div className="pt-1">
                <Button type="submit" size="sm" disabled={saving}>
                  <Save className="h-3.5 w-3.5" />
                  <span>{t('保存风控与订阅配置')}</span>
                </Button>
              </div>
            </div>
          </BentoCard>
        )}

        {tab === 'notify' && (
          <BentoCard
            title={t('告警通知渠道与事件订阅')}
            subtitle={t('配置 Telegram Bot / Webhook 推送通道并精细勾选订阅的事件类型')}
            action={
              <Button
                type="button"
                size="xs"
                variant="outline"
                onClick={testNotify}
              >
                <Bell className="h-3.5 w-3.5" />
                <span>{t('测试告警')}</span>
              </Button>
            }
          >
            <div className="space-y-3.5">
              <div className="flex items-center justify-between rounded-lg border border-divider/70 bg-default-50/40 px-3 py-2.5">
                <div>
                  <div className="text-xs font-medium text-foreground">
                    {t('启用异步事件通知推送')}
                  </div>
                  <div className="text-[11px] text-default-400">
                    {t('关闭后将暂停发送常规告警（测试告警不受影响）')}
                  </div>
                </div>
                <Switch
                  checked={settings.notify_enabled !== false}
                  onCheckedChange={(v) =>
                    setSettings({ ...settings, notify_enabled: v })
                  }
                />
              </div>

              <div>
                <div className="mb-1.5 text-xs font-medium text-default-600 dark:text-default-400">
                  {t('推送事件范围')}
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {NOTIFY_EVENT_OPTIONS.map((ev) => {
                    const active = selectedEvents.includes(ev.key);
                    return (
                      <button
                        key={ev.key}
                        type="button"
                        onClick={() => toggleNotifyEvent(ev.key)}
                        className={cn(
                          'rounded-md border px-2.5 py-1 text-[11px] font-medium transition-colors cursor-pointer',
                          active
                            ? 'border-primary/60 bg-primary/10 text-foreground'
                            : 'border-divider bg-default-50/40 text-default-400 hover:text-foreground'
                        )}
                      >
                        {active ? '✓ ' : ''}
                        {t(ev.label)}
                      </button>
                    );
                  })}
                </div>
              </div>

              <Input
                label="Telegram Bot Token"
                value={settings.telegram_bot_token || ''}
                onChange={(e) =>
                  setSettings({
                    ...settings,
                    telegram_bot_token: e.target.value,
                  })
                }
              />
              <Input
                label="Telegram Chat ID"
                value={settings.telegram_chat_id || ''}
                onChange={(e) =>
                  setSettings({ ...settings, telegram_chat_id: e.target.value })
                }
              />
              <Input
                label="Webhook URL (JSON POST)"
                value={settings.webhook_url || ''}
                onChange={(e) =>
                  setSettings({ ...settings, webhook_url: e.target.value })
                }
              />

              <div className="pt-1">
                <Button type="submit" size="sm" disabled={saving}>
                  <Save className="h-3.5 w-3.5" />
                  <span>{t('保存告警配置')}</span>
                </Button>
              </div>
            </div>
          </BentoCard>
        )}

        {tab === 'probe' && (
        <BentoCard
          title={
            <span className="inline-flex items-center gap-1.5">
              <Activity className="h-3.5 w-3.5 text-default-500" />
              <span>{t('自定义延迟测速目标 (Latency Targets)')}</span>
            </span>
          }
          subtitle={t('参考 flyx：节点执行可用性探测或定时巡检时，由 Agent 从节点侧测试至以下目标的 TCP 握手延迟')}
          action={
            <Button type="submit" size="xs" disabled={saving}>
              <Save className="h-3.5 w-3.5" />
              <span>{t('保存目标列表')}</span>
            </Button>
          }
        >
          <div className="space-y-3">
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-4 items-end">
              <Input
                label={t('名称')}
                placeholder={t('如 OpenAI API')}
                value={newTarget.name}
                onChange={(e) =>
                  setNewTarget({ ...newTarget, name: e.target.value })
                }
              />
              <Input
                label={t('主机 / IP')}
                placeholder="api.openai.com"
                value={newTarget.host}
                onChange={(e) =>
                  setNewTarget({ ...newTarget, host: e.target.value })
                }
              />
              <Input
                label={t('端口')}
                type="number"
                value={newTarget.port}
                onChange={(e) =>
                  setNewTarget({ ...newTarget, port: Number(e.target.value) })
                }
              />
              <Button type="button" size="md" variant="outline" onClick={addTarget}>
                <Plus className="h-3.5 w-3.5" />
                <span>{t('添加测速点')}</span>
              </Button>
            </div>

            {latencyTargets.length > 0 && (
              <div className="grid gap-2 sm:grid-cols-3 text-xs">
                {latencyTargets.map((tItem) => (
                  <div
                    key={tItem.id}
                    className="flex items-center justify-between rounded-lg border border-divider/70 bg-default-50/40 px-3 py-2"
                  >
                    <div className="min-w-0">
                      <div className="truncate font-medium text-foreground">
                        {tItem.name}
                      </div>
                      <div className="truncate font-mono text-[11px] text-default-400">
                        {tItem.host}:{tItem.port}
                      </div>
                    </div>
                    <Button
                      type="button"
                      size="xs"
                      variant="ghost"
                      className="text-default-400 hover:bg-danger/10 hover:text-danger"
                      onClick={() => removeTarget(tItem.id)}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                ))}
              </div>
            )}
          </div>
        </BentoCard>
        )}
      </form>
    </PageShell>
  );
}
