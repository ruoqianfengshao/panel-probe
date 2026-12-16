import React, { useEffect, useRef, useState } from 'react';
import {
  Activity,
  Eye,
  EyeOff,
  Fingerprint,
  Github,
  Moon,
  Shield,
  Sun,
} from 'lucide-react';
import { apiFetch, getAdminApiBase } from '../lib/api';
import { isDemoMode } from '../lib/demo-mock';
import { useI18n } from '../lib/i18n';
import type { SiteInfo } from '../lib/settings';
import { Button } from '../components/ui/button';

declare global {
  interface Window {
    turnstile?: {
      render: (
        el: HTMLElement,
        opts: {
          sitekey: string;
          theme?: 'light' | 'dark' | 'auto';
          callback: (token: string) => void;
          'expired-callback'?: () => void;
        }
      ) => string;
      reset?: (id: string) => void;
      remove?: (id: string) => void;
    };
  }
}

function b64urlToBuf(s: string): ArrayBuffer {
  const norm = s.replace(/-/g, '+').replace(/_/g, '/');
  const pad = '='.repeat((4 - (norm.length % 4)) % 4);
  const raw = atob(norm + pad);
  const out = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
  return out.buffer;
}

function bufToB64url(buf: ArrayBuffer): string {
  const bytes = new Uint8Array(buf);
  let s = '';
  for (let i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

export function LoginPage({
  onSuccess,
  siteInfo,
  dark,
  onToggleDark,
}: {
  onSuccess: (user: { user_id: string; username: string; role: string }) => void;
  siteInfo?: SiteInfo;
  dark?: boolean;
  onToggleDark?: () => void;
}) {
  const { lang, toggleLang, t } = useI18n();
  const [username, setUsername] = useState('admin');
  const [password, setPassword] = useState('');
  const [showPwd, setShowPwd] = useState(false);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);
  const [pkLoading, setPkLoading] = useState(false);
  const [totpRequired, setTotpRequired] = useState(false);
  const [totpCode, setTotpCode] = useState('');
  const [turnstileToken, setTurnstileToken] = useState('');
  const turnstileRef = useRef<HTMLDivElement | null>(null);
  const widgetIdRef = useRef<string | null>(null);

  const captchaActive = Boolean(
    siteInfo?.captcha_enabled && siteInfo?.turnstile_site_key
  );
  const githubEnabled = siteInfo?.github_login_enabled !== false;
  const disablePassword = Boolean(siteInfo?.disable_password_login);

  useEffect(() => {
    if (!captchaActive || !siteInfo?.turnstile_site_key) return;
    const renderWidget = () => {
      if (!turnstileRef.current || !window.turnstile) return;
      if (widgetIdRef.current && window.turnstile.remove) {
        window.turnstile.remove(widgetIdRef.current);
      }
      widgetIdRef.current = window.turnstile.render(turnstileRef.current, {
        sitekey: siteInfo.turnstile_site_key,
        theme: dark ? 'dark' : 'light',
        callback: (tok) => setTurnstileToken(tok),
        'expired-callback': () => setTurnstileToken(''),
      });
    };

    if (window.turnstile) {
      renderWidget();
      return;
    }

    const scriptId = 'cf-turnstile-script';
    let script = document.getElementById(scriptId) as HTMLScriptElement | null;
    if (!script) {
      script = document.createElement('script');
      script.id = scriptId;
      script.src =
        'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit';
      script.async = true;
      script.defer = true;
      document.head.appendChild(script);
    }
    script.addEventListener('load', renderWidget);
    return () => {
      script?.removeEventListener('load', renderWidget);
    };
  }, [captchaActive, siteInfo?.turnstile_site_key, dark]);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setError('');
    setLoading(true);
    try {
      if (isDemoMode()) {
        const res = await apiFetch<any>('/auth/login', {
          method: 'POST',
          body: JSON.stringify({ username, password }),
        });
        onSuccess({
          user_id: res.user_id,
          username: res.username,
          role: res.role || 'admin',
        });
        return;
      }
      const resp = await fetch(`${getAdminApiBase()}/auth/login`, {
        method: 'POST',
        credentials: 'include',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          username,
          password,
          totp_code: totpCode,
          turnstile_token: turnstileToken,
        }),
      });
      const res = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        if (res?.totp_required) {
          setTotpRequired(true);
        }
        throw new Error(res?.error || t('账号或密码错误'));
      }
      onSuccess({
        user_id: res.user_id,
        username: res.username,
        role: res.role || 'admin',
      });
    } catch (err: any) {
      if (widgetIdRef.current && window.turnstile?.reset) {
        window.turnstile.reset(widgetIdRef.current);
        setTurnstileToken('');
      }
      setError(err.message || t('账号或密码错误'));
    } finally {
      setLoading(false);
    }
  }

  async function loginWithPasskey() {
    if (!window.PublicKeyCredential || !navigator.credentials) {
      setError(t('当前浏览器不支持 Passkey / WebAuthn'));
      return;
    }
    setError('');
    setPkLoading(true);
    try {
      const opts = await apiFetch<any>('/auth/passkey/login-options', {
        method: 'POST',
      });
      const assertion = (await navigator.credentials.get({
        publicKey: {
          challenge: b64urlToBuf(opts.challenge),
          rpId: opts.rpId,
          timeout: opts.timeout || 60000,
          userVerification: 'preferred',
        },
      })) as PublicKeyCredential | null;

      if (!assertion) throw new Error(t('已取消 Passkey 验证'));
      const resp = assertion.response as AuthenticatorAssertionResponse;
      const res = await apiFetch<{
        ok: boolean;
        user_id: string;
        username: string;
        role: string;
      }>('/auth/passkey/login-verify', {
        method: 'POST',
        body: JSON.stringify({
          challenge: opts.challenge,
          credential_id: bufToB64url(assertion.rawId),
          authenticator_data: bufToB64url(resp.authenticatorData),
          client_data_json: bufToB64url(resp.clientDataJSON),
          signature: bufToB64url(resp.signature),
        }),
      });
      onSuccess({
        user_id: res.user_id || '',
        username: res.username,
        role: res.role || 'admin',
      });
    } catch (err: any) {
      setError(err.message || t('Passkey 验证失败'));
    } finally {
      setPkLoading(false);
    }
  }

  return (
    <div className="bg-mesh-gradient relative flex min-h-screen flex-col items-center justify-center px-4 py-12">
      <div className="fixed right-5 top-5 z-20 flex items-center gap-1.5">
        <button
          type="button"
          onClick={toggleLang}
          title={t('切换语言')}
          className="flex h-8 items-center justify-center rounded-lg border border-divider bg-content1/80 px-2.5 font-mono text-[11px] text-default-500 backdrop-blur transition-colors hover:text-foreground cursor-pointer"
        >
          {lang === 'zh' ? 'EN' : '中文'}
        </button>
        {onToggleDark && (
          <button
            type="button"
            onClick={onToggleDark}
            title={t('切换主题')}
            className="flex h-8 w-8 items-center justify-center rounded-lg border border-divider bg-content1/80 text-default-500 backdrop-blur transition-colors hover:text-foreground cursor-pointer"
          >
            {dark ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
          </button>
        )}
      </div>

      <div className="relative z-10 w-full max-w-[392px] rounded-2xl border border-divider bg-content1/90 p-7 shadow-xl backdrop-blur-md">
        <div className="mb-6 flex flex-col items-center text-center">
          <div className="mb-3 flex h-11 w-11 items-center justify-center rounded-xl bg-primary text-primary-foreground shadow-xs">
            <Shield className="h-5 w-5" />
          </div>
          <h1 className="text-lg font-semibold tracking-tight text-foreground">
            {siteInfo?.app_name || 'Panel-Probe'}
          </h1>
          <p className="mt-1 text-xs text-default-500">
            {t('登录管理节点、转发链路与个人订阅门户')}
          </p>
        </div>

        {disablePassword ? (
          <div className="mb-4 rounded-lg border border-divider/80 bg-default-50/60 px-3.5 py-3 text-center text-xs text-default-500">
            {t('已开启禁止账号密码登录策略，请通过下方 Passkey 或 GitHub 验证身份。')}
          </div>
        ) : (
          <form onSubmit={submit} className="space-y-4">
            <div className="space-y-1.5">
              <label className="block text-xs font-medium text-default-600">
                {t('账号')}
              </label>
              <input
                type="text"
                value={username}
                onChange={(e) => setUsername(e.target.value)}
                autoFocus
                required
                autoComplete="username"
                placeholder={t('admin 或成员用户名')}
                className="h-10 w-full rounded-lg border border-input bg-background px-3 text-sm text-foreground placeholder:text-default-400 outline-none transition-colors focus:border-ring focus:ring-2 focus:ring-ring/25"
              />
            </div>

            <div className="space-y-1.5">
              <label className="block text-xs font-medium text-default-600">
                {t('登录密码')}
              </label>
              <div className="relative">
                <input
                  type={showPwd ? 'text' : 'password'}
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  required
                  autoComplete="current-password"
                  placeholder={t('请输入面板登录密码')}
                  className="h-10 w-full rounded-lg border border-input bg-background pl-3 pr-10 text-sm text-foreground placeholder:text-default-400 outline-none transition-colors focus:border-ring focus:ring-2 focus:ring-ring/25"
                />
                <button
                  type="button"
                  onClick={() => setShowPwd((v) => !v)}
                  tabIndex={-1}
                  aria-label={showPwd ? t('隐藏密码') : t('显示密码')}
                  className="absolute right-2.5 top-1/2 -translate-y-1/2 rounded p-1 text-default-400 hover:text-foreground cursor-pointer"
                >
                  {showPwd ? (
                    <EyeOff className="h-4 w-4" />
                  ) : (
                    <Eye className="h-4 w-4" />
                  )}
                </button>
              </div>
            </div>

            {totpRequired && (
              <div className="space-y-1.5">
                <label className="block text-xs font-medium text-default-600">
                  {t('TOTP 两步验证码 (6 位)')}
                </label>
                <input
                  type="text"
                  inputMode="numeric"
                  maxLength={6}
                  autoFocus
                  value={totpCode}
                  onChange={(e) => setTotpCode(e.target.value)}
                  placeholder={t('请输入验证器中的 6 位数字')}
                  className="h-10 w-full rounded-lg border border-input bg-background px-3 font-mono text-sm tracking-widest text-foreground placeholder:font-sans placeholder:tracking-normal placeholder:text-default-400 outline-none transition-colors focus:border-ring focus:ring-2 focus:ring-ring/25"
                />
              </div>
            )}

            {captchaActive && (
              <div className="flex justify-center pt-1">
                <div ref={turnstileRef} />
              </div>
            )}

            {error && (
              <div className="rounded-lg border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger-600 dark:text-danger-400">
                {error}
              </div>
            )}

            <Button
              type="submit"
              disabled={loading || (captchaActive && !turnstileToken)}
              className="h-10 w-full rounded-lg text-sm font-medium"
            >
              {loading ? t('正在验证...') : t('登录')}
            </Button>
          </form>
        )}

        {disablePassword && error && (
          <div className="mb-3 rounded-lg border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger-600 dark:text-danger-400">
            {error}
          </div>
        )}

        <div
          className={
            githubEnabled ? 'mt-3 grid grid-cols-2 gap-2' : 'mt-3 grid grid-cols-1'
          }
        >
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={pkLoading}
            onClick={loginWithPasskey}
            className="h-9 text-xs"
          >
            <Fingerprint className="h-3.5 w-3.5" />
            <span>Passkey</span>
          </Button>
          {githubEnabled && (
            <a
              href={`${getAdminApiBase()}/auth/github/start`}
              className="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-divider bg-background px-3 text-xs font-medium text-foreground transition-colors hover:bg-default-100"
            >
              <Github className="h-3.5 w-3.5" />
              <span>GitHub</span>
            </a>
          )}
        </div>

        <div className="mt-5 flex items-center justify-center border-t border-divider/60 pt-4">
          <a
            href="/status"
            target="_blank"
            rel="noreferrer"
            className="inline-flex items-center gap-1.5 text-xs text-default-500 transition-colors hover:text-foreground"
          >
            <Activity className="h-3.5 w-3.5" />
            <span>{t('公开探针状态页')}</span>
          </a>
        </div>
      </div>
    </div>
  );
}
