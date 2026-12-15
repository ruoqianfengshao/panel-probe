import {
  Check,
  Languages,
  Monitor,
  Moon,
  Palette,
  PanelLeft,
  RotateCcw,
  Sun,
} from 'lucide-react';
import { useI18n } from '../lib/i18n';
import {
  ACCENT_THEMES,
  type AccentThemeId,
  type ThemeMode,
} from '../lib/settings';
import { cn } from '../lib/utils';
import { Button } from '../components/ui/button';
import { Switch } from '../components/ui/input';
import { toast } from '../components/ui/toast';
import { BentoCard, PageHeader, PageShell } from '../components/page-kit';

export function SettingsAppearancePage({
  themeMode,
  onSetThemeMode,
  accentTheme,
  onSetAccentTheme,
  compactMode,
  onSetCompactMode,
  collapsed,
  onSetCollapsed,
  embedded = false,
}: {
  themeMode: ThemeMode;
  onSetThemeMode: (v: ThemeMode) => void;
  accentTheme: AccentThemeId;
  onSetAccentTheme: (v: AccentThemeId) => void;
  compactMode: boolean;
  onSetCompactMode: (v: boolean) => void;
  collapsed: boolean;
  onSetCollapsed: (v: boolean) => void;
  embedded?: boolean;
}) {
  const { lang, setLang, t } = useI18n();

  function resetAll() {
    onSetThemeMode('dark');
    onSetAccentTheme('default');
    onSetCompactMode(false);
    onSetCollapsed(false);
    toast.success(t('已恢复默认外观设置'));
  }

  const body = (
    <>
      {embedded && (
        <div className="mb-3 flex items-center justify-between">
          <span className="text-xs text-default-500">
            {t('切换亮色/暗色/跟随系统、主题色系与界面密度（即时保存于浏览器）')}
          </span>
          <Button size="xs" variant="outline" onClick={resetAll}>
            <RotateCcw className="h-3.5 w-3.5" />
            <span>{t('恢复默认')}</span>
          </Button>
        </div>
      )}
      <div className="grid gap-4 lg:grid-cols-2">
        <BentoCard
          title={
            <span className="inline-flex items-center gap-1.5">
              {themeMode === 'light' ? (
                <Sun className="h-3.5 w-3.5 text-default-500" />
              ) : themeMode === 'system' ? (
                <Monitor className="h-3.5 w-3.5 text-default-500" />
              ) : (
                <Moon className="h-3.5 w-3.5 text-default-500" />
              )}
              <span>{t('色彩外观模式')}</span>
            </span>
          }
          subtitle={t('支持亮色、暗色或自动跟随操作系统设置')}
        >
          <div className="grid grid-cols-3 gap-2.5">
            {[
              {
                key: 'light' as ThemeMode,
                label: '亮色模式',
                desc: '日间清爽视图',
                icon: Sun,
              },
              {
                key: 'dark' as ThemeMode,
                label: '暗色模式',
                desc: '夜间低眩光',
                icon: Moon,
              },
              {
                key: 'system' as ThemeMode,
                label: '跟随系统',
                desc: '随 OS 自动切换',
                icon: Monitor,
              },
            ].map((item) => {
              const Icon = item.icon;
              const active = themeMode === item.key;
              return (
                <button
                  key={item.key}
                  type="button"
                  onClick={() => onSetThemeMode(item.key)}
                  className={cn(
                    'flex flex-col items-start rounded-lg border p-3 text-left transition-colors cursor-pointer',
                    active
                      ? 'border-primary bg-primary/8 text-foreground'
                      : 'border-divider/70 bg-default-50/40 text-default-500 hover:bg-default-100/60 hover:text-foreground'
                  )}
                >
                  <div className="flex w-full items-center justify-between">
                    <Icon className="h-4 w-4" />
                    {active && <Check className="h-3.5 w-3.5 text-primary" />}
                  </div>
                  <span className="mt-2 text-xs font-medium text-foreground">
                    {t(item.label)}
                  </span>
                  <span className="text-[11px] text-default-400">
                    {t(item.desc)}
                  </span>
                </button>
              );
            })}
          </div>
        </BentoCard>

        <BentoCard
          title={
            <span className="inline-flex items-center gap-1.5">
              <Palette className="h-3.5 w-3.5 text-default-500" />
              <span>{t('主题强调色系')}</span>
            </span>
          }
          subtitle={t('共 {count} 套配色预设，点击立即预览生效', { count: ACCENT_THEMES.length })}
        >
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
            {ACCENT_THEMES.map((theme) => {
              const active = accentTheme === theme.id;
              return (
                <button
                  key={theme.id}
                  type="button"
                  onClick={() => {
                    onSetAccentTheme(theme.id);
                    toast.success(t('已切换主题「{name}」', { name: theme.name }));
                  }}
                  className={cn(
                    'flex items-center gap-2.5 rounded-lg border px-2.5 py-2 text-left transition-colors cursor-pointer',
                    active
                      ? 'border-primary bg-primary/8 text-foreground'
                      : 'border-divider/70 bg-default-50/40 hover:bg-default-100/60'
                  )}
                >
                  <span
                    className="h-4 w-4 shrink-0 rounded-full ring-1 ring-black/10 dark:ring-white/15"
                    style={{ backgroundColor: theme.swatch }}
                  />
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-xs font-medium text-foreground">
                      {theme.name}
                    </div>
                    <div className="truncate text-[10px] text-default-400">
                      {theme.desc}
                    </div>
                  </div>
                </button>
              );
            })}
          </div>
        </BentoCard>

        <BentoCard
          title={
            <span className="inline-flex items-center gap-1.5">
              <Languages className="h-3.5 w-3.5 text-default-500" />
              <span>{t('界面语言')}</span>
            </span>
          }
          subtitle={t('切换侧栏目录、按钮及操作提示的显示语言')}
        >
          <div className="grid grid-cols-2 gap-2.5">
            {[
              { key: 'zh' as const, label: '简体中文', desc: '默认运维中文界面' },
              { key: 'en' as const, label: 'English', desc: 'International UI' },
            ].map((item) => {
              const active = lang === item.key;
              return (
                <button
                  key={item.key}
                  type="button"
                  onClick={() => setLang(item.key)}
                  className={cn(
                    'flex flex-col items-start rounded-lg border p-3 text-left transition-colors cursor-pointer',
                    active
                      ? 'border-primary bg-primary/8 text-foreground'
                      : 'border-divider/70 bg-default-50/40 text-default-500 hover:bg-default-100/60 hover:text-foreground'
                  )}
                >
                  <div className="flex w-full items-center justify-between">
                    <span className="font-mono text-xs uppercase text-default-400">
                      {item.key}
                    </span>
                    {active && <Check className="h-3.5 w-3.5 text-primary" />}
                  </div>
                  <span className="mt-2 text-xs font-medium text-foreground">
                    {t(item.label)}
                  </span>
                  <span className="text-[11px] text-default-400">
                    {t(item.desc)}
                  </span>
                </button>
              );
            })}
          </div>
        </BentoCard>

        <BentoCard
          title={
            <span className="inline-flex items-center gap-1.5">
              <PanelLeft className="h-3.5 w-3.5 text-default-500" />
              <span>{t('布局与信息密度')}</span>
            </span>
          }
          subtitle={t('调整桌面端侧边栏展开形态与列表行高密度')}
        >
          <div className="space-y-4">
            <div className="grid grid-cols-2 gap-2.5">
              {[
                {
                  key: 'expanded',
                  active: !collapsed,
                  label: '展开目录',
                  desc: '显示分类与标题',
                  onClick: () => onSetCollapsed(false),
                },
                {
                  key: 'collapsed',
                  active: collapsed,
                  label: '紧凑收起',
                  desc: '仅保留图标栏',
                  onClick: () => onSetCollapsed(true),
                },
              ].map((item) => (
                <button
                  key={item.key}
                  type="button"
                  onClick={item.onClick}
                  className={cn(
                    'flex flex-col items-start rounded-lg border p-2.5 text-left transition-colors cursor-pointer',
                    item.active
                      ? 'border-primary bg-primary/8 text-foreground'
                      : 'border-divider/70 bg-default-50/40 text-default-500 hover:bg-default-100/60 hover:text-foreground'
                  )}
                >
                  <span className="text-xs font-medium text-foreground">
                    {t(item.label)}
                  </span>
                  <span className="text-[11px] text-default-400">
                    {t(item.desc)}
                  </span>
                </button>
              ))}
            </div>

            <div className="flex items-center justify-between border-t border-divider/60 pt-3">
              <div>
                <div className="text-xs font-medium text-foreground">
                  {t('列表精简紧凑模式')}
                </div>
                <div className="text-[11px] text-default-400">
                  {t('减小规则、节点与日志列表的上下留白，单屏可展示更多条目')}
                </div>
              </div>
              <Switch
                checked={compactMode}
                onCheckedChange={onSetCompactMode}
              />
            </div>
          </div>
        </BentoCard>
      </div>
    </>
  );

  if (embedded) return body;

  return (
    <PageShell>
      <PageHeader
        title={t('主题外观')}
        subtitle={t('参考 flyx 主题体系：切换亮色/暗色/跟随系统、主题色系与界面密度（即时保存于浏览器）')}
        actions={
          <Button size="sm" variant="outline" onClick={resetAll}>
            <RotateCcw className="h-3.5 w-3.5" />
            <span>{t('恢复默认')}</span>
          </Button>
        }
      />
      {body}
    </PageShell>
  );
}
