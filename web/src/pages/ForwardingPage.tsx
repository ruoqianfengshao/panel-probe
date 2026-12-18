import React, { useEffect, useMemo, useState } from 'react';
import {
  Activity,
  ArrowDown,
  ArrowRight,
  ArrowUp,
  Copy,
  Download,
  GitBranch,
  Pencil,
  Plus,
  Trash2,
  Upload,
  Zap,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
import { copyText, formatBytes } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import { Modal } from '../components/ui/dialog';
import { Input, Select, Switch, Textarea } from '../components/ui/input';
import { toast } from '../components/ui/toast';
import {
  EmptyHint,
  ListGroup,
  ListRow,
  PageHeader,
  PageShell,
  PageTabs,
  PageToolbar,
  PaginationBar,
} from '../components/page-kit';

export function ForwardingPage() {
  const { t } = useI18n();
  const [tab, setTab] = useState<'rules' | 'tunnels'>('rules');
  const [tunnels, setTunnels] = useState<any[]>([]);
  const [members, setMembers] = useState<any[]>([]);
  const [showTunnelModal, setShowTunnelModal] = useState(false);
  const [tunnelForm, setTunnelForm] = useState({
    id: '',
    name: '',
    tunnel_type: 'tunnel_forward',
    entry_node_ids: [] as string[],
    exit_node_ids: [] as string[],
    protocol: 'tls',
    engine: 'userspace',
    cert_id: '',
    sni: '',
    ws_path: '/tunnel',
    insecure_skip_verify: true,
    proxy_protocol: false,
    traffic_multiplier: 1.0,
    billing_mode: 'both',
    port_range_start: 10000,
    port_range_end: 60000,
    blocked_ports_text: '22,80,443,3306,6379',
    is_public: true,
    allowed_user_ids: [] as string[],
    default_speed_limit_mbps: 0,
    enabled: true,
  });
  const [rules, setRules] = useState<any[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [nodes, setNodes] = useState<any[]>([]);
  const [inbounds, setInbounds] = useState<any[]>([]);
  const [certs, setCerts] = useState<any[]>([]);
  const [search, setSearch] = useState('');
  const [diagnosingId, setDiagnosingId] = useState<string | null>(null);
  const [diagMap, setDiagMap] = useState<
    Record<string, { ok: boolean; output: string }>
  >({});

  const [showModal, setShowModal] = useState(false);
  const [showBatch, setShowBatch] = useState(false);
  const [batchText, setBatchText] = useState('');
  const [form, setForm] = useState({
    id: '',
    name: '',
    tunnel_id: '',
    node_id: '',
    engine: 'userspace',
    protocol: 'tcp+udp',
    listen_port: 0,
    target_host: '',
    target_port: 443,
    target_inbound_id: '',
    tunnel_mode: 'direct',
    sni: '',
    ws_path: '/tunnel',
    cert_id: '',
    proxy_protocol: false,
    insecure_skip_verify: false,
  });

  async function load(targetPage = page, targetPageSize = pageSize, targetQ = search) {
    const qs = new URLSearchParams({
      page: String(targetPage),
      page_size: String(targetPageSize),
    });
    if (targetQ.trim()) qs.set('q', targetQ.trim());
    const [fRes, tRes, nRes, iRes, cRes, uRes] = await Promise.all([
      apiFetch<{ items: any[]; total?: number }>(`/forwards?${qs.toString()}`),
      apiFetch<{ items: any[] }>('/tunnels').catch(() => ({ items: [] })),
      apiFetch<{ items: any[] }>('/nodes'),
      apiFetch<{ items: any[] }>('/inbounds'),
      apiFetch<{ items: any[] }>('/certificates').catch(() => ({ items: [] })),
      apiFetch<{ items: any[] }>('/users?page=1&page_size=200').catch(() => ({ items: [] })),
    ]);
    setRules(fRes.items || []);
    setTotal(fRes.total ?? (fRes.items || []).length);
    setTunnels(tRes.items || []);
    setNodes(nRes.items || []);
    setInbounds(iRes.items || []);
    setCerts(cRes.items || []);
    setMembers((uRes.items || []).filter((u: any) => u.role !== 'admin'));
  }

  async function submitTunnel(e: React.FormEvent) {
    e.preventDefault();
    try {
      const blocked_ports = tunnelForm.blocked_ports_text
        .split(/[\s,]+/)
        .map((s) => Number(s.trim()))
        .filter((n) => Number.isInteger(n) && n > 0 && n <= 65535);
      await apiFetch('/tunnels', {
        method: 'POST',
        body: JSON.stringify({
          id: tunnelForm.id || undefined,
          name: tunnelForm.name,
          tunnel_type: tunnelForm.tunnel_type,
          entry_node_ids: tunnelForm.entry_node_ids,
          exit_node_ids:
            tunnelForm.tunnel_type === 'tunnel_forward'
              ? tunnelForm.exit_node_ids
              : [],
          protocol:
            tunnelForm.tunnel_type === 'tunnel_forward'
              ? tunnelForm.protocol
              : 'direct',
          engine: tunnelForm.engine,
          cert_id: tunnelForm.cert_id || null,
          sni: tunnelForm.sni,
          ws_path: tunnelForm.ws_path,
          insecure_skip_verify: tunnelForm.insecure_skip_verify,
          proxy_protocol: tunnelForm.proxy_protocol,
          traffic_multiplier: Number(tunnelForm.traffic_multiplier || 1),
          billing_mode: tunnelForm.billing_mode,
          port_range_start: Number(tunnelForm.port_range_start || 10000),
          port_range_end: Number(tunnelForm.port_range_end || 60000),
          blocked_ports,
          is_public: tunnelForm.is_public,
          allowed_user_ids: tunnelForm.is_public ? [] : tunnelForm.allowed_user_ids,
          default_speed_limit_mbps: Number(tunnelForm.default_speed_limit_mbps || 0),
          enabled: tunnelForm.enabled,
        }),
      });
      setShowTunnelModal(false);
      toast.success(tunnelForm.id ? t('隧道已更新并同步节点') : t('隧道已创建'));
      load();
    } catch (err: any) {
      toast.error(err.message || t('保存隧道失败'));
    }
  }

  useEffect(() => {
    load(page, pageSize, search);
  }, [page, pageSize, search]);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    try {
      await apiFetch('/forwards', {
        method: 'POST',
        body: JSON.stringify({
          id: form.id || undefined,
          name: form.name,
          tunnel_id: form.tunnel_id || null,
          node_id: form.node_id,
          engine: form.engine,
          protocol: form.protocol,
          listen_port: Number(form.listen_port || 0),
          target_host: form.target_host,
          target_port: Number(form.target_port),
          target_inbound_id: form.target_inbound_id || null,
          tunnel_mode: form.tunnel_id ? 'direct' : form.tunnel_mode,
          tunnel_opts: {
            mode: form.tunnel_id ? 'direct' : form.tunnel_mode,
            sni: form.sni,
            ws_path: form.ws_path,
            cert_id: form.cert_id || null,
            proxy_protocol: form.proxy_protocol,
            insecure_skip_verify: form.insecure_skip_verify,
          },
        }),
      });
      setShowModal(false);
      toast.success(t('转发规则已保存并下发'));
      await load();
    } catch (err: any) {
      toast.error(err.message || t('保存转发规则失败'));
    }
  }

  async function diagnose(id: string) {
    setDiagnosingId(id);
    try {
      const res = await apiFetch<{ ok: boolean; output: string }>(
        `/forwards/${id}/diagnose`,
        { method: 'POST' }
      );
      setDiagMap((m) => ({ ...m, [id]: res }));
      if (res.ok) toast.success(res.output);
      else toast.error(res.output);
    } catch (err: any) {
      toast.error(err.message || t('诊断请求超时'));
    } finally {
      setDiagnosingId(null);
    }
  }

  async function moveRule(idx: number, dir: -1 | 1) {
    const target = idx + dir;
    if (target < 0 || target >= rules.length) return;
    const next = [...rules];
    [next[idx], next[target]] = [next[target], next[idx]];
    setRules(next);
    try {
      await apiFetch('/forwards/reorder', {
        method: 'POST',
        body: JSON.stringify({ ids: next.map((r) => r.id) }),
      });
    } catch (err: any) {
      toast.error(err.message || t('保存排序失败'));
    }
  }

  async function exportRules() {
    const payload = rules.map((r) => ({
      name: r.name,
      node_id: r.node_id,
      engine: r.engine,
      protocol: r.protocol,
      listen_port: r.listen_port,
      target_host: r.target_host,
      target_port: r.target_port,
      tunnel_mode: r.tunnel_mode || 'direct',
      tunnel_opts: r.tunnel_opts || {},
    }));
    const txt = JSON.stringify(payload, null, 2);
    if (await copyText(txt)) {
      toast.success(t('已复制 {count} 条规则 JSON 到剪贴板', { count: payload.length }));
    }
  }

  async function submitBatchImport(e: React.FormEvent) {
    e.preventDefault();
    try {
      const items = JSON.parse(batchText || '[]');
      if (!Array.isArray(items)) throw new Error(t('请输入 JSON 数组格式'));
      const res = await apiFetch<{ ok: boolean; created: number }>(
        '/forwards/batch-import',
        {
          method: 'POST',
          body: JSON.stringify({ items }),
        }
      );
      setShowBatch(false);
      toast.success(t('成功导入 {count} 条规则', { count: res.created }));
      load();
    } catch (err: any) {
      toast.error(err.message || t('导入失败，请检查 JSON 格式'));
    }
  }

  const nodeName = (id: string) =>
    nodes.find((n) => n.node.id === id)?.node.name || id;
  const inboundById = (id?: string | null) =>
    inbounds.find((i) => i.id === id);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return rules;
    return rules.filter(
      (r) =>
        r.name?.toLowerCase().includes(q) ||
        nodeName(r.node_id).toLowerCase().includes(q) ||
        r.target_host?.toLowerCase().includes(q)
    );
  }, [rules, nodes, search]);

  return (
    <PageShell>
      <PageHeader
        title={t('转发与链路')}
        subtitle={t('支持直连、TLS/WS/WSS 加密隧道转发、Proxy Protocol 透传真实 IP 与实时连通诊断')}
        count={rules.length}
        actions={
          <>
            <Button size="sm" variant="outline" onClick={exportRules}>
              <Download className="h-3.5 w-3.5" />
              <span>{t('导出 JSON')}</span>
            </Button>
            <Button
              size="sm"
              variant="outline"
              onClick={() => {
                setBatchText(
                  JSON.stringify(
                    [
                      {
                        name: t('示例规则'),
                        node_id: nodes[0]?.node.id || '',
                        listen_port: 21001,
                        target_host: '1.2.3.4',
                        target_port: 443,
                        tunnel_mode: 'direct',
                      },
                    ],
                    null,
                    2
                  )
                );
                setShowBatch(true);
              }}
            >
              <Upload className="h-3.5 w-3.5" />
              <span>{t('批量导入')}</span>
            </Button>
          </>
        }
      />

      <PageTabs<'rules' | 'tunnels'>
        active={tab}
        onChange={setTab}
        items={[
          {
            id: 'rules',
            label: t('转发规则'),
            count: total,
            icon: <Zap className="h-3.5 w-3.5" />,
          },
          {
            id: 'tunnels',
            label: t('隧道管理'),
            count: tunnels.length,
            icon: <GitBranch className="h-3.5 w-3.5" />,
          },
        ]}
      />

      {tab === 'tunnels' ? (
        <>
          <PageToolbar
            search={search}
            onSearchChange={setSearch}
            searchPlaceholder={t('搜索隧道名称...')}
            primaryAction={
              <Button
                size="sm"
                onClick={() => {
                  setTunnelForm({
                    id: '',
                    name: '',
                    tunnel_type: 'tunnel_forward',
                    entry_node_ids: nodes[0]?.node.id ? [nodes[0].node.id] : [],
                    exit_node_ids: nodes[1]?.node.id ? [nodes[1].node.id] : [],
                    protocol: 'tls',
                    engine: 'userspace',
                    cert_id: '',
                    sni: '',
                    ws_path: '/tunnel',
                    insecure_skip_verify: true,
                    proxy_protocol: false,
                    traffic_multiplier: 1.0,
                    billing_mode: 'both',
                    port_range_start: 10000,
                    port_range_end: 60000,
                    blocked_ports_text: '22,80,443,3306,6379',
                    is_public: true,
                    allowed_user_ids: [],
                    default_speed_limit_mbps: 0,
                    enabled: true,
                  });
                  setShowTunnelModal(true);
                }}
              >
                <Plus className="h-3.5 w-3.5" />
                <span>{t('新建隧道')}</span>
              </Button>
            }
          />
          {tunnels.length === 0 ? (
            <EmptyHint
              icon={<GitBranch className="h-4 w-4" />}
              title={t('暂无隧道')}
              description={t(
                '创建端口转发或入口→出口加密隧道，转发规则绑定隧道后自动完成两端配对与端口分配'
              )}
            />
          ) : (
            <ListGroup title={t('转发隧道列表')} count={tunnels.length}>
              {tunnels
                .filter(
                  (tun) =>
                    !search.trim() ||
                    tun.name.toLowerCase().includes(search.trim().toLowerCase())
                )
                .map((tun) => {
                  const billingLabel =
                    tun.billing_mode === 'down_only'
                      ? t('仅计下行')
                      : tun.billing_mode === 'up_only'
                      ? t('仅计上行')
                      : t('双向计费');
                  return (
                    <ListRow
                      key={tun.id}
                      status={tun.enabled ? 'success' : 'muted'}
                      title={tun.name}
                      badges={
                        <>
                          <Chip
                            color={
                              tun.tunnel_type === 'tunnel_forward'
                                ? 'primary'
                                : 'secondary'
                            }
                            size="sm"
                          >
                            {tun.tunnel_type === 'tunnel_forward'
                              ? t('加密隧道 · {proto}', {
                                  proto: String(tun.protocol || 'tls').toUpperCase(),
                                })
                              : t('端口直转')}
                          </Chip>
                          <Chip color="default" size="sm">
                            {tun.traffic_multiplier}x · {billingLabel}
                          </Chip>
                          <Chip color="default" size="sm">
                            {tun.port_range_start}-{tun.port_range_end}
                          </Chip>
                          {(tun.default_speed_limit_mbps || 0) > 0 && (
                            <Chip color="warning" size="sm">
                              {tun.default_speed_limit_mbps} Mbps
                            </Chip>
                          )}
                          {tun.is_public === false && (
                            <Chip color="secondary" size="sm">
                              {(tun.allowed_user_ids || []).length > 0
                                ? t('指定 {n} 位车友', {
                                    n: tun.allowed_user_ids.length,
                                  })
                                : t('仅管理员')}
                            </Chip>
                          )}
                        </>
                      }
                      meta={
                        <span className="inline-flex flex-wrap items-center gap-1.5">
                          <Chip color="success" variant="flat" size="sm">
                            {t('入口：{nodes}', {
                              nodes: (tun.entry_node_ids || [])
                                .map((nid: string) => nodeName(nid))
                                .join(' / '),
                            })}
                          </Chip>
                          {tun.tunnel_type === 'tunnel_forward' &&
                            (tun.exit_node_ids || []).length > 0 && (
                              <>
                                <ArrowRight className="h-3 w-3 text-default-400" />
                                <Chip color="primary" variant="flat" size="sm">
                                  {t('出口：{nodes}', {
                                    nodes: (tun.exit_node_ids || [])
                                      .map((nid: string) => nodeName(nid))
                                      .join(' / '),
                                  })}
                                </Chip>
                              </>
                            )}
                        </span>
                      }
                      right={
                        <>
                          <Button
                            size="xs"
                            variant="ghost"
                            onClick={() => {
                              setTunnelForm({
                                id: tun.id,
                                name: tun.name,
                                tunnel_type: tun.tunnel_type || 'port_forward',
                                entry_node_ids: tun.entry_node_ids || [],
                                exit_node_ids: tun.exit_node_ids || [],
                                protocol: tun.protocol || 'tls',
                                engine: tun.engine || 'userspace',
                                cert_id: tun.cert_id || '',
                                sni: tun.sni || '',
                                ws_path: tun.ws_path || '/tunnel',
                                insecure_skip_verify:
                                  tun.insecure_skip_verify !== false,
                                proxy_protocol: Boolean(tun.proxy_protocol),
                                traffic_multiplier: Number(
                                  tun.traffic_multiplier ?? 1
                                ),
                                billing_mode: tun.billing_mode || 'both',
                                port_range_start: Number(
                                  tun.port_range_start ?? 10000
                                ),
                                port_range_end: Number(
                                  tun.port_range_end ?? 60000
                                ),
                                blocked_ports_text: (
                                  tun.blocked_ports || [22, 80, 443, 3306, 6379]
                                ).join(','),
                                is_public: tun.is_public !== false,
                                allowed_user_ids: tun.allowed_user_ids || [],
                                default_speed_limit_mbps: Number(
                                  tun.default_speed_limit_mbps || 0
                                ),
                                enabled: tun.enabled !== false,
                              });
                              setShowTunnelModal(true);
                            }}
                          >
                            <Pencil className="h-3.5 w-3.5" />
                          </Button>
                          <Button
                            size="xs"
                            variant="ghost"
                            className="text-default-400 hover:text-danger hover:bg-danger/10"
                            onClick={async () => {
                              await apiFetch(`/tunnels/${tun.id}`, {
                                method: 'DELETE',
                              });
                              toast.success(t('隧道已删除'));
                              load();
                            }}
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </Button>
                        </>
                      }
                    />
                  );
                })}
            </ListGroup>
          )}
        </>
      ) : (
        <>
          <PageToolbar
            search={search}
            onSearchChange={(val) => {
              setSearch(val);
              setPage(1);
            }}
            searchPlaceholder={t('搜索规则名、入口节点或目标地址...')}
            primaryAction={
              <Button
                size="sm"
                onClick={() => {
                  const defaultTun = tunnels.find((tun) => tun.enabled);
                  setForm({
                    id: '',
                    name: '',
                    tunnel_id: defaultTun?.id || '',
                    node_id:
                      defaultTun?.entry_node_ids?.[0] ||
                      nodes[0]?.node.id ||
                      '',
                    engine: 'userspace',
                    protocol: 'tcp+udp',
                    listen_port: defaultTun ? 0 : 20001,
                    target_host: '',
                    target_port: 443,
                    target_inbound_id: '',
                    tunnel_mode: 'direct',
                    sni: '',
                    ws_path: '/tunnel',
                    cert_id: '',
                    proxy_protocol: false,
                    insecure_skip_verify: false,
                  });
                  setShowModal(true);
                }}
              >
                <Plus className="h-3.5 w-3.5" />
                <span>{t('新增转发规则')}</span>
              </Button>
            }
          />

      {filtered.length === 0 ? (
        <EmptyHint
          icon={<Zap className="h-4 w-4" />}
          title={t('暂无转发规则')}
          description={t('支持直连与 TLS/WSS 多跳加密隧道，关联落地入站后自动映射订阅')}
        />
      ) : (
        <ListGroup title={t('转发规则列表')} count={filtered.length}>
          {filtered.map((r, idx) => {
            const diag = diagMap[r.id];
            const boundTunnel = r.tunnel_id
              ? tunnels.find((tun) => tun.id === r.tunnel_id)
              : null;
            const targetInb = inboundById(r.target_inbound_id);
            const landingNode = targetInb ? nodeName(targetInb.node_id) : null;
            return (
              <ListRow
                key={r.id}
                status={r.enabled ? 'success' : 'muted'}
                title={r.name}
                badges={
                  <>
                    {boundTunnel ? (
                      <Chip color="primary" size="sm">
                        {boundTunnel.name}
                        {r.exit_port ? ` · :${r.exit_port}` : ''}
                      </Chip>
                    ) : (
                      <Chip
                        color={
                          (r.tunnel_mode || 'direct') === 'direct'
                            ? 'secondary'
                            : 'warning'
                        }
                        size="sm"
                      >
                        {r.tunnel_mode || 'direct'}
                      </Chip>
                    )}
                    <Chip color="default" size="sm">
                      {r.protocol}
                    </Chip>
                    {r.tunnel_opts?.proxy_protocol && (
                      <Chip color="success" size="sm">
                        ProxyProtocol
                      </Chip>
                    )}
                    {r.target_inbound_id && (
                      <Chip color="success" size="sm">
                        {t('订阅映射')}
                      </Chip>
                    )}
                  </>
                }
                meta={
                  <>
                    <span className="inline-flex flex-wrap items-center gap-1.5">
                      <Chip color="success" variant="flat" size="sm">
                        {t('入口 {node}:{port}', { node: nodeName(r.node_id), port: r.listen_port })}
                      </Chip>
                      <ArrowRight className="h-3 w-3 text-default-400" />
                      <span className="rounded border border-divider bg-background px-1.5 py-0.5 font-mono text-[11px] text-foreground/85">
                        {(r.tunnel_mode || 'direct').toUpperCase()} ({r.protocol}) → {r.target_host}:{r.target_port}
                      </span>
                      {targetInb && (
                        <>
                          <ArrowRight className="h-3 w-3 text-default-400" />
                          <Chip color="secondary" variant="flat" size="sm">
                            {t('落地 {node} / {tag} ({protocol})', {
                              node: landingNode,
                              tag: targetInb.tag,
                              protocol: targetInb.protocol,
                            })}
                          </Chip>
                        </>
                      )}
                    </span>
                    <span className="font-mono tabular-nums">
                      ↑ {formatBytes(r.up_bytes)} · ↓ {formatBytes(r.down_bytes)}
                    </span>
                    {diag && (
                      <span
                        className={
                          diag.ok ? 'text-success font-medium' : 'text-danger'
                        }
                      >
                        {diag.output}
                      </span>
                    )}
                  </>
                }
                right={
                  <>
                    <Button
                      size="xs"
                      variant="ghost"
                      disabled={idx === 0}
                      onClick={() => moveRule(idx, -1)}
                      title={t('上移')}
                    >
                      <ArrowUp className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="xs"
                      variant="ghost"
                      disabled={idx === filtered.length - 1}
                      onClick={() => moveRule(idx, 1)}
                      title={t('下移')}
                    >
                      <ArrowDown className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="xs"
                      variant="outline"
                      disabled={diagnosingId === r.id}
                      onClick={() => diagnose(r.id)}
                      title={t('从入口节点探测到目标端口的连通性与延迟')}
                    >
                      <Activity className="h-3.5 w-3.5" />
                      <span>{diagnosingId === r.id ? t('诊断中') : t('诊断')}</span>
                    </Button>
                    <Button
                      size="xs"
                      variant="ghost"
                      onClick={async () => {
                        const entryNode = nodes.find((n) => n.node.id === r.node_id)?.node;
                        const addr = `${entryNode?.public_host || r.node_id}:${r.listen_port}`;
                        if (await copyText(addr)) {
                          toast.success(t('已复制入口地址 {addr}', { addr }));
                        }
                      }}
                      title={t('复制入口连接地址')}
                    >
                      <Copy className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="xs"
                      variant="ghost"
                      onClick={() => {
                        setForm({
                          id: r.id,
                          name: r.name,
                          tunnel_id: r.tunnel_id || '',
                          node_id: r.node_id,
                          engine: r.engine,
                          protocol: r.protocol,
                          listen_port: r.listen_port,
                          target_host: r.target_host,
                          target_port: r.target_port,
                          target_inbound_id: r.target_inbound_id || '',
                          tunnel_mode: r.tunnel_mode || 'direct',
                          sni: r.tunnel_opts?.sni || '',
                          ws_path: r.tunnel_opts?.ws_path || '/tunnel',
                          cert_id: r.tunnel_opts?.cert_id || '',
                          proxy_protocol: Boolean(r.tunnel_opts?.proxy_protocol),
                          insecure_skip_verify: Boolean(
                            r.tunnel_opts?.insecure_skip_verify
                          ),
                        });
                        setShowModal(true);
                      }}
                    >
                      <Pencil className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="xs"
                      variant="ghost"
                      className="text-default-400 hover:text-danger hover:bg-danger/10"
                      onClick={async () => {
                        await apiFetch(`/forwards/${r.id}`, {
                          method: 'DELETE',
                        });
                        toast.success(t('规则已删除'));
                        load();
                      }}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </>
                }
              />
            );
          })}
        </ListGroup>
      )}

      <PaginationBar
        page={page}
        pageSize={pageSize}
        total={total}
        onPageChange={setPage}
        onPageSizeChange={(ps) => {
          setPageSize(ps);
          setPage(1);
        }}
      />
        </>
      )}

      <Modal
        open={showTunnelModal}
        onClose={() => setShowTunnelModal(false)}
        title={tunnelForm.id ? t('编辑转发隧道') : t('新建转发隧道')}
        maxWidth="max-w-2xl"
        onSubmit={submitTunnel}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowTunnelModal(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('保存隧道')}</Button>
          </>
        }
      >
        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('隧道名称')}
            placeholder={t('深港 IEPL 加密隧道')}
            value={tunnelForm.name}
            onChange={(e) =>
              setTunnelForm({ ...tunnelForm, name: e.target.value })
            }
            required
          />
          <Select
            label={t('隧道类型')}
            value={tunnelForm.tunnel_type}
            onChange={(e) =>
              setTunnelForm({ ...tunnelForm, tunnel_type: e.target.value })
            }
          >
            <option value="tunnel_forward">
              {t('加密隧道转发（入口 → 出口自动配对）')}
            </option>
            <option value="port_forward">{t('端口直转（单节点直接转发）')}</option>
          </Select>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div className="space-y-1.5 rounded-lg border border-divider/70 bg-default-50/40 p-3">
            <div className="text-xs font-medium text-default-600">
              {t('入口节点（可多选）')}
            </div>
            <div className="max-h-36 space-y-1 overflow-y-auto">
              {nodes.map((item) => {
                const nid = item.node.id;
                const checked = tunnelForm.entry_node_ids.includes(nid);
                return (
                  <label
                    key={nid}
                    className="flex items-center gap-2 text-xs text-foreground cursor-pointer"
                  >
                    <input
                      type="checkbox"
                      checked={checked}
                      onChange={(e) => {
                        const next = e.target.checked
                          ? [...tunnelForm.entry_node_ids, nid]
                          : tunnelForm.entry_node_ids.filter((x) => x !== nid);
                        setTunnelForm({ ...tunnelForm, entry_node_ids: next });
                      }}
                    />
                    <span>
                      {item.node.flag_emoji} {item.node.name}
                    </span>
                  </label>
                );
              })}
            </div>
          </div>

          {tunnelForm.tunnel_type === 'tunnel_forward' && (
            <div className="space-y-1.5 rounded-lg border border-divider/70 bg-default-50/40 p-3">
              <div className="text-xs font-medium text-default-600">
                {t('出口节点（多选时自动优先在线节点）')}
              </div>
              <div className="max-h-36 space-y-1 overflow-y-auto">
                {nodes.map((item) => {
                  const nid = item.node.id;
                  const checked = tunnelForm.exit_node_ids.includes(nid);
                  return (
                    <label
                      key={nid}
                      className="flex items-center gap-2 text-xs text-foreground cursor-pointer"
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={(e) => {
                          const next = e.target.checked
                            ? [...tunnelForm.exit_node_ids, nid]
                            : tunnelForm.exit_node_ids.filter((x) => x !== nid);
                          setTunnelForm({ ...tunnelForm, exit_node_ids: next });
                        }}
                      />
                      <span>
                        {item.node.flag_emoji} {item.node.name}
                      </span>
                    </label>
                  );
                })}
              </div>
            </div>
          )}
        </div>

        <div className="grid grid-cols-3 gap-3">
          {tunnelForm.tunnel_type === 'tunnel_forward' ? (
            <Select
              label={t('加密协议')}
              value={tunnelForm.protocol}
              onChange={(e) =>
                setTunnelForm({ ...tunnelForm, protocol: e.target.value })
              }
            >
              <option value="tls">TLS</option>
              <option value="wss">WSS (WebSocket + TLS)</option>
              <option value="ws">WS (WebSocket)</option>
              <option value="mtls">mTLS</option>
            </Select>
          ) : (
            <Select
              label={t('转发引擎')}
              value={tunnelForm.engine}
              onChange={(e) =>
                setTunnelForm({ ...tunnelForm, engine: e.target.value })
              }
            >
              <option value="userspace">{t('Userspace (免 root)')}</option>
              <option value="nftables">{t('nftables (内核态)')}</option>
            </Select>
          )}
          <Input
            label={t('流量倍率')}
            type="number"
            step="0.1"
            min={0}
            value={tunnelForm.traffic_multiplier}
            onChange={(e) =>
              setTunnelForm({
                ...tunnelForm,
                traffic_multiplier: Number(e.target.value),
              })
            }
          />
          <Select
            label={t('计费方向')}
            value={tunnelForm.billing_mode}
            onChange={(e) =>
              setTunnelForm({ ...tunnelForm, billing_mode: e.target.value })
            }
          >
            <option value="both">{t('双向（上行 + 下行）')}</option>
            <option value="down_only">{t('单向（仅计下行）')}</option>
            <option value="up_only">{t('单向（仅计上行）')}</option>
          </Select>
        </div>

        <div className="grid grid-cols-3 gap-3">
          <Input
            label={t('允许起始端口')}
            type="number"
            min={1024}
            max={65535}
            value={tunnelForm.port_range_start}
            onChange={(e) =>
              setTunnelForm({
                ...tunnelForm,
                port_range_start: Number(e.target.value),
              })
            }
          />
          <Input
            label={t('允许结束端口')}
            type="number"
            min={1024}
            max={65535}
            value={tunnelForm.port_range_end}
            onChange={(e) =>
              setTunnelForm({
                ...tunnelForm,
                port_range_end: Number(e.target.value),
              })
            }
          />
          <Input
            label={t('禁用端口黑名单')}
            placeholder="22,80,443,3306,6379"
            value={tunnelForm.blocked_ports_text}
            onChange={(e) =>
              setTunnelForm({
                ...tunnelForm,
                blocked_ports_text: e.target.value,
              })
            }
          />
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <Input
            label={t('默认规则限速 (Mbps, 0=不限)')}
            type="number"
            min={0}
            value={tunnelForm.default_speed_limit_mbps}
            onChange={(e) =>
              setTunnelForm({
                ...tunnelForm,
                default_speed_limit_mbps: Number(e.target.value),
              })
            }
          />
          <div className="space-y-2 rounded-lg border border-divider/70 bg-default-50/40 p-2.5">
            <Switch
              label={t('对全部车友开放')}
              checked={tunnelForm.is_public}
              onCheckedChange={(v) =>
                setTunnelForm({ ...tunnelForm, is_public: v })
              }
            />
            {!tunnelForm.is_public && (
              members.length === 0 ? (
                <div className="text-[11px] text-default-400">
                  {t('暂无车友（未勾选时仅管理员可用）')}
                </div>
              ) : (
                <div className="flex max-h-24 flex-wrap gap-x-3 gap-y-1 overflow-y-auto pt-1 border-t border-divider/60">
                  {members.map((u) => {
                    const checked = tunnelForm.allowed_user_ids.includes(u.id);
                    return (
                      <label
                        key={u.id}
                        className="inline-flex items-center gap-1.5 text-xs text-foreground cursor-pointer"
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={(e) => {
                            const next = e.target.checked
                              ? [...tunnelForm.allowed_user_ids, u.id]
                              : tunnelForm.allowed_user_ids.filter(
                                  (id) => id !== u.id
                                );
                            setTunnelForm({
                              ...tunnelForm,
                              allowed_user_ids: next,
                            });
                          }}
                        />
                        <span>{u.username}</span>
                      </label>
                    );
                  })}
                </div>
              )
            )}
          </div>
        </div>

        {tunnelForm.tunnel_type === 'tunnel_forward' && (
          <div className="grid grid-cols-3 gap-3 rounded-lg border border-divider/70 bg-default-50/40 p-3">
            <Select
              label={t('出口 TLS 证书（可选）')}
              value={tunnelForm.cert_id}
              onChange={(e) =>
                setTunnelForm({ ...tunnelForm, cert_id: e.target.value })
              }
            >
              <option value="">{t('自动自签证书')}</option>
              {certs.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.domain}
                </option>
              ))}
            </Select>
            <Input
              label="SNI"
              placeholder={t('留空默认出口域名')}
              value={tunnelForm.sni}
              onChange={(e) =>
                setTunnelForm({ ...tunnelForm, sni: e.target.value })
              }
            />
            <Input
              label="WS Path"
              placeholder="/tunnel"
              value={tunnelForm.ws_path}
              onChange={(e) =>
                setTunnelForm({ ...tunnelForm, ws_path: e.target.value })
              }
            />
          </div>
        )}

        <div className="flex flex-wrap items-center gap-6">
          <Switch
            label={t('透传 Proxy Protocol v1')}
            checked={tunnelForm.proxy_protocol}
            onCheckedChange={(v) =>
              setTunnelForm({ ...tunnelForm, proxy_protocol: v })
            }
          />
          {tunnelForm.tunnel_type === 'tunnel_forward' && (
            <Switch
              label={t('跳过出口自签证书校验')}
              checked={tunnelForm.insecure_skip_verify}
              onCheckedChange={(v) =>
                setTunnelForm({ ...tunnelForm, insecure_skip_verify: v })
              }
            />
          )}
          <Switch
            label={t('启用该隧道')}
            checked={tunnelForm.enabled}
            onCheckedChange={(v) =>
              setTunnelForm({ ...tunnelForm, enabled: v })
            }
          />
        </div>
      </Modal>

      <Modal
        open={showModal}
        onClose={() => setShowModal(false)}
        title={form.id ? t('编辑端口转发规则') : t('新增端口转发规则')}
        maxWidth="max-w-2xl"
        onSubmit={submit}
        bodyClassName="space-y-4"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowModal(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('保存并下发')}</Button>
          </>
        }
      >
        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('规则名称')}
            placeholder={t('广移入口 -> HK-01')}
            value={form.name}
            onChange={(e) => setForm({ ...form, name: e.target.value })}
            required
          />
          <Select
            label={t('绑定隧道（推荐，自动配对两端）')}
            value={form.tunnel_id}
            onChange={(e) => {
              const tid = e.target.value;
              const tun = tunnels.find((x) => x.id === tid);
              setForm({
                ...form,
                tunnel_id: tid,
                node_id: tun?.entry_node_ids?.[0] || form.node_id,
              });
            }}
          >
            <option value="">{t('不使用隧道（手动配置单节点）')}</option>
            {tunnels.map((tun) => (
              <option key={tun.id} value={tun.id}>
                {tun.name} (
                {tun.tunnel_type === 'tunnel_forward'
                  ? String(tun.protocol || 'tls').toUpperCase()
                  : t('直连')}
                · {tun.traffic_multiplier}x)
              </option>
            ))}
          </Select>
        </div>

        {!form.tunnel_id && (
          <>
            <div className="grid grid-cols-3 gap-3">
              <Select
                label={t('执行节点')}
                value={form.node_id}
                onChange={(e) => setForm({ ...form, node_id: e.target.value })}
                required
              >
                <option value="">{t('-- 选择 --')}</option>
                {nodes.map((n) => (
                  <option key={n.node.id} value={n.node.id}>
                    {n.node.name}
                  </option>
                ))}
              </Select>
              <Select
                label={t('转发引擎')}
                value={form.engine}
                onChange={(e) => setForm({ ...form, engine: e.target.value })}
              >
                <option value="userspace">{t('Userspace (免 root)')}</option>
                <option value="nftables">{t('nftables (需 CAP_NET_ADMIN)')}</option>
              </Select>
              <Select
                label={t('隧道 / 转发模式')}
                value={form.tunnel_mode}
                onChange={(e) =>
                  setForm({ ...form, tunnel_mode: e.target.value })
                }
              >
                <option value="direct">{t('直连转发 (Direct TCP/UDP)')}</option>
                <option value="tls_client">{t('入口加密封装 → TLS (tls_client)')}</option>
                <option value="tls_server">{t('落地 TLS 解密 → 明文 (tls_server)')}</option>
                <option value="ws_client">{t('入口加密封装 → WS (ws_client)')}</option>
                <option value="ws_server">{t('落地 WS 解密 → 明文 (ws_server)')}</option>
                <option value="wss_client">{t('入口加密封装 → WSS (wss_client)')}</option>
                <option value="wss_server">{t('落地 WSS 解密 → 明文 (wss_server)')}</option>
              </Select>
            </div>
          </>
        )}

        <div className="grid grid-cols-4 gap-3">
          <Select
            label={t('协议')}
            value={form.protocol}
            onChange={(e) => setForm({ ...form, protocol: e.target.value })}
          >
            <option value="tcp+udp">TCP + UDP</option>
            <option value="tcp">TCP</option>
            <option value="udp">UDP</option>
          </Select>
          <Input
            label={t('监听端口 (0=自动分配)')}
            type="number"
            min={0}
            max={65535}
            value={form.listen_port}
            onChange={(e) =>
              setForm({ ...form, listen_port: Number(e.target.value) })
            }
          />
          <Input
            label={t('目标地址')}
            value={form.target_host}
            onChange={(e) => setForm({ ...form, target_host: e.target.value })}
            required
          />
          <Input
            label={t('目标端口')}
            type="number"
            value={form.target_port}
            onChange={(e) =>
              setForm({ ...form, target_port: Number(e.target.value) })
            }
            required
          />
        </div>

        {!form.tunnel_id && form.tunnel_mode !== 'direct' && (
          <div className="space-y-3 rounded-lg border border-divider/70 bg-default-50/40 p-3">
            <div className="grid grid-cols-3 gap-3">
              <Input
                label="SNI / Host"
                placeholder="tunnel.example.com"
                value={form.sni}
                onChange={(e) => setForm({ ...form, sni: e.target.value })}
              />
              <Input
                label="WebSocket Path"
                placeholder="/tunnel"
                value={form.ws_path}
                onChange={(e) => setForm({ ...form, ws_path: e.target.value })}
              />
              <Select
                label={t('服务端证书 (tls/wss_server)')}
                value={form.cert_id}
                onChange={(e) => setForm({ ...form, cert_id: e.target.value })}
              >
                <option value="">{t('无需证书')}</option>
                {certs.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.domain}
                  </option>
                ))}
              </Select>
            </div>
            <div className="flex flex-wrap items-center gap-6">
              <Switch
                size="sm"
                checked={form.insecure_skip_verify}
                onCheckedChange={(v) =>
                  setForm({ ...form, insecure_skip_verify: v })
                }
                label={t('客户端跳过证书校验 (自签证书开启)')}
              />
            </div>
          </div>
        )}

        <div className="flex items-center justify-between gap-4">
          <div className="flex-1">
            <Select
              label={t('关联落地入站（可选，自动生成中转订阅节点）')}
              value={form.target_inbound_id}
              onChange={(e) => {
                const inb = inbounds.find((i) => i.id === e.target.value);
                const targetNode = inb
                  ? nodes.find((n) => n.node.id === inb.node_id)?.node
                  : null;
                setForm({
                  ...form,
                  target_inbound_id: e.target.value,
                  target_host: form.target_host.trim()
                    ? form.target_host
                    : targetNode?.public_host || '',
                  target_port: inb?.listen_port || form.target_port,
                });
              }}
            >
              <option value="">{t('不关联（纯端口转发）')}</option>
              {inbounds.map((i) => (
                <option key={i.id} value={i.id}>
                  {nodeName(i.node_id)} / {i.tag} ({i.listen_port})
                </option>
              ))}
            </Select>
          </div>
          <div className="pt-5">
            <Switch
              size="sm"
              checked={form.proxy_protocol}
              onCheckedChange={(v) => setForm({ ...form, proxy_protocol: v })}
              label={t('Proxy Protocol v1 透传 IP')}
            />
          </div>
        </div>
      </Modal>

      <Modal
        open={showBatch}
        onClose={() => setShowBatch(false)}
        title={t('批量导入转发规则 JSON')}
        maxWidth="max-w-xl"
        onSubmit={submitBatchImport}
        bodyClassName="space-y-3"
        footer={
          <>
            <Button
              type="button"
              variant="ghost"
              onClick={() => setShowBatch(false)}
            >
              {t('取消')}
            </Button>
            <Button type="submit">{t('导入并下发')}</Button>
          </>
        }
      >
        <Textarea
          label={t('JSON 数组（可先点导出参考格式）')}
          rows={12}
          value={batchText}
          onChange={(e) => setBatchText(e.target.value)}
        />
      </Modal>
    </PageShell>
  );
}
