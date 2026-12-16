import React, {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react';
import {
  Activity,
  ArrowUpDown,
  BarChart3,
  ExternalLink,
  Info,
  KeyRound,
  Languages,
  Layers,
  LayoutDashboard,
  LogOut,
  Menu,
  Moon,
  Palette,
  PanelLeftClose,
  PanelLeftOpen,
  Rss,
  ScrollText,
  Server,
  Share2,
  Shield,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Users,
  X,
} from 'lucide-react';
import { apiFetch } from './lib/api';
import { getDemoRole, isDemoMode, setDemoRole } from './lib/demo-mock';
import {
  DemoFloatingCard,
  type DemoViewMode,
} from './components/DemoFloatingCard';
import { I18nProvider, useI18n } from './lib/i18n';
import {
  type AccentThemeId,
  resolveDark,
  type SiteInfo,
  type ThemeMode,
} from './lib/settings';
import { cn } from './lib/utils';
import { Toaster } from './components/ui/toast';
import { AuditPage } from './pages/AuditPage';
import { DashboardPage } from './pages/DashboardPage';
import { FederationPage } from './pages/FederationPage';
import { ForwardingPage } from './pages/ForwardingPage';
import { LoginPage } from './pages/LoginPage';
import { MemberPortalPage } from './pages/MemberPortalPage';
import { NodesPage } from './pages/NodesPage';
import { PortalPage } from './pages/PortalPage';
import { ProxiesPage } from './pages/ProxiesPage';
import { SettingsBasicPage } from './pages/SettingsBasicPage';
import { SettingsConfigPage } from './pages/SettingsConfigPage';
import { SettingsSecurityPage } from './pages/SettingsSecurityPage';
import { StatisticsPage } from './pages/StatisticsPage';
import { SubscriptionsPage } from './pages/SubscriptionsPage';
import { UsersPlansPage } from './pages/UsersPlansPage';

export type NavKey =
  | 'dashboard'
  | 'statistics'
  | 'nodes'
  | 'proxies'
  | 'forwards'
  | 'users'
  | 'subscriptions'
  | 'federation'
  | 'settings_security'
  | 'audit'
  | 'settings_basic'
  | 'settings_config'
  | 'settings_appearance'
  | 'probe_admin'
  | 'my_forwards'
  | 'my_subscription';

interface NavGroup {
  label: string;
  items: {
    key: NavKey;
    label: string;
    icon: React.ComponentType<{ className?: string }>;
    href?: string;
  }[];
}

const ADMIN_NAV_GROUPS: NavGroup[] = [
  {
    label: '概览与监控',
    items: [
      { key: 'dashboard', label: '仪表盘', icon: LayoutDashboard },
      { key: 'statistics', label: '流量统计', icon: BarChart3 },
    ],
  },
  {
    label: '网络与节点',
    items: [
      { key: 'nodes', label: '节点与探针', icon: Server },
      { key: 'proxies', label: '出入站与证书', icon: Layers },
      { key: 'forwards', label: '转发与链路', icon: ArrowUpDown },
    ],
  },
  {
    label: '用户与分发',
    items: [
      { key: 'users', label: '车友与套餐', icon: Users },
      { key: 'subscriptions', label: '订阅工坊', icon: Sparkles },
      { key: 'federation', label: '联邦共享', icon: Share2 },
    ],
  },
  {
    label: '安全与审计',
    items: [
      { key: 'settings_security', label: '账户安全', icon: KeyRound },
      { key: 'audit', label: '审计日志', icon: ScrollText },
    ],
  },
  {
    label: '系统设置',
    items: [
      { key: 'settings_basic', label: '基本信息', icon: Info },
      { key: 'settings_config', label: '参数配置', icon: SlidersHorizontal },
      { key: 'probe_admin', label: '探针后台', icon: Activity, href: '/status/admin' },
    ],
  },
];

const MEMBER_NAV_GROUPS: NavGroup[] = [
  {
    label: '我的服务',
    items: [
      { key: 'my_forwards', label: '我的转发', icon: ArrowUpDown },
      { key: 'my_subscription', label: '我的订阅', icon: Rss },
    ],
  },
];

interface SessionProfile {
  user_id: string;
  username: string;
  role: string;
}

const DEFAULT_SITE_INFO: SiteInfo = {
  app_name: 'Panel-Probe',
  app_subtitle: 'multi-core admin',
  app_favicon: '',
  hide_footer_brand: false,
  github_login_enabled: true,
  disable_password_login: false,
  captcha_enabled: false,
  turnstile_site_key: '',
};

function AppShell() {
  const { lang, toggleLang, t } = useI18n();
  const [session, setSession] = useState<SessionProfile | null>(null);
  const [checking, setChecking] = useState(true);
  const [demoPortalMode, setDemoPortalMode] = useState(false);
  const [demoResetKey, setDemoResetKey] = useState(0);
  const [nav, setNav] = useState<NavKey>('dashboard');
  const [siteInfo, setSiteInfo] = useState<SiteInfo>(DEFAULT_SITE_INFO);
  const [collapsed, setCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem('pp-sidebar-collapsed') === '1';
    } catch {
      return false;
    }
  });
  const [mobileOpen, setMobileOpen] = useState(false);
  const [themeMode, setThemeMode] = useState<ThemeMode>(() => {
    try {
      const saved = localStorage.getItem('pp-theme');
      if (saved === 'light' || saved === 'dark' || saved === 'system') {
        return saved;
      }
    } catch {
      // ignore
    }
    return 'dark';
  });
  const [accentTheme, setAccentTheme] = useState<AccentThemeId>(() => {
    try {
      const saved = localStorage.getItem('pp-accent') as AccentThemeId | null;
      if (
        saved &&
        ['default', 'ocean', 'emerald', 'violet', 'amber'].includes(saved)
      ) {
        return saved;
      }
    } catch {
      // ignore
    }
    return 'default';
  });
  const [compactMode, setCompactMode] = useState<boolean>(() => {
    try {
      return localStorage.getItem('pp-compact') === '1';
    } catch {
      return false;
    }
  });
  const [osDark, setOsDark] = useState<boolean>(() => resolveDark('system'));
  const dark = themeMode === 'system' ? osDark : themeMode === 'dark';

  useEffect(() => {
    const mq = window.matchMedia?.('(prefers-color-scheme: dark)');
    if (!mq) return;
    const onChange = () => setOsDark(mq.matches);
    mq.addEventListener?.('change', onChange);
    return () => mq.removeEventListener?.('change', onChange);
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark);
    try {
      localStorage.setItem('pp-theme', themeMode);
    } catch {
      // ignore
    }
  }, [dark, themeMode]);

  useEffect(() => {
    if (accentTheme === 'default') {
      document.documentElement.removeAttribute('data-accent');
    } else {
      document.documentElement.setAttribute('data-accent', accentTheme);
    }
    try {
      localStorage.setItem('pp-accent', accentTheme);
    } catch {
      // ignore
    }
  }, [accentTheme]);

  useEffect(() => {
    document.documentElement.classList.toggle('compact', compactMode);
    try {
      localStorage.setItem('pp-compact', compactMode ? '1' : '0');
    } catch {
      // ignore
    }
  }, [compactMode]);

  useEffect(() => {
    try {
      localStorage.setItem('pp-sidebar-collapsed', collapsed ? '1' : '0');
    } catch {
      // ignore
    }
  }, [collapsed]);

  const loadSiteInfo = useCallback(() => {
    apiFetch<SiteInfo>('/api/site-info', {}, true)
      .then((info) => {
        if (info?.app_name) {
          setSiteInfo(info);
          document.title = info.app_name;
          let link = document.querySelector<HTMLLinkElement>('link[rel~="icon"]');
          if (info.app_favicon?.trim()) {
            if (!link) {
              link = document.createElement('link');
              link.rel = 'icon';
              document.head.appendChild(link);
            }
            link.href = info.app_favicon.trim();
          } else if (link) {
            link.href = '/favicon.ico';
          }
        }
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    loadSiteInfo();
    window.addEventListener('pp-site-info-changed', loadSiteInfo);
    return () =>
      window.removeEventListener('pp-site-info-changed', loadSiteInfo);
  }, [loadSiteInfo]);

  const loadSession = useCallback(() => {
    apiFetch<SessionProfile>('/auth/me')
      .then((res) => {
        setSession(res);
        setNav(res.role === 'admin' ? 'dashboard' : 'my_forwards');
      })
      .catch(() => setSession(null))
      .finally(() => setChecking(false));
  }, []);

  useEffect(() => {
    loadSession();
  }, [loadSession]);

  const handleDemoSwitchView = useCallback(
    async (mode: DemoViewMode) => {
      if (mode === 'portal') {
        setDemoPortalMode(true);
        return;
      }
      setDemoPortalMode(false);
      setDemoRole(mode);
      await apiFetch('/auth/login', { method: 'POST' }).catch(() => {});
      const me = await apiFetch<SessionProfile>('/auth/me');
      setSession(me);
      setNav(me.role === 'admin' ? 'dashboard' : 'my_forwards');
      setDemoResetKey((k) => k + 1);
    },
    []
  );

  const handleDemoReset = useCallback(() => {
    setDemoResetKey((k) => k + 1);
    loadSiteInfo();
    loadSession();
  }, [loadSiteInfo, loadSession]);

  const navGroups =
    session?.role === 'admin' ? ADMIN_NAV_GROUPS : MEMBER_NAV_GROUPS;

  // Sliding active highlight in the desktop sidebar nav (flyx exact behavior).
  const navListRef = useRef<HTMLUListElement>(null);
  const itemRefs = useRef<Record<string, HTMLButtonElement | null>>({});
  const [navPill, setNavPill] = useState<{ y: number; h: number } | null>(null);
  const [navMoving, setNavMoving] = useState(false);
  const lastNavRef = useRef(nav);

  const measureIndicator = useCallback(() => {
    const list = navListRef.current;
    const activeEl = itemRefs.current[nav];
    if (!list || !activeEl) {
      setNavPill(null);
      return;
    }
    const listRect = list.getBoundingClientRect();
    const activeRect = activeEl.getBoundingClientRect();
    setNavPill({
      y: activeRect.top - listRect.top,
      h: activeRect.height,
    });
  }, [nav, collapsed, session, lang]);

  useLayoutEffect(() => {
    measureIndicator();
  }, [measureIndicator]);

  useLayoutEffect(() => {
    if (lastNavRef.current === nav) return;
    lastNavRef.current = nav;
    setNavMoving(true);
  }, [nav]);

  useEffect(() => {
    const list = navListRef.current;
    if (!list || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measureIndicator);
    ro.observe(list);
    return () => ro.disconnect();
  }, [measureIndicator]);

  if (checking) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-background text-xs text-default-500">
        <div className="flex items-center gap-2.5">
          <span className="h-2 w-2 rounded-full bg-default-400 animate-pulse" />
          <span>{t('正在连接控制台...')}</span>
        </div>
      </div>
    );
  }

  if (isDemoMode() && demoPortalMode) {
    return (
      <>
        <PortalPage key={demoResetKey} token="demo-alice-token" />
        <DemoFloatingCard
          viewMode="portal"
          onSwitchView={handleDemoSwitchView}
          dark={dark}
          onToggleTheme={() => setThemeMode(dark ? 'light' : 'dark')}
          onReset={handleDemoReset}
        />
        <Toaster />
      </>
    );
  }

  if (!session) {
    return (
      <>
        <LoginPage
          onSuccess={(u) => {
            setSession(u);
            setNav(u.role === 'admin' ? 'dashboard' : 'my_forwards');
          }}
          siteInfo={siteInfo}
          dark={dark}
          onToggleDark={() => setThemeMode(dark ? 'light' : 'dark')}
        />
        <DemoFloatingCard
          viewMode={getDemoRole()}
          onSwitchView={handleDemoSwitchView}
          dark={dark}
          onToggleTheme={() => setThemeMode(dark ? 'light' : 'dark')}
          onReset={handleDemoReset}
        />
        <Toaster />
      </>
    );
  }

  async function logout() {
    try {
      await apiFetch('/auth/logout', { method: 'POST' });
    } catch {
      // ignore
    }
    setSession(null);
  }

  const allItems = navGroups.flatMap((g) => g.items);
  const activeLabel = t(allItems.find((i) => i.key === nav)?.label ?? '控制台');

  return (
    <div className="desktop-shell flex h-screen w-full overflow-hidden bg-background text-foreground">
      {/* Desktop Sidebar */}
      <aside
        className={cn(
          'hidden md:flex shrink-0 flex-col border-r border-divider bg-default-50/70 dark:bg-default-50/40 select-none transition-[width] duration-200',
          collapsed ? 'w-16' : 'w-56'
        )}
      >
        <div
          className={cn(
            'flex h-14 shrink-0 items-center border-b border-divider/60',
            collapsed ? 'justify-center px-2' : 'justify-between px-3.5'
          )}
        >
          <div className="flex min-w-0 items-center gap-2.5">
            <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-primary text-primary-foreground">
              <Shield className="h-4 w-4" />
            </div>
            {!collapsed && (
              <div className="min-w-0">
                <div className="truncate text-[13px] font-semibold leading-tight tracking-tight text-foreground">
                  {siteInfo.app_name || 'Panel-Probe'}
                </div>
                <div className="truncate text-[10px] font-mono text-default-400">
                  {session.role === 'admin'
                    ? siteInfo.app_subtitle || 'multi-core admin'
                    : 'member portal'}
                </div>
              </div>
            )}
          </div>
          {!collapsed && (
            <button
              type="button"
              onClick={() => setCollapsed(true)}
              title={t('收起侧边栏')}
              className="rounded-md p-1 text-default-400 transition-colors hover:bg-default-100 hover:text-foreground cursor-pointer"
            >
              <PanelLeftClose className="h-4 w-4" />
            </button>
          )}
        </div>

        {/* Navigation Groups */}
        <nav
          className="sidebar-nav flex-1 overflow-y-auto overflow-x-hidden px-3 py-2 scrollbar-hide"
          data-indicator={
            navPill ? (navMoving ? 'moving' : 'ready') : undefined
          }
        >
          <ul ref={navListRef} className="relative space-y-0.5">
            {navPill && (
              <span
                aria-hidden
                className="sidebar-active-indicator"
                style={{
                  height: navPill.h,
                  transform: `translateY(${navPill.y}px)`,
                }}
              />
            )}

            {navGroups.map((group, gIdx) => (
              <React.Fragment key={group.label}>
                {collapsed ? (
                  gIdx > 0 && (
                    <li className="relative z-10 list-none">
                      <div className="mx-2 my-2 border-t border-divider" />
                    </li>
                  )
                ) : (
                  <li
                    className={cn(
                      'relative z-10 list-none px-2.5 pb-1 text-[11px] font-medium tracking-wide text-default-400',
                      gIdx === 0
                        ? 'pt-1'
                        : 'mt-2.5 border-t border-divider/50 pt-3'
                    )}
                  >
                    {t(group.label)}
                  </li>
                )}
                {group.items.map((item) => {
                  const isActive = !item.href && nav === item.key;
                  const Icon = item.icon;
                  const itemClass = cn(
                    'flex h-9 w-full items-center rounded-lg text-left text-sm cursor-pointer transition-[color,background-color,transform] duration-150 active:scale-[0.98]',
                    collapsed ? 'justify-center' : 'gap-2.5 px-2.5',
                    isActive
                      ? cn(
                          !navPill && 'bg-default-200 dark:bg-default-100',
                          'font-medium text-foreground'
                        )
                      : 'text-default-500 hover:bg-default-200/50 hover:text-foreground dark:hover:bg-default-100/50'
                  );
                  return (
                    <li key={item.key} className="relative z-10 list-none">
                      {item.href ? (
                        <a
                          href={item.href}
                          target="_blank"
                          rel="noreferrer"
                          title={collapsed ? t(item.label) : undefined}
                          className={itemClass}
                        >
                          <span className="flex h-4 w-4 shrink-0 items-center justify-center">
                            <Icon className="h-4 w-4" />
                          </span>
                          {!collapsed && (
                            <>
                              <span className="truncate">{t(item.label)}</span>
                              <ExternalLink className="ml-auto h-3 w-3 shrink-0 opacity-50" />
                            </>
                          )}
                        </a>
                      ) : (
                        <button
                          ref={(el) => {
                            itemRefs.current[item.key] = el;
                          }}
                          type="button"
                          aria-current={isActive ? 'page' : undefined}
                          onClick={() => setNav(item.key)}
                          title={collapsed ? t(item.label) : undefined}
                          className={itemClass}
                        >
                          <span className="flex h-4 w-4 shrink-0 items-center justify-center">
                            <Icon className="h-4 w-4" />
                          </span>
                          {!collapsed && (
                            <span className="truncate">{t(item.label)}</span>
                          )}
                        </button>
                      )}
                    </li>
                  );
                })}
              </React.Fragment>
            ))}
          </ul>
        </nav>

        {/* Sidebar Footer */}
        <div className="shrink-0 space-y-1.5 border-t border-divider/60 p-2.5">
          <a
            href="/status"
            target="_blank"
            rel="noreferrer"
            title={t('公开状态页')}
            className={cn(
              'flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-xs text-default-500 transition-colors hover:bg-default-100/60 hover:text-foreground',
              collapsed && 'justify-center px-0'
            )}
          >
            <Activity className="h-3.5 w-3.5 shrink-0" />
            {!collapsed && <span className="truncate">{t('公开状态页')}</span>}
          </a>

          {collapsed ? (
            <div className="flex flex-col items-center gap-1 pt-1">
              <button
                type="button"
                onClick={() => setCollapsed(false)}
                title={t('展开侧边栏')}
                className="flex h-8 w-8 items-center justify-center rounded-md text-default-400 hover:bg-default-100 hover:text-foreground cursor-pointer"
              >
                <PanelLeftOpen className="h-4 w-4" />
              </button>
              <button
                type="button"
                onClick={toggleLang}
                title={t('切换语言')}
                className="flex h-8 w-8 items-center justify-center rounded-md text-[10px] font-mono text-default-400 hover:bg-default-100 hover:text-foreground cursor-pointer"
              >
                {lang.toUpperCase()}
              </button>
              <button
                type="button"
                onClick={() => setThemeMode(dark ? 'light' : 'dark')}
                title={t('切换主题')}
                className="flex h-8 w-8 items-center justify-center rounded-md text-default-400 hover:bg-default-100 hover:text-foreground cursor-pointer"
              >
                {dark ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
              </button>
              <button
                type="button"
                onClick={logout}
                title={t('退出登录')}
                className="flex h-8 w-8 items-center justify-center rounded-md text-default-400 hover:bg-danger/10 hover:text-danger cursor-pointer"
              >
                <LogOut className="h-4 w-4" />
              </button>
            </div>
          ) : (
            <div className="flex items-center justify-between rounded-lg border border-divider/60 bg-content1/80 px-2.5 py-1.5">
              <div className="flex min-w-0 items-center gap-2">
                <div className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-default-100 text-[11px] font-semibold uppercase text-foreground">
                  {session.username.slice(0, 1)}
                </div>
                <span className="truncate text-xs font-medium text-foreground">
                  {session.username}
                </span>
              </div>
              <div className="flex items-center gap-0.5">
                <button
                  type="button"
                  onClick={toggleLang}
                  title={t('切换语言')}
                  className="rounded-md px-1 py-1 font-mono text-[10px] text-default-400 transition-colors hover:bg-default-100 hover:text-foreground cursor-pointer"
                >
                  {lang === 'zh' ? 'EN' : '中'}
                </button>
                <button
                  type="button"
                  onClick={() => setThemeMode(dark ? 'light' : 'dark')}
                  title={t('切换主题')}
                  className="rounded-md p-1 text-default-400 transition-colors hover:bg-default-100 hover:text-foreground cursor-pointer"
                >
                  {dark ? <Sun className="h-3.5 w-3.5" /> : <Moon className="h-3.5 w-3.5" />}
                </button>
                <button
                  type="button"
                  onClick={logout}
                  title={t('退出登录')}
                  className="rounded-md p-1 text-default-400 transition-colors hover:bg-danger/10 hover:text-danger cursor-pointer"
                >
                  <LogOut className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>
          )}
        </div>
      </aside>

      {/* Main Content Area */}
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-12 shrink-0 items-center justify-between border-b border-divider bg-content1/90 px-4 backdrop-blur md:hidden">
          <div className="flex items-center gap-2.5">
            <button
              type="button"
              onClick={() => setMobileOpen(true)}
              className="rounded-md p-1 text-default-500 hover:bg-default-100 hover:text-foreground cursor-pointer"
            >
              <Menu className="h-5 w-5" />
            </button>
            <span className="text-sm font-semibold text-foreground">
              {activeLabel}
            </span>
          </div>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={toggleLang}
              className="rounded-md p-1.5 text-default-500 hover:bg-default-100 cursor-pointer"
            >
              <Languages className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={() => setThemeMode(dark ? 'light' : 'dark')}
              className="rounded-md p-1.5 text-default-500 hover:bg-default-100 cursor-pointer"
            >
              {dark ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
            </button>
            <button
              type="button"
              onClick={logout}
              className="rounded-md p-1.5 text-default-500 hover:bg-danger/10 hover:text-danger cursor-pointer"
            >
              <LogOut className="h-4 w-4" />
            </button>
          </div>
        </header>

        {mobileOpen && (
          <div
            className="fixed inset-0 z-50 flex bg-black/45 backdrop-blur-[2px] md:hidden"
            onMouseDown={(e) => {
              if (e.target === e.currentTarget) setMobileOpen(false);
            }}
          >
            <div className="flex h-full w-64 flex-col border-r border-divider bg-content1 p-3 shadow-2xl">
              <div className="mb-3 flex items-center justify-between border-b border-divider/60 pb-3 px-1">
                <div className="flex items-center gap-2">
                  <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-primary text-primary-foreground">
                    <Shield className="h-4 w-4" />
                  </div>
                  <span className="text-sm font-semibold">Panel-Probe</span>
                </div>
                <button
                  type="button"
                  onClick={() => setMobileOpen(false)}
                  className="rounded-md p-1 text-default-400 hover:bg-default-100"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>
              <div className="flex-1 space-y-4 overflow-y-auto">
                {navGroups.map((group) => (
                  <div key={group.label} className="space-y-0.5">
                    <div className="px-2 pb-1 text-[10px] font-semibold uppercase tracking-wider text-default-400">
                      {t(group.label)}
                    </div>
                    {group.items.map((item) => {
                      const Icon = item.icon;
                      const active = !item.href && nav === item.key;
                      const itemClass = cn(
                        'flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-sm transition-colors',
                        active
                          ? 'bg-default-100 font-medium text-foreground'
                          : 'text-default-500 hover:bg-default-100/50 hover:text-foreground'
                      );
                      return item.href ? (
                        <a
                          key={item.key}
                          href={item.href}
                          target="_blank"
                          rel="noreferrer"
                          onClick={() => setMobileOpen(false)}
                          className={itemClass}
                        >
                          <Icon className="h-4 w-4 shrink-0" />
                          <span>{t(item.label)}</span>
                          <ExternalLink className="ml-auto h-3.5 w-3.5 shrink-0 opacity-50" />
                        </a>
                      ) : (
                        <button
                          key={item.key}
                          type="button"
                          onClick={() => {
                            setNav(item.key);
                            setMobileOpen(false);
                          }}
                          className={itemClass}
                        >
                          <Icon className="h-4 w-4 shrink-0" />
                          <span>{t(item.label)}</span>
                        </button>
                      );
                    })}
                  </div>
                ))}
              </div>
              <div className="border-t border-divider/60 pt-2.5 text-xs text-default-500 px-2">
                @{session.username} ({session.role})
              </div>
            </div>
          </div>
        )}

        <main
          key={demoResetKey}
          className="admin-canvas flex-1 overflow-y-auto desktop-scrollbar py-3"
        >
          {session.role === 'admin' ? (
            <>
              {nav === 'dashboard' && <DashboardPage onNavigate={setNav} />}
              {nav === 'statistics' && <StatisticsPage />}
              {nav === 'nodes' && <NodesPage />}
              {nav === 'proxies' && <ProxiesPage />}
              {nav === 'forwards' && <ForwardingPage />}
              {nav === 'users' && <UsersPlansPage />}
              {nav === 'subscriptions' && <SubscriptionsPage />}
              {nav === 'federation' && <FederationPage />}
              {nav === 'settings_security' && <SettingsSecurityPage />}
              {nav === 'audit' && <AuditPage />}
              {(nav === 'settings_basic' || nav === 'settings_appearance') && (
                <SettingsBasicPage
                  appearance={{
                    themeMode,
                    onSetThemeMode: setThemeMode,
                    accentTheme,
                    onSetAccentTheme: setAccentTheme,
                    compactMode,
                    onSetCompactMode: setCompactMode,
                    collapsed,
                    onSetCollapsed: setCollapsed,
                  }}
                />
              )}
              {nav === 'settings_config' && <SettingsConfigPage />}
            </>
          ) : (
            <MemberPortalPage
              activeTab={nav === 'my_subscription' ? 'subscription' : 'forwards'}
            />
          )}
        </main>
      </div>

      <DemoFloatingCard
        viewMode={
          demoPortalMode
            ? 'portal'
            : session?.role === 'member'
            ? 'member'
            : getDemoRole()
        }
        onSwitchView={handleDemoSwitchView}
        dark={dark}
        onToggleTheme={() => setThemeMode(dark ? 'light' : 'dark')}
        onReset={handleDemoReset}
      />
      <Toaster />
    </div>
  );
}

export function App() {
  const subMatch = window.location.pathname.match(/^\/s\/([^/]+)/);
  if (subMatch && subMatch[1]) {
    return (
      <I18nProvider>
        <PortalPage token={subMatch[1]} />
        <Toaster />
      </I18nProvider>
    );
  }
  return (
    <I18nProvider>
      <AppShell />
    </I18nProvider>
  );
}

export default App;
