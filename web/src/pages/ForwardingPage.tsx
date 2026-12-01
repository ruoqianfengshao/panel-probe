import React, { useEffect, useState } from 'react';
import { ArrowRight, GitBranch, Pencil, Plus, Trash2, Zap } from 'lucide-react';
import { apiFetch } from '../lib/api';
import { formatBytes } from '../lib/format';
import { Badge, Button, Card, Input, Modal, Select } from '../components/ui/primitives';

export function ForwardingPage() {
  const [rules, setRules] = useState<any[]>([]);
  const [nodes, setNodes] = useState<any[]>([]);
  const [inbounds, setInbounds] = useState<any[]>([]);
  const [showModal, setShowModal] = useState(false);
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
  });

  async function load() {
    const [fRes, nRes, iRes] = await Promise.all([
      apiFetch<{ items: any[] }>('/forwards'),
      apiFetch<{ items: any[] }>('/nodes'),
      apiFetch<{ items: any[] }>('/inbounds'),
    ]);
    setRules(fRes.items || []);
    setNodes(nRes.items || []);
    setInbounds(iRes.items || []);
  }

  useEffect(() => {
    load();
  }, []);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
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
      }),
    });
    setShowModal(false);
    await load();
  }

  const nodeName = (id: string) => nodes.find((n) => n.node.id === id)?.node.name || id;
  const inboundById = (id?: string | null) => inbounds.find((i) => i.id === id);

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight">流量转发与链路拓扑</h1>
          <p className="text-xs text-zinc-400">
            支持免 root 用户态 Tokio 转发与可选 nftables 内核转发，关联落地入站后自动映射进朋友订阅
          </p>
        </div>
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
            });
            setShowModal(true);
          }}
        >
          <Plus className="h-4 w-4" /> 新增转发规则
        </Button>
      </div>

      {rules.length > 0 && (
        <Card className="space-y-3">
          <div className="flex items-center gap-2 text-sm font-semibold">
            <GitBranch className="h-4 w-4 text-indigo-400" /> 链路拓扑视图（入口机 → 转发目标 → 落地入站）
          </div>
          <div className="space-y-2.5">
            {rules.map((r) => {
              const targetInb = inboundById(r.target_inbound_id);
              const landingNode = targetInb ? nodeName(targetInb.node_id) : null;
              return (
                <div
                  key={`topo-${r.id}`}
                  className="flex flex-wrap items-center gap-2 rounded-xl border border-zinc-800 bg-zinc-950/60 px-4 py-3 text-xs"
                >
                  <div className="rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-1 font-medium text-emerald-300">
                    入口: {nodeName(r.node_id)}:{r.listen_port}
                  </div>
                  <ArrowRight className="h-4 w-4 text-zinc-500" />
                  <div className="rounded-lg border border-sky-500/30 bg-sky-500/10 px-2.5 py-1 font-mono text-sky-300">
                    {r.engine.toUpperCase()} ({r.protocol}) → {r.target_host}:{r.target_port}
                  </div>
                  {targetInb && (
                    <>
                      <ArrowRight className="h-4 w-4 text-zinc-500" />
                      <div className="rounded-lg border border-indigo-500/30 bg-indigo-500/10 px-2.5 py-1 text-indigo-300">
                        落地: {landingNode} / {targetInb.tag} ({targetInb.protocol})
                      </div>
                    </>
                  )}
                  <span className="ml-auto text-[11px] text-zinc-500">
                    ↑{formatBytes(r.up_bytes)} / ↓{formatBytes(r.down_bytes)}
                  </span>
                </div>
              );
            })}
          </div>
        </Card>
      )}

      <div className="grid gap-4 md:grid-cols-2">
        {rules.map((r) => (
          <Card key={r.id} className="space-y-3">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Zap className="h-4 w-4 text-amber-400" />
                <span className="font-semibold">{r.name}</span>
                <Badge tone="indigo">{r.engine}</Badge>
                <Badge tone="zinc">{r.protocol}</Badge>
              </div>
              <div className="flex gap-1">
                <Button
                  size="sm"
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
                    });
                    setShowModal(true);
                  }}
                >
                  <Pencil className="h-3.5 w-3.5" />
                </Button>
                <Button
                  size="sm"
                  variant="danger"
                  onClick={async () => {
                    await apiFetch(`/forwards/${r.id}`, { method: 'DELETE' });
                    load();
                  }}
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </Button>
              </div>
            </div>

            <div className="flex items-center gap-2 rounded-lg bg-zinc-950/70 px-3 py-2 text-xs font-mono">
              <span className="text-emerald-400">{nodeName(r.node_id)}:{r.listen_port}</span>
              <ArrowRight className="h-3.5 w-3.5 text-zinc-500" />
              <span className="text-sky-400">{r.target_host}:{r.target_port}</span>
            </div>

            <div className="flex items-center justify-between text-xs text-zinc-400">
              <span>上行 {formatBytes(r.up_bytes)} · 下行 {formatBytes(r.down_bytes)}</span>
              {r.target_inbound_id && <Badge tone="emerald">已关联订阅映射</Badge>}
            </div>
          </Card>
        ))}
        {rules.length === 0 && (
          <Card className="col-span-full py-12 text-center text-sm text-zinc-500">
            暂无转发规则。你可以直接配中转入口转发到落地节点，订阅工坊会自动生成入口线路。
          </Card>
        )}
      </div>

      <Modal open={showModal} onClose={() => setShowModal(false)} title={form.id ? '编辑端口转发规则' : '新增端口转发规则'}>
        <form onSubmit={submit} className="space-y-4">
          <Input
            label="规则名称"
            placeholder="广移入口 -> HK-01"
            value={form.name}
            onChange={(e) => setForm({ ...form, name: e.target.value })}
            required
          />
          <div className="grid grid-cols-3 gap-3">
            <Select
              label="入口转发节点"
              value={form.node_id}
              onChange={(e) => setForm({ ...form, node_id: e.target.value })}
              required
            >
              <option value="">-- 选择 --</option>
              {nodes.map((n) => (
                <option key={n.node.id} value={n.node.id}>{n.node.name}</option>
              ))}
            </Select>
            <Select
              label="转发引擎"
              value={form.engine}
              onChange={(e) => setForm({ ...form, engine: e.target.value })}
            >
              <option value="userspace">Userspace (免 root)</option>
              <option value="nftables">nftables (需 CAP_NET_ADMIN)</option>
            </Select>
            <Select
              label="协议"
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
              label="入口监听端口"
              type="number"
              value={form.listen_port}
              onChange={(e) => setForm({ ...form, listen_port: Number(e.target.value) })}
              required
            />
            <Input
              label="目标落地地址"
              value={form.target_host}
              onChange={(e) => setForm({ ...form, target_host: e.target.value })}
              required
            />
            <Input
              label="目标落地端口"
              type="number"
              value={form.target_port}
              onChange={(e) => setForm({ ...form, target_port: Number(e.target.value) })}
              required
            />
          </div>
          <Select
            label="关联落地入站（可选，关联后自动生成中转订阅节点）"
            value={form.target_inbound_id}
            onChange={(e) => {
              const inb = inbounds.find((i) => i.id === e.target.value);
              const targetNode = inb ? nodes.find((n) => n.node.id === inb.node_id)?.node : null;
              setForm({
                ...form,
                target_inbound_id: e.target.value,
                target_host: targetNode?.public_host || form.target_host,
                target_port: inb?.listen_port || form.target_port,
              });
            }}
          >
            <option value="">不关联（纯端口转发）</option>
            {inbounds.map((i) => (
              <option key={i.id} value={i.id}>
                {nodeName(i.node_id)} / {i.tag} ({i.listen_port})
              </option>
            ))}
          </Select>
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setShowModal(false)}>取消</Button>
            <Button type="submit">保存并下发</Button>
          </div>
        </form>
      </Modal>
    </div>
  );
}
