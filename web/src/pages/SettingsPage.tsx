import React, { useEffect, useState } from 'react';
import { Bell, Download, Key, Save, ScrollText } from 'lucide-react';
import { apiFetch, getAdminApiBase } from '../lib/api';
import { formatTime } from '../lib/format';
import { Button, Card, Input, Select } from '../components/ui/primitives';

export function SettingsPage() {
  const [settings, setSettings] = useState<Record<string, any>>({});
  const [logs, setLogs] = useState<any[]>([]);
  const [newPass, setNewPass] = useState('');
  const [savedMsg, setSavedMsg] = useState('');

  async function load() {
    const [s, a] = await Promise.all([
      apiFetch<Record<string, any>>('/settings'),
      apiFetch<{ items: any[] }>('/audit-logs'),
    ]);
    setSettings(s || {});
    setLogs(a.items || []);
  }

  useEffect(() => {
    load();
  }, []);

  async function saveSettings(e: React.FormEvent) {
    e.preventDefault();
    await apiFetch('/settings', {
      method: 'PUT',
      body: JSON.stringify(settings),
    });
    setSavedMsg('设置已保存');
    setTimeout(() => setSavedMsg(''), 2000);
  }

  async function changePass(e: React.FormEvent) {
    e.preventDefault();
    await apiFetch('/auth/password', {
      method: 'POST',
      body: JSON.stringify({ new_password: newPass }),
    });
    setNewPass('');
    setSavedMsg('管理员密码已更新');
    setTimeout(() => setSavedMsg(''), 2000);
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight">系统设置与安全审计</h1>
          <p className="text-xs text-zinc-400">
            配置三入口分离域名、并发 IP 策略、Telegram 双向机器人与数据库热备份
          </p>
        </div>
        <a
          href={`${getAdminApiBase()}/backup`}
          className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-800 px-3 py-2 text-xs font-medium hover:bg-zinc-700"
        >
          <Download className="h-3.5 w-3.5" /> 导出 SQLite 备份 (.db)
        </a>
      </div>

      {savedMsg && (
        <div className="rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-4 py-2 text-xs text-emerald-400">
          {savedMsg}
        </div>
      )}

      <form onSubmit={saveSettings} className="grid gap-6 lg:grid-cols-2">
        <Card className="space-y-4">
          <h2 className="text-sm font-semibold">入口域名、分发加速与风控</h2>
          <Input
            label="公开订阅域名（发给朋友，可套 Cloudflare）"
            placeholder="https://sub.example.com"
            value={settings.sub_base_url || ''}
            onChange={(e) => setSettings({ ...settings, sub_base_url: e.target.value })}
          />
          <Input
            label="Agent 控制回连域名（建议直连不套 CDN）"
            placeholder="https://ctrl.example.com"
            value={settings.agent_ws_url || ''}
            onChange={(e) => setSettings({ ...settings, agent_ws_url: e.target.value })}
          />
          <Input
            label="GitHub 规则集 & 内核下载加速前缀"
            placeholder="https://ghfast.top"
            value={settings.gh_proxy_url || ''}
            onChange={(e) => setSettings({ ...settings, gh_proxy_url: e.target.value })}
          />
          <div className="grid grid-cols-2 gap-3">
            <Input
              label="节点离线告警阈值（秒）"
              type="number"
              value={settings.alert_offline_sec ?? 120}
              onChange={(e) =>
                setSettings({ ...settings, alert_offline_sec: Number(e.target.value) })
              }
            />
            <Select
              label="超出并发 IP 限制动作"
              value={settings.ip_limit_action || 'suspend'}
              onChange={(e) => setSettings({ ...settings, ip_limit_action: e.target.value })}
            >
              <option value="suspend">告警并自动禁用账号踢下线</option>
              <option value="alert_only">仅发送告警通知</option>
            </Select>
          </div>
          <Input
            label="内置 monitor-probe 管理员密码（填写后添加节点自动生成探针 Token）"
            type="password"
            value={settings.monitor_admin_password || ''}
            onChange={(e) =>
              setSettings({ ...settings, monitor_admin_password: e.target.value })
            }
          />
          <Button type="submit">
            <Save className="h-4 w-4" /> 保存配置
          </Button>
        </Card>

        <Card className="space-y-4">
          <div className="flex items-center justify-between">
            <h2 className="text-sm font-semibold">Telegram Bot 告警 & 双向运维指令</h2>
            <Button
              type="button"
              size="sm"
              variant="secondary"
              onClick={() => apiFetch('/notify/test', { method: 'POST' })}
            >
              <Bell className="h-3.5 w-3.5" /> 发送测试通知
            </Button>
          </div>
          <p className="text-[11px] text-zinc-400">
            配好 Bot Token 与 Chat ID 后，可在 Telegram 对话中发送 <code>/status</code>、<code>/users</code>、<code>/backup</code> 进行远程运维。
          </p>
          <Input
            label="Telegram Bot Token"
            value={settings.telegram_bot_token || ''}
            onChange={(e) =>
              setSettings({ ...settings, telegram_bot_token: e.target.value })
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
            onChange={(e) => setSettings({ ...settings, webhook_url: e.target.value })}
          />
          <Button type="submit">
            <Save className="h-4 w-4" /> 保存告警配置
          </Button>
        </Card>
      </form>

      <Card>
        <h2 className="mb-3 flex items-center gap-2 text-sm font-semibold">
          <Key className="h-4 w-4 text-indigo-400" /> 修改管理员密码
        </h2>
        <form onSubmit={changePass} className="flex flex-wrap items-end gap-3">
          <Input
            label="新密码（至少 8 位）"
            type="password"
            value={newPass}
            onChange={(e) => setNewPass(e.target.value)}
            minLength={8}
            required
          />
          <Button type="submit" variant="secondary">更新密码</Button>
        </form>
      </Card>

      <Card>
        <h2 className="mb-3 flex items-center gap-2 text-sm font-semibold">
          <ScrollText className="h-4 w-4 text-zinc-400" /> 最近安全审计日志
        </h2>
        <div className="max-h-72 overflow-y-auto divide-y divide-zinc-800 text-xs">
          {logs.map((l) => (
            <div key={l.id} className="flex flex-wrap items-center justify-between gap-2 py-2">
              <div>
                <span className="font-mono text-indigo-300">{l.action}</span>
                <span className="mx-2 text-zinc-500">{'->'}</span>
                <span>{l.target}</span>
              </div>
              <div className="text-zinc-500">
                {l.ip || 'local'} · {formatTime(l.created_at)}
              </div>
            </div>
          ))}
        </div>
      </Card>
    </div>
  );
}
