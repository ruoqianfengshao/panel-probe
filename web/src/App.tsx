import React, { useEffect, useState } from 'react';
import {
  Activity,
  ArrowUpDown,
  Layers,
  LayoutDashboard,
  LogOut,
  Moon,
  Server,
  Settings,
  Sparkles,
  Sun,
  Users,
} from 'lucide-react';
import { apiFetch } from './lib/api';
import { DashboardPage } from './pages/DashboardPage';
import { ForwardingPage } from './pages/ForwardingPage';
import { LoginPage } from './pages/LoginPage';
import { NodesPage } from './pages/NodesPage';
import { PortalPage } from './pages/PortalPage';
import { ProxiesPage } from './pages/ProxiesPage';
import { SettingsPage } from './pages/SettingsPage';
import { SubscriptionsPage } from './pages/SubscriptionsPage';
import { UsersPlansPage } from './pages/UsersPlansPage';

type NavKey =
  | 'dashboard'
  | 'nodes'
  | 'proxies'
  | 'forwards'
  | 'users'
  | 'subscriptions'
  | 'settings';

export function App() {
  // Check if user opened a friend portal link `/s/<token>`
  const subMatch = window.location.pathname.match(/^\/s\/([^/]+)/);
  if (subMatch && subMatch[1]) {
    return <PortalPage token={subMatch[1]} />;
  }

  const [adminUser, setAdminUser] = useState<string | null>(null);
  const [checking, setChecking] = useState(true);
  const [nav, setNav] = useState<NavKey>('dashboard');
  const [dark, setDark] = useState(true);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark);
  }, [dark]);

  useEffect(() => {
    apiFetch<{ username: string }>('/auth/me')
      .then((res) => setAdminUser(res.username))
      .catch(() => setAdminUser(null))
      .finally(() => setChecking(false));
  }, []);

  if (checking) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-zinc-950 text-sm text-zinc-400">
        正在初始化 Panel-Probe...
      </div>
    );
  }

  if (!adminUser) {
    return <LoginPage onSuccess={(u) => setAdminUser(u)} />;
  }

  const navItems: { key: NavKey; label: string; icon: any }[] = [
    { key: 'dashboard', label: '总览仪表盘', icon: LayoutDashboard },
    { key: 'nodes', label: '节点与探针', icon: Server },
    { key: 'proxies', label: '多内核与证书', icon: Layers },
    { key: 'forwards', label: '转发与链路', icon: ArrowUpDown },
    { key: 'users', label: '车友与套餐', icon: Users },
    { key: 'subscriptions', label: '订阅工坊', icon: Sparkles },
    { key: 'settings', label: '设置与审计', icon: Settings },
  ];

  async function logout() {
    await apiFetch('/auth/logout', { method: 'POST' });
    setAdminUser(null);
  }

  return (
    <div className="flex min-h-screen bg-zinc-50 text-zinc-900 dark:bg-zinc-950 dark:text-zinc-100">
      {/* Sidebar */}
      <aside className="hidden w-60 flex-col border-r border-zinc-200 bg-white p-4 dark:border-zinc-800 dark:bg-zinc-950 md:flex">
        <div className="mb-6 flex items-center gap-2.5 px-2">
          <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-indigo-600 text-white font-bold">
            P
          </div>
          <div>
            <div className="text-sm font-bold leading-tight">Panel-Probe</div>
            <div className="text-[11px] text-zinc-500">Rust · Multi-Core</div>
          </div>
        </div>

        <nav className="flex-1 space-y-1">
          {navItems.map((item) => {
            const active = nav === item.key;
            return (
              <button
                key={item.key}
                onClick={() => setNav(item.key)}
                className={`flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-sm font-medium transition cursor-pointer ${
                  active
                    ? 'bg-indigo-600 text-white shadow-xs'
                    : 'text-zinc-600 hover:bg-zinc-100 dark:text-zinc-400 dark:hover:bg-zinc-900 dark:hover:text-zinc-100'
                }`}
              >
                <item.icon className="h-4 w-4" />
                {item.label}
              </button>
            );
          })}
        </nav>

        <div className="space-y-2 border-t border-zinc-200 pt-4 dark:border-zinc-800">
          <a
            href="/status"
            target="_blank"
            rel="noreferrer"
            className="flex items-center gap-2 rounded-lg px-3 py-2 text-xs text-zinc-500 hover:bg-zinc-900 hover:text-zinc-200"
          >
            <Activity className="h-4 w-4" /> 公开状态页 (/status)
          </a>
          <div className="flex items-center justify-between px-2">
            <span className="text-xs text-zinc-500">@{adminUser}</span>
            <div className="flex gap-1">
              <button
                onClick={() => setDark(!dark)}
                className="rounded-lg p-1.5 text-zinc-400 hover:bg-zinc-800 cursor-pointer"
                title="切换明暗主题"
              >
                {dark ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
              </button>
              <button
                onClick={logout}
                className="rounded-lg p-1.5 text-zinc-400 hover:bg-zinc-800 hover:text-rose-400 cursor-pointer"
                title="退出登录"
              >
                <LogOut className="h-4 w-4" />
              </button>
            </div>
          </div>
        </div>
      </aside>

      {/* Mobile Top Nav */}
      <div className="flex flex-1 flex-col min-w-0">
        <header className="flex items-center justify-between border-b border-zinc-200 px-4 py-3 dark:border-zinc-800 md:hidden">
          <span className="font-bold">Panel-Probe</span>
          <div className="flex gap-1 overflow-x-auto">
            {navItems.map((i) => (
              <button
                key={i.key}
                onClick={() => setNav(i.key)}
                className={`rounded px-2 py-1 text-xs ${
                  nav === i.key ? 'bg-indigo-600 text-white' : 'text-zinc-400'
                }`}
              >
                {i.label}
              </button>
            ))}
          </div>
        </header>

        <main className="mx-auto w-full max-w-6xl flex-1 p-5 md:p-8">
          {nav === 'dashboard' && <DashboardPage />}
          {nav === 'nodes' && <NodesPage />}
          {nav === 'proxies' && <ProxiesPage />}
          {nav === 'forwards' && <ForwardingPage />}
          {nav === 'users' && <UsersPlansPage />}
          {nav === 'subscriptions' && <SubscriptionsPage />}
          {nav === 'settings' && <SettingsPage />}
        </main>
      </div>
    </div>
  );
}
export default App;
