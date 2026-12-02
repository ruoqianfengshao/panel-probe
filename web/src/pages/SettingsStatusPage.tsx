import React, { useEffect, useRef, useState } from 'react';
import {
  Check,
  ExternalLink,
  FolderUp,
  Globe,
  Palette,
  RefreshCw,
  RotateCcw,
  Save,
  SlidersHorizontal,
  Sparkles,
  Trash2,
} from 'lucide-react';
import { apiFetch, getAdminApiBase } from '../lib/api';
import { BentoCard, PageHeader, PageShell } from '../components/page-kit';
import { Badge, Chip } from '../components/ui/badge';
import { Button } from '../components/ui/button';
import { Modal } from '../components/ui/dialog';
import { Input, Select, Switch, Textarea } from '../components/ui/input';
import { toast } from '../components/ui/toast';
import { cn } from '../lib/utils';

interface ThemeItem {
  name: string;
  short: string;
  description: string;
  version: string;
  author: string;
  url: string;
  selected: boolean;
  builtin: boolean;
  config?: unknown;
  preview: boolean;
}

interface ProbeSettings {
  embedded?: boolean;
  public_page?: boolean;
  site_name?: string;
  theme?: string;
  retention_days?: string;
  timezone?: string;
  timezone_system?: string;
  github_proxy?: string;
}

type ConfigField = {
  key: string;
  type: 'string' | 'text' | 'number' | 'boolean' | 'select';
  label?: string;
  help?: string;
  default: unknown;
  options?: { value: string; label?: string }[];
  min?: number;
  max?: number;
};

type ConfigTitle = { type: 'title'; label: string };

const CONFIG_TYPES = ['string', 'text', 'number', 'boolean', 'select'];

function fits(field: ConfigField, value: unknown): boolean {
  switch (field.type) {
    case 'boolean':
      return typeof value === 'boolean';
    case 'number':
      return (
        typeof value === 'number' &&
        Number.isFinite(value) &&
        (field.min === undefined || value >= field.min) &&
        (field.max === undefined || value <= field.max)
      );
    case 'select':
      return !!field.options?.some((o) => o.value === value);
    default:
      return typeof value === 'string';
  }
}

function configForm(config: unknown): (ConfigField | ConfigTitle)[] {
  if (!Array.isArray(config)) return [];
  const seen = new Set<string>();
  const isText = (v: unknown) => v === undefined || typeof v === 'string';
  const drawable = config.filter((item): item is ConfigField | ConfigTitle => {
    if (typeof item !== 'object' || item === null) return false;
    if (item.type === 'title') {
      return typeof item.label === 'string' && item.label !== '';
    }
    const { key, type, label, help, options, min, max } = item;
    const ok =
      typeof key === 'string' &&
      key !== '' &&
      !seen.has(key) &&
      CONFIG_TYPES.includes(type) &&
      isText(label) &&
      isText(help) &&
      (type !== 'select' ||
        (Array.isArray(options) &&
          options.every(
            (o) => typeof o?.value === 'string' && o.value !== '' && isText(o.label)
          ))) &&
      [min, max].every((b) => b === undefined || typeof b === 'number') &&
      fits(item, item.default);
    if (ok) seen.add(key);
    return ok;
  });
  return drawable.filter((entry, i) => {
    const next = drawable[i + 1];
    return entry.type !== 'title' || (next !== undefined && next.type !== 'title');
  });
}

function configSections(
  form: (ConfigField | ConfigTitle)[]
): { label: string; fields: ConfigField[] }[] {
  const sections: { label: string; fields: ConfigField[] }[] = [];
  for (const entry of form) {
    if (entry.type === 'title') {
      sections.push({ label: entry.label, fields: [] });
    } else {
      if (!sections.length) sections.push({ label: '通用', fields: [] });
      sections[sections.length - 1].fields.push(entry);
    }
  }
  return sections;
}

function configValues(
  fields: ConfigField[],
  saved: Record<string, unknown>
): Record<string, unknown> {
  return Object.fromEntries(
    fields.map((f) => [f.key, fits(f, saved[f.key]) ? saved[f.key] : f.default])
  );
}

function configOverrides(
  fields: ConfigField[],
  saved: Record<string, unknown>,
  values: Record<string, unknown>
): Record<string, unknown> {
  const next = { ...saved };
  for (const f of fields) {
    if (values[f.key] === f.default) delete next[f.key];
    else next[f.key] = values[f.key];
  }
  return next;
}

function ThemeConfigModal({
  theme,
  saved,
  onClose,
}: {
  theme: ThemeItem;
  saved: Record<string, unknown>;
  onClose: () => void;
}) {
  const form = configForm(theme.config);
  const fields = form.filter((e): e is ConfigField => e.type !== 'title');
  const sections = configSections(form);
  const large = fields.length > 6;
  const paged = large && sections.length > 1;
  const [current, setCurrent] = useState(0);
  const [values, setValues] = useState<Record<string, unknown>>(() =>
    configValues(fields, saved)
  );
  const [base, setBase] = useState<Record<string, unknown>>(saved);
  const [saving, setSaving] = useState(false);

  const set = (key: string, val: unknown) =>
    setValues((prev) => ({ ...prev, [key]: val }));
  const label = (f: ConfigField) => f.label || f.key;
  const typed = (f: ConfigField) =>
    f.type !== 'number'
      ? values[f.key]
      : values[f.key] === ''
      ? NaN
      : Number(values[f.key]);
  const differs = (f: ConfigField) => typed(f) !== f.default;

  async function save(e: React.FormEvent) {
    e.preventDefault();
    const invalid = fields.find((f) => f.type === 'number' && !fits(f, typed(f)));
    if (invalid) {
      setCurrent(
        Math.max(
          0,
          sections.findIndex((s) => s.fields.includes(invalid))
        )
      );
      toast.error(`「${label(invalid)}」数字超出允许范围`);
      return;
    }
    setSaving(true);
    try {
      const payload = configOverrides(
        fields,
        base,
        Object.fromEntries(fields.map((f) => [f.key, typed(f)]))
      );
      await apiFetch(`/probe/themes/${encodeURIComponent(theme.short)}/config`, {
        method: 'PUT',
        body: JSON.stringify(payload),
      });
      toast.success('主题设置已保存，刷新 /status 即可生效');
      onClose();
    } catch (err: any) {
      toast.error(err.message || '保存失败');
    } finally {
      setSaving(false);
    }
  }

  const renderField = (field: ConfigField) => {
    if (field.type === 'boolean') {
      return (
        <div
          key={field.key}
          className="flex items-start justify-between gap-3 rounded-lg border border-divider/60 bg-default-50/40 px-3.5 py-2.5"
        >
          <div className="min-w-0">
            <div className="text-xs font-medium text-foreground">{label(field)}</div>
            {field.help && (
              <div className="mt-0.5 text-[11px] text-default-500">{field.help}</div>
            )}
          </div>
          <Switch
            checked={Boolean(values[field.key])}
            onCheckedChange={(v) => set(field.key, v)}
          />
        </div>
      );
    }
    if (field.type === 'text') {
      return (
        <div key={field.key} className={large ? 'sm:col-span-2' : ''}>
          <Textarea
            label={label(field)}
            rows={3}
            value={String(values[field.key] ?? '')}
            onChange={(e) => set(field.key, e.target.value)}
          />
          {field.help && (
            <p className="mt-1 text-[11px] text-default-500">{field.help}</p>
          )}
        </div>
      );
    }
    if (field.type === 'select') {
      return (
        <Select
          key={field.key}
          label={label(field)}
          hint={field.help}
          value={String(values[field.key] ?? '')}
          onValueChange={(v) => set(field.key, v)}
          options={(field.options || []).map((o) => ({
            value: o.value,
            label: o.label || o.value,
          }))}
        />
      );
    }
    if (field.type === 'number') {
      return (
        <Input
          key={field.key}
          type="number"
          step="any"
          min={field.min}
          max={field.max}
          label={label(field)}
          hint={field.help}
          value={String(values[field.key] ?? '')}
          onChange={(e) => set(field.key, e.target.value)}
        />
      );
    }
    return (
      <Input
        key={field.key}
        label={label(field)}
        hint={field.help}
        value={String(values[field.key] ?? '')}
        onChange={(e) => set(field.key, e.target.value)}
      />
    );
  };

  return (
    <Modal
      open
      onClose={onClose}
      title={`${theme.name} 主题设置`}
      description={
        fields.length === 0
          ? '该主题未声明额外可配置项（仅保留内置外观）。'
          : '仅保存与默认值的差异项，升级主题时不会丢失自定义配置。'
      }
      maxWidth={large ? 'max-w-4xl' : 'max-w-lg'}
      onSubmit={save}
      footer={
        <>
          {fields.length > 0 && (
            <Button
              type="button"
              variant="ghost"
              className="mr-auto"
              onClick={() => {
                setValues(Object.fromEntries(fields.map((f) => [f.key, f.default])));
                setBase({});
                toast.info('已重置为默认值，点击保存后生效');
              }}
            >
              <RotateCcw className="h-3.5 w-3.5" />
              <span>{paged ? '全部恢复默认' : '恢复默认'}</span>
            </Button>
          )}
          <Button type="button" variant="ghost" onClick={onClose}>
            取消
          </Button>
          <Button type="submit" disabled={saving || fields.length === 0}>
            <Save className="h-3.5 w-3.5" />
            <span>{saving ? '保存中...' : '保存主题设置'}</span>
          </Button>
        </>
      }
    >
      {fields.length === 0 ? (
        <p className="text-xs text-default-500">当前主题无需额外配置参数。</p>
      ) : (
        <div className="flex flex-col gap-4 sm:flex-row">
          {paged && (
            <nav className="flex shrink-0 gap-1 overflow-x-auto pb-1 sm:w-44 sm:flex-col sm:overflow-y-auto">
              {sections.map((sec, idx) => (
                <button
                  key={idx}
                  type="button"
                  onClick={() => setCurrent(idx)}
                  className={cn(
                    'flex shrink-0 items-center justify-between rounded-md px-3 py-1.5 text-left text-xs transition-colors cursor-pointer',
                    idx === current
                      ? 'bg-default-100 font-semibold text-foreground'
                      : 'text-default-500 hover:bg-default-100/50 hover:text-foreground'
                  )}
                >
                  <span className="truncate">{sec.label}</span>
                  {sec.fields.some(differs) && (
                    <span className="ml-2 h-1.5 w-1.5 shrink-0 rounded-full bg-primary" />
                  )}
                </button>
              ))}
            </nav>
          )}

          <div
            className={cn(
              'min-w-0 flex-1 grid items-start gap-3',
              large && 'sm:grid-cols-2'
            )}
          >
            {paged
              ? sections[current]?.fields.map(renderField)
              : form.map((entry, idx) =>
                  entry.type === 'title' ? (
                    <h4
                      key={`title-${idx}`}
                      className={cn(
                        'pt-2 text-xs font-semibold text-foreground first:pt-0',
                        large && 'sm:col-span-2'
                      )}
                    >
                      {entry.label}
                    </h4>
                  ) : (
                    renderField(entry)
                  )
                )}
          </div>
        </div>
      )}
    </Modal>
  );
}

export function SettingsStatusPage() {
  const [settings, setSettings] = useState<ProbeSettings | null>(null);
  const [themes, setThemes] = useState<ThemeItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [savingSettings, setSavingSettings] = useState(false);
  const [installUrl, setInstallUrl] = useState('');
  const [busyAction, setBusyAction] = useState('');
  const [configuring, setConfiguring] = useState<{
    theme: ThemeItem;
    saved: Record<string, unknown>;
  } | null>(null);
  const filePicker = useRef<HTMLInputElement>(null);

  async function loadAll() {
    setLoading(true);
    try {
      const s = await apiFetch<ProbeSettings>('/probe/settings');
      setSettings(s);
      if (s.embedded !== false) {
        const th = await apiFetch<{ themes: ThemeItem[] }>('/probe/themes');
        setThemes(th.themes || []);
      }
    } catch (err: any) {
      toast.error(err.message || '加载状态页配置失败');
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    loadAll();
  }, []);

  async function saveProbeSettings(e: React.FormEvent) {
    e.preventDefault();
    if (!settings) return;
    setSavingSettings(true);
    try {
      await apiFetch('/probe/settings', {
        method: 'PUT',
        body: JSON.stringify({
          public_page: Boolean(settings.public_page),
          site_name: settings.site_name || '',
          retention_days: String(settings.retention_days || '7'),
          github_proxy: settings.github_proxy || '',
        }),
      });
      toast.success('状态页设置已保存');
      loadAll();
    } catch (err: any) {
      toast.error(err.message || '保存设置失败');
    } finally {
      setSavingSettings(false);
    }
  }

  async function selectTheme(short: string) {
    setBusyAction(`select:${short}`);
    try {
      await apiFetch('/probe/settings', {
        method: 'PUT',
        body: JSON.stringify({ theme: short }),
      });
      setThemes((prev) =>
        prev.map((t) => ({ ...t, selected: t.short === short }))
      );
      toast.success(`已切换为 ${short}`);
    } catch (err: any) {
      toast.error(err.message || '切换主题失败');
    } finally {
      setBusyAction('');
    }
  }

  async function openThemeConfig(theme: ThemeItem) {
    try {
      const saved = await apiFetch<Record<string, unknown>>(
        `/probe/themes/${encodeURIComponent(theme.short)}/config`
      );
      setConfiguring({ theme, saved });
    } catch (err: any) {
      toast.error(err.message || '读取主题配置失败');
    }
  }

  async function installThemeFromUrl(e: React.FormEvent) {
    e.preventDefault();
    if (!installUrl.trim()) return;
    setBusyAction('install');
    try {
      const res = await apiFetch<{ theme: ThemeItem }>('/probe/themes/install', {
        method: 'POST',
        body: JSON.stringify({ url: installUrl.trim() }),
      });
      toast.success(`已安装主题 ${res.theme.name} ${res.theme.version}`);
      setInstallUrl('');
      loadAll();
    } catch (err: any) {
      toast.error(err.message || '安装主题失败');
    } finally {
      setBusyAction('');
    }
  }

  async function handleUploadTheme(file: File | undefined) {
    if (!file) return;
    setBusyAction('upload');
    try {
      const resp = await fetch(`${getAdminApiBase()}/probe/themes/upload`, {
        method: 'POST',
        credentials: 'include',
        body: file,
      });
      const text = await resp.text();
      const data = text ? JSON.parse(text) : {};
      if (!resp.ok) {
        throw new Error(data.error || text || `HTTP ${resp.status}`);
      }
      toast.success(`已安装主题 ${data.theme?.name || file.name}`);
      loadAll();
    } catch (err: any) {
      toast.error(err.message || '上传主题包失败');
    } finally {
      setBusyAction('');
      if (filePicker.current) filePicker.current.value = '';
    }
  }

  async function updateTheme(theme: ThemeItem) {
    setBusyAction(`update:${theme.short}`);
    try {
      const res = await apiFetch<{ updated: boolean; version: string }>(
        `/probe/themes/${encodeURIComponent(theme.short)}/update`,
        { method: 'POST' }
      );
      toast.success(
        res.updated
          ? `${theme.name} 已更新至 ${res.version}`
          : `${theme.name} 已是最新版本 ${res.version}`
      );
      if (res.updated) loadAll();
    } catch (err: any) {
      toast.error(err.message || '检查更新失败');
    } finally {
      setBusyAction('');
    }
  }

  async function deleteTheme(theme: ThemeItem) {
    if (!window.confirm(`确认删除外部主题「${theme.name}」吗？（其已保存配置会保留在库中）`)) {
      return;
    }
    setBusyAction(`delete:${theme.short}`);
    try {
      await apiFetch(`/probe/themes/${encodeURIComponent(theme.short)}`, {
        method: 'DELETE',
      });
      toast.success(`已删除 ${theme.name}`);
      loadAll();
    } catch (err: any) {
      toast.error(err.message || '删除主题失败');
    } finally {
      setBusyAction('');
    }
  }

  return (
    <PageShell>
      <PageHeader
        title="状态页与主题"
        subtitle="内置极简探针状态页引擎配置（数据独立保存在 monitor.db，支持 LuminaPlus 等官方生态主题）"
        actions={
          <div className="flex items-center gap-2">
            <Button size="sm" variant="outline" onClick={loadAll} disabled={loading}>
              <RefreshCw className={cn('h-3.5 w-3.5', loading && 'animate-spin')} />
              <span>刷新</span>
            </Button>
            <a href="/status" target="_blank" rel="noreferrer">
              <Button size="sm">
                <ExternalLink className="h-3.5 w-3.5" />
                <span>打开状态页</span>
              </Button>
            </a>
          </div>
        }
      />

      {settings?.embedded === false ? (
        <BentoCard
          title="当前使用外部探针地址"
          subtitle="系统通过 PANEL_MONITOR_URL 代理外部极简探针，主题管理请在对应外部极简探针后台操作。"
        >
          <p className="text-xs text-default-500">
            如需切换到单服务内置模式，请移除环境变量 <code>PANEL_MONITOR_URL</code> 并重启 <code>panel-probe</code>。
          </p>
        </BentoCard>
      ) : (
        <>
          <div className="grid gap-4 lg:grid-cols-2">
            <BentoCard
              title={
                <span className="inline-flex items-center gap-1.5">
                  <Globe className="h-3.5 w-3.5 text-default-500" />
                  <span>/status 状态页访问与基础设置</span>
                </span>
              }
              subtitle="控制 /status 是否对游客公开、站点名称及历史监控保留天数"
            >
              <form onSubmit={saveProbeSettings} className="space-y-3.5">
                <div className="flex items-center justify-between rounded-lg border border-divider/60 bg-default-50/40 px-3.5 py-2.5">
                  <div>
                    <div className="text-xs font-medium text-foreground">
                      公开状态页（免登录访问 /status）
                    </div>
                    <div className="text-[11px] text-default-500">
                      关闭后访客访问 /status 需输入探针管理员密码才能查看节点负载
                    </div>
                  </div>
                  <Switch
                    checked={Boolean(settings?.public_page)}
                    onCheckedChange={(v) =>
                      setSettings((s) => ({ ...(s || {}), public_page: v }))
                    }
                  />
                </div>

                <div className="grid gap-3 sm:grid-cols-2">
                  <Input
                    label="状态页站点标题"
                    placeholder="Panel-Probe Status"
                    value={settings?.site_name || ''}
                    onChange={(e) =>
                      setSettings((s) => ({ ...(s || {}), site_name: e.target.value }))
                    }
                  />
                  <Input
                    label="监控历史保留天数"
                    type="number"
                    min={1}
                    max={365}
                    value={settings?.retention_days || '7'}
                    onChange={(e) =>
                      setSettings((s) => ({
                        ...(s || {}),
                        retention_days: e.target.value,
                      }))
                    }
                  />
                </div>

                <Input
                  label="主题下载 GitHub 代理（可选）"
                  placeholder="https://ghproxy.example.com"
                  hint="留空直连 GitHub；若部署在国内机器拉取主题失败可填写 https:// 代理前缀"
                  value={settings?.github_proxy || ''}
                  onChange={(e) =>
                    setSettings((s) => ({ ...(s || {}), github_proxy: e.target.value }))
                  }
                />

                <div className="flex justify-end">
                  <Button type="submit" size="sm" disabled={savingSettings || !settings}>
                    <Save className="h-3.5 w-3.5" />
                    <span>{savingSettings ? '保存中...' : '保存基础设置'}</span>
                  </Button>
                </div>
              </form>
            </BentoCard>

            <BentoCard
              title={
                <span className="inline-flex items-center gap-1.5">
                  <Sparkles className="h-3.5 w-3.5 text-default-500" />
                  <span>安装或上传状态页主题</span>
                </span>
              }
              subtitle="兼容全部极简探针（Monitor-Probe）生态主题，例如 LuminaPlus"
            >
              <div className="space-y-4">
                <form onSubmit={installThemeFromUrl} className="space-y-2.5">
                  <Input
                    label="从 GitHub 仓库安装最新 Release"
                    placeholder="https://github.com/kure29/Monitor-Theme-LuminaPlus"
                    value={installUrl}
                    onChange={(e) => setInstallUrl(e.target.value)}
                  />
                  <Button
                    type="submit"
                    size="sm"
                    disabled={busyAction === 'install' || !installUrl.trim()}
                  >
                    <Palette className="h-3.5 w-3.5" />
                    <span>{busyAction === 'install' ? '下载安装中...' : '安装主题'}</span>
                  </Button>
                </form>

                <div className="border-t border-divider/60 pt-3">
                  <div className="mb-2 text-xs font-medium text-default-600">
                    或上传本地主题压缩包（theme.tar.gz）
                  </div>
                  <input
                    ref={filePicker}
                    type="file"
                    accept=".tar.gz,.tgz,application/gzip"
                    className="hidden"
                    onChange={(e) => handleUploadTheme(e.target.files?.[0])}
                  />
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    disabled={busyAction === 'upload'}
                    onClick={() => filePicker.current?.click()}
                  >
                    <FolderUp className="h-3.5 w-3.5" />
                    <span>{busyAction === 'upload' ? '上传中...' : '选择主题包上传'}</span>
                  </Button>
                </div>
              </div>
            </BentoCard>
          </div>

          <BentoCard
            title={
              <span className="inline-flex items-center gap-1.5">
                <Palette className="h-3.5 w-3.5 text-default-500" />
                <span>已安装状态页主题 ({themes.length})</span>
              </span>
            }
            subtitle="切换当前生效主题，或点击「主题设置」自定义视图、背景、分组等参数"
          >
            <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
              {themes.map((theme) => (
                <div
                  key={theme.short}
                  className={cn(
                    'flex flex-col overflow-hidden rounded-xl border bg-content1 transition-colors',
                    theme.selected
                      ? 'border-primary ring-1 ring-primary/30'
                      : 'border-divider/70'
                  )}
                >
                  <div className="relative h-36 w-full overflow-hidden bg-default-100/60">
                    {theme.preview ? (
                      <img
                        src={`${getAdminApiBase()}/probe/themes/${encodeURIComponent(
                          theme.short
                        )}/preview`}
                        alt={theme.name}
                        className="h-full w-full object-cover"
                      />
                    ) : (
                      <div className="flex h-full items-center justify-center text-xs text-default-400">
                        暂无预览图
                      </div>
                    )}
                    <div className="absolute right-2 top-2 flex gap-1.5">
                      {theme.builtin && (
                        <Badge className="bg-black/65 text-white">
                          内置
                        </Badge>
                      )}
                      {theme.selected && (
                        <Chip color="success" size="sm">
                          当前使用
                        </Chip>
                      )}
                    </div>
                  </div>

                  <div className="flex flex-1 flex-col p-4">
                    <div className="flex items-baseline justify-between gap-2">
                      <h4 className="truncate text-sm font-semibold text-foreground">
                        {theme.name}
                      </h4>
                      <span className="shrink-0 font-mono text-[11px] text-default-400">
                        v{theme.version}
                      </span>
                    </div>
                    <p className="mt-1 line-clamp-2 min-h-[2rem] text-xs text-default-500">
                      {theme.description || '无描述'}
                    </p>
                    <div className="mt-2 text-[11px] text-default-400">
                      作者: {theme.author || '-'}
                    </div>

                    <div className="mt-4 flex flex-wrap items-center gap-1.5 border-t border-divider/60 pt-3">
                      <Button
                        size="xs"
                        variant={theme.selected ? 'outline' : 'default'}
                        disabled={theme.selected || busyAction === `select:${theme.short}`}
                        onClick={() => selectTheme(theme.short)}
                      >
                        <Check className="h-3 w-3" />
                        <span>{theme.selected ? '使用中' : '启用'}</span>
                      </Button>

                      <Button
                        size="xs"
                        variant="outline"
                        onClick={() => openThemeConfig(theme)}
                      >
                        <SlidersHorizontal className="h-3 w-3" />
                        <span>主题设置</span>
                      </Button>

                      {theme.url?.startsWith('https://github.com/') && (
                        <Button
                          size="xs"
                          variant="ghost"
                          disabled={busyAction === `update:${theme.short}`}
                          onClick={() => updateTheme(theme)}
                          title="检查更新"
                        >
                          <RefreshCw
                            className={cn(
                              'h-3 w-3',
                              busyAction === `update:${theme.short}` && 'animate-spin'
                            )}
                          />
                        </Button>
                      )}

                      {!theme.builtin && (
                        <Button
                          size="xs"
                          variant="ghost"
                          className="ml-auto text-default-400 hover:bg-danger/10 hover:text-danger"
                          disabled={busyAction === `delete:${theme.short}`}
                          onClick={() => deleteTheme(theme)}
                          title="删除主题"
                        >
                          <Trash2 className="h-3 w-3" />
                        </Button>
                      )}
                    </div>
                  </div>
                </div>
              ))}
            </div>
          </BentoCard>
        </>
      )}

      {configuring && (
        <ThemeConfigModal
          theme={configuring.theme}
          saved={configuring.saved}
          onClose={() => setConfiguring(null)}
        />
      )}
    </PageShell>
  );
}
