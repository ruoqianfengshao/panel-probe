import { useCallback, useEffect, useMemo, useState } from 'react';
import { RefreshCw, Rss, ScrollText, Search } from 'lucide-react';
import { apiFetch } from '../lib/api';
import { formatTime } from '../lib/format';
import { TranslateVars, useI18n } from '../lib/i18n';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import { Input } from '../components/ui/input';
import { toast } from '../components/ui/toast';
import {
  EmptyHint,
  ListGroup,
  ListRow,
  PageHeader,
  PageShell,
  PageTabs,
} from '../components/page-kit';

type AuditTab = 'actions' | 'sub_pulls';
type ChipColor = 'default' | 'primary' | 'secondary' | 'success' | 'warning' | 'danger';
type TranslateFn = (zh: string, vars?: TranslateVars) => string;

const ACTION_META: Record<string, { label: string; color: ChipColor }> = {
  login: { label: '账号登录', color: 'success' },
  passkey_login: { label: 'Passkey 登录', color: 'success' },
  totp_enable: { label: '开启两步验证', color: 'primary' },
  totp_disable: { label: '关闭两步验证', color: 'warning' },
  create_node: { label: '新增节点', color: 'primary' },
  sync_probe_nodes: { label: '同步探针节点', color: 'primary' },
  node_op: { label: '节点远程操作', color: 'secondary' },
  create_user: { label: '新增用户', color: 'primary' },
  reset_creds: { label: '重置用户凭据', color: 'warning' },
  block_user_ip: { label: '封禁用户 IP', color: 'danger' },
  unblock_user_ip: { label: '解封用户 IP', color: 'success' },
  ip_limit_exceeded: { label: '超并发 IP 风控', color: 'danger' },
  sub_fetch: { label: '拉取订阅', color: 'default' },
  update_settings: { label: '修改系统设置', color: 'secondary' },
  download_backup: { label: '导出数据库备份', color: 'secondary' },
  import_json_backup: { label: '导入 JSON 恢复', color: 'warning' },
  gist_backup_push: { label: '上传 Gist 云备份', color: 'primary' },
  gist_backup_restore: { label: '从 Gist 恢复备份', color: 'warning' },
  update_probe_settings: { label: '修改探针设置', color: 'secondary' },
  install_probe_theme: { label: '安装探针主题', color: 'primary' },
  upload_probe_theme: { label: '上传探针主题', color: 'primary' },
  save_probe_theme_config: { label: '保存探针主题配置', color: 'secondary' },
  update_probe_theme: { label: '更新探针主题', color: 'secondary' },
  delete_probe_theme: { label: '删除探针主题', color: 'danger' },
};

const NODE_OP_LABELS: Record<string, string> = {
  restart_kernel: '重启代理内核',
  restart_agent: '重启 Agent',
  diagnose_forward: '诊断端口转发',
  status: '查询节点状态',
};

function parseDetail(raw: any): Record<string, any> | null {
  if (!raw) return null;
  if (typeof raw === 'object') return raw;
  if (typeof raw === 'string') {
    const trimmed = raw.trim();
    if (!trimmed || trimmed === '{}') return null;
    try {
      const parsed = JSON.parse(trimmed);
      return parsed && typeof parsed === 'object' ? parsed : null;
    } catch {
      return { raw: trimmed };
    }
  }
  return null;
}

function formatDetailText(
  action: string,
  detailObj: Record<string, any> | null,
  t: TranslateFn
): string {
  if (!detailObj) return '';
  if (detailObj.raw) return String(detailObj.raw);

  const parts: string[] = [];
  if (action === 'login' && detailObj.role) {
    parts.push(
      t('角色: {role}', {
        role: detailObj.role === 'admin' ? t('管理员') : t('普通用户'),
      })
    );
  }
  if (action === 'passkey_login' && detailObj.pk) {
    parts.push(t('Passkey 设备: {pk}', { pk: detailObj.pk }));
  }
  if (action === 'node_op' && detailObj.op) {
    const opLabel = NODE_OP_LABELS[detailObj.op] ? t(NODE_OP_LABELS[detailObj.op]) : detailObj.op;
    parts.push(t('指令: {op}', { op: opLabel }));
  }
  if (detailObj.ip) {
    parts.push(t('目标 IP: {ip}', { ip: detailObj.ip }));
  }
  if (action === 'ip_limit_exceeded') {
    if (detailObj.active_ips !== undefined && detailObj.limit !== undefined) {
      parts.push(
        t('在线 IP {active} / 上限 {limit}', {
          active: detailObj.active_ips,
          limit: detailObj.limit,
        })
      );
    }
    if (detailObj.action) {
      parts.push(t('执行动作: {action}', { action: detailObj.action }));
    }
  }
  if (detailObj.summary && typeof detailObj.summary === 'object') {
    const s = detailObj.summary;
    parts.push(
      t('导入统计: 节点 {nodes} / 入站 {inbounds} / 用户 {users} / 转发 {forwards}', {
        nodes: s.nodes_imported ?? 0,
        inbounds: s.inbounds_imported ?? 0,
        users: s.users_imported ?? 0,
        forwards: s.forwards_imported ?? 0,
      })
    );
  }
  if (action === 'sub_fetch' && detailObj.ua) {
    parts.push(`UA: ${detailObj.ua}`);
  }
  if (parts.length > 0) return parts.join(' · ');

  return Object.entries(detailObj)
    .filter(([, v]) => v !== null && v !== '' && v !== undefined)
    .map(([k, v]) => `${k}: ${typeof v === 'object' ? JSON.stringify(v) : v}`)
    .join(' · ');
}

function formatPullReason(reason: string | null | undefined, t: TranslateFn): string {
  if (!reason) return '';
  if (reason === 'locked') return t('订阅已锁定（未在开放时间内）');
  if (reason === 'blocked IP') return t('客户端 IP 已被封禁');
  if (reason.startsWith('account status:')) {
    return t('账号状态异常 ({status})', {
      status: reason.replace('account status:', '').trim(),
    });
  }
  if (reason.includes('pull IP')) {
    return t('超过 24h 拉取 IP 上限 ({reason})', { reason });
  }
  return reason;
}

export function AuditPage() {
  const { t } = useI18n();
  const [tab, setTab] = useState<AuditTab>('actions');
  const [logs, setLogs] = useState<any[]>([]);
  const [pullLogs, setPullLogs] = useState<any[]>([]);
  const [userMap, setUserMap] = useState<Record<string, string>>({});
  const [nodeMap, setNodeMap] = useState<Record<string, string>>({});
  const [query, setQuery] = useState('');
  const [loading, setLoading] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const [a, p, u, n] = await Promise.all([
        apiFetch<{ items: any[] }>('/audit-logs'),
        apiFetch<{ items: any[] }>('/sub-pull-logs').catch(() => ({ items: [] })),
        apiFetch<{ items: any[] }>('/users').catch(() => ({ items: [] })),
        apiFetch<{ items: any[] }>('/nodes').catch(() => ({ items: [] })),
      ]);
      setLogs(a.items || []);
      setPullLogs(p.items || []);
      const uMap: Record<string, string> = {};
      for (const item of u.items || []) {
        if (item.id) uMap[item.id] = item.username || item.id;
      }
      setUserMap(uMap);
      const nMap: Record<string, string> = {};
      for (const item of n.items || []) {
        if (item.id) nMap[item.id] = item.name || item.id;
      }
      setNodeMap(nMap);
    } catch (err: any) {
      toast.error(err.message || t('加载审计日志失败'));
    } finally {
      setLoading(false);
    }
  }, [t]);

  useEffect(() => {
    load();
  }, [load]);

  const resolveActor = useCallback(
    (actorId?: string) => {
      if (!actorId) return '';
      if (actorId === 'system') return t('系统自动');
      return userMap[actorId] || actorId;
    },
    [userMap, t]
  );

  const resolveTarget = useCallback(
    (target?: string) => {
      if (!target) return '';
      if (target === 'system_settings') return t('系统全局设置');
      if (target === 'panel.db') return t('主数据库 (panel.db)');
      if (target === 'monitor.db') return t('探针数据库 (monitor.db)');
      if (target === 'nodes') return t('全部探针节点');
      if (target === 'system') return t('系统配置');
      return nodeMap[target] || userMap[target] || target;
    },
    [nodeMap, userMap, t]
  );

  const kw = query.trim().toLowerCase();

  const filteredActions = useMemo(() => {
    if (!kw) return logs;
    return logs.filter((l) => {
      const meta = ACTION_META[l.action]?.label ? t(ACTION_META[l.action].label) : '';
      const actor = resolveActor(l.actor_id);
      const target = resolveTarget(l.target);
      const detail = formatDetailText(l.action, parseDetail(l.detail), t);
      return (
        String(l.action || '').toLowerCase().includes(kw) ||
        meta.toLowerCase().includes(kw) ||
        target.toLowerCase().includes(kw) ||
        actor.toLowerCase().includes(kw) ||
        detail.toLowerCase().includes(kw) ||
        String(l.ip || '').toLowerCase().includes(kw)
      );
    });
  }, [logs, kw, resolveActor, resolveTarget, t]);

  const filteredPulls = useMemo(() => {
    if (!kw) return pullLogs;
    return pullLogs.filter((p) => {
      const uname = userMap[p.user_id] || '';
      return (
        String(p.user_id || '').toLowerCase().includes(kw) ||
        uname.toLowerCase().includes(kw) ||
        String(p.client || '').toLowerCase().includes(kw) ||
        String(p.ip || '').toLowerCase().includes(kw) ||
        String(p.reason || '').toLowerCase().includes(kw) ||
        String(p.user_agent || '').toLowerCase().includes(kw)
      );
    });
  }, [pullLogs, kw, userMap]);

  return (
    <PageShell>
      <PageHeader
        title={t('审计日志')}
        subtitle={t('集中查看管理员操作安全审计与 24h 订阅客户端拉取风控明细')}
        actions={
          <Button
            size="sm"
            variant="outline"
            onClick={load}
            disabled={loading}
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} />
            <span>{t('刷新')}</span>
          </Button>
        }
      />

      <PageTabs<AuditTab>
        active={tab}
        onChange={setTab}
        items={[
          { id: 'actions', label: t('操作审计'), count: filteredActions.length },
          { id: 'sub_pulls', label: t('订阅拉取审计'), count: filteredPulls.length },
        ]}
      />

      <div className="max-w-sm">
        <div className="relative">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-default-400" />
          <Input
            placeholder={
              tab === 'actions'
                ? t('搜索动作、目标对象、操作者或 IP...')
                : t('搜索用户名、客户端、IP 或拦截原因...')
            }
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="pl-8"
          />
        </div>
      </div>

      {tab === 'actions' ? (
        <ListGroup
          title={
            <span className="inline-flex items-center gap-1.5">
              <ScrollText className="h-3.5 w-3.5" />
              <span>{t('安全操作审计')}</span>
            </span>
          }
          count={filteredActions.length}
        >
          {filteredActions.length === 0 ? (
            <EmptyHint
              title={t('暂无匹配的审计记录')}
              description={t('所有登录、凭证重置、备份与配置变更都会记录在此')}
              className="border-0 bg-transparent py-8"
            />
          ) : (
            <div className="max-h-[34rem] overflow-y-auto divide-y divide-divider/60 desktop-scrollbar">
              {filteredActions.map((l) => {
                const rawMeta = ACTION_META[l.action];
                const actionLabel = rawMeta ? t(rawMeta.label) : l.action;
                const actionColor = rawMeta?.color || ('secondary' as ChipColor);
                const actorName = resolveActor(l.actor_id);
                const targetName = resolveTarget(l.target);
                const detailText = formatDetailText(l.action, parseDetail(l.detail), t);

                return (
                  <ListRow
                    key={l.id}
                    title={
                      <span className="inline-flex flex-wrap items-center gap-2 text-xs">
                        <Chip color={actionColor} size="sm">
                          {actionLabel}
                        </Chip>
                        {targetName && (
                          <span className="font-medium text-foreground">
                            {targetName}
                          </span>
                        )}
                        {actorName && (
                          <span className="text-[11px] text-default-400">
                            {t('操作者: {actor}', { actor: actorName })}
                          </span>
                        )}
                      </span>
                    }
                    meta={
                      detailText ? (
                        <span className="block max-w-2xl truncate text-[11px] text-default-500">
                          {detailText}
                        </span>
                      ) : undefined
                    }
                    right={
                      <span className="font-mono text-[11px] text-default-400">
                        {l.ip || t('本机/后台')} · {formatTime(l.created_at)}
                      </span>
                    }
                  />
                );
              })}
            </div>
          )}
        </ListGroup>
      ) : (
        <ListGroup
          title={
            <span className="inline-flex items-center gap-1.5">
              <Rss className="h-3.5 w-3.5" />
              <span>{t('订阅拉取 IP 审计')}</span>
            </span>
          }
          count={filteredPulls.length}
        >
          {filteredPulls.length === 0 ? (
            <EmptyHint
              title={t('暂无订阅拉取记录')}
              description={t('当车友或客户端请求订阅链接时，拉取客户端、IP 与拦截结果会记录在此')}
              className="border-0 bg-transparent py-8"
            />
          ) : (
            <div className="max-h-[34rem] overflow-y-auto divide-y divide-divider/60 desktop-scrollbar">
              {filteredPulls.map((p) => {
                const uname = userMap[p.user_id];
                const reasonText = formatPullReason(p.reason, t);
                return (
                  <ListRow
                    key={p.id}
                    title={
                      <span className="inline-flex flex-wrap items-center gap-2 text-xs">
                        <Chip color={p.allowed ? 'success' : 'danger'} size="sm">
                          {p.allowed ? t('允许拉取') : t('已拦截')}
                        </Chip>
                        <span className="font-medium text-foreground">
                          {uname || p.user_id}
                        </span>
                        <Chip color="default" size="sm">
                          {p.client}
                        </Chip>
                        {reasonText && (
                          <span className="text-[11px] text-danger">
                            {reasonText}
                          </span>
                        )}
                      </span>
                    }
                    meta={
                      p.user_agent ? (
                        <span className="block max-w-2xl truncate font-mono text-[11px] text-default-400">
                          UA: {p.user_agent}
                        </span>
                      ) : undefined
                    }
                    right={
                      <span className="font-mono text-[11px] text-default-400">
                        {p.ip} · {formatTime(p.created_at)}
                      </span>
                    }
                  />
                );
              })}
            </div>
          )}
        </ListGroup>
      )}
    </PageShell>
  );
}
