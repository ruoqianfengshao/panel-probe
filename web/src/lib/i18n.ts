import React, { createContext, useContext, useEffect, useState } from 'react';

export type Lang = 'zh' | 'en';

const DICT: Record<string, string> = {
  // Navigation & Common
  '概览与监控': 'Overview',
  '监控': 'Monitor',
  '仪表盘': 'Dashboard',
  '网络与节点': 'Infrastructure',
  '网络': 'Network',
  '节点与探针': 'Nodes & Probe',
  '入站与证书': 'Inbounds & Certs',
  '转发与链路': 'Forwards & Tunnels',
  '用户与分发': 'Users & Delivery',
  '分发与系统': 'Delivery & System',
  '车友与套餐': 'Users & Plans',
  '订阅工坊': 'Subscriptions',
  '联邦共享': 'Federation',
  '系统管理': 'System',
  '设置与审计': 'Settings & Audit',
  '安全与审计': 'Security & Audit',
  '账户安全': 'Security',
  '审计日志': 'Audit Logs',
  '系统设置': 'Settings',
  '基本信息': 'General Info',
  '参数配置': 'Configuration',
  '探针后台': 'Probe Admin',
  '主题外观': 'Appearance',
  '我的服务': 'My Services',
  '我的转发': 'My Forwards',
  '我的订阅': 'My Subscription',
  '公开状态页': 'Public Status',
  '退出登录': 'Sign Out',
  '收起侧边栏': 'Collapse Sidebar',
  '展开侧边栏': 'Expand Sidebar',
  '切换主题': 'Toggle Theme',
  '切换语言': 'Switch Language',
  '刷新': 'Refresh',
  '保存': 'Save',
  '取消': 'Cancel',
  '删除': 'Delete',
  '编辑': 'Edit',
  '详情': 'Details',
  '在线': 'Online',
  '离线': 'Offline',
  '全部': 'All',
  '登录': 'Sign In',
  '使用 Passkey 登录': 'Sign in with Passkey',
  '使用 GitHub 登录': 'Sign in with GitHub',
};

interface I18nCtx {
  lang: Lang;
  setLang: (l: Lang) => void;
  toggleLang: () => void;
  t: (zh: string) => string;
}

const I18nContext = createContext<I18nCtx>({
  lang: 'zh',
  setLang: () => {},
  toggleLang: () => {},
  t: (s) => s,
});

export function I18nProvider({ children }: { children: React.ReactNode }) {
  const [lang, setLangState] = useState<Lang>(() => {
    try {
      return localStorage.getItem('pp-lang') === 'en' ? 'en' : 'zh';
    } catch {
      return 'zh';
    }
  });

  useEffect(() => {
    try {
      localStorage.setItem('pp-lang', lang);
    } catch {
      // ignore
    }
  }, [lang]);

  const setLang = (l: Lang) => setLangState(l);
  const toggleLang = () => setLangState((prev) => (prev === 'zh' ? 'en' : 'zh'));
  const t = (zh: string) => (lang === 'en' ? DICT[zh] || zh : zh);

  return React.createElement(
    I18nContext.Provider,
    { value: { lang, setLang, toggleLang, t } },
    children
  );
}

export function useI18n() {
  return useContext(I18nContext);
}
