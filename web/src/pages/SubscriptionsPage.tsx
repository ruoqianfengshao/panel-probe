import React, { useEffect, useState } from 'react';
import { BookOpen, Eye, Link2, Plus, RefreshCw, Sparkles, Trash2 } from 'lucide-react';
import { apiFetch } from '../lib/api';
import { formatBytes, formatTime } from '../lib/format';
import { Badge, Button, Card, Input, Modal, Select, Textarea } from '../components/ui/primitives';

interface VisualGroup {
  name: string;
  type: string;
  include_all: boolean;
  filter_regex: string;
  extra_proxies: string[];
  dialer_proxy?: string;
}

export function SubscriptionsPage() {
  const [tab, setTab] = useState<'templates' | 'external' | 'rules' | 'preview'>('templates');
  const [templates, setTemplates] = useState<any[]>([]);
  const [sources, setSources] = useState<any[]>([]);
  const [rules, setRules] = useState<any[]>([]);
  const [users, setUsers] = useState<any[]>([]);

  const [showTpl, setShowTpl] = useState(false);
  const [visualMode, setVisualMode] = useState(true);
  const [visualGroups, setVisualGroups] = useState<VisualGroup[]>([]);
  const [tplForm, setTplForm] = useState({
    id: '',
    name: '',
    target_client: 'mihomo',
    template_body: '',
    proxy_groups: '[\n  { "name": "🚀 节点选择", "type": "select", "include_all": true, "extra_proxies": ["DIRECT"] }\n]',
    rename_rules: '[]',
    is_default: false,
  });

  const [showExt, setShowExt] = useState(false);
  const [extForm, setExtForm] = useState({
    name: '',
    source_type: 'sub_url',
    source_url: '',
    manual_content: '',
    name_prefix: '[外部]',
    include_regex: '',
    exclude_regex: '',
  });

  const [showRule, setShowRule] = useState(false);
  const [ruleForm, setRuleForm] = useState({
    name: 'cn_domain',
    format: 'yaml',
    behavior: 'domain',
    upstream_url: 'https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/meta/geo/geosite/cn.yaml',
    use_gh_proxy: true,
  });

  const [previewUser, setPreviewUser] = useState('');
  const [previewClient, setPreviewClient] = useState('mihomo');
  const [previewOut, setPreviewOut] = useState('');

  async function load() {
    const [tRes, eRes, rRes, uRes] = await Promise.all([
      apiFetch<{ items: any[] }>('/sub-templates'),
      apiFetch<{ items: any[] }>('/external-sources'),
      apiFetch<{ items: any[] }>('/rule-providers'),
      apiFetch<{ items: any[] }>('/users'),
    ]);
    setTemplates(tRes.items || []);
    setSources(eRes.items || []);
    setRules(rRes.items || []);
    setUsers(uRes.items || []);
    if (!previewUser && uRes.items?.length) {
      setPreviewUser(uRes.items[0].id);
    }
  }

  useEffect(() => {
    load();
  }, []);

  function openTplModal(t?: any) {
    if (t) {
      const groupsArr: VisualGroup[] = Array.isArray(t.proxy_groups) ? t.proxy_groups : [];
      setVisualGroups(groupsArr);
      setTplForm({
        id: t.id,
        name: t.name,
        target_client: t.target_client,
        template_body: t.template_body,
        proxy_groups: JSON.stringify(groupsArr, null, 2),
        rename_rules: JSON.stringify(t.rename_rules, null, 2),
        is_default: t.is_default,
      });
    } else {
      const defGroups: VisualGroup[] = [
        {
          name: '🚀 节点选择',
          type: 'select',
          include_all: true,
          filter_regex: '',
          extra_proxies: ['DIRECT'],
          dialer_proxy: '',
        },
      ];
      setVisualGroups(defGroups);
      setTplForm({
        id: '',
        name: '',
        target_client: 'mihomo',
        template_body: 'mode: rule\nlog-level: info\nrules:\n  - MATCH,🚀 节点选择\n',
        proxy_groups: JSON.stringify(defGroups, null, 2),
        rename_rules: '[]',
        is_default: false,
      });
    }
    setShowTpl(true);
  }

  function updateVisualGroups(next: VisualGroup[]) {
    setVisualGroups(next);
    setTplForm((prev) => ({
      ...prev,
      proxy_groups: JSON.stringify(next, null, 2),
    }));
  }

  async function saveTpl(e: React.FormEvent) {
    e.preventDefault();
    const groupsPayload = visualMode ? visualGroups : JSON.parse(tplForm.proxy_groups || '[]');
    await apiFetch('/sub-templates', {
      method: 'POST',
      body: JSON.stringify({
        id: tplForm.id || undefined,
        name: tplForm.name,
        target_client: tplForm.target_client,
        template_body: tplForm.template_body,
        proxy_groups: groupsPayload,
        rename_rules: JSON.parse(tplForm.rename_rules || '[]'),
        is_default: tplForm.is_default,
      }),
    });
    setShowTpl(false);
    await load();
  }

  async function saveExt(e: React.FormEvent) {
    e.preventDefault();
    await apiFetch('/external-sources', {
      method: 'POST',
      body: JSON.stringify(extForm),
    });
    setShowExt(false);
    await load();
  }

  async function saveRule(e: React.FormEvent) {
    e.preventDefault();
    await apiFetch('/rule-providers', {
      method: 'POST',
      body: JSON.stringify(ruleForm),
    });
    setShowRule(false);
    await load();
  }

  async function runPreview() {
    if (!previewUser) return;
    const res = await apiFetch<{ content: string }>(
      `/subscriptions/preview?user_id=${encodeURIComponent(previewUser)}&client=${encodeURIComponent(previewClient)}`
    );
    setPreviewOut(res.content || '');
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight">订阅工坊与规则集托管</h1>
          <p className="text-xs text-zinc-400">
            混编自建与外部节点、客户端侧 dialer-proxy 链式代理、本地缓存 GitHub 规则集
          </p>
        </div>
        <div className="flex gap-2">
          {tab === 'templates' && (
            <Button size="sm" onClick={() => openTplModal()}>
              <Plus className="h-4 w-4" /> 新建订阅模板
            </Button>
          )}
          {tab === 'external' && (
            <Button size="sm" onClick={() => setShowExt(true)}>
              <Plus className="h-4 w-4" /> 导入外部源/散节点
            </Button>
          )}
          {tab === 'rules' && (
            <Button size="sm" onClick={() => setShowRule(true)}>
              <Plus className="h-4 w-4" /> 托管规则集
            </Button>
          )}
        </div>
      </div>

      <div className="flex flex-wrap gap-2 border-b border-zinc-800 pb-2">
        {[
          { k: 'templates', label: `订阅模板与链式分组 (${templates.length})`, icon: Sparkles },
          { k: 'external', label: `外部订阅与散节点 (${sources.length})`, icon: Link2 },
          { k: 'rules', label: `本地托管规则集 (${rules.length})`, icon: BookOpen },
          { k: 'preview', label: '订阅实时预览', icon: Eye },
        ].map((t) => (
          <button
            key={t.k}
            onClick={() => setTab(t.k as any)}
            className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium cursor-pointer ${
              tab === t.k ? 'bg-indigo-600 text-white' : 'text-zinc-400 hover:bg-zinc-800'
            }`}
          >
            <t.icon className="h-3.5 w-3.5" /> {t.label}
          </button>
        ))}
      </div>

      {tab === 'templates' && (
        <div className="grid gap-4 md:grid-cols-2">
          {templates.map((t) => (
            <Card key={t.id} className="space-y-3">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <span className="font-semibold">{t.name}</span>
                  <Badge tone="indigo">{t.target_client}</Badge>
                  {t.is_default && <Badge tone="emerald">默认</Badge>}
                </div>
                <div className="flex gap-1">
                  <Button size="sm" variant="secondary" onClick={() => openTplModal(t)}>
                    编辑
                  </Button>
                  <Button
                    size="sm"
                    variant="danger"
                    onClick={async () => {
                      await apiFetch(`/sub-templates/${t.id}`, { method: 'DELETE' });
                      load();
                    }}
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </Button>
                </div>
              </div>
              <pre className="max-h-36 overflow-auto rounded bg-zinc-950 p-2 text-[11px] text-zinc-400">
                {JSON.stringify(t.proxy_groups, null, 2)}
              </pre>
            </Card>
          ))}
        </div>
      )}

      {tab === 'external' && (
        <div className="grid gap-4 md:grid-cols-2">
          {sources.map((s) => (
            <Card key={s.id} className="space-y-3">
              <div className="flex items-center justify-between">
                <div>
                  <div className="flex items-center gap-2 font-semibold">
                    <span>{s.name}</span>
                    <Badge tone="zinc">{s.source_type}</Badge>
                  </div>
                  <div className="mt-0.5 text-xs text-zinc-400">
                    已解析 {Array.isArray(s.cached_nodes) ? s.cached_nodes.length : 0} 个节点 · 同步：{formatTime(s.last_synced_at)}
                  </div>
                </div>
                <div className="flex gap-1">
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={async () => {
                      await apiFetch(`/external-sources/${s.id}/sync`, { method: 'POST' });
                      load();
                    }}
                  >
                    <RefreshCw className="h-3.5 w-3.5" /> 同步
                  </Button>
                  <Button
                    size="sm"
                    variant="danger"
                    onClick={async () => {
                      await apiFetch(`/external-sources/${s.id}`, { method: 'DELETE' });
                      load();
                    }}
                  >
                    删除
                  </Button>
                </div>
              </div>
              {s.last_error && (
                <div className="rounded bg-rose-500/10 p-2 text-xs text-rose-400">{s.last_error}</div>
              )}
            </Card>
          ))}
        </div>
      )}

      {tab === 'rules' && (
        <div className="grid gap-4 md:grid-cols-2">
          {rules.map((r) => (
            <Card key={r.id} className="space-y-2">
              <div className="flex items-center justify-between">
                <div>
                  <div className="flex items-center gap-2 font-semibold">
                    <span>{r.name}</span>
                    <Badge tone="indigo">{r.format}</Badge>
                    <Badge tone="zinc">{r.behavior}</Badge>
                  </div>
                  <div className="mt-1 text-xs text-zinc-400">
                    缓存路径：<code className="text-indigo-300">/rules/{r.name}</code> ({formatBytes(r.size_bytes)})
                  </div>
                </div>
                <div className="flex gap-1">
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={async () => {
                      await apiFetch(`/rule-providers/${r.id}/sync`, { method: 'POST' });
                      load();
                    }}
                  >
                    拉取缓存
                  </Button>
                  <Button
                    size="sm"
                    variant="danger"
                    onClick={async () => {
                      await apiFetch(`/rule-providers/${r.id}`, { method: 'DELETE' });
                      load();
                    }}
                  >
                    删除
                  </Button>
                </div>
              </div>
              {r.last_error && (
                <div className="rounded bg-rose-500/10 p-2 text-xs text-rose-400">{r.last_error}</div>
              )}
            </Card>
          ))}
        </div>
      )}

      {tab === 'preview' && (
        <Card className="space-y-4">
          <div className="flex flex-wrap items-end gap-3">
            <Select label="选择用户" value={previewUser} onChange={(e) => setPreviewUser(e.target.value)}>
              {users.map((u) => (
                <option key={u.id} value={u.id}>{u.username}</option>
              ))}
            </Select>
            <Select label="目标客户端" value={previewClient} onChange={(e) => setPreviewClient(e.target.value)}>
              <option value="mihomo">Mihomo / Clash Meta (YAML)</option>
              <option value="sing-box">sing-box (JSON)</option>
              <option value="surge">Surge (INI)</option>
              <option value="base64">Base64 / Shadowrocket</option>
            </Select>
            <Button onClick={runPreview}>生成预览</Button>
          </div>
          <pre className="max-h-[500px] overflow-auto rounded-xl bg-zinc-950 p-4 font-mono text-xs text-emerald-300">
            {previewOut || '点击「生成预览」查看实际下发给该朋友的订阅内容...'}
          </pre>
        </Card>
      )}

      <Modal open={showTpl} onClose={() => setShowTpl(false)} title="订阅模板与可视化链式代理编排" maxWidth="max-w-3xl">
        <form onSubmit={saveTpl} className="space-y-4">
          <div className="grid grid-cols-2 gap-3">
            <Input
              label="模板名称"
              value={tplForm.name}
              onChange={(e) => setTplForm({ ...tplForm, name: e.target.value })}
              required
            />
            <Select
              label="目标客户端"
              value={tplForm.target_client}
              onChange={(e) => setTplForm({ ...tplForm, target_client: e.target.value })}
            >
              <option value="mihomo">mihomo</option>
              <option value="sing-box">sing-box</option>
              <option value="surge">surge</option>
              <option value="base64">base64</option>
            </Select>
          </div>

          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-zinc-400">代理组与链式代理（dialer-proxy / detour）</span>
            <div className="flex gap-2">
              <Button
                type="button"
                size="sm"
                variant="ghost"
                onClick={() => setVisualMode(!visualMode)}
              >
                {visualMode ? '切换到原始 JSON' : '切换到可视化编辑器'}
              </Button>
              {visualMode && (
                <Button
                  type="button"
                  size="sm"
                  variant="secondary"
                  onClick={() =>
                    updateVisualGroups([
                      ...visualGroups,
                      {
                        name: '🌐 新分组',
                        type: 'select',
                        include_all: true,
                        filter_regex: '',
                        extra_proxies: [],
                        dialer_proxy: '',
                      },
                    ])
                  }
                >
                  <Plus className="h-3.5 w-3.5" /> 添加组
                </Button>
              )}
            </div>
          </div>

          {visualMode ? (
            <div className="space-y-2.5 max-h-64 overflow-y-auto pr-1">
              {visualGroups.map((g, idx) => (
                <div
                  key={idx}
                  className="grid gap-2 rounded-xl border border-zinc-800 bg-zinc-950/60 p-3 md:grid-cols-6 items-end"
                >
                  <Input
                    label="组名"
                    value={g.name}
                    onChange={(e) => {
                      const next = [...visualGroups];
                      next[idx] = { ...g, name: e.target.value };
                      updateVisualGroups(next);
                    }}
                  />
                  <Select
                    label="类型"
                    value={g.type}
                    onChange={(e) => {
                      const next = [...visualGroups];
                      next[idx] = { ...g, type: e.target.value };
                      updateVisualGroups(next);
                    }}
                  >
                    <option value="select">select</option>
                    <option value="url-test">url-test</option>
                    <option value="fallback">fallback</option>
                    <option value="load-balance">load-balance</option>
                  </Select>
                  <Input
                    label="节点正则过滤"
                    placeholder="US|美"
                    value={g.filter_regex || ''}
                    onChange={(e) => {
                      const next = [...visualGroups];
                      next[idx] = { ...g, filter_regex: e.target.value };
                      updateVisualGroups(next);
                    }}
                  />
                  <Input
                    label="前置链式代理 (可选)"
                    placeholder="填写中转组或节点名"
                    value={g.dialer_proxy || ''}
                    onChange={(e) => {
                      const next = [...visualGroups];
                      next[idx] = { ...g, dialer_proxy: e.target.value };
                      updateVisualGroups(next);
                    }}
                  />
                  <label className="flex items-center gap-1.5 pb-2 text-xs">
                    <input
                      type="checkbox"
                      checked={g.include_all}
                      onChange={(e) => {
                        const next = [...visualGroups];
                        next[idx] = { ...g, include_all: e.target.checked };
                        updateVisualGroups(next);
                      }}
                    />
                    全选节点
                  </label>
                  <div className="flex justify-end pb-1">
                    <Button
                      type="button"
                      size="sm"
                      variant="danger"
                      onClick={() => updateVisualGroups(visualGroups.filter((_, i) => i !== idx))}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          ) : (
            <Textarea
              rows={6}
              value={tplForm.proxy_groups}
              onChange={(e) => {
                setTplForm({ ...tplForm, proxy_groups: e.target.value });
                try {
                  const parsed = JSON.parse(e.target.value);
                  if (Array.isArray(parsed)) setVisualGroups(parsed);
                } catch {}
              }}
            />
          )}

          <Textarea
            label="正则重命名规则 JSON（[{ pattern, replace }]）"
            rows={2}
            value={tplForm.rename_rules}
            onChange={(e) => setTplForm({ ...tplForm, rename_rules: e.target.value })}
          />
          <Textarea
            label="模板主体（YAML / JSON）"
            rows={7}
            value={tplForm.template_body}
            onChange={(e) => setTplForm({ ...tplForm, template_body: e.target.value })}
          />
          <label className="flex items-center gap-2 text-xs">
            <input
              type="checkbox"
              checked={tplForm.is_default}
              onChange={(e) => setTplForm({ ...tplForm, is_default: e.target.checked })}
            />
            设为该客户端默认模板
          </label>
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setShowTpl(false)}>取消</Button>
            <Button type="submit">保存模板</Button>
          </div>
        </form>
      </Modal>

      <Modal open={showExt} onClose={() => setShowExt(false)} title="添加外部订阅源 / 手动散节点">
        <form onSubmit={saveExt} className="space-y-4">
          <div className="grid grid-cols-2 gap-3">
            <Input
              label="名称"
              value={extForm.name}
              onChange={(e) => setExtForm({ ...extForm, name: e.target.value })}
              required
            />
            <Select
              label="类型"
              value={extForm.source_type}
              onChange={(e) => setExtForm({ ...extForm, source_type: e.target.value })}
            >
              <option value="sub_url">外部订阅 URL (定时抓取)</option>
              <option value="manual_links">手动分享链接 / Clash YAML</option>
            </Select>
          </div>
          {extForm.source_type === 'sub_url' ? (
            <Input
              label="订阅 URL (内置 SSRF 内网防护)"
              value={extForm.source_url}
              onChange={(e) => setExtForm({ ...extForm, source_url: e.target.value })}
              required
            />
          ) : (
            <Textarea
              label="每行一个分享链接（vless:// / hy2:// / ss:// ...）"
              rows={5}
              value={extForm.manual_content}
              onChange={(e) => setExtForm({ ...extForm, manual_content: e.target.value })}
            />
          )}
          <div className="grid grid-cols-3 gap-3">
            <Input
              label="节点名前缀"
              value={extForm.name_prefix}
              onChange={(e) => setExtForm({ ...extForm, name_prefix: e.target.value })}
            />
            <Input
              label="包含正则"
              value={extForm.include_regex}
              onChange={(e) => setExtForm({ ...extForm, include_regex: e.target.value })}
            />
            <Input
              label="排除正则"
              value={extForm.exclude_regex}
              onChange={(e) => setExtForm({ ...extForm, exclude_regex: e.target.value })}
            />
          </div>
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setShowExt(false)}>取消</Button>
            <Button type="submit">保存</Button>
          </div>
        </form>
      </Modal>

      <Modal open={showRule} onClose={() => setShowRule(false)} title="新增本地托管规则集">
        <form onSubmit={saveRule} className="space-y-4">
          <div className="grid grid-cols-3 gap-3">
            <Input
              label="规则集名称"
              value={ruleForm.name}
              onChange={(e) => setRuleForm({ ...ruleForm, name: e.target.value })}
              required
            />
            <Select
              label="格式"
              value={ruleForm.format}
              onChange={(e) => setRuleForm({ ...ruleForm, format: e.target.value })}
            >
              <option value="yaml">yaml</option>
              <option value="mrs">mrs (Mihomo)</option>
              <option value="srs">srs (sing-box)</option>
              <option value="text">text</option>
            </Select>
            <Select
              label="Behavior"
              value={ruleForm.behavior}
              onChange={(e) => setRuleForm({ ...ruleForm, behavior: e.target.value })}
            >
              <option value="classical">classical</option>
              <option value="domain">domain</option>
              <option value="ipcidr">ipcidr</option>
            </Select>
          </div>
          <Input
            label="上游规则集 URL"
            value={ruleForm.upstream_url}
            onChange={(e) => setRuleForm({ ...ruleForm, upstream_url: e.target.value })}
            required
          />
          <label className="flex items-center gap-2 text-xs">
            <input
              type="checkbox"
              checked={ruleForm.use_gh_proxy}
              onChange={(e) => setRuleForm({ ...ruleForm, use_gh_proxy: e.target.checked })}
            />
            抓取 GitHub 时走面板配置的加速站
          </label>
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setShowRule(false)}>取消</Button>
            <Button type="submit">保存规则集</Button>
          </div>
        </form>
      </Modal>
    </div>
  );
}
