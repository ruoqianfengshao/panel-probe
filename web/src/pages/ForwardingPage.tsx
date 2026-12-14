import React, { useEffect, useMemo, useState } from 'react';
import {
  Activity,
  ArrowDown,
  ArrowRight,
  ArrowUp,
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
  BentoCard,
  EmptyHint,
  ListGroup,
  ListRow,
  PageHeader,
  PageShell,
  PageToolbar,
  PaginationBar,
} from '../components/page-kit';

export function ForwardingPage() {
  const { t } = useI18n();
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
    node_id: '',
    engine: 'userspace',
    protocol: 'tcp+udp',
    listen_port: 20001,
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
    const [fRes, nRes, iRes, cRes] = await Promise.all([
      apiFetch<{ items: any[]; total?: number }>(`/forwards?${qs.toString()}`),
      apiFetch<{ items: any[] }>('/nodes'),
      apiFetch<{ items: any[] }>('/inbounds'),
      apiFetch<{ items: any[] }>('/certificates').catch(() => ({ items: [] })),
    ]);
    setRules(fRes.items || []);
    setTotal(fRes.total ?? (fRes.items || []).length);
    setNodes(nRes.items || []);
    setInbounds(iRes.items || []);
    setCerts(cRes.items || []);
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
          node_id: form.node_id,
          engine: form.engine,
          protocol: form.protocol,
          listen_port: Number(form.listen_port),
          target_host: form.target_host,
          target_port: Number(form.target_port),
          target_inbound_id: form.target_inbound_id || null,
          tunnel_mode: form.tunnel_mode,
          tunnel_opts: {
            mode: form.tunnel_mode,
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
              setForm({
                id: '',
                name: '',
                node_id: nodes[0]?.node.id || '',
                engine: 'userspace',
                protocol: 'tcp+udp',
                listen_port: 20001,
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

      {filtered.length > 0 && (
        <BentoCard
          title={
            <span className="inline-flex items-center gap-1.5">
              <GitBranch className="h-3.5 w-3.5 text-default-500" />
              <span>{t('链路拓扑视图')}</span>
            </span>
          }
          subtitle={t('入口节点 → 隧道传输模式 → 目标落地')}
          contentClassName="p-0"
        >
          <div className="divide-y divide-divider/60">
            {filtered.map((r) => {
              const targetInb = inboundById(r.target_inbound_id);
              const landingNode = targetInb
                ? nodeName(targetInb.node_id)
                : null;
              return (
                <div
                  key={`topo-${r.id}`}
                  className="flex flex-wrap items-center gap-2 px-4 py-3 text-xs"
                >
                  <Chip color="success" variant="flat" size="sm">
                    {t('入口 {node}:{port}', { node: nodeName(r.node_id), port: r.listen_port })}
                  </Chip>
                  <ArrowRight className="h-3.5 w-3.5 text-default-400" />
                  <span className="rounded-md border border-divider bg-background px-2 py-0.5 font-mono text-[11px] text-foreground">
                    {(r.tunnel_mode || 'direct').toUpperCase()} ({r.protocol}) →{' '}
                    {r.target_host}:{r.target_port}
                  </span>
                  {targetInb && (
                    <>
                      <ArrowRight className="h-3.5 w-3.5 text-default-400" />
                      <Chip color="secondary" variant="flat" size="sm">
                        {t('落地 {node} / {tag} ({protocol})', {
                          node: landingNode,
                          tag: targetInb.tag,
                          protocol: targetInb.protocol,
                        })}
                      </Chip>
                    </>
                  )}
                  <span className="ml-auto font-mono text-[11px] tabular-nums text-default-500">
                    ↑ {formatBytes(r.up_bytes)} · ↓ {formatBytes(r.down_bytes)}
                  </span>
                </div>
              );
            })}
          </div>
        </BentoCard>
      )}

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
            return (
              <ListRow
                key={r.id}
                status={r.enabled ? 'success' : 'muted'}
                title={r.name}
                badges={
                  <>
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
                    <span className="font-mono text-foreground/80">
                      {nodeName(r.node_id)}:{r.listen_port} → {r.target_host}:
                      {r.target_port}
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
                      onClick={() => {
                        setForm({
                          id: r.id,
                          name: r.name,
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
            placeholder={t('广移入口 -> HK-01 (WSS)')}
            value={form.name}
            onChange={(e) => setForm({ ...form, name: e.target.value })}
            required
          />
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
            label={t('协议')}
            value={form.protocol}
            onChange={(e) => setForm({ ...form, protocol: e.target.value })}
          >
            <option value="tcp+udp">TCP + UDP</option>
            <option value="tcp">TCP</option>
            <option value="udp">UDP</option>
          </Select>
        </div>

        <div className="grid grid-cols-3 gap-3">
          <Input
            label={t('监听端口')}
            type="number"
            value={form.listen_port}
            onChange={(e) =>
              setForm({ ...form, listen_port: Number(e.target.value) })
            }
            required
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

        {form.tunnel_mode !== 'direct' && (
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
