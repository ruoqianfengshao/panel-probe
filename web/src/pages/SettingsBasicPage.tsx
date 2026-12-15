import React, { useEffect, useRef, useState } from 'react';
import {
  CloudUpload,
  Download,
  FileJson,
  Globe,
  HardDrive,
  Palette,
  RotateCcw,
  Save,
  Tag,
  Upload,
} from 'lucide-react';
import { apiFetch, getAdminApiBase } from '../lib/api';
import { formatBytes } from '../lib/format';
import { useI18n } from '../lib/i18n';
import {
  useSystemSettings,
  type AccentThemeId,
  type ThemeMode,
} from '../lib/settings';
import { cn } from '../lib/utils';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import { Input, Switch } from '../components/ui/input';
import { toast } from '../components/ui/toast';
import { BentoCard, PageHeader, PageShell, PageTabs } from '../components/page-kit';
import { TagManagerCard } from '../components/tag-manager';
import { SettingsAppearancePage } from './SettingsAppearancePage';

const BASIC_SETTING_KEYS = [
  'app_name',
  'app_subtitle',
  'app_favicon',
  'hide_footer_brand',
  'panel_public_url',
  'sub_base_url',
  'agent_ws_url',
  'gh_proxy_url',
];

const BACKUP_MODULES = [
  { key: 'tags', label: '标签' },
  { key: 'plans', label: '套餐' },
  { key: 'nodes', label: '节点' },
  { key: 'inbounds', label: '入站' },
  { key: 'outbounds', label: '出站' },
  { key: 'forwards', label: '转发' },
  { key: 'users', label: '车友' },
  { key: 'sub_templates', label: '订阅模板' },
  { key: 'settings', label: '系统设置' },
];

export function SettingsBasicPage({
  appearance,
}: {
  appearance?: {
    themeMode: ThemeMode;
    onSetThemeMode: (v: ThemeMode) => void;
    accentTheme: AccentThemeId;
    onSetAccentTheme: (v: AccentThemeId) => void;
    compactMode: boolean;
    onSetCompactMode: (v: boolean) => void;
    collapsed: boolean;
    onSetCollapsed: (v: boolean) => void;
  };
}) {
  const { t } = useI18n();
  const { settings, setSettings, saving, savePartial } = useSystemSettings();
  const [tab, setTab] = useState<'general' | 'appearance' | 'status' | 'backup' | 'tags'>('general');
  const [me, setMe] = useState<{
    user_id: string;
    username: string;
    role: string;
  } | null>(null);
  const [dbSizeBytes, setDbSizeBytes] = useState<number | null>(null);
  const [selectedModules, setSelectedModules] = useState<string[]>(
    BACKUP_MODULES.map((m) => m.key)
  );
  const [importing, setImporting] = useState(false);
  const [gistBusy, setGistBusy] = useState(false);
  const fileRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    apiFetch('/auth/me')
      .then(setMe)
      .catch(() => setMe(null));
    apiFetch<{ db_size_bytes?: number }>('/overview')
      .then((res) => {
        if (typeof res?.db_size_bytes === 'number') {
          setDbSizeBytes(res.db_size_bytes);
        }
      })
      .catch(() => {});
  }, []);

  function onSubmit(e: React.FormEvent) {
    e.preventDefault();
    savePartial(BASIC_SETTING_KEYS, t('基本信息与入口域名已保存'));
  }

  function toggleModule(k: string) {
    setSelectedModules((prev) =>
      prev.includes(k) ? prev.filter((x) => x !== k) : [...prev, k]
    );
  }

  async function exportJson() {
    try {
      const qs = selectedModules.join(',');
      const data = await apiFetch<any>(`/backup/json?types=${encodeURIComponent(qs)}`);
      const blob = new Blob([JSON.stringify(data, null, 2)], {
        type: 'application/json',
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `panel-probe-backup-${new Date().toISOString().slice(0, 10)}.json`;
      a.click();
      URL.revokeObjectURL(url);
      toast.success(t('JSON 模块备份已导出'));
    } catch (err: any) {
      toast.error(err.message || t('导出失败'));
    }
  }

  async function handleFileImport(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    setImporting(true);
    try {
      const text = await file.text();
      const parsed = JSON.parse(text);
      const res = await apiFetch<any>('/backup/import-json', {
        method: 'POST',
        body: JSON.stringify({ types: selectedModules, data: parsed }),
      });
      const s = res.summary || {};
      toast.success(
        t('导入完成：节点 {nodes} / 入站 {inbounds} / 用户 {users} / 转发 {forwards}', {
          nodes: s.nodes_imported ?? 0,
          inbounds: s.inbounds_imported ?? 0,
          users: s.users_imported ?? 0,
          forwards: s.forwards_imported ?? 0,
        })
      );
      window.dispatchEvent(new Event('pp-site-info-changed'));
    } catch (err: any) {
      toast.error(err.message || t('导入恢复失败，请检查 JSON 文件格式'));
    } finally {
      setImporting(false);
    }
  }

  async function pushGist() {
    setGistBusy(true);
    try {
      const res = await apiFetch<any>('/backup/gist/push', {
        method: 'POST',
        body: JSON.stringify({
          token: settings.gist_token || '',
          gist_id: settings.gist_id || '',
          passphrase: settings.gist_passphrase || '',
        }),
      });
      if (res.gist_id) {
        setSettings((prev) => ({ ...prev, gist_id: res.gist_id }));
      }
      toast.success(t('加密云备份已上传到私有 Gist ({id})', { id: res.gist_id || 'ok' }));
    } catch (err: any) {
      toast.error(err.message || t('Gist 备份失败'));
    } finally {
      setGistBusy(false);
    }
  }

  async function restoreGist() {
    setGistBusy(true);
    try {
      const res = await apiFetch<any>('/backup/gist/restore', {
        method: 'POST',
        body: JSON.stringify({
          token: settings.gist_token || '',
          gist_id: settings.gist_id || '',
          passphrase: settings.gist_passphrase || '',
          types: selectedModules,
        }),
      });
      const s = res.summary || {};
      toast.success(
        t('云端恢复成功：节点 {nodes} / 入站 {inbounds} / 用户 {users}', {
          nodes: s.nodes_imported ?? 0,
          inbounds: s.inbounds_imported ?? 0,
          users: s.users_imported ?? 0,
        })
      );
      window.dispatchEvent(new Event('pp-site-info-changed'));
    } catch (err: any) {
      toast.error(err.message || t('从 Gist 恢复失败'));
    } finally {
      setGistBusy(false);
    }
  }

  return (
    <PageShell>
      <PageHeader
        title={t('基本信息')}
        subtitle={t('配置面板品牌名称、三入口分离域名、本地 JSON 导入恢复与 GitHub Gist 加密云备份')}
      />

      <PageTabs
        active={tab}
        onChange={setTab}
        items={[
          {
            id: 'general',
            label: t('品牌与域名'),
            icon: <Globe className="h-3.5 w-3.5" />,
          },
          ...(appearance
            ? [
                {
                  id: 'appearance' as const,
                  label: t('主题外观'),
                  icon: <Palette className="h-3.5 w-3.5" />,
                },
              ]
            : []),
          {
            id: 'status',
            label: t('实例与热备份'),
            icon: <HardDrive className="h-3.5 w-3.5" />,
          },
          {
            id: 'backup',
            label: t('JSON 与云备份'),
            icon: <FileJson className="h-3.5 w-3.5" />,
          },
          {
            id: 'tags',
            label: t('标签管理'),
            icon: <Tag className="h-3.5 w-3.5" />,
          },
        ]}
      />

      {tab === 'general' && (
        <form onSubmit={onSubmit}>
          <BentoCard
            title={
              <span className="inline-flex items-center gap-1.5">
                <Globe className="h-3.5 w-3.5 text-default-500" />
                <span>{t('品牌信息与入口域名')}</span>
              </span>
            }
            subtitle={t('自定义控制台标题、分离入口域名（订阅可套 CDN）及 Agent 控制通道')}
          >
            <div className="space-y-3.5">
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <Input
                  label={t('面板品牌名称')}
                  placeholder="Panel-Probe"
                  value={settings.app_name || ''}
                  onChange={(e) =>
                    setSettings({ ...settings, app_name: e.target.value })
                  }
                />
                <Input
                  label={t('副标题 / 版本标识')}
                  placeholder="multi-core admin"
                  value={settings.app_subtitle || ''}
                  onChange={(e) =>
                    setSettings({ ...settings, app_subtitle: e.target.value })
                  }
                />
              </div>
              <div className="flex items-end gap-3">
                <div className="flex-1">
                  <Input
                    label={t('网站图标 (Favicon URL / Data URI)')}
                    placeholder="https://example.com/favicon.ico"
                    value={settings.app_favicon || ''}
                    onChange={(e) =>
                      setSettings({ ...settings, app_favicon: e.target.value })
                    }
                  />
                </div>
                {settings.app_favicon && (
                  <img
                    src={settings.app_favicon}
                    alt="favicon"
                    className="mb-1 h-8 w-8 rounded border border-divider bg-background object-contain p-0.5"
                  />
                )}
              </div>
              <Input
                label={t('管理面板公网地址（Passkey / OAuth 回调基准 URL）')}
                placeholder="https://panel.example.com"
                value={settings.panel_public_url || ''}
                onChange={(e) =>
                  setSettings({ ...settings, panel_public_url: e.target.value })
                }
              />
              <Input
                label={t('公开订阅域名（发给车友，可套 Cloudflare）')}
                placeholder="https://sub.example.com"
                value={settings.sub_base_url || ''}
                onChange={(e) =>
                  setSettings({ ...settings, sub_base_url: e.target.value })
                }
              />
              <Input
                label={t('Agent 控制回连域名（建议直连不套 CDN）')}
                placeholder="https://ctrl.example.com"
                value={settings.agent_ws_url || ''}
                onChange={(e) =>
                  setSettings({ ...settings, agent_ws_url: e.target.value })
                }
              />
              <Input
                label={t('GitHub 规则集与内核下载加速前缀')}
                placeholder="https://ghfast.top"
                value={settings.gh_proxy_url || ''}
                onChange={(e) =>
                  setSettings({ ...settings, gh_proxy_url: e.target.value })
                }
              />
              <div className="flex items-center justify-between border-t border-divider/60 pt-3">
                <div>
                  <div className="text-xs font-medium text-foreground">
                    {t('隐藏门户底部版权标识')}
                  </div>
                  <div className="text-[11px] text-default-400">
                    {t('开启后友链与订阅门户页不再显示底部 Powered 信息')}
                  </div>
                </div>
                <Switch
                  checked={Boolean(settings.hide_footer_brand)}
                  onCheckedChange={(v) =>
                    setSettings({ ...settings, hide_footer_brand: v })
                  }
                />
              </div>
              <div className="pt-1">
                <Button type="submit" size="sm" disabled={saving}>
                  <Save className="h-3.5 w-3.5" />
                  <span>{t('保存')}</span>
                </Button>
              </div>
            </div>
          </BentoCard>
        </form>
      )}

      {tab === 'appearance' && appearance && (
        <SettingsAppearancePage
          embedded
          themeMode={appearance.themeMode}
          onSetThemeMode={appearance.onSetThemeMode}
          accentTheme={appearance.accentTheme}
          onSetAccentTheme={appearance.onSetAccentTheme}
          compactMode={appearance.compactMode}
          onSetCompactMode={appearance.onSetCompactMode}
          collapsed={appearance.collapsed}
          onSetCollapsed={appearance.onSetCollapsed}
        />
      )}

      {tab === 'status' && (
          <BentoCard
            title={
              <span className="inline-flex items-center gap-1.5">
                <HardDrive className="h-3.5 w-3.5 text-default-500" />
                <span>{t('系统实例与 SQLite 热备份')}</span>
              </span>
            }
            subtitle={t('查看实例状态与数据库存储占用')}
          >
            <div className="space-y-3.5 text-xs">
              <div className="divide-y divide-divider/60 rounded-lg border border-divider/70 bg-default-50/40">
                <div className="flex items-center justify-between px-3 py-2">
                  <span className="text-default-500">{t('当前登录账号')}</span>
                  <span className="font-medium text-foreground">
                    {me?.username || '-'}
                  </span>
                </div>
                <div className="flex items-center justify-between px-3 py-2">
                  <span className="text-default-500">{t('账户权限角色')}</span>
                  <Chip color="primary" size="sm">
                    {me?.role || 'admin'}
                  </Chip>
                </div>
                <div className="flex items-center justify-between px-3 py-2">
                  <span className="text-default-500">{t('数据库文件占用')}</span>
                  <span className="font-mono text-foreground">
                    {dbSizeBytes !== null ? formatBytes(dbSizeBytes) : '-'}
                  </span>
                </div>
                <div className="flex items-center justify-between px-3 py-2">
                  <span className="text-default-500">{t('管理 API 前缀')}</span>
                  <span className="font-mono text-default-600 dark:text-default-400">
                    {getAdminApiBase()}
                  </span>
                </div>
              </div>

              <a
                href={`${getAdminApiBase()}/backup`}
                className="inline-flex h-8 w-full items-center justify-center gap-1.5 rounded-md border border-divider bg-content1 px-3 text-xs font-medium text-foreground transition-colors hover:bg-default-100"
              >
                <Download className="h-3.5 w-3.5 text-default-400" />
                <span>{t('导出原始 SQLite 热备份 (.db)')}</span>
              </a>
            </div>
          </BentoCard>
      )}

      {tab === 'backup' && (
          <BentoCard
            title={
              <span className="inline-flex items-center gap-1.5">
                <FileJson className="h-3.5 w-3.5 text-default-500" />
                <span>{t('JSON 选择性导入恢复 & 云端备份')}</span>
              </span>
            }
            subtitle={t('参考 flyx：勾选模块在线导入恢复，或使用密码短语加密推送至 GitHub 私有 Gist')}
          >
            <div className="space-y-3.5">
              <div>
                <div className="mb-1.5 text-[11px] font-medium text-default-500">
                  {t('勾选备份 / 恢复范围 ({selected}/{total})', {
                    selected: selectedModules.length,
                    total: BACKUP_MODULES.length,
                  })}
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {BACKUP_MODULES.map((m) => {
                    const active = selectedModules.includes(m.key);
                    return (
                      <button
                        key={m.key}
                        type="button"
                        onClick={() => toggleModule(m.key)}
                        className={cn(
                          'rounded-md border px-2 py-1 text-[11px] font-medium transition-colors cursor-pointer',
                          active
                            ? 'border-primary/60 bg-primary/10 text-foreground'
                            : 'border-divider bg-default-50/40 text-default-400 hover:text-foreground'
                        )}
                      >
                        {active ? '✓ ' : ''}
                        {t(m.label)}
                      </button>
                    );
                  })}
                </div>
              </div>

              <input
                ref={fileRef}
                type="file"
                accept=".json"
                className="hidden"
                onChange={handleFileImport}
              />
              <div className="grid grid-cols-2 gap-2">
                <Button size="sm" variant="outline" onClick={exportJson}>
                  <Download className="h-3.5 w-3.5" />
                  <span>{t('导出 JSON 备份')}</span>
                </Button>
                <Button
                  size="sm"
                  variant="outline"
                  disabled={importing}
                  onClick={() => fileRef.current?.click()}
                >
                  <Upload className="h-3.5 w-3.5" />
                  <span>{importing ? t('正在恢复...') : t('上传 JSON 恢复')}</span>
                </Button>
              </div>

              <div className="space-y-2.5 border-t border-divider/60 pt-3">
                <Input
                  label={t('GitHub PAT Token (需勾选 gist 权限)')}
                  type="password"
                  placeholder="ghp_..."
                  value={settings.gist_token || ''}
                  onChange={(e) =>
                    setSettings({ ...settings, gist_token: e.target.value })
                  }
                />
                <div className="grid grid-cols-2 gap-2">
                  <Input
                    label={t('Gist ID（首次留空自动建）')}
                    placeholder={t('自动创建并回填')}
                    value={settings.gist_id || ''}
                    onChange={(e) =>
                      setSettings({ ...settings, gist_id: e.target.value })
                    }
                  />
                  <Input
                    label={t('加密密码短语（≥4位，仅本次使用不落库）')}
                    type="password"
                    placeholder={t('ChaCha20 加密口令')}
                    value={settings.gist_passphrase || ''}
                    onChange={(e) =>
                      setSettings({ ...settings, gist_passphrase: e.target.value })
                    }
                  />
                </div>
                <div className="grid grid-cols-2 gap-2 pt-0.5">
                  <Button
                    size="sm"
                    variant="default"
                    disabled={gistBusy}
                    onClick={pushGist}
                  >
                    <CloudUpload className="h-3.5 w-3.5" />
                    <span>{gistBusy ? t('处理中...') : t('加密上传至 Gist')}</span>
                  </Button>
                  <Button
                    size="sm"
                    variant="outline"
                    disabled={gistBusy || !settings.gist_id}
                    onClick={restoreGist}
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                    <span>{t('从 Gist 解密恢复')}</span>
                  </Button>
                </div>
              </div>
            </div>
          </BentoCard>
      )}

      {tab === 'tags' && <TagManagerCard />}
    </PageShell>
  );
}
