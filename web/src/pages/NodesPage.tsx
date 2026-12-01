import React, { useEffect, useState } from 'react';
import {
  Plus,
  RefreshCw,
  Terminal,
  Trash2,
  Cpu,
  HardDrive,
  KeyRound,
  Pencil,
  RotateCw,
  ArrowUpCircle,
  FileText,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
import { copyText, formatBytes, formatTime } from '../lib/format';
import { Badge, Button, Card, Drawer, Input, Modal, Select } from '../components/ui/primitives';

export function NodesPage() {
  const [items, setItems] = useState<any[]>([]);
  const [showAdd, setShowAdd] = useState(false);
  const [editNode, setEditNode] = useState<any>(null);
  const [selected, setSelected] = useState<any>(null);
  const [installCmd, setInstallCmd] = useState('');
  const [logKernel, setLogKernel] = useState('sing-box');
  const [logText, setLogText] = useState('');
  const [opBusy, setOpBusy] = useState(false);

  const [form, setForm] = useState({
    name: '',
    region_code: 'HK',
    flag_emoji: '🇭🇰',
    public_host: '',
    probe_token: '',
    tags: 'direct',
    billing_cycle: 'monthly',
    price_cents: 500,
    currency: 'USD',
  });

  async function load() {
    const res = await apiFetch<{ items: any[] }>('/nodes');
    setItems(res.items || []);
    if (selected) {
      const updated = (res.items || []).find((x) => x.node.id === selected.node.id);
      if (updated) setSelected(updated);
    }
  }

  useEffect(() => {
    load();
  }, []);

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    const res = await apiFetch('/nodes', {
      method: 'POST',
      body: JSON.stringify({
        ...form,
        probe_token: form.probe_token || null,
        tags: form.tags
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
      }),
    });
    setInstallCmd(res.install_command || '');
    setShowAdd(false);
    await load();
  }

  async function handleUpdate(e: React.FormEvent) {
    e.preventDefault();
    if (!editNode) return;
    await apiFetch(`/nodes/${editNode.id}`, {
      method: 'PUT',
      body: JSON.stringify({
        name: editNode.name,
        region_code: editNode.region_code,
        flag_emoji: editNode.flag_emoji,
        public_host: editNode.public_host,
        probe_node_id: editNode.probe_node_id || null,
        tags: String(editNode.tagsStr || '')
          .split(',')
          .map((s: string) => s.trim())
          .filter(Boolean),
        billing_cycle: editNode.billing_cycle || 'monthly',
        price_cents: Number(editNode.price_cents || 0),
        currency: editNode.currency || 'USD',
      }),
    });
    setEditNode(null);
    await load();
  }

  async function handleSync(id: string) {
    await apiFetch(`/nodes/${id}/sync`, { method: 'POST' });
    await load();
  }

  async function handleDelete(id: string) {
    if (!confirm('确认删除该节点及其下的入站/转发配置？')) return;
    await apiFetch(`/nodes/${id}`, { method: 'DELETE' });
    setSelected(null);
    await load();
  }

  async function handleRotateToken(id: string) {
    const res = await apiFetch<{ agent_token: string }>(`/nodes/${id}/rotate-token`, {
      method: 'POST',
    });
    setInstallCmd(`新的 Agent Token（仅显示一次）：${res.agent_token}`);
  }

  async function toggleKernel(nodeId: string, k: any) {
    await apiFetch(`/nodes/${nodeId}/kernels`, {
      method: 'PUT',
      body: JSON.stringify({
        kernel_type: k.kernel_type,
        desired_version: k.desired_version,
        enabled: !k.enabled,
      }),
    });
    await load();
  }

  async function runNodeOp(nodeId: string, op: string, params: Record<string, any> = {}) {
    setOpBusy(true);
    try {
      const res = await apiFetch<{ ok: boolean; output: string }>(`/nodes/${nodeId}/op`, {
        method: 'POST',
        body: JSON.stringify({ op, params }),
      });
      if (op === 'fetch_logs') {
        setLogText(res.output || '(empty log)');
      } else {
        setLogText(`[${op}] ${res.ok ? 'OK' : 'ERR'}: ${res.output}`);
        await load();
      }
    } catch (e: any) {
      setLogText(`操作失败: ${e.message}`);
    } finally {
      setOpBusy(false);
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight">节点与探针中心</h1>
          <p className="text-xs text-zinc-400">
            单一非 root Rust Agent 同时承担系统探针、多内核托管与流量转发
          </p>
        </div>
        <div className="flex gap-2">
          <Button variant="secondary" size="sm" onClick={load}>
            <RefreshCw className="h-3.5 w-3.5" /> 刷新
          </Button>
          <Button size="sm" onClick={() => setShowAdd(true)}>
            <Plus className="h-4 w-4" /> 添加节点
          </Button>
        </div>
      </div>

      {installCmd && (
        <Card className="border-indigo-500/40 bg-indigo-950/20">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2 text-sm font-medium text-indigo-300">
              <Terminal className="h-4 w-4" /> 节点安装指令 / 凭证（请妥善保存，仅展示一次）
            </div>
            <div className="flex gap-2">
              <Button size="sm" onClick={() => copyText(installCmd)}>复制指令</Button>
              <Button size="sm" variant="ghost" onClick={() => setInstallCmd('')}>关闭</Button>
            </div>
          </div>
          <pre className="mt-3 overflow-x-auto rounded-lg bg-zinc-950 p-3 text-xs text-emerald-400">
            {installCmd}
          </pre>
        </Card>
      )}

      <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
        {items.map((item) => {
          const n = item.node;
          const sys = item.live?.system_metrics;
          const memPct = sys?.mem_total_bytes
            ? Math.round((sys.mem_used_bytes / sys.mem_total_bytes) * 100)
            : 0;
          const ipTotal = Object.values(item.live?.active_ips || {}).reduce(
            (acc: number, v: any) => acc + Number(v || 0),
            0
          );
          return (
            <Card
              key={n.id}
              className="flex flex-col justify-between transition hover:border-indigo-500/40"
            >
              <div>
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <div className="flex items-center gap-2 font-semibold">
                      <span>{n.flag_emoji || '🌐'}</span>
                      <span>{n.name}</span>
                    </div>
                    <div className="mt-0.5 text-xs text-zinc-400">{n.public_host}</div>
                  </div>
                  <div className="flex items-center gap-1">
                    {ipTotal > 0 && <Badge tone="indigo">{ipTotal} IP 在线</Badge>}
                    <Badge tone={n.status === 'online' ? 'emerald' : n.status === 'offline' ? 'rose' : 'amber'}>
                      {n.status}
                    </Badge>
                  </div>
                </div>

                <div className="mt-4 grid grid-cols-2 gap-2 text-xs text-zinc-400">
                  <div className="flex items-center gap-1.5 rounded-lg bg-zinc-950/60 px-2.5 py-2">
                    <Cpu className="h-3.5 w-3.5 text-indigo-400" />
                    <span>CPU {sys ? `${sys.cpu_percent.toFixed(1)}%` : '--'}</span>
                  </div>
                  <div className="flex items-center gap-1.5 rounded-lg bg-zinc-950/60 px-2.5 py-2">
                    <HardDrive className="h-3.5 w-3.5 text-sky-400" />
                    <span>内存 {sys ? `${memPct}%` : '--'}</span>
                  </div>
                </div>

                <div className="mt-3 flex flex-wrap gap-1.5">
                  {n.tags.map((t: string) => (
                    <Badge key={t} tone="zinc">#{t}</Badge>
                  ))}
                  {item.kernels
                    .filter((k: any) => k.enabled)
                    .map((k: any) => (
                      <Badge key={k.kernel_type} tone={k.running_status === 'running' ? 'emerald' : 'indigo'}>
                        {k.kernel_type} {k.active_version || k.desired_version}
                      </Badge>
                    ))}
                </div>

                {n.last_error && (
                  <div className="mt-3 rounded-lg bg-rose-500/10 px-2.5 py-1.5 text-[11px] text-rose-400">
                    {n.last_error}
                  </div>
                )}
              </div>

              <div className="mt-4 flex items-center justify-between border-t border-zinc-800 pt-3">
                <span className="text-[11px] text-zinc-500">
                  {n.price_cents > 0 ? `${n.currency} ${(n.price_cents / 100).toFixed(2)}/${n.billing_cycle}` : '自用节点'}
                </span>
                <div className="flex gap-1">
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() =>
                      setEditNode({ ...n, tagsStr: (n.tags || []).join(', ') })
                    }
                    title="编辑节点"
                  >
                    <Pencil className="h-3.5 w-3.5" />
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => handleSync(n.id)}>
                    同步
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => {
                      setLogText('');
                      setSelected(item);
                    }}
                  >
                    详情
                  </Button>
                </div>
              </div>
            </Card>
          );
        })}
        {items.length === 0 && (
          <Card className="col-span-full py-12 text-center text-sm text-zinc-500">
            暂无节点，点击右上角「添加节点」生成非 root 安装指令。
          </Card>
        )}
      </div>

      <Modal open={showAdd} onClose={() => setShowAdd(false)} title="添加新节点">
        <form onSubmit={handleCreate} className="space-y-4">
          <div className="grid grid-cols-2 gap-3">
            <Input
              label="节点名称"
              placeholder="HK-BGP-01"
              value={form.name}
              onChange={(e) => setForm({ ...form, name: e.target.value })}
              required
            />
            <Input
              label="对外连接域名/IP"
              placeholder="hk1.example.com"
              value={form.public_host}
              onChange={(e) => setForm({ ...form, public_host: e.target.value })}
              required
            />
          </div>
          <div className="grid grid-cols-3 gap-3">
            <Input
              label="地区代码"
              value={form.region_code}
              onChange={(e) => setForm({ ...form, region_code: e.target.value })}
            />
            <Input
              label="旗帜 Emoji"
              value={form.flag_emoji}
              onChange={(e) => setForm({ ...form, flag_emoji: e.target.value })}
            />
            <Input
              label="月费用 (分)"
              type="number"
              value={form.price_cents}
              onChange={(e) => setForm({ ...form, price_cents: Number(e.target.value) })}
            />
          </div>
          <Input
            label="分组标签（逗号分隔，用于套餐权限过滤）"
            value={form.tags}
            onChange={(e) => setForm({ ...form, tags: e.target.value })}
          />
          <Input
            label="monitor-probe Token（可选；若已在设置页配好 monitor 密码则自动创建）"
            value={form.probe_token}
            onChange={(e) => setForm({ ...form, probe_token: e.target.value })}
            placeholder="留空则自动注册或仅运行主控探针"
          />
          <div className="flex justify-end gap-2 pt-2">
            <Button type="button" variant="ghost" onClick={() => setShowAdd(false)}>取消</Button>
            <Button type="submit">创建并生成安装脚本</Button>
          </div>
        </form>
      </Modal>

      <Modal open={!!editNode} onClose={() => setEditNode(null)} title="编辑节点信息">
        {editNode && (
          <form onSubmit={handleUpdate} className="space-y-4">
            <div className="grid grid-cols-2 gap-3">
              <Input
                label="节点名称"
                value={editNode.name}
                onChange={(e) => setEditNode({ ...editNode, name: e.target.value })}
                required
              />
              <Input
                label="对外域名/IP"
                value={editNode.public_host}
                onChange={(e) => setEditNode({ ...editNode, public_host: e.target.value })}
                required
              />
            </div>
            <div className="grid grid-cols-3 gap-3">
              <Input
                label="地区代码"
                value={editNode.region_code}
                onChange={(e) => setEditNode({ ...editNode, region_code: e.target.value })}
              />
              <Input
                label="旗帜 Emoji"
                value={editNode.flag_emoji}
                onChange={(e) => setEditNode({ ...editNode, flag_emoji: e.target.value })}
              />
              <Input
                label="月费用 (分)"
                type="number"
                value={editNode.price_cents}
                onChange={(e) => setEditNode({ ...editNode, price_cents: Number(e.target.value) })}
              />
            </div>
            <Input
              label="分组标签（逗号分隔）"
              value={editNode.tagsStr}
              onChange={(e) => setEditNode({ ...editNode, tagsStr: e.target.value })}
            />
            <div className="flex justify-end gap-2">
              <Button type="button" variant="ghost" onClick={() => setEditNode(null)}>取消</Button>
              <Button type="submit">保存修改</Button>
            </div>
          </form>
        )}
      </Modal>

      <Drawer
        open={!!selected}
        onClose={() => setSelected(null)}
        title={selected ? `节点管理 · ${selected.node.name}` : ''}
      >
        {selected && (
          <div className="space-y-6">
            <div className="grid grid-cols-2 gap-3 text-xs">
              <div className="rounded-lg border border-zinc-800 p-3">
                <div className="text-zinc-400">Agent 版本 / 架构</div>
                <div className="mt-1 font-medium">
                  {selected.node.agent_version || '未连接'} · {selected.live?.arch || 'linux'}
                </div>
              </div>
              <div className="rounded-lg border border-zinc-800 p-3">
                <div className="text-zinc-400">最近心跳</div>
                <div className="mt-1 font-medium">{formatTime(selected.node.last_seen_at)}</div>
              </div>
              <div className="rounded-lg border border-zinc-800 p-3">
                <div className="text-zinc-400">已应用配置版本</div>
                <div className="mt-1 truncate font-mono">{selected.node.applied_revision || '--'}</div>
              </div>
              <div className="rounded-lg border border-zinc-800 p-3">
                <div className="text-zinc-400">内存 / 磁盘</div>
                <div className="mt-1 font-medium">
                  {selected.live?.system_metrics
                    ? `${formatBytes(selected.live.system_metrics.mem_used_bytes)} / ${formatBytes(selected.live.system_metrics.mem_total_bytes)}`
                    : '--'}
                </div>
              </div>
            </div>

            {selected.live?.active_ip_lists && Object.keys(selected.live.active_ip_lists).length > 0 && (
              <div>
                <h4 className="mb-2 text-sm font-semibold">实时活跃客户端 IP</h4>
                <div className="space-y-1.5 rounded-lg border border-zinc-800 p-3 text-xs">
                  {Object.entries(selected.live.active_ip_lists).map(([utag, ips]: [string, any]) => (
                    <div key={utag} className="flex items-center justify-between gap-2">
                      <span className="font-mono text-indigo-300">{utag}</span>
                      <span className="text-zinc-400">{Array.isArray(ips) ? ips.join(', ') : ''}</span>
                    </div>
                  ))}
                </div>
              </div>
            )}

            <div>
              <h4 className="mb-2 text-sm font-semibold">托管代理内核</h4>
              <div className="space-y-2">
                {selected.kernels.map((k: any) => (
                  <div
                    key={k.kernel_type}
                    className="flex items-center justify-between rounded-lg border border-zinc-800 px-3 py-2.5 text-sm"
                  >
                    <div>
                      <span className="font-medium">{k.kernel_type}</span>
                      <span className="ml-2 text-xs text-zinc-400">目标 v{k.desired_version}</span>
                    </div>
                    <div className="flex items-center gap-2">
                      <Badge tone={k.running_status === 'running' ? 'emerald' : 'zinc'}>
                        {k.running_status}
                      </Badge>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={opBusy}
                        onClick={() => runNodeOp(selected.node.id, 'restart_kernel', { kernel: k.kernel_type })}
                        title="重启该内核"
                      >
                        <RotateCw className="h-3.5 w-3.5" />
                      </Button>
                      <Button
                        size="sm"
                        variant="secondary"
                        onClick={() => toggleKernel(selected.node.id, k)}
                      >
                        {k.enabled ? '停用' : '启用'}
                      </Button>
                    </div>
                  </div>
                ))}
              </div>
            </div>

            <div className="space-y-2">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h4 className="text-sm font-semibold">远程日志与运维</h4>
                <div className="flex items-center gap-2">
                  <Select
                    value={logKernel}
                    onChange={(e) => setLogKernel(e.target.value)}
                    className="py-1 text-xs"
                  >
                    <option value="sing-box">sing-box</option>
                    <option value="xray">xray</option>
                    <option value="snell">snell</option>
                  </Select>
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={opBusy}
                    onClick={() =>
                      runNodeOp(selected.node.id, 'fetch_logs', { kernel: logKernel, lines: 120 })
                    }
                  >
                    <FileText className="h-3.5 w-3.5" /> 拉取日志
                  </Button>
                </div>
              </div>
              {logText && (
                <pre className="max-h-56 overflow-auto rounded-lg bg-zinc-950 p-3 font-mono text-[11px] text-zinc-300">
                  {logText}
                </pre>
              )}
            </div>

            <div className="flex flex-wrap justify-between gap-2 border-t border-zinc-800 pt-4">
              <div className="flex gap-2">
                <Button size="sm" variant="secondary" onClick={() => handleRotateToken(selected.node.id)}>
                  <KeyRound className="h-3.5 w-3.5" /> 轮换 Token
                </Button>
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={opBusy}
                  onClick={() => {
                    if (confirm('确认通知该节点在线升级并重启 Agent 进程？')) {
                      runNodeOp(selected.node.id, 'upgrade_agent', {});
                    }
                  }}
                >
                  <ArrowUpCircle className="h-3.5 w-3.5" /> 在线升级 Agent
                </Button>
              </div>
              <Button size="sm" variant="danger" onClick={() => handleDelete(selected.node.id)}>
                <Trash2 className="h-3.5 w-3.5" /> 删除节点
              </Button>
            </div>
          </div>
        )}
      </Drawer>
    </div>
  );
}
