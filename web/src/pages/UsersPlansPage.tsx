import React, { useEffect, useState } from 'react';
import { Clock, Copy, KeyRound, Plus, RotateCcw, Sliders, Trash2, Users } from 'lucide-react';
import { apiFetch } from '../lib/api';
import { copyText, formatBytes, formatDateShort, formatTime } from '../lib/format';
import { Badge, Button, Card, Input, Modal, ProgressBar, Select } from '../components/ui/primitives';

export function UsersPlansPage() {
  const [tab, setTab] = useState<'users' | 'plans'>('users');
  const [users, setUsers] = useState<any[]>([]);
  const [plans, setPlans] = useState<any[]>([]);
  const [templates, setTemplates] = useState<any[]>([]);
  const [extSources, setExtSources] = useState<any[]>([]);
  const [inbounds, setInbounds] = useState<any[]>([]);

  const [subCfgUser, setSubCfgUser] = useState<any>(null);
  const [subCfgForm, setSubCfgForm] = useState<{
    external_source_ids: string[];
    hidden_inbound_ids: string[];
    sub_template_id: string;
  }>({ external_source_ids: [], hidden_inbound_ids: [], sub_template_id: '' });

  const [showUser, setShowUser] = useState(false);
  const [uForm, setUForm] = useState({
    username: '',
    plan_id: 'plan-friends-default',
    traffic_gb: '',
    days: 30,
    max_concurrent_ips: '',
    sub_enabled: true,
    notes: '',
  });

  const [showPlan, setShowPlan] = useState(false);
  const [pForm, setPForm] = useState({
    name: '',
    traffic_gb: 200,
    reset_day: 1,
    max_concurrent_ips: 5,
    allowed_tags: '',
    default_template_id: 'sub-tpl-mihomo-default',
  });

  async function load() {
    const [uRes, pRes, tRes, eRes, iRes] = await Promise.all([
      apiFetch<{ items: any[] }>('/users'),
      apiFetch<{ items: any[] }>('/plans'),
      apiFetch<{ items: any[] }>('/sub-templates'),
      apiFetch<{ items: any[] }>('/external-sources'),
      apiFetch<{ items: any[] }>('/inbounds'),
    ]);
    setUsers(uRes.items || []);
    setPlans(pRes.items || []);
    setTemplates(tRes.items || []);
    setExtSources(eRes.items || []);
    setInbounds(iRes.items || []);
  }

  async function openSubConfig(u: any) {
    const cfg = await apiFetch<any>(`/users/${u.id}/sub-config`);
    setSubCfgForm({
      external_source_ids: cfg.external_source_ids || [],
      hidden_inbound_ids: cfg.hidden_inbound_ids || [],
      sub_template_id: cfg.sub_template_id || '',
    });
    setSubCfgUser(u);
  }

  async function saveSubConfig(e: React.FormEvent) {
    e.preventDefault();
    if (!subCfgUser) return;
    await apiFetch(`/users/${subCfgUser.id}/sub-config`, {
      method: 'PUT',
      body: JSON.stringify({
        user_id: subCfgUser.id,
        external_source_ids: subCfgForm.external_source_ids,
        hidden_inbound_ids: subCfgForm.hidden_inbound_ids,
        sub_template_id: subCfgForm.sub_template_id || null,
      }),
    });
    setSubCfgUser(null);
  }

  useEffect(() => {
    load();
  }, []);

  async function createUser(e: React.FormEvent) {
    e.preventDefault();
    const expires_at =
      uForm.days > 0 ? Math.floor(Date.now() / 1000) + uForm.days * 86400 : null;
    await apiFetch('/users', {
      method: 'POST',
      body: JSON.stringify({
        username: uForm.username,
        plan_id: uForm.plan_id || null,
        sub_enabled: uForm.sub_enabled,
        traffic_limit_bytes: uForm.traffic_gb
          ? Math.round(Number(uForm.traffic_gb) * 1024 * 1024 * 1024)
          : null,
        expires_at,
        max_concurrent_ips: uForm.max_concurrent_ips
          ? Number(uForm.max_concurrent_ips)
          : null,
        notes: uForm.notes,
      }),
    });
    setShowUser(false);
    setUForm({ ...uForm, username: '', notes: '' });
    await load();
  }

  async function createPlan(e: React.FormEvent) {
    e.preventDefault();
    await apiFetch('/plans', {
      method: 'POST',
      body: JSON.stringify({
        name: pForm.name,
        traffic_limit_bytes: Math.round(Number(pForm.traffic_gb) * 1024 * 1024 * 1024),
        reset_day: pForm.reset_day > 0 ? Number(pForm.reset_day) : null,
        max_concurrent_ips: Number(pForm.max_concurrent_ips),
        allowed_tags: pForm.allowed_tags
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
        default_template_id: pForm.default_template_id || null,
      }),
    });
    setShowPlan(false);
    await load();
  }

  async function toggleSubLock(u: any) {
    await apiFetch(`/users/${u.id}`, {
      method: 'PUT',
      body: JSON.stringify({
        plan_id: u.plan_id,
        sub_enabled: !u.sub_enabled,
        sub_open_until: null,
        traffic_limit_bytes: u.traffic_limit_bytes,
        expires_at: u.expires_at,
        max_concurrent_ips: u.max_concurrent_ips,
        status: u.status,
        notes: u.notes,
      }),
    });
    await load();
  }

  async function open10Mins(u: any) {
    await apiFetch(`/users/${u.id}/timed-sub`, {
      method: 'POST',
      body: JSON.stringify({ minutes: 10 }),
    });
    await load();
  }

  const planById = (id?: string | null) => plans.find((p) => p.id === id);

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight">车友与套餐管理</h1>
          <p className="text-xs text-zinc-400">
            每人一套统一代理身份凭证，支持套餐配额、并发 IP 限制、限时开放订阅与一键全网吊销
          </p>
        </div>
        <div className="flex gap-2">
          {tab === 'users' ? (
            <Button size="sm" onClick={() => setShowUser(true)}>
              <Plus className="h-4 w-4" /> 新增车友
            </Button>
          ) : (
            <Button size="sm" onClick={() => setShowPlan(true)}>
              <Plus className="h-4 w-4" /> 新增套餐
            </Button>
          )}
        </div>
      </div>

      <div className="flex gap-2 border-b border-zinc-800 pb-2">
        <button
          onClick={() => setTab('users')}
          className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium cursor-pointer ${
            tab === 'users' ? 'bg-indigo-600 text-white' : 'text-zinc-400 hover:bg-zinc-800'
          }`}
        >
          <Users className="h-3.5 w-3.5" /> 成员账号 ({users.length})
        </button>
        <button
          onClick={() => setTab('plans')}
          className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium cursor-pointer ${
            tab === 'plans' ? 'bg-indigo-600 text-white' : 'text-zinc-400 hover:bg-zinc-800'
          }`}
        >
          套餐规则 ({plans.length})
        </button>
      </div>

      {tab === 'users' && (
        <div className="grid gap-4 md:grid-cols-2">
          {users.map((u) => {
            const p = planById(u.plan_id);
            const limit = u.traffic_limit_bytes ?? p?.traffic_limit_bytes ?? 0;
            const used = (u.traffic_used_up || 0) + (u.traffic_used_down || 0);
            const subUrl = `${window.location.origin}/s/${u.sub_token}`;
            const nowSec = Math.floor(Date.now() / 1000);
            const timedOpen = u.sub_open_until && u.sub_open_until > nowSec;
            return (
              <Card key={u.id} className="space-y-3">
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <div className="flex items-center gap-2 font-semibold">
                      <span>{u.username}</span>
                      <Badge tone={u.role === 'admin' ? 'indigo' : 'zinc'}>{u.role}</Badge>
                      <Badge tone={u.status === 'active' ? 'emerald' : 'rose'}>{u.status}</Badge>
                    </div>
                    <div className="mt-0.5 text-xs text-zinc-400">
                      套餐：{p?.name || '自定义'} · 到期：{formatDateShort(u.expires_at)}
                    </div>
                  </div>
                  <div className="flex gap-1">
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => openSubConfig(u)}
                      title="混编与模板微调"
                    >
                      <Sliders className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => copyText(subUrl)}
                      title="复制订阅/自助页链接"
                    >
                      <Copy className="h-3.5 w-3.5" /> 订阅
                    </Button>
                  </div>
                </div>

                <div className="space-y-1.5">
                  <div className="flex justify-between text-xs text-zinc-400">
                    <span>已用 {formatBytes(used)}</span>
                    <span>上限 {limit > 0 ? formatBytes(limit) : '不限'}</span>
                  </div>
                  {limit > 0 && <ProgressBar value={used} max={limit} />}
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 border-t border-zinc-800 pt-3 text-xs">
                  <div className="flex items-center gap-1.5">
                    <Badge tone={u.sub_enabled || timedOpen ? 'emerald' : 'amber'}>
                      {u.sub_enabled
                        ? '订阅常开'
                        : timedOpen
                        ? `限时开至 ${formatTime(u.sub_open_until)}`
                        : '订阅已锁'}
                    </Badge>
                  </div>
                  <div className="flex flex-wrap gap-1">
                    <Button size="sm" variant="ghost" onClick={() => toggleSubLock(u)}>
                      {u.sub_enabled ? '锁定订阅' : '解锁订阅'}
                    </Button>
                    {!u.sub_enabled && (
                      <Button size="sm" variant="secondary" onClick={() => open10Mins(u)}>
                        <Clock className="h-3 w-3" /> 开放10分钟
                      </Button>
                    )}
                    <Button
                      size="sm"
                      variant="ghost"
                      title="清零流量"
                      onClick={async () => {
                        await apiFetch(`/users/${u.id}/reset-traffic`, { method: 'POST' });
                        load();
                      }}
                    >
                      <RotateCcw className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      title="全网吊销并重置凭据"
                      onClick={async () => {
                        if (!confirm('确认重置该用户的 UUID/密码和订阅 Token？旧订阅将立即失效。')) return;
                        await apiFetch(`/users/${u.id}/reset-creds`, { method: 'POST' });
                        load();
                      }}
                    >
                      <KeyRound className="h-3.5 w-3.5" />
                    </Button>
                    {u.role !== 'admin' && (
                      <Button
                        size="sm"
                        variant="danger"
                        onClick={async () => {
                          if (!confirm(`确认删除 ${u.username}？`)) return;
                          await apiFetch(`/users/${u.id}`, { method: 'DELETE' });
                          load();
                        }}
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </Button>
                    )}
                  </div>
                </div>
              </Card>
            );
          })}
        </div>
      )}

      {tab === 'plans' && (
        <div className="grid gap-4 md:grid-cols-2">
          {plans.map((p) => (
            <Card key={p.id} className="space-y-2">
              <div className="flex items-center justify-between">
                <span className="font-semibold">{p.name}</span>
                <Button
                  size="sm"
                  variant="danger"
                  onClick={async () => {
                    await apiFetch(`/plans/${p.id}`, { method: 'DELETE' });
                    load();
                  }}
                >
                  删除
                </Button>
              </div>
              <div className="text-xs text-zinc-400 space-y-1">
                <div>月配额：{p.traffic_limit_bytes > 0 ? formatBytes(p.traffic_limit_bytes) : '不限'}</div>
                <div>自动重置日：{p.reset_day ? `每月 ${p.reset_day} 号` : '不自动重置'}</div>
                <div>并发 IP 上限：{p.max_concurrent_ips || '不限'}</div>
                <div>允许节点标签：{p.allowed_tags.length ? p.allowed_tags.join(', ') : '全部节点'}</div>
              </div>
            </Card>
          ))}
        </div>
      )}

      <Modal open={showUser} onClose={() => setShowUser(false)} title="新增朋友账号">
        <form onSubmit={createUser} className="space-y-4">
          <div className="grid grid-cols-2 gap-3">
            <Input
              label="昵称 / 用户名"
              placeholder="zhangsan"
              value={uForm.username}
              onChange={(e) => setUForm({ ...uForm, username: e.target.value })}
              required
            />
            <Select
              label="绑定套餐"
              value={uForm.plan_id}
              onChange={(e) => setUForm({ ...uForm, plan_id: e.target.value })}
            >
              <option value="">不绑套餐（全节点）</option>
              {plans.map((p) => (
                <option key={p.id} value={p.id}>{p.name}</option>
              ))}
            </Select>
          </div>
          <div className="grid grid-cols-3 gap-3">
            <Input
              label="自定义配额 GB (留空继承)"
              type="number"
              value={uForm.traffic_gb}
              onChange={(e) => setUForm({ ...uForm, traffic_gb: e.target.value })}
            />
            <Input
              label="有效天数 (0=永久)"
              type="number"
              value={uForm.days}
              onChange={(e) => setUForm({ ...uForm, days: Number(e.target.value) })}
            />
            <Input
              label="并发 IP 上限"
              type="number"
              value={uForm.max_concurrent_ips}
              onChange={(e) => setUForm({ ...uForm, max_concurrent_ips: e.target.value })}
            />
          </div>
          <Input
            label="备注"
            value={uForm.notes}
            onChange={(e) => setUForm({ ...uForm, notes: e.target.value })}
          />
          <label className="flex items-center gap-2 text-xs text-zinc-300">
            <input
              type="checkbox"
              checked={uForm.sub_enabled}
              onChange={(e) => setUForm({ ...uForm, sub_enabled: e.target.checked })}
            />
            创建后允许拉取订阅（取消勾选则需手动点击“开放10分钟”防止链接外泄）
          </label>
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setShowUser(false)}>取消</Button>
            <Button type="submit">创建账号并同步全网节点</Button>
          </div>
        </form>
      </Modal>

      <Modal open={showPlan} onClose={() => setShowPlan(false)} title="新增套餐模板">
        <form onSubmit={createPlan} className="space-y-4">
          <Input
            label="套餐名称"
            placeholder="VIP 专线车队"
            value={pForm.name}
            onChange={(e) => setPForm({ ...pForm, name: e.target.value })}
            required
          />
          <div className="grid grid-cols-3 gap-3">
            <Input
              label="月流量上限 (GB)"
              type="number"
              value={pForm.traffic_gb}
              onChange={(e) => setPForm({ ...pForm, traffic_gb: Number(e.target.value) })}
            />
            <Input
              label="重置日 (1-28, 0=不重置)"
              type="number"
              value={pForm.reset_day}
              onChange={(e) => setPForm({ ...pForm, reset_day: Number(e.target.value) })}
            />
            <Input
              label="并发 IP 数"
              type="number"
              value={pForm.max_concurrent_ips}
              onChange={(e) => setPForm({ ...pForm, max_concurrent_ips: Number(e.target.value) })}
            />
          </div>
          <Input
            label="允许访问的节点 Tags（逗号分隔，留空表示全部）"
            placeholder="hk, direct"
            value={pForm.allowed_tags}
            onChange={(e) => setPForm({ ...pForm, allowed_tags: e.target.value })}
          />
          <Select
            label="默认订阅模板"
            value={pForm.default_template_id}
            onChange={(e) => setPForm({ ...pForm, default_template_id: e.target.value })}
          >
            {templates.map((t) => (
              <option key={t.id} value={t.id}>{t.name} ({t.target_client})</option>
            ))}
          </Select>
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setShowPlan(false)}>取消</Button>
            <Button type="submit">保存套餐</Button>
          </div>
        </form>
      </Modal>

      <Modal
        open={!!subCfgUser}
        onClose={() => setSubCfgUser(null)}
        title={subCfgUser ? `混编订阅微调 · ${subCfgUser.username}` : ''}
      >
        <form onSubmit={saveSubConfig} className="space-y-4">
          <Select
            label="专属订阅模板（留空继承套餐）"
            value={subCfgForm.sub_template_id}
            onChange={(e) => setSubCfgForm({ ...subCfgForm, sub_template_id: e.target.value })}
          >
            <option value="">继承套餐/默认</option>
            {templates.map((t) => (
              <option key={t.id} value={t.id}>{t.name} ({t.target_client})</option>
            ))}
          </Select>

          <div className="space-y-1.5">
            <span className="text-xs font-medium text-zinc-400">绑定外部订阅源（不勾则默认全开放）</span>
            <div className="max-h-28 space-y-1 overflow-y-auto rounded-lg border border-zinc-800 p-2.5">
              {extSources.map((s) => (
                <label key={s.id} className="flex items-center gap-2 text-xs">
                  <input
                    type="checkbox"
                    checked={subCfgForm.external_source_ids.includes(s.id)}
                    onChange={(e) => {
                      const ids = e.target.checked
                        ? [...subCfgForm.external_source_ids, s.id]
                        : subCfgForm.external_source_ids.filter((x) => x !== s.id);
                      setSubCfgForm({ ...subCfgForm, external_source_ids: ids });
                    }}
                  />
                  <span>{s.name}</span>
                </label>
              ))}
              {extSources.length === 0 && <div className="text-xs text-zinc-500">暂无外部源</div>}
            </div>
          </div>

          <div className="space-y-1.5">
            <span className="text-xs font-medium text-zinc-400">隐藏特定入站节点</span>
            <div className="max-h-28 space-y-1 overflow-y-auto rounded-lg border border-zinc-800 p-2.5">
              {inbounds.map((i) => (
                <label key={i.id} className="flex items-center gap-2 text-xs">
                  <input
                    type="checkbox"
                    checked={subCfgForm.hidden_inbound_ids.includes(i.id)}
                    onChange={(e) => {
                      const ids = e.target.checked
                        ? [...subCfgForm.hidden_inbound_ids, i.id]
                        : subCfgForm.hidden_inbound_ids.filter((x) => x !== i.id);
                      setSubCfgForm({ ...subCfgForm, hidden_inbound_ids: ids });
                    }}
                  />
                  <span>{i.tag} ({i.protocol}:{i.listen_port})</span>
                </label>
              ))}
            </div>
          </div>

          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setSubCfgUser(null)}>取消</Button>
            <Button type="submit">保存微调</Button>
          </div>
        </form>
      </Modal>
    </div>
  );
}
