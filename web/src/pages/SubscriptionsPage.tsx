import React, { useEffect, useMemo, useState } from 'react';
import {
  Activity,
  ArrowLeft,
  BookOpen,
  Code2,
  Download,
  Eye,
  FileCode2,
  FlaskConical,
  GitBranch,
  Link2,
  Pencil,
  Plus,
  RefreshCw,
  Save,
  Sparkles,
  Trash2,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
import { formatBytes, formatTime } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import { Modal } from '../components/ui/dialog';
import { Input, Select, Switch, Textarea } from '../components/ui/input';
import { toast } from '../components/ui/toast';
import {
  BentoCard,
  EmptyHint,
  FilterPills,
  PageHeader,
  PageShell,
  PageTabs,
  PaginationBar,
} from '../components/page-kit';
import {
  GroupFlowEditor,
  type NodeCandidate,
  type VisualGroup,
} from '../components/GroupFlowEditor';

export function SubscriptionsPage() {
  const { t } = useI18n();
  const [tab, setTab] = useState<'templates' | 'external' | 'rules' | 'preview'>(
    'templates'
  );
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [templatesTotal, setTemplatesTotal] = useState(0);
  const [sourcesTotal, setSourcesTotal] = useState(0);
  const [rulesTotal, setRulesTotal] = useState(0);
  const [templates, setTemplates] = useState<any[]>([]);
  const [sources, setSources] = useState<any[]>([]);
  const [rules, setRules] = useState<any[]>([]);
  const [users, setUsers] = useState<any[]>([]);
  const [nodes, setNodes] = useState<any[]>([]);
  const [inbounds, setInbounds] = useState<any[]>([]);

  // Full-width Template Flow Studio state
  const [editingTpl, setEditingTpl] = useState(false);
  const [studioMode, setStudioMode] = useState<'flow' | 'body' | 'json'>('flow');
  const [studioSessionKey, setStudioSessionKey] = useState(0);
  const [selectedGroupIdx, setSelectedGroupIdx] = useState(0);
  const [selectedGroupJsonDraft, setSelectedGroupJsonDraft] = useState('');
  const [visualGroups, setVisualGroups] = useState<VisualGroup[]>([]);
  const [tplForm, setTplForm] = useState({
    id: '',
    name: '',
    target_client: 'mihomo',
    template_body: '',
    proxy_groups:
      '[\n  { "name": "🚀 节点选择", "type": "select", "include_all": true, "extra_proxies": ["DIRECT"] }\n]',
    rename_rules: '[]',
    is_default: false,
  });

  const [showExt, setShowExt] = useState(false);
  const [extForm, setExtForm] = useState({
    id: '',
    name: '',
    source_type: 'sub_url',
    source_url: '',
    manual_content: '',
    name_prefix: t('[外部]'),
    include_regex: '',
    exclude_regex: '',
    update_interval_min: 360,
    enabled: true,
  });

  const [showRule, setShowRule] = useState(false);
  const [ruleForm, setRuleForm] = useState({
    id: '',
    name: 'cn_domain',
    format: 'yaml',
    behavior: 'domain',
    upstream_url:
      'https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/meta/geo/geosite/cn.yaml',
    use_gh_proxy: true,
  });

  const [previewUser, setPreviewUser] = useState('');
  const [previewClient, setPreviewClient] = useState('mihomo');
  const [previewOut, setPreviewOut] = useState('');

  // Remote URL template import modal
  const [showImportTpl, setShowImportTpl] = useState(false);
  const [importTplForm, setImportTplForm] = useState({
    name: t('ACL4SSR / Mihomo 在线模板'),
    url: '',
    target_client: 'mihomo',
  });
  const [importingTpl, setImportingTpl] = useState(false);

  // External source probing & regex tester
  const [probingExtId, setProbingExtId] = useState<string | null>(null);
  const [regexSource, setRegexSource] = useState<any>(null);
  const [regexForm, setRegexForm] = useState({
    include_regex: '',
    exclude_regex: '',
    name_prefix: '',
    rename_pattern: '',
    rename_replace: '',
  });
  const [regexPreview, setRegexPreview] = useState<{
    matched: any[];
    excluded: string[];
  } | null>(null);

  async function load(
    targetTab = tab,
    targetPage = page,
    targetPageSize = pageSize
  ) {
    const qs = `?page=${targetPage}&page_size=${targetPageSize}`;
    const [tRes, eRes, rRes, uRes, nRes, iRes] = await Promise.all([
      apiFetch<{ items: any[]; total?: number }>(
        targetTab === 'templates' ? `/sub-templates${qs}` : '/sub-templates'
      ),
      apiFetch<{ items: any[]; total?: number }>(
        targetTab === 'external' ? `/external-sources${qs}` : '/external-sources'
      ),
      apiFetch<{ items: any[]; total?: number }>(
        targetTab === 'rules' ? `/rule-providers${qs}` : '/rule-providers'
      ),
      apiFetch<{ items: any[] }>('/users'),
      apiFetch<{ items: any[] }>('/nodes').catch(() => ({ items: [] })),
      apiFetch<{ items: any[] }>('/inbounds').catch(() => ({ items: [] })),
    ]);
    setTemplates(tRes.items || []);
    setTemplatesTotal(tRes.total ?? (tRes.items || []).length);
    setSources(eRes.items || []);
    setSourcesTotal(eRes.total ?? (eRes.items || []).length);
    setRules(rRes.items || []);
    setRulesTotal(rRes.total ?? (rRes.items || []).length);
    setUsers(uRes.items || []);
    setNodes(nRes.items || []);
    setInbounds(iRes.items || []);
    if (!previewUser && uRes.items?.length) {
      setPreviewUser(uRes.items[0].id);
    }
  }

  useEffect(() => {
    load(tab, page, pageSize);
  }, [tab, page, pageSize]);

  // Build candidate node names for real-time Flow regex matching & dialer selection
  const nodeCandidates = useMemo<NodeCandidate[]>(() => {
    const list: NodeCandidate[] = [];
    const nodeById = new Map<string, any>();
    nodes.forEach((n) => {
      if (n.node) nodeById.set(n.node.id, n.node);
    });
    const inboundCounts = new Map<string, number>();
    inbounds.forEach((inb) => {
      if (inb.enabled !== false) {
        inboundCounts.set(inb.node_id, (inboundCounts.get(inb.node_id) || 0) + 1);
      }
    });
    inbounds.forEach((inb) => {
      if (inb.enabled === false) return;
      const hostNode = nodeById.get(inb.node_id);
      if (hostNode) {
        const prefix = hostNode.flag_emoji ? `${hostNode.flag_emoji} ` : '';
        const multi = (inboundCounts.get(inb.node_id) || 0) > 1;
        const label =
          multi && inb.tag ? `${hostNode.name} · ${inb.tag}` : hostNode.name;
        list.push({
          name: `${prefix}${label} | ${String(inb.protocol || '').toUpperCase()}`,
          source: t('自建入站'),
        });
      }
    });
    sources.forEach((s) => {
      if (Array.isArray(s.cached_nodes)) {
        s.cached_nodes.forEach((cn: any) => {
          if (cn?.name) {
            list.push({ name: cn.name, source: s.name });
          }
        });
      }
    });
    return list;
  }, [nodes, inbounds, sources]);

  function openTplStudio(tpl?: any) {
    if (tpl) {
      const groupsArr: VisualGroup[] = Array.isArray(tpl.proxy_groups)
        ? tpl.proxy_groups
        : [];
      setVisualGroups(groupsArr);
      setTplForm({
        id: tpl.id,
        name: tpl.name,
        target_client: tpl.target_client,
        template_body: tpl.template_body,
        proxy_groups: JSON.stringify(groupsArr, null, 2),
        rename_rules: JSON.stringify(tpl.rename_rules, null, 2),
        is_default: tpl.is_default,
      });
    } else {
      const defGroups: VisualGroup[] = [
        {
          name: '🚀 节点选择',
          type: 'select',
          include_all: false,
          filter_regex: '',
          extra_proxies: ['⚡ 自动测速', 'DIRECT'],
          dialer_proxy: '',
        },
        {
          name: '⚡ 自动测速',
          type: 'url-test',
          include_all: true,
          filter_regex: '',
          extra_proxies: [],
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
    setStudioMode('flow');
    setSelectedGroupIdx(0);
    setStudioSessionKey((k) => k + 1);
    setEditingTpl(true);
  }

  function updateVisualGroups(next: VisualGroup[]) {
    setVisualGroups(next);
    setTplForm((prev) => ({
      ...prev,
      proxy_groups: JSON.stringify(next, null, 2),
    }));
  }

  const selectedGroup =
    selectedGroupIdx >= 0 && selectedGroupIdx < visualGroups.length
      ? visualGroups[selectedGroupIdx]
      : null;

  useEffect(() => {
    if (selectedGroup) {
      setSelectedGroupJsonDraft(JSON.stringify(selectedGroup, null, 2));
    } else {
      setSelectedGroupJsonDraft('');
    }
  }, [selectedGroupIdx, studioMode, studioSessionKey]);

  function resolveGroupMembers(group: VisualGroup): string[] {
    const members = [...(group.extra_proxies || [])];
    let re: RegExp | null = null;
    if (group.filter_regex?.trim()) {
      try {
        re = new RegExp(group.filter_regex);
      } catch {
        re = null;
      }
    }
    for (const c of nodeCandidates) {
      const matched = re ? re.test(c.name) : group.include_all;
      if (matched) members.push(c.name);
    }
    if (members.length === 0) members.push('DIRECT');
    return members;
  }

  function formatSelectedGroupPreview(group: VisualGroup): string {
    const members = resolveGroupMembers(group);
    if (tplForm.target_client === 'sing-box') {
      const sbType = group.type === 'url-test' ? 'urltest' : 'selector';
      const obj: Record<string, unknown> = {
        type: sbType,
        tag: group.name,
        outbounds: members,
      };
      const base = JSON.stringify(obj, null, 2);
      return group.dialer_proxy?.trim()
        ? `${t('// 本组命中节点将自动附加 "detour": "{proxy}"', { proxy: group.dialer_proxy })}\n${base}`
        : base;
    }
    const q = (s: string) =>
      /[:#\[\]{},&*!|>'"%@`\n]/.test(s) || /^\s|\s$/.test(s)
        ? JSON.stringify(s)
        : s;
    const lines = [
      ...(group.dialer_proxy?.trim()
        ? [t('# 本组命中节点将自动附加 dialer-proxy: {proxy}', { proxy: group.dialer_proxy })]
        : []),
      `- name: ${q(group.name)}`,
      `  type: ${group.type || 'select'}`,
      `  proxies:`,
      ...members.map((m) => `    - ${q(m)}`),
    ];
    if (['url-test', 'fallback', 'load-balance'].includes(group.type)) {
      lines.push(
        `  url: ${group.url || 'https://www.gstatic.com/generate_204'}`
      );
      lines.push(`  interval: ${group.interval || 300}`);
    }
    return lines.join('\n');
  }

  function applySelectedGroupAsDefaultMatch(groupName: string) {
    if (!groupName.trim()) return;
    if (tplForm.target_client === 'sing-box') {
      try {
        const parsed = JSON.parse(tplForm.template_body || '{}');
        parsed.route = { ...(parsed.route || {}), final: groupName };
        setTplForm((prev) => ({
          ...prev,
          template_body: JSON.stringify(parsed, null, 2),
        }));
        toast.success(t('已将 route.final 设为「{name}」', { name: groupName }));
      } catch {
        toast.error(t('当前 sing-box 模板主体不是合法 JSON'));
      }
      return;
    }
    const body = tplForm.template_body || '';
    const nextBody = /^(\s*-\s*MATCH,).*$/m.test(body)
      ? body.replace(/^(\s*-\s*MATCH,).*$/m, `$1${groupName}`)
      : `${body.trimEnd()}\n  - MATCH,${groupName}\n`;
    setTplForm((prev) => ({ ...prev, template_body: nextBody }));
    toast.success(t('已将兜底规则 MATCH 设为「{name}」', { name: groupName }));
  }

  async function saveTpl() {
    if (!tplForm.name.trim()) {
      toast.error(t('请填写模板名称'));
      return;
    }
    try {
      const groupsPayload =
        studioMode === 'json'
          ? JSON.parse(tplForm.proxy_groups || '[]')
          : visualGroups;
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
      setEditingTpl(false);
      toast.success(t('订阅模板已保存'));
      await load();
    } catch (err: any) {
      toast.error(err.message || t('保存模板失败（请检查 JSON 格式）'));
    }
  }

  async function saveExt(e: React.FormEvent) {
    e.preventDefault();
    try {
      await apiFetch('/external-sources', {
        method: 'POST',
        body: JSON.stringify(extForm),
      });
      setShowExt(false);
      toast.success(t('外部订阅源已保存'));
      await load();
    } catch (err: any) {
      toast.error(err.message || t('保存失败'));
    }
  }

  function openExtSource(s?: any) {
    setExtForm({
      id: s?.id || '',
      name: s?.name || '',
      source_type: s?.source_type || 'sub_url',
      source_url: s?.source_url || '',
      manual_content: s?.manual_content || '',
      name_prefix: s?.name_prefix ?? t('[外部]'),
      include_regex: s?.include_regex || '',
      exclude_regex: s?.exclude_regex || '',
      update_interval_min: Number(s?.update_interval_min ?? 360),
      enabled: s?.enabled !== false,
    });
    setShowExt(true);
  }

  function openRuleProvider(r?: any) {
    setRuleForm({
      id: r?.id || '',
      name: r?.name || 'cn_domain',
      format: r?.format || 'yaml',
      behavior: r?.behavior || 'domain',
      upstream_url:
        r?.upstream_url ||
        'https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/meta/geo/geosite/cn.yaml',
      use_gh_proxy: r?.use_gh_proxy !== false,
    });
    setShowRule(true);
  }

  async function saveRule(e: React.FormEvent) {
    e.preventDefault();
    try {
      await apiFetch('/rule-providers', {
        method: 'POST',
        body: JSON.stringify(ruleForm),
      });
      setShowRule(false);
      toast.success(ruleForm.id ? t('规则集已更新') : t('规则集已创建'));
      await load();
    } catch (err: any) {
      toast.error(err.message || t('保存规则集失败'));
    }
  }

  async function runPreview() {
    if (!previewUser) return;
    try {
      const res = await apiFetch<{ content: string }>(
        `/subscriptions/preview?user_id=${encodeURIComponent(
          previewUser
        )}&client=${encodeURIComponent(previewClient)}`
      );
      setPreviewOut(res.content || '');
    } catch (err: any) {
      toast.error(err.message || t('生成预览失败'));
    }
  }

  // Full-width Flow Studio view when editing or creating a template
  if (editingTpl) {
    const groupSwitcher =
      visualGroups.length > 1 ? (
        <div className="mb-3 flex flex-wrap gap-1.5">
          {visualGroups.map((g, idx) => (
            <button
              key={`${g.name}-${idx}`}
              type="button"
              onClick={() => setSelectedGroupIdx(idx)}
              className={`rounded-md border px-2 py-1 text-xs font-medium transition-colors cursor-pointer ${
                idx === selectedGroupIdx
                  ? 'border-foreground bg-default-200 text-foreground'
                  : 'border-divider bg-content1 text-default-500 hover:text-foreground'
              }`}
            >
              {g.name}
            </button>
          ))}
        </div>
      ) : null;

    return (
      <PageShell className="max-w-7xl">
        <PageHeader
          title={
            <span className="flex items-center gap-2.5">
              <Button
                size="xs"
                variant="outline"
                onClick={() => setEditingTpl(false)}
              >
                <ArrowLeft className="h-3.5 w-3.5" />
                <span>{t('返回')}</span>
              </Button>
              <span>{tplForm.id ? t('编排模板 · {name}', { name: tplForm.name }) : t('新建订阅模板')}</span>
            </span>
          }
          subtitle={t('拖拽连线编排策略组包含关系与 dialer-proxy 链式代理，保存后即时对订阅渲染生效')}
          actions={
            <>
              <Button
                size="sm"
                variant="outline"
                onClick={() => setEditingTpl(false)}
              >
                {t('取消')}
              </Button>
              <Button size="sm" onClick={saveTpl}>
                <Save className="h-3.5 w-3.5" />
                <span>{t('保存模板')}</span>
              </Button>
            </>
          }
        />

        {/* Compact Top Metadata & View Switcher Bar */}
        <BentoCard>
          <div className="flex flex-wrap items-end justify-between gap-4">
            <div className="grid flex-1 min-w-[260px] gap-3 sm:grid-cols-3">
              <Input
                label={t('模板名称')}
                placeholder={t('Mihomo 链式混编模板')}
                value={tplForm.name}
                onChange={(e) =>
                  setTplForm({ ...tplForm, name: e.target.value })
                }
                required
              />
              <Select
                label={t('目标客户端')}
                value={tplForm.target_client}
                onChange={(e) =>
                  setTplForm({ ...tplForm, target_client: e.target.value })
                }
              >
                <option value="mihomo">mihomo</option>
                <option value="sing-box">sing-box</option>
                <option value="surge">surge</option>
                <option value="base64">base64</option>
              </Select>
              <div className="flex h-9 items-center self-end pb-0.5">
                <Switch
                  checked={tplForm.is_default}
                  onCheckedChange={(checked) =>
                    setTplForm({ ...tplForm, is_default: checked })
                  }
                  label={t('设为该客户端默认模板')}
                />
              </div>
            </div>

            <FilterPills
              size="md"
              active={studioMode}
              onChange={(m) => setStudioMode(m)}
              items={[
                { id: 'flow', label: t('Flow 链路画布') },
                { id: 'body', label: t('YAML / 重命名规则') },
                { id: 'json', label: t('原始 Groups JSON') },
              ]}
            />
          </div>
        </BentoCard>

        <div className={studioMode === 'flow' ? '' : 'hidden'}>
          <GroupFlowEditor
            key={studioSessionKey}
            groups={visualGroups}
            onChange={updateVisualGroups}
            candidates={nodeCandidates}
            selectedIdx={selectedGroupIdx}
            onSelectedIdxChange={setSelectedGroupIdx}
          />
        </div>

        {studioMode === 'body' && (
          <div className="space-y-4">
            {selectedGroup && (
              <BentoCard
                title={t('当前选中策略组「{name}」的编译预览', { name: selectedGroup.name })}
                subtitle={
                  tplForm.target_client === 'sing-box'
                    ? t('由 Flow 画布实时生成（自动匹配节点），下方的模板主体仅配置全局 route/dns 等规则')
                    : t('由 Flow 画布实时生成（自动展开命中的节点）；下方右侧「模板主体」仅放全局 rules 与基础参数')
                }
                action={
                  <Button
                    size="xs"
                    variant="outline"
                    onClick={() =>
                      applySelectedGroupAsDefaultMatch(selectedGroup.name)
                    }
                  >
                    {tplForm.target_client === 'sing-box'
                      ? t('设为 route.final ({name})', { name: selectedGroup.name })
                      : t('设为默认兜底 MATCH ({name})', { name: selectedGroup.name })}
                  </Button>
                }
              >
                {groupSwitcher}
                <pre className="max-h-56 overflow-auto rounded-lg border border-divider/70 bg-background p-3 font-mono text-xs text-foreground desktop-scrollbar">
                  {formatSelectedGroupPreview(selectedGroup)}
                </pre>
              </BentoCard>
            )}

            <div className="grid gap-4 lg:grid-cols-2">
              <BentoCard
                title={t('全局模板主体（YAML / JSON）')}
                subtitle={t('定义 DNS、基础配置及全局 rules 分流规则（如 MATCH），渲染时会自动把上方所有策略组注入 proxy-groups')}
              >
                <Textarea
                  rows={16}
                  value={tplForm.template_body}
                  onChange={(e) =>
                    setTplForm({ ...tplForm, template_body: e.target.value })
                  }
                />
              </BentoCard>
              <BentoCard
                title={t('正则重命名规则（rename_rules）')}
                subtitle={t('JSON 数组格式：[{"pattern": "...", "replace": "..."}]，在分组匹配前执行')}
              >
                <Textarea
                  rows={16}
                  value={tplForm.rename_rules}
                  onChange={(e) =>
                    setTplForm({ ...tplForm, rename_rules: e.target.value })
                  }
                />
              </BentoCard>
            </div>
          </div>
        )}

        {studioMode === 'json' && (
          <div className="space-y-4">
            {selectedGroup && (
              <BentoCard
                title={t('当前选中策略组「{name}」JSON', { name: selectedGroup.name })}
                subtitle={t('仅编辑 Flow 中当前选中的节点对象，与 Flow 画布及下方完整数组实时双向同步')}
              >
                {groupSwitcher}
                <Textarea
                  rows={10}
                  value={selectedGroupJsonDraft}
                  onChange={(e) => {
                    const raw = e.target.value;
                    setSelectedGroupJsonDraft(raw);
                    try {
                      const parsed = JSON.parse(raw);
                      if (
                        parsed &&
                        typeof parsed === 'object' &&
                        !Array.isArray(parsed)
                      ) {
                        const next = visualGroups.map((item, idx) =>
                          idx === selectedGroupIdx ? parsed : item
                        );
                        updateVisualGroups(next);
                      }
                    } catch {
                      // ignore while editing invalid json
                    }
                  }}
                />
              </BentoCard>
            )}

            <BentoCard
              title={t('全部 ProxyGroups 原始 JSON')}
              subtitle={t('与 Flow 画布双向同步，适合批量粘贴或脚本生成完整策略组列表')}
              action={
                <span className="inline-flex items-center gap-1 text-xs text-default-400">
                  <Code2 className="h-3.5 w-3.5" /> JSON
                </span>
              }
            >
              <Textarea
                rows={14}
                value={tplForm.proxy_groups}
                onChange={(e) => {
                  setTplForm({ ...tplForm, proxy_groups: e.target.value });
                  try {
                    const parsed = JSON.parse(e.target.value);
                    if (Array.isArray(parsed)) {
                      setVisualGroups(parsed);
                      const cur = parsed[selectedGroupIdx];
                      if (cur) {
                        setSelectedGroupJsonDraft(JSON.stringify(cur, null, 2));
                      }
                    }
                  } catch {
                    // ignore while editing invalid json
                  }
                }}
              />
            </BentoCard>
          </div>
        )}
      </PageShell>
    );
  }

  return (
    <PageShell>
      <PageHeader
        title={t('订阅工坊')}
        subtitle={t('混编自建与外部节点、Flow 可视化链式代理编排及本地规则集托管')}
        actions={
          <>
            {tab === 'templates' && (
              <>
                <Button
                  size="sm"
                  variant="outline"
                  onClick={() => setShowImportTpl(true)}
                >
                  <Download className="h-3.5 w-3.5" />
                  <span>{t('从 URL 导入模板')}</span>
                </Button>
                <Button size="sm" onClick={() => openTplStudio()}>
                  <Plus className="h-3.5 w-3.5" />
                  <span>{t('新建订阅模板')}</span>
                </Button>
              </>
            )}
            {tab === 'external' && (
              <Button size="sm" onClick={() => openExtSource()}>
                <Plus className="h-3.5 w-3.5" />
                <span>{t('导入外部源 / 散节点')}</span>
              </Button>
            )}
            {tab === 'rules' && (
              <Button size="sm" onClick={() => openRuleProvider()}>
                <Plus className="h-3.5 w-3.5" />
                <span>{t('托管规则集')}</span>
              </Button>
            )}
          </>
        }
      />

      <PageTabs
        active={tab}
        onChange={(nextTab) => {
          setTab(nextTab);
          setPage(1);
        }}
        items={[
          {
            id: 'templates',
            label: t('订阅模板与链式分组'),
            count: templatesTotal,
            icon: <Sparkles className="h-3.5 w-3.5" />,
          },
          {
            id: 'external',
            label: t('外部订阅与散节点'),
            count: sourcesTotal,
            icon: <Link2 className="h-3.5 w-3.5" />,
          },
          {
            id: 'rules',
            label: t('本地托管规则集'),
            count: rulesTotal,
            icon: <BookOpen className="h-3.5 w-3.5" />,
          },
          {
            id: 'preview',
            label: t('实时预览'),
            icon: <Eye className="h-3.5 w-3.5" />,
          },
        ]}
      />

      {tab === 'templates' &&
        (templates.length === 0 ? (
          <EmptyHint
            icon={<GitBranch className="h-4 w-4" />}
            title={t('暂无订阅模板')}
            description={t('点击右上角「新建订阅模板」，在 Flow 画布中可视化编排策略组与链式代理')}
          />
        ) : (
          <div className="grid gap-4 md:grid-cols-2">
            {templates.map((tpl) => {
              const groups: VisualGroup[] = Array.isArray(tpl.proxy_groups)
                ? tpl.proxy_groups
                : [];
              const chainCount = groups.filter(
                (g) => g.dialer_proxy && g.dialer_proxy.trim()
              ).length;

              return (
                <BentoCard
                  key={tpl.id}
                  title={
                    <span className="flex items-center gap-2">
                      <span>{tpl.name}</span>
                      <Chip color="secondary" size="sm">
                        {tpl.target_client}
                      </Chip>
                      {tpl.is_default && (
                        <Chip color="success" size="sm">
                          {t('默认')}
                        </Chip>
                      )}
                    </span>
                  }
                  subtitle={`${t('{count} 个策略组', { count: groups.length })}${
                    chainCount > 0 ? t(' · {count} 条链式跳板', { count: chainCount }) : ''
                  }`}
                  action={
                    <div className="flex items-center gap-1">
                      <Button
                        size="xs"
                        variant="outline"
                        onClick={() => openTplStudio(tpl)}
                      >
                        <GitBranch className="h-3.5 w-3.5" />
                        <span>{t('Flow 编排')}</span>
                      </Button>
                      <Button
                        size="xs"
                        variant="ghost"
                        className="text-default-400 hover:text-danger hover:bg-danger/10"
                        onClick={async () => {
                          await apiFetch(`/sub-templates/${tpl.id}`, {
                            method: 'DELETE',
                          });
                          toast.success(t('模板已删除'));
                          load();
                        }}
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </Button>
                    </div>
                  }
                >
                  {groups.length === 0 ? (
                    <div className="py-4 text-center text-xs text-default-400">
                      {t('尚未配置策略组，点击右上角「Flow 编排」添加')}
                    </div>
                  ) : (
                    <div className="space-y-2">
                      {groups.slice(0, 5).map((g, i) => (
                        <div
                          key={i}
                          className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-divider/60 bg-background/70 px-3 py-2 text-xs"
                        >
                          <div className="flex items-center gap-2 min-w-0">
                            <span className="truncate font-medium text-foreground">
                              {g.name}
                            </span>
                            <Chip color="default" size="sm">
                              {g.type}
                            </Chip>
                          </div>
                          <div className="flex items-center gap-1.5 text-[11px]">
                            {g.dialer_proxy ? (
                              <Chip color="warning" size="sm">
                                ⛓ via {g.dialer_proxy}
                              </Chip>
                            ) : (
                              <span className="font-mono text-default-400">
                                {g.filter_regex
                                  ? `/${g.filter_regex}/`
                                  : g.include_all
                                  ? t('全部节点')
                                  : t('组合引用')}
                              </span>
                            )}
                          </div>
                        </div>
                      ))}
                      {groups.length > 5 && (
                        <div className="text-center text-[11px] text-default-400">
                          {t('还有 {count} 个策略组，进入 Flow 编排查看完整拓扑', { count: groups.length - 5 })}
                        </div>
                      )}
                    </div>
                  )}
                </BentoCard>
              );
            })}
          </div>
        ))}

      {tab === 'external' &&
        (sources.length === 0 ? (
          <EmptyHint
            icon={<Link2 className="h-4 w-4" />}
            title={t('暂无外部订阅或散节点')}
            description={t('支持定时拉取机场订阅或直接粘贴 vless:// / hy2:// / ss:// / https:// / socks5:// / WireGuard .conf 进行混编')}
          />
        ) : (
          <div className="grid gap-4 md:grid-cols-2">
            {sources.map((s) => {
              const cached = Array.isArray(s.cached_nodes) ? s.cached_nodes : [];
              const probedCount = cached.filter(
                (n: any) => n?.extra?.alive !== undefined
              ).length;
              const aliveCount = cached.filter(
                (n: any) => n?.extra?.alive === true
              ).length;
              return (
              <BentoCard
                key={s.id}
                title={
                  <span className="flex flex-wrap items-center gap-2">
                    <span>{s.name}</span>
                    <Chip color="default" size="sm">
                      {s.source_type}
                    </Chip>
                    {probedCount > 0 && (
                      <Chip
                        color={aliveCount > 0 ? 'success' : 'danger'}
                        size="sm"
                      >
                        {t('可用 {alive}/{total}', { alive: aliveCount, total: cached.length })}
                      </Chip>
                    )}
                  </span>
                }
                subtitle={t('已解析 {count} 个节点 · 同步：{time}', { count: cached.length, time: formatTime(s.last_synced_at) })}
                action={
                  <div className="flex flex-wrap items-center gap-1">
                    <Button
                      size="xs"
                      variant="ghost"
                      onClick={() => openExtSource(s)}
                      title={t('编辑外部源')}
                    >
                      <Pencil className="h-3 w-3" />
                    </Button>
                    <Button
                      size="xs"
                      variant="outline"
                      disabled={probingExtId === s.id}
                      onClick={async () => {
                        setProbingExtId(s.id);
                        try {
                          const res = await apiFetch<any>(
                            `/external-sources/${s.id}/probe`,
                            { method: 'POST' }
                          );
                          toast.success(
                            t('真连测速完成：可用 {alive}/{total}', { alive: res.alive ?? 0, total: res.total ?? 0 })
                          );
                          load();
                        } catch (err: any) {
                          toast.error(err.message || t('探测失败'));
                        } finally {
                          setProbingExtId(null);
                        }
                      }}
                    >
                      <Activity className="h-3 w-3" />
                      <span>{probingExtId === s.id ? t('测速中') : t('真连测速')}</span>
                    </Button>
                    <Button
                      size="xs"
                      variant="outline"
                      onClick={() => {
                        setRegexSource(s);
                        setRegexForm({
                          include_regex: s.include_regex || '',
                          exclude_regex: s.exclude_regex || '',
                          name_prefix: s.name_prefix || '',
                          rename_pattern: '',
                          rename_replace: '',
                        });
                        setRegexPreview(null);
                      }}
                    >
                      <FlaskConical className="h-3 w-3" />
                      <span>{t('正则测试')}</span>
                    </Button>
                    <Button
                      size="xs"
                      variant="outline"
                      onClick={async () => {
                        await apiFetch(`/external-sources/${s.id}/sync`, {
                          method: 'POST',
                        });
                        toast.success(t('外部源同步完成'));
                        load();
                      }}
                    >
                      <RefreshCw className="h-3 w-3" />
                      <span>{t('同步')}</span>
                    </Button>
                    <Button
                      size="xs"
                      variant="danger"
                      onClick={async () => {
                        await apiFetch(`/external-sources/${s.id}`, {
                          method: 'DELETE',
                        });
                        toast.success(t('外部源已删除'));
                        load();
                      }}
                    >
                      {t('删除')}
                    </Button>
                  </div>
                }
              >
                {s.last_error ? (
                  <div className="rounded-lg border border-danger/25 bg-danger/10 p-2.5 text-xs text-danger-600 dark:text-danger-400">
                    {s.last_error}
                  </div>
                ) : (
                  <div className="space-y-2 text-xs text-default-500">
                    <div>
                      {t('前缀：{prefix}', { prefix: s.name_prefix || t('无') })}
                      {s.include_regex ? t(' · 包含 /{regex}/', { regex: s.include_regex }) : ''}
                      {s.exclude_regex ? t(' · 排除 /{regex}/', { regex: s.exclude_regex }) : ''}
                    </div>
                    {cached.length > 0 && probedCount > 0 && (
                      <div className="flex flex-wrap gap-1">
                        {cached.slice(0, 6).map((n: any, idx: number) => (
                          <Chip
                            key={idx}
                            size="sm"
                            color={n?.extra?.alive ? 'success' : 'danger'}
                          >
                            {n.name}
                            {n?.extra?.alive ? ` ${n.extra.latency_ms}ms` : ' ✕'}
                          </Chip>
                        ))}
                        {cached.length > 6 && (
                          <span className="text-[11px] text-default-400">
                            {t('等 {count} 个', { count: cached.length })}
                          </span>
                        )}
                      </div>
                    )}
                  </div>
                )}
              </BentoCard>
              );
            })}
          </div>
        ))}

      {tab === 'rules' &&
        (rules.length === 0 ? (
          <EmptyHint
            icon={<BookOpen className="h-4 w-4" />}
            title={t('暂无本地托管规则集')}
            description={t('面板可定时缓存 GitHub 上游 yaml / mrs / srs 规则集并经由加速域名直供客户端')}
          />
        ) : (
          <div className="grid gap-4 md:grid-cols-2">
            {rules.map((r) => (
              <BentoCard
                key={r.id}
                title={
                  <span className="flex items-center gap-2">
                    <span>{r.name}</span>
                    <Chip color="secondary" size="sm">
                      {r.format}
                    </Chip>
                    <Chip color="default" size="sm">
                      {r.behavior}
                    </Chip>
                  </span>
                }
                subtitle={
                  <span className="font-mono">
                    /rules/{r.name} · {formatBytes(r.size_bytes)}
                  </span>
                }
                action={
                  <div className="flex items-center gap-1">
                    <Button
                      size="xs"
                      variant="ghost"
                      onClick={() => openRuleProvider(r)}
                      title={t('编辑规则集')}
                    >
                      <Pencil className="h-3 w-3" />
                    </Button>
                    <Button
                      size="xs"
                      variant="outline"
                      onClick={async () => {
                        await apiFetch(`/rule-providers/${r.id}/sync`, {
                          method: 'POST',
                        });
                        toast.success(t('规则集缓存已更新'));
                        load();
                      }}
                    >
                      {t('拉取缓存')}
                    </Button>
                    <Button
                      size="xs"
                      variant="danger"
                      onClick={async () => {
                        await apiFetch(`/rule-providers/${r.id}`, {
                          method: 'DELETE',
                        });
                        toast.success(t('规则集已删除'));
                        load();
                      }}
                    >
                      {t('删除')}
                    </Button>
                  </div>
                }
              >
                {r.last_error ? (
                  <div className="rounded-lg border border-danger/25 bg-danger/10 p-2.5 text-xs text-danger-600 dark:text-danger-400">
                    {r.last_error}
                  </div>
                ) : (
                  <div className="truncate font-mono text-[11px] text-default-400">
                    {r.upstream_url}
                  </div>
                )}
              </BentoCard>
            ))}
          </div>
        ))}

      {tab !== 'preview' && (
        <PaginationBar
          page={page}
          pageSize={pageSize}
          total={
            tab === 'templates'
              ? templatesTotal
              : tab === 'external'
              ? sourcesTotal
              : rulesTotal
          }
          onPageChange={setPage}
          onPageSizeChange={(ps) => {
            setPageSize(ps);
            setPage(1);
          }}
        />
      )}

      {tab === 'preview' && (
        <BentoCard
          title={t('渲染订阅实时预览')}
          subtitle={t('检查特定用户在不同客户端下实际渲染出的最终订阅配置')}
        >
          <div className="space-y-4">
            <div className="flex flex-wrap items-end gap-3">
              <div className="w-48">
                <Select
                  label={t('选择用户')}
                  value={previewUser}
                  onChange={(e) => setPreviewUser(e.target.value)}
                >
                  {users.map((u) => (
                    <option key={u.id} value={u.id}>
                      {u.username}
                    </option>
                  ))}
                </Select>
              </div>
              <div className="w-56">
                <Select
                  label={t('目标客户端')}
                  value={previewClient}
                  onChange={(e) => setPreviewClient(e.target.value)}
                >
                  <option value="mihomo">Mihomo / Clash Meta (YAML)</option>
                  <option value="egern">Egern (YAML)</option>
                  <option value="stash">Stash (YAML)</option>
                  <option value="sing-box">sing-box (JSON)</option>
                  <option value="surge">Surge (INI)</option>
                  <option value="surfboard">Surfboard (INI)</option>
                  <option value="loon">Loon</option>
                  <option value="quanx">Quantumult X</option>
                  <option value="base64">Base64 / Shadowrocket</option>
                </Select>
              </div>
              <Button size="md" onClick={runPreview}>
                <FileCode2 className="h-3.5 w-3.5" />
                <span>{t('生成预览')}</span>
              </Button>
            </div>
            <pre className="max-h-[500px] overflow-auto rounded-lg border border-divider/70 bg-background p-4 font-mono text-xs text-foreground desktop-scrollbar">
              {previewOut || t('点击「生成预览」查看实际下发给该用户的订阅内容...')}
            </pre>
          </div>
        </BentoCard>
      )}

      {/* External Source Modal */}
      <Modal
        open={showExt}
        onClose={() => setShowExt(false)}
        title={extForm.id ? t('编辑外部订阅源 / 手动散节点') : t('添加外部订阅源 / 手动散节点')}
        onSubmit={saveExt}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowExt(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('保存')}</Button>
          </>
        }
      >
        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('名称')}
            value={extForm.name}
            onChange={(e) => setExtForm({ ...extForm, name: e.target.value })}
            required
          />
          <Select
            label={t('类型')}
            value={extForm.source_type}
            onChange={(e) =>
              setExtForm({ ...extForm, source_type: e.target.value })
            }
          >
            <option value="sub_url">{t('外部订阅 URL (定时抓取)')}</option>
            <option value="manual_links">{t('手动分享链接 / Clash YAML')}</option>
          </Select>
        </div>
        {extForm.source_type === 'sub_url' ? (
          <Input
            label={t('订阅 URL (内置 SSRF 内网防护)')}
            value={extForm.source_url}
            onChange={(e) =>
              setExtForm({ ...extForm, source_url: e.target.value })
            }
            required
          />
        ) : (
          <Textarea
            label={t('每行一个分享链接（vless:// / hy2:// / https:// / socks5:// ...）或 Clash YAML / WireGuard .conf')}
            rows={5}
            value={extForm.manual_content}
            onChange={(e) =>
              setExtForm({ ...extForm, manual_content: e.target.value })
            }
          />
        )}
        <div className="grid grid-cols-3 gap-3">
          <Input
            label={t('节点名前缀')}
            value={extForm.name_prefix}
            onChange={(e) =>
              setExtForm({ ...extForm, name_prefix: e.target.value })
            }
          />
          <Input
            label={t('包含正则')}
            value={extForm.include_regex}
            onChange={(e) =>
              setExtForm({ ...extForm, include_regex: e.target.value })
            }
          />
          <Input
            label={t('排除正则')}
            value={extForm.exclude_regex}
            onChange={(e) =>
              setExtForm({ ...extForm, exclude_regex: e.target.value })
            }
          />
        </div>
        <div className="grid grid-cols-2 items-end gap-3">
          <Input
            label={t('更新间隔（分钟）')}
            type="number"
            min={0}
            value={extForm.update_interval_min}
            onChange={(e) =>
              setExtForm({
                ...extForm,
                update_interval_min: Number(e.target.value),
              })
            }
          />
          <label className="flex items-center gap-2 pb-2 text-xs text-default-600 cursor-pointer">
            <input
              type="checkbox"
              checked={extForm.enabled}
              onChange={(e) =>
                setExtForm({ ...extForm, enabled: e.target.checked })
              }
            />
            <span>{t('启用定时同步')}</span>
          </label>
        </div>
      </Modal>

      {/* Rule Provider Modal */}
      <Modal
        open={showRule}
        onClose={() => setShowRule(false)}
        title={ruleForm.id ? t('编辑本地托管规则集') : t('新增本地托管规则集')}
        onSubmit={saveRule}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowRule(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('保存规则集')}</Button>
          </>
        }
      >
        <div className="grid grid-cols-3 gap-3">
          <Input
            label={t('规则集名称')}
            value={ruleForm.name}
            onChange={(e) =>
              setRuleForm({ ...ruleForm, name: e.target.value })
            }
            required
          />
          <Select
            label={t('格式')}
            value={ruleForm.format}
            onChange={(e) =>
              setRuleForm({ ...ruleForm, format: e.target.value })
            }
          >
            <option value="yaml">yaml</option>
            <option value="mrs">mrs (Mihomo)</option>
            <option value="srs">srs (sing-box)</option>
            <option value="text">text</option>
          </Select>
          <Select
            label="Behavior"
            value={ruleForm.behavior}
            onChange={(e) =>
              setRuleForm({ ...ruleForm, behavior: e.target.value })
            }
          >
            <option value="classical">classical</option>
            <option value="domain">domain</option>
            <option value="ipcidr">ipcidr</option>
          </Select>
        </div>
        <Input
          label={t('上游规则集 URL')}
          value={ruleForm.upstream_url}
          onChange={(e) =>
            setRuleForm({ ...ruleForm, upstream_url: e.target.value })
          }
          required
        />
        <label className="flex items-center gap-2 text-xs text-default-600 cursor-pointer">
          <input
            type="checkbox"
            checked={ruleForm.use_gh_proxy}
            onChange={(e) =>
              setRuleForm({ ...ruleForm, use_gh_proxy: e.target.checked })
            }
          />
          <span>{t('抓取 GitHub 时走面板配置的加速站')}</span>
        </label>
      </Modal>

      {/* Import Remote Subscription Template Modal */}
      <Modal
        open={showImportTpl}
        onClose={() => setShowImportTpl(false)}
        title={t('从远程 URL 导入订阅模板')}
        onSubmit={async (e) => {
          e.preventDefault();
          setImportingTpl(true);
          try {
            const res = await apiFetch<any>('/sub-templates/import-url', {
              method: 'POST',
              body: JSON.stringify(importTplForm),
            });
            setShowImportTpl(false);
            toast.success(t('模板导入成功（解析到 {count} 个策略组）', { count: res.group_count ?? 1 }));
            load();
          } catch (err: any) {
            toast.error(err.message || t('导入模板失败'));
          } finally {
            setImportingTpl(false);
          }
        }}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowImportTpl(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit" disabled={importingTpl}>
              {importingTpl ? t('正在拉取解析...') : t('导入并生成模板')}
            </Button>
          </>
        }
      >
        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('模板名称')}
            value={importTplForm.name}
            onChange={(e) =>
              setImportTplForm({ ...importTplForm, name: e.target.value })
            }
            required
          />
          <Select
            label={t('目标客户端')}
            value={importTplForm.target_client}
            onChange={(e) =>
              setImportTplForm({
                ...importTplForm,
                target_client: e.target.value,
              })
            }
          >
            <option value="mihomo">Mihomo / Clash</option>
            <option value="egern">Egern</option>
            <option value="stash">Stash</option>
            <option value="surge">Surge</option>
            <option value="sing-box">sing-box</option>
          </Select>
        </div>
        <Input
          label={t('远程模板 URL（支持 Clash/Mihomo YAML 或 ACL4SSR INI）')}
          placeholder="https://raw.githubusercontent.com/.../config.yaml"
          value={importTplForm.url}
          onChange={(e) =>
            setImportTplForm({ ...importTplForm, url: e.target.value })
          }
          required
        />
      </Modal>

      {/* External Source Regex Tester Modal */}
      <Modal
        open={!!regexSource}
        onClose={() => setRegexSource(null)}
        title={regexSource ? t('正则筛选与重命名实时调试 · {name}', { name: regexSource.name }) : ''}
        maxWidth="max-w-2xl"
        bodyClassName="space-y-4"
        footer={
          <Button type="button" variant="outline" onClick={() => setRegexSource(null)}>
            {t('关闭')}
          </Button>
        }
      >
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <Input
            label={t('包含正则 (include)')}
            placeholder={t('香港|HK|狮城')}
            value={regexForm.include_regex}
            onChange={(e) =>
              setRegexForm({ ...regexForm, include_regex: e.target.value })
            }
          />
          <Input
            label={t('排除正则 (exclude)')}
            placeholder={t('倍率|过期|官网')}
            value={regexForm.exclude_regex}
            onChange={(e) =>
              setRegexForm({ ...regexForm, exclude_regex: e.target.value })
            }
          />
          <Input
            label={t('节点前缀 (prefix)')}
            value={regexForm.name_prefix}
            onChange={(e) =>
              setRegexForm({ ...regexForm, name_prefix: e.target.value })
            }
          />
        </div>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3 items-end">
          <Input
            label={t('重命名匹配正则')}
            placeholder="\\s*\\[.*?\\]"
            value={regexForm.rename_pattern}
            onChange={(e) =>
              setRegexForm({ ...regexForm, rename_pattern: e.target.value })
            }
          />
          <Input
            label={t('替换为')}
            placeholder=""
            value={regexForm.rename_replace}
            onChange={(e) =>
              setRegexForm({ ...regexForm, rename_replace: e.target.value })
            }
          />
          <Button
            type="button"
            size="md"
            onClick={async () => {
              if (!regexSource) return;
              try {
                const res = await apiFetch<any>('/external-sources/regex-test', {
                  method: 'POST',
                  body: JSON.stringify({
                    source_id: regexSource.id,
                    ...regexForm,
                  }),
                });
                setRegexPreview(res);
              } catch (err: any) {
                toast.error(err.message || t('正则测试失败'));
              }
            }}
          >
            <FlaskConical className="h-3.5 w-3.5" />
            <span>{t('测试匹配效果')}</span>
          </Button>
        </div>

        {regexPreview && (
          <div className="grid gap-3 sm:grid-cols-2 text-xs">
            <div className="rounded-lg border border-success/30 bg-success/5 p-3">
              <div className="mb-2 font-medium text-success-700 dark:text-success-400">
                {t('保留并预览 ({count})', { count: regexPreview.matched?.length || 0 })}
              </div>
              <div className="max-h-48 space-y-1 overflow-y-auto desktop-scrollbar">
                {(regexPreview.matched || []).map((m: any, i: number) => (
                  <div key={i} className="truncate font-mono text-[11px] text-foreground">
                    {m.preview}
                  </div>
                ))}
              </div>
            </div>
            <div className="rounded-lg border border-divider bg-default-50/40 p-3">
              <div className="mb-2 font-medium text-default-500">
                {t('已排除 ({count})', { count: regexPreview.excluded?.length || 0 })}
              </div>
              <div className="max-h-48 space-y-1 overflow-y-auto desktop-scrollbar">
                {(regexPreview.excluded || []).map((name: string, i: number) => (
                  <div key={i} className="truncate font-mono text-[11px] text-default-400">
                    {name}
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}
      </Modal>
    </PageShell>
  );
}
