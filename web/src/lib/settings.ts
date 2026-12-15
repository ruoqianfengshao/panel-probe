import { useCallback, useEffect, useState } from 'react';
import { apiFetch } from './api';
import { toast } from '../components/ui/toast';

export type ThemeMode = 'light' | 'dark' | 'system';
export type AccentThemeId = 'default' | 'ocean' | 'emerald' | 'violet' | 'amber';

export interface SiteInfo {
  app_name: string;
  app_subtitle: string;
  app_favicon?: string;
  hide_footer_brand: boolean;
  github_login_enabled: boolean;
  disable_password_login: boolean;
  captcha_enabled: boolean;
  turnstile_site_key: string;
}

export const ACCENT_THEMES: {
  id: AccentThemeId;
  name: string;
  desc: string;
  swatch: string;
}[] = [
  { id: 'default', name: '极简灰黑', desc: 'Flyx 默认中性', swatch: '#525866' },
  { id: 'ocean', name: '深海蔚蓝', desc: '清透科技蓝', swatch: '#0284c7' },
  { id: 'emerald', name: '翡翠墨绿', desc: '低疲劳护眼绿', swatch: '#059669' },
  { id: 'violet', name: '极客紫罗兰', desc: '深邃高对比', swatch: '#7c3aed' },
  { id: 'amber', name: '琥珀暖金', desc: '终端亮橙调', swatch: '#d97706' },
];

export function resolveDark(mode: ThemeMode): boolean {
  if (mode === 'dark') return true;
  if (mode === 'light') return false;
  if (typeof window !== 'undefined' && window.matchMedia) {
    return window.matchMedia('(prefers-color-scheme: dark)').matches;
  }
  return true;
}

/** Shared system settings hook supporting partial key saves & live site-info events. */
export function useSystemSettings() {
  const [settings, setSettings] = useState<Record<string, any>>({});
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const s = await apiFetch<Record<string, any>>('/settings');
      setSettings(s || {});
    } catch (err: any) {
      toast.error(err.message || '加载系统配置失败');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const savePartial = useCallback(
    async (keys: string[], successMessage = '设置已保存') => {
      setSaving(true);
      try {
        const payload: Record<string, any> = {};
        for (const k of keys) {
          if (settings[k] !== undefined) {
            payload[k] = settings[k];
          }
        }
        await apiFetch('/settings', {
          method: 'PUT',
          body: JSON.stringify(payload),
        });
        window.dispatchEvent(new Event('pp-site-info-changed'));
        toast.success(successMessage);
      } catch (err: any) {
        toast.error(err.message || '保存失败');
      } finally {
        setSaving(false);
      }
    },
    [settings]
  );

  return { settings, setSettings, loading, saving, reload: load, savePartial };
}
