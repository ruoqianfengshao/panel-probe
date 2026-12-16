import { demoApiFetch, isDemoMode } from './demo-mock';

export function getAdminApiBase(): string {
  const path = window.location.pathname;
  if (path.startsWith('/s/') || path.startsWith('/status')) {
    return '/api/admin';
  }
  const seg = path.split('/').filter(Boolean)[0];
  if (seg && seg !== 'admin' && !['dashboard', 'nodes', 'proxies', 'forwards', 'users', 'subscriptions', 'federation', 'audit', 'settings', 'settings_basic', 'settings_config', 'settings_security', 'settings_appearance'].includes(seg)) {
    return `/${seg}/api`;
  }
  return '/api/admin';
}

export async function apiFetch<T = any>(
  path: string,
  options: RequestInit = {},
  absolute = false
): Promise<T> {
  if (isDemoMode()) {
    return demoApiFetch<T>(path, options, absolute);
  }
  const url = absolute ? path : `${getAdminApiBase()}${path}`;
  const headers: Record<string, string> = {
    ...(options.body ? { 'Content-Type': 'application/json' } : {}),
    ...((options.headers as Record<string, string>) || {}),
  };

  const resp = await fetch(url, {
    ...options,
    credentials: 'include',
    headers,
  });

  if (resp.status === 401 && !absolute) {
    throw new Error('UNAUTHORIZED');
  }
  const text = await resp.text();
  let data: any = {};
  try {
    data = text ? JSON.parse(text) : {};
  } catch {
    data = { raw: text };
  }
  if (!resp.ok) {
    throw new Error(data.error || data.raw || `HTTP ${resp.status}`);
  }
  return data as T;
}
