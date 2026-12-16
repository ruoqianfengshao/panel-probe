import React, { useState } from 'react';
import {
  ChevronDown,
  ChevronUp,
  Languages,
  Moon,
  RotateCcw,
  Rss,
  Shield,
  Sparkles,
  Sun,
  User,
} from 'lucide-react';
import { type DemoRole, isDemoMode, resetDemoState } from '../lib/demo-mock';
import { useI18n } from '../lib/i18n';
import { cn } from '../lib/utils';
import { toast } from './ui/toast';

export type DemoViewMode = DemoRole | 'portal';

export function DemoFloatingCard({
  viewMode,
  onSwitchView,
  dark,
  onToggleTheme,
  onReset,
}: {
  viewMode: DemoViewMode;
  onSwitchView: (mode: DemoViewMode) => void;
  dark?: boolean;
  onToggleTheme?: () => void;
  onReset: () => void;
}) {
  const { lang, toggleLang } = useI18n();
  const [collapsed, setCollapsed] = useState(false);

  if (!isDemoMode()) return null;

  const isZh = lang === 'zh';

  if (collapsed) {
    return (
      <div className="fixed bottom-4 right-4 z-50">
        <button
          type="button"
          onClick={() => setCollapsed(false)}
          className="inline-flex items-center gap-1.5 rounded-full border border-primary/30 bg-content1/95 px-3 py-1.5 text-xs font-medium text-foreground shadow-lg backdrop-blur-md transition hover:border-primary/60 cursor-pointer"
        >
          <Sparkles className="h-3.5 w-3.5 text-primary" />
          <span>{isZh ? '演示模式' : 'Demo'}</span>
          <ChevronUp className="h-3.5 w-3.5 text-default-400" />
        </button>
      </div>
    );
  }

  return (
    <div className="fixed bottom-4 right-4 z-50 w-64 rounded-xl border border-divider/80 bg-content1/95 p-3 shadow-xl backdrop-blur-md">
      <div className="flex items-center justify-between gap-2 pb-2 border-b border-divider/60">
        <div className="flex items-center gap-1.5 min-w-0">
          <Sparkles className="h-3.5 w-3.5 shrink-0 text-primary" />
          <span className="truncate text-xs font-semibold text-foreground">
            {isZh ? '在线交互演示' : 'Interactive Demo'}
          </span>
        </div>
        <button
          type="button"
          onClick={() => setCollapsed(true)}
          className="rounded p-0.5 text-default-400 hover:bg-default-100 hover:text-foreground cursor-pointer"
          title={isZh ? '收起' : 'Collapse'}
        >
          <ChevronDown className="h-3.5 w-3.5" />
        </button>
      </div>

      <p className="mt-2 text-[11px] leading-relaxed text-default-500">
        {isZh
          ? '纯浏览器本地模拟数据，可自由体验增删改查，刷新或重置后恢复初始状态。'
          : 'Browser-side mock data. Changes stay in memory and reset on refresh.'}
      </p>

      <div className="mt-2.5 grid grid-cols-3 gap-1 rounded-lg bg-default-100/70 p-1">
        {(
          [
            {
              id: 'admin',
              label: isZh ? '管理端' : 'Admin',
              icon: Shield,
            },
            {
              id: 'member',
              label: isZh ? '车友端' : 'Member',
              icon: User,
            },
            {
              id: 'portal',
              label: isZh ? '订阅页' : 'Portal',
              icon: Rss,
            },
          ] as const
        ).map((item) => {
          const Icon = item.icon;
          const active = viewMode === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => onSwitchView(item.id)}
              className={cn(
                'flex flex-col items-center justify-center gap-0.5 rounded-md py-1.5 text-[11px] font-medium transition cursor-pointer',
                active
                  ? 'bg-background text-primary shadow-xs'
                  : 'text-default-500 hover:text-foreground'
              )}
            >
              <Icon className="h-3.5 w-3.5" />
              <span>{item.label}</span>
            </button>
          );
        })}
      </div>

      <div className="mt-2.5 flex items-center justify-between gap-1.5">
        <button
          type="button"
          onClick={toggleLang}
          className="inline-flex flex-1 items-center justify-center gap-1 rounded-md border border-divider/70 bg-background/60 px-2 py-1 text-[11px] font-medium text-default-600 hover:bg-default-100 hover:text-foreground cursor-pointer"
        >
          <Languages className="h-3 w-3" />
          <span>{isZh ? 'EN' : '中文'}</span>
        </button>
        {onToggleTheme && (
          <button
            type="button"
            onClick={onToggleTheme}
            className="inline-flex flex-1 items-center justify-center gap-1 rounded-md border border-divider/70 bg-background/60 px-2 py-1 text-[11px] font-medium text-default-600 hover:bg-default-100 hover:text-foreground cursor-pointer"
          >
            {dark ? <Sun className="h-3 w-3" /> : <Moon className="h-3 w-3" />}
            <span>{dark ? (isZh ? '浅色' : 'Light') : isZh ? '深色' : 'Dark'}</span>
          </button>
        )}
        <button
          type="button"
          onClick={() => {
            resetDemoState();
            onReset();
            toast.success(isZh ? '演示数据已重置' : 'Demo data reset');
          }}
          className="inline-flex flex-1 items-center justify-center gap-1 rounded-md border border-divider/70 bg-background/60 px-2 py-1 text-[11px] font-medium text-default-600 hover:bg-default-100 hover:text-foreground cursor-pointer"
          title={isZh ? '重置演示数据' : 'Reset demo data'}
        >
          <RotateCcw className="h-3 w-3" />
          <span>{isZh ? '重置' : 'Reset'}</span>
        </button>
      </div>
    </div>
  );
}
