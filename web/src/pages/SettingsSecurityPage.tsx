import React, { useEffect, useState } from 'react';
import {
  Fingerprint,
  Github,
  Key,
  Plus,
  QrCode,
  Save,
  ShieldCheck,
  Trash2,
} from 'lucide-react';
import { QRCodeSVG } from 'qrcode.react';
import { apiFetch, getAdminApiBase } from '../lib/api';
import { formatTime } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { useSystemSettings } from '../lib/settings';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import { Input, Switch } from '../components/ui/input';
import { toast } from '../components/ui/toast';
import { BentoCard, PageHeader, PageShell, PageTabs } from '../components/page-kit';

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

const SECURITY_POLICY_KEYS = [
  'github_login_enabled',
  'github_client_id',
  'github_client_secret',
  'disable_password_login',
  'fetch_allow_local',
  'captcha_enabled',
  'turnstile_site_key',
  'turnstile_secret_key',
];

export function SettingsSecurityPage() {
  const { t } = useI18n();
  const { settings, setSettings, saving, savePartial } = useSystemSettings();
  const [passkeys, setPasskeys] = useState<any[]>([]);
  const [me, setMe] = useState<any>(null);
  const [newPass, setNewPass] = useState('');
  const [pkLabel, setPkLabel] = useState('MacBook / iPhone');
  const [totpDraft, setTotpDraft] = useState<{
    secret: string;
    otpauth_uri: string;
  } | null>(null);
  const [totpCode, setTotpCode] = useState('');

  async function load() {
    const [pks, m] = await Promise.all([
      apiFetch<{ items: any[] }>('/auth/passkeys').catch(() => ({ items: [] })),
      apiFetch('/auth/me').catch(() => null),
    ]);
    setPasskeys(pks.items || []);
    setMe(m);
  }

  useEffect(() => {
    load();
  }, []);

  async function changePass(e: React.FormEvent) {
    e.preventDefault();
    try {
      await apiFetch('/auth/password', {
        method: 'POST',
        body: JSON.stringify({ new_password: newPass }),
      });
      setNewPass('');
      toast.success(t('管理员密码已更新'));
    } catch (err: any) {
      toast.error(err.message || t('更新密码失败'));
    }
  }

  async function registerPasskey() {
    if (!window.PublicKeyCredential || !navigator.credentials) {
      toast.error(t('当前浏览器不支持 Passkey'));
      return;
    }
    try {
      const opts = await apiFetch<any>('/auth/passkey/register-options', {
        method: 'POST',
      });
      const cred = (await navigator.credentials.create({
        publicKey: {
          challenge: b64urlToBuf(opts.challenge),
          rp: opts.rp,
          user: {
            id: b64urlToBuf(opts.user.id),
            name: opts.user.name,
            displayName: opts.user.displayName,
          },
          pubKeyCredParams: opts.pubKeyCredParams,
          timeout: opts.timeout || 60000,
          attestation: 'none',
          excludeCredentials: (opts.excludeCredentials || []).map((c: any) => ({
            type: 'public-key',
            id: b64urlToBuf(c.id),
          })),
          authenticatorSelection: opts.authenticatorSelection,
        },
      })) as PublicKeyCredential | null;

      if (!cred) return;
      const resp = cred.response as AuthenticatorAttestationResponse;
      await apiFetch('/auth/passkey/register-verify', {
        method: 'POST',
        body: JSON.stringify({
          challenge: opts.challenge,
          attestation_object: bufToB64url(resp.attestationObject),
          client_data_json: bufToB64url(resp.clientDataJSON),
          label: pkLabel || 'Passkey',
        }),
      });
      toast.success(t('Passkey 注册成功'));
      load();
    } catch (err: any) {
      toast.error(err.message || t('Passkey 注册失败'));
    }
  }

  async function startTotpSetup() {
    try {
      const res = await apiFetch<{ secret: string; otpauth_uri: string }>(
        '/auth/totp/setup',
        { method: 'POST' }
      );
      setTotpDraft(res);
      setTotpCode('');
    } catch (err: any) {
      toast.error(err.message || t('生成 TOTP 密钥失败'));
    }
  }

  async function enableTotp(e: React.FormEvent) {
    e.preventDefault();
    if (!totpDraft) return;
    try {
      await apiFetch('/auth/totp/enable', {
        method: 'POST',
        body: JSON.stringify({ secret: totpDraft.secret, code: totpCode }),
      });
      setTotpDraft(null);
      setTotpCode('');
      toast.success(t('TOTP 两步验证已启用'));
      load();
    } catch (err: any) {
      toast.error(err.message || t('验证码错误'));
    }
  }

  async function disableTotp(e: React.FormEvent) {
    e.preventDefault();
    try {
      await apiFetch('/auth/totp/disable', {
        method: 'POST',
        body: JSON.stringify({ code: totpCode }),
      });
      setTotpCode('');
      toast.success(t('TOTP 两步验证已关闭'));
      load();
    } catch (err: any) {
      toast.error(err.message || t('关闭失败'));
    }
  }

  const [tab, setTab] = useState<'credentials' | 'passkey' | 'totp' | 'policy'>('credentials');
  const hasAltLogin = passkeys.length > 0 || Boolean(me?.github_id);

  return (
    <PageShell>
      <PageHeader
        title={t('账户安全')}
        subtitle={t('管理个人密码、TOTP 两步验证、Passkey / GitHub 绑定，以及无密码策略与 Turnstile 验证')}
      />

      <PageTabs
        active={tab}
        onChange={setTab}
        items={[
          {
            id: 'credentials',
            label: t('密码与登录'),
            icon: <Key className="h-3.5 w-3.5" />,
          },
          {
            id: 'passkey',
            label: t('Passkey 通行密钥'),
            count: passkeys.length,
            icon: <Fingerprint className="h-3.5 w-3.5" />,
          },
          {
            id: 'totp',
            label: t('TOTP 两步验证'),
            icon: <QrCode className="h-3.5 w-3.5" />,
          },
          {
            id: 'policy',
            label: t('OAuth 与安全策略'),
            icon: <ShieldCheck className="h-3.5 w-3.5" />,
          },
        ]}
      />

      {tab === 'credentials' && (
        <BentoCard
          title={
            <span className="inline-flex items-center gap-1.5">
              <Key className="h-3.5 w-3.5 text-default-500" />
              <span>{t('当前账号密码与 GitHub 绑定')}</span>
            </span>
          }
          subtitle={t('修改当前账号密码或绑定个人 GitHub 用于一键登录')}
        >
          <div className="space-y-4">
            <form onSubmit={changePass} className="flex flex-wrap items-end gap-3">
              <div className="min-w-[200px] flex-1">
                <Input
                  label={t('新密码（至少 8 位）')}
                  type="password"
                  value={newPass}
                  onChange={(e) => setNewPass(e.target.value)}
                  minLength={8}
                  required
                />
              </div>
              <Button type="submit" size="md" variant="outline">
                {t('更新密码')}
              </Button>
            </form>

            <div className="flex items-center justify-between border-t border-divider/60 pt-3 text-xs">
              <div className="flex items-center gap-2">
                <Github className="h-4 w-4 text-default-500" />
                <span>
                  {me?.github_id
                    ? t('已绑定 GitHub ID #{id}', { id: me.github_id })
                    : t('尚未绑定 GitHub 账号')}
                </span>
              </div>
              {me?.github_id ? (
                <Button
                  size="xs"
                  variant="danger"
                  onClick={async () => {
                    await apiFetch('/auth/github/unbind', { method: 'POST' });
                    toast.success(t('已解绑 GitHub'));
                    load();
                  }}
                >
                  {t('解绑')}
                </Button>
              ) : (
                <a
                  href={`${getAdminApiBase()}/auth/github/start`}
                  className="inline-flex h-7 items-center gap-1.5 rounded-md border border-divider bg-background px-2.5 text-xs font-medium hover:bg-default-100"
                >
                  {t('立即绑定 GitHub')}
                </a>
              )}
            </div>
          </div>
        </BentoCard>
      )}

      {tab === 'passkey' && (
        <BentoCard
          title={
            <span className="inline-flex items-center gap-1.5">
              <Fingerprint className="h-3.5 w-3.5 text-default-500" />
              <span>{t('Passkey 通行证密钥')}</span>
            </span>
          }
          subtitle={t('支持指纹 / 面容 ID / 硬件密钥无密码登录（ES256 WebAuthn）')}
        >
          <div className="space-y-3">
            <div className="flex items-end gap-2">
              <div className="flex-1">
                <Input
                  label={t('设备备注名称')}
                  value={pkLabel}
                  onChange={(e) => setPkLabel(e.target.value)}
                />
              </div>
              <Button size="md" variant="default" onClick={registerPasskey}>
                <Plus className="h-3.5 w-3.5" />
                <span>{t('注册新 Passkey')}</span>
              </Button>
            </div>

            {passkeys.length === 0 ? (
              <div className="rounded-lg border border-dashed border-divider px-3 py-4 text-center text-xs text-default-400">
                {t('尚未绑定任何 Passkey 设备')}
              </div>
            ) : (
              <div className="divide-y divide-divider/60 rounded-lg border border-divider/70 text-xs">
                {passkeys.map((pk) => (
                  <div
                    key={pk.id}
                    className="flex items-center justify-between px-3 py-2"
                  >
                    <div>
                      <span className="font-medium text-foreground">
                        {pk.label}
                      </span>
                      <span className="ml-2 font-mono text-[11px] text-default-400">
                        {formatTime(pk.created_at)}
                      </span>
                    </div>
                    <Button
                      size="xs"
                      variant="ghost"
                      className="text-default-400 hover:bg-danger/10 hover:text-danger"
                      onClick={async () => {
                        await apiFetch(`/auth/passkeys/${pk.id}`, {
                          method: 'DELETE',
                        });
                        toast.success(t('Passkey 已删除'));
                        load();
                      }}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                ))}
              </div>
            )}
          </div>
        </BentoCard>
      )}

      {tab === 'totp' && (
      <BentoCard
        title={
          <span className="inline-flex items-center gap-2">
            <QrCode className="h-3.5 w-3.5 text-default-500" />
            <span>{t('TOTP 动态口令两步验证 (2FA)')}</span>
            <Chip color={me?.totp_enabled ? 'success' : 'default'} size="sm">
              {me?.totp_enabled ? t('已开启') : t('未开启')}
            </Chip>
          </span>
        }
        subtitle={t('参考 3x-ui / miaomiaowux：使用 Google Authenticator、1Password 或 Bitwarden 扫码绑定 6 位动态密码')}
      >
        {me?.totp_enabled ? (
          <form onSubmit={disableTotp} className="flex flex-wrap items-end gap-3">
            <div className="w-60">
              <Input
                label={t('输入当前 6 位动态码以关闭 2FA')}
                placeholder="000000"
                maxLength={6}
                value={totpCode}
                onChange={(e) => setTotpCode(e.target.value)}
                required
              />
            </div>
            <Button type="submit" size="md" variant="danger">
              {t('关闭 TOTP 验证')}
            </Button>
          </form>
        ) : !totpDraft ? (
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="text-xs text-default-500">
              {t('开启后使用账号密码登录时将要求输入 30 秒滚动一次的 6 位动态码。')}
            </p>
            <Button size="sm" variant="default" onClick={startTotpSetup}>
              <QrCode className="h-3.5 w-3.5" />
              <span>{t('生成 TOTP 绑定二维码')}</span>
            </Button>
          </div>
        ) : (
          <div className="grid items-center gap-6 md:grid-cols-[160px_1fr]">
            <div className="flex items-center justify-center rounded-xl border border-divider bg-white p-3">
              <QRCodeSVG value={totpDraft.otpauth_uri} size={132} />
            </div>
            <form onSubmit={enableTotp} className="space-y-3">
              <div className="text-xs text-default-500">
                {t('请使用身份验证器扫描左侧二维码，或手动输入密钥：')}
                <code className="ml-1.5 rounded bg-default-100 px-1.5 py-0.5 font-mono text-foreground">
                  {totpDraft.secret}
                </code>
              </div>
              <div className="flex flex-wrap items-end gap-3">
                <div className="w-56">
                  <Input
                    label={t('验证 6 位动态码')}
                    placeholder={t('请输入 App 中显示的 6 位数字')}
                    maxLength={6}
                    value={totpCode}
                    onChange={(e) => setTotpCode(e.target.value)}
                    required
                  />
                </div>
                <Button type="submit" size="md">
                  {t('确认并启用 2FA')}
                </Button>
                <Button
                  type="button"
                  size="md"
                  variant="outline"
                  onClick={() => setTotpDraft(null)}
                >
                  {t('取消')}
                </Button>
              </div>
            </form>
          </div>
        )}
      </BentoCard>
      )}

      {tab === 'policy' && (
      <form
        onSubmit={(e) => {
          e.preventDefault();
          savePartial(SECURITY_POLICY_KEYS, t('全局安全与登录策略已保存'));
        }}
        className="grid gap-4 lg:grid-cols-2"
      >
        <BentoCard
          title={
            <span className="inline-flex items-center gap-1.5">
              <Github className="h-3.5 w-3.5 text-default-500" />
              <span>{t('GitHub OAuth 应用与登录方式')}</span>
            </span>
          }
          subtitle={t('回调 URL: {url}', {
            url: `{panel_public_url}${getAdminApiBase()}/auth/github/callback`,
          })}
        >
          <div className="space-y-3.5">
            <div className="flex items-center justify-between">
              <div>
                <div className="text-xs font-medium text-foreground">
                  {t('启用 GitHub 一键登录')}
                </div>
                <div className="text-[11px] text-default-400">
                  {t('在登录页展示 GitHub 登录入口（未绑定过的 GitHub 账号无法登录）')}
                </div>
              </div>
              <Switch
                checked={settings.github_login_enabled !== false}
                onCheckedChange={(v) =>
                  setSettings({ ...settings, github_login_enabled: v })
                }
              />
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <Input
                label="GitHub OAuth Client ID"
                value={settings.github_client_id || ''}
                onChange={(e) =>
                  setSettings({ ...settings, github_client_id: e.target.value })
                }
              />
              <Input
                label="GitHub OAuth Client Secret"
                type="password"
                value={settings.github_client_secret || ''}
                onChange={(e) =>
                  setSettings({
                    ...settings,
                    github_client_secret: e.target.value,
                  })
                }
              />
            </div>

            <div className="flex items-center justify-between border-t border-divider/60 pt-3">
              <div>
                <div className="text-xs font-medium text-foreground">
                  {t('禁止管理员账号密码登录')}
                </div>
                <div className="text-[11px] text-default-400">
                  {t('仅限 Passkey 或已绑定的 GitHub 登录；须先至少绑定一种方式才允许生效')}
                </div>
              </div>
              <Switch
                checked={Boolean(settings.disable_password_login)}
                disabled={!hasAltLogin && !settings.disable_password_login}
                onCheckedChange={(v) =>
                  setSettings({ ...settings, disable_password_login: v })
                }
              />
            </div>

            <div className="pt-1">
              <Button type="submit" size="sm" disabled={saving}>
                <Save className="h-3.5 w-3.5" />
                <span>{t('保存登录策略')}</span>
              </Button>
            </div>
          </div>
        </BentoCard>

        <BentoCard
          title={
            <span className="inline-flex items-center gap-1.5">
              <ShieldCheck className="h-3.5 w-3.5 text-default-500" />
              <span>{t('Turnstile 人机验证与内网策略')}</span>
            </span>
          }
          subtitle={t('防止密码爆破，并按需放行内网订阅拉取')}
        >
          <div className="space-y-3.5">
            <div className="flex items-center justify-between">
              <div>
                <div className="text-xs font-medium text-foreground">
                  {t('启用 Cloudflare Turnstile 验证')}
                </div>
                <div className="text-[11px] text-default-400">
                  {t('开启后密码登录必须先通过 Turnstile 验证')}
                </div>
              </div>
              <Switch
                checked={Boolean(settings.captcha_enabled)}
                onCheckedChange={(v) =>
                  setSettings({ ...settings, captcha_enabled: v })
                }
              />
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <Input
                label="Turnstile Site Key"
                placeholder="0x4AAAAAAA..."
                value={settings.turnstile_site_key || ''}
                onChange={(e) =>
                  setSettings({
                    ...settings,
                    turnstile_site_key: e.target.value,
                  })
                }
              />
              <Input
                label="Turnstile Secret Key"
                type="password"
                value={settings.turnstile_secret_key || ''}
                onChange={(e) =>
                  setSettings({
                    ...settings,
                    turnstile_secret_key: e.target.value,
                  })
                }
              />
            </div>

            <div className="flex items-center justify-between border-t border-divider/60 pt-3">
              <div>
                <div className="text-xs font-medium text-foreground">
                  {t('允许拉取外部订阅/联邦访问内网地址')}
                </div>
                <div className="text-[11px] text-default-400">
                  {t('默认拦截 127.0.0.1 / 192.168.x 防 SSRF；同机部署 Sub-Store 等可开启')}
                </div>
              </div>
              <Switch
                checked={Boolean(settings.fetch_allow_local)}
                onCheckedChange={(v) =>
                  setSettings({ ...settings, fetch_allow_local: v })
                }
              />
            </div>

            <div className="pt-1">
              <Button type="submit" size="sm" disabled={saving}>
                <Save className="h-3.5 w-3.5" />
                <span>{t('保存安全策略')}</span>
              </Button>
            </div>
          </div>
        </BentoCard>
      </form>
      )}
    </PageShell>
  );
}
