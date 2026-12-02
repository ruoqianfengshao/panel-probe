import { useCallback, useEffect, useMemo, useState } from 'react';
import { RefreshCw, Rss, ScrollText, Search } from 'lucide-react';
import { apiFetch } from '../lib/api';
import { formatTime } from '../lib/format';
import { useI18n } from '../lib/i18n';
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

export function AuditPage() {
  const { t } = useI18n();
  const [tab, setTab] = useState<AuditTab>('actions');
  const [logs, setLogs] = useState<any[]>([]);
  const [pullLogs, setPullLogs] = useState<any[]>([]);
  const [query, setQuery] = useState('');
  const [loading, setLoading] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const [a, p] = await Promise.all([
        apiFetch<{ items: any[] }>('/audit-logs'),
        apiFetch<{ items: any[] }>('/sub-pull-logs').catch(() => ({ items: [] })),
      ]);
      setLogs(a.items || []);
      setPullLogs(p.items || []);
    } catch (err: any) {
      toast.error(err.message || '加载审计日志失败');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const kw = query.trim().toLowerCase();

  const filteredActions = useMemo(() => {
    if (!kw) return logs;
    return logs.filter(
      (l) =>
        String(l.action || '').toLowerCase().includes(kw) ||
        String(l.target || '').toLowerCase().includes(kw) ||
        String(l.actor_id || '').toLowerCase().includes(kw) ||
        String(l.ip || '').toLowerCase().includes(kw)
    );
  }, [logs, kw]);

  const filteredPulls = useMemo(() => {
    if (!kw) return pullLogs;
    return pullLogs.filter(
      (p) =>
        String(p.user_id || '').toLowerCase().includes(kw) ||
        String(p.client || '').toLowerCase().includes(kw) ||
        String(p.ip || '').toLowerCase().includes(kw) ||
        String(p.reason || '').toLowerCase().includes(kw) ||
        String(p.user_agent || '').toLowerCase().includes(kw)
    );
  }, [pullLogs, kw]);

  return (
    <PageShell>
      <PageHeader
        title={t('审计日志')}
        subtitle="集中查看管理员操作安全审计与 24h 订阅客户端拉取风控明细"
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
          { id: 'actions', label: '操作审计', count: filteredActions.length },
          { id: 'sub_pulls', label: '订阅拉取审计', count: filteredPulls.length },
        ]}
      />

      <div className="max-w-sm">
        <div className="relative">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-default-400" />
          <Input
            placeholder={
              tab === 'actions'
                ? '搜索动作、目标、操作者或 IP...'
                : '搜索用户、客户端、IP 或拦截原因...'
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
              <span>安全操作审计</span>
            </span>
          }
          count={filteredActions.length}
        >
          {filteredActions.length === 0 ? (
            <EmptyHint
              title="暂无匹配的审计记录"
              description="所有登录、凭证重置、备份与配置变更都会记录在此"
              className="border-0 bg-transparent py-8"
            />
          ) : (
            <div className="max-h-[34rem] overflow-y-auto divide-y divide-divider/60 desktop-scrollbar">
              {filteredActions.map((l) => (
                <ListRow
                  key={l.id}
                  title={
                    <span className="inline-flex flex-wrap items-center gap-2 font-mono text-xs">
                      <Chip color="secondary" size="sm">
                        {l.action}
                      </Chip>
                      <span className="font-sans text-foreground">{l.target}</span>
                      {l.actor_id && (
                        <span className="text-[11px] text-default-400">
                          by {l.actor_id}
                        </span>
                      )}
                    </span>
                  }
                  right={
                    <span className="font-mono text-[11px] text-default-400">
                      {l.ip || 'local'} · {formatTime(l.created_at)}
                    </span>
                  }
                />
              ))}
            </div>
          )}
        </ListGroup>
      ) : (
        <ListGroup
          title={
            <span className="inline-flex items-center gap-1.5">
              <Rss className="h-3.5 w-3.5" />
              <span>订阅拉取 IP 审计</span>
            </span>
          }
          count={filteredPulls.length}
        >
          {filteredPulls.length === 0 ? (
            <EmptyHint
              title="暂无订阅拉取记录"
              description="当车友或客户端请求订阅链接时，拉取客户端、IP 与拦截结果会记录在此"
              className="border-0 bg-transparent py-8"
            />
          ) : (
            <div className="max-h-[34rem] overflow-y-auto divide-y divide-divider/60 desktop-scrollbar">
              {filteredPulls.map((p) => (
                <ListRow
                  key={p.id}
                  title={
                    <span className="inline-flex flex-wrap items-center gap-2 text-xs">
                      <Chip color={p.allowed ? 'success' : 'danger'} size="sm">
                        {p.allowed ? '允许' : '拦截'}
                      </Chip>
                      <span className="font-mono font-medium text-foreground">
                        {p.user_id}
                      </span>
                      <Chip color="default" size="sm">
                        {p.client}
                      </Chip>
                      {p.reason && (
                        <span className="text-[11px] text-danger">{p.reason}</span>
                      )}
                    </span>
                  }
                  meta={
                    p.user_agent ? (
                      <span className="font-mono text-[11px] text-default-400 truncate block max-w-2xl">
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
              ))}
            </div>
          )}
        </ListGroup>
      )}
    </PageShell>
  );
}
