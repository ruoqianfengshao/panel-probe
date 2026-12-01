import React, { useEffect, useState } from 'react';
import { Layers, Plus, ShieldCheck, Trash2, Wand2, Globe, Pencil, KeyRound } from 'lucide-react';
import { apiFetch } from '../lib/api';
import { formatDateShort } from '../lib/format';
import { Badge, Button, Card, Input, Modal, Select, Textarea } from '../components/ui/primitives';

export function ProxiesPage() {
  const [tab, setTab] = useState<'inbounds' | 'outbounds' | 'certs'>('inbounds');
  const [nodes, setNodes] = useState<any[]>([]);
  const [templates, setTemplates] = useState<any[]>([]);
  const [inbounds, setInbounds] = useState<any[]>([]);
  const [outbounds, setOutbounds] = useState<any[]>([]);
  const [certs, setCerts] = useState<any[]>([]);

  const [showBatch, setShowBatch] = useState(false);
  const [batchForm, setBatchForm] = useState({ template_id: '', port_override: 443, cert_id: '', node_ids: [] as string[] });

  const [showInbound, setShowInbound] = useState(false);
  const [inbForm, setInbForm] = useState({
    id: '',
    node_id: '',
    tag: 'vless-reality-443',
    kernel_type: 'sing-box',
    protocol: 'vless-reality',
    listen_port: 443,
    public_port: '',
    cert_id: '',
    traffic_multiplier: 1.0,
    settings: '{\n  "server_name": "www.microsoft.com",\n  "flow": "xtls-rprx-vision"\n}',
    override_json: '{}',
  });

  const [showCert, setShowCert] = useState(false);
  const [certForm, setCertForm] = useState({
    domain: '',
    provider: 'cloudflare',
    api_token: '',
    zone_id: '',
    access_key_id: '',
    access_key_secret: '',
    cert_pem: '',
    key_pem: '',
  });

  const [showOutbound, setShowOutbound] = useState(false);
  const [obForm, setObForm] = useState({
    node_id: '',
    tag: 'warp-out',
    outbound_type: 'warp',
    settings: '{\n  "endpoint": "engage.cloudflareclient.com",\n  "port": 2408,\n  "private_key": "",\n  "local_address": ["172.16.0.2/32"]\n}',
    routing_rules: '[\n  {\n    "domain_suffix": ["openai.com", "chatgpt.com", "netflix.com"]\n  }\n]',
  });

  async function loadAll() {
    const [nRes, tRes, iRes, oRes, cRes] = await Promise.all([
      apiFetch<{ items: any[] }>('/nodes'),
      apiFetch<{ items: any[] }>('/inbound-templates'),
      apiFetch<{ items: any[] }>('/inbounds'),
      apiFetch<{ items: any[] }>('/outbounds'),
      apiFetch<{ items: any[] }>('/certificates'),
    ]);
    setNodes(nRes.items || []);
    setTemplates(tRes.items || []);
    setInbounds(iRes.items || []);
    setOutbounds(oRes.items || []);
    setCerts(cRes.items || []);
  }

  useEffect(() => {
    loadAll();
  }, []);

  async function submitBatch(e: React.FormEvent) {
    e.preventDefault();
    await apiFetch('/inbounds/batch-deploy', {
      method: 'POST',
      body: JSON.stringify({
        template_id: batchForm.template_id,
        node_ids: batchForm.node_ids,
        port_override: Number(batchForm.port_override),
        cert_id: batchForm.cert_id || null,
      }),
    });
    setShowBatch(false);
    await loadAll();
  }

  async function submitInbound(e: React.FormEvent) {
    e.preventDefault();
    const payload = {
      node_id: inbForm.node_id,
      tag: inbForm.tag,
      kernel_type: inbForm.kernel_type,
      protocol: inbForm.protocol,
      listen_port: Number(inbForm.listen_port),
      public_port: inbForm.public_port ? Number(inbForm.public_port) : null,
      cert_id: inbForm.cert_id || null,
      traffic_multiplier: Number(inbForm.traffic_multiplier),
      accounting_mode: inbForm.protocol === 'snell' ? 'shared_node' : 'per_user',
      settings: JSON.parse(inbForm.settings || '{}'),
      override_json: JSON.parse(inbForm.override_json || '{}'),
    };
    if (inbForm.id) {
      await apiFetch(`/inbounds/${inbForm.id}`, {
        method: 'PUT',
        body: JSON.stringify(payload),
      });
    } else {
      await apiFetch('/inbounds', {
        method: 'POST',
        body: JSON.stringify(payload),
      });
    }
    setShowInbound(false);
    await loadAll();
  }

  async function genRealityKeys() {
    const kp = await apiFetch<{ private_key: string; public_key: string; short_id: string }>(
      '/tools/reality-keypair',
      { method: 'POST' }
    );
    try {
      const cur = JSON.parse(inbForm.settings || '{}');
      cur.private_key = kp.private_key;
      cur.public_key = kp.public_key;
      cur.short_id = kp.short_id;
      setInbForm({ ...inbForm, settings: JSON.stringify(cur, null, 2) });
    } catch {
      setInbForm({ ...inbForm, settings: JSON.stringify(kp, null, 2) });
    }
  }

  async function submitCert(e: React.FormEvent) {
    e.preventDefault();
    const creds =
      certForm.provider === 'cloudflare'
        ? { api_token: certForm.api_token, zone_id: certForm.zone_id }
        : certForm.provider === 'alidns'
        ? { access_key_id: certForm.access_key_id, access_key_secret: certForm.access_key_secret }
        : null;
    await apiFetch('/certificates', {
      method: 'POST',
      body: JSON.stringify({
        domain: certForm.domain,
        provider: certForm.provider,
        credentials: creds,
        cert_pem: certForm.provider === 'custom' ? certForm.cert_pem : '',
        key_pem: certForm.provider === 'custom' ? certForm.key_pem : '',
        auto_renew: certForm.provider === 'cloudflare' || certForm.provider === 'alidns',
      }),
    });
    setShowCert(false);
    await loadAll();
  }

  async function submitOutbound(e: React.FormEvent) {
    e.preventDefault();
    await apiFetch('/outbounds', {
      method: 'POST',
      body: JSON.stringify({
        node_id: obForm.node_id,
        tag: obForm.tag,
        outbound_type: obForm.outbound_type,
        settings: JSON.parse(obForm.settings || '{}'),
        routing_rules: JSON.parse(obForm.routing_rules || '[]'),
      }),
    });
    setShowOutbound(false);
    await loadAll();
  }

  const nodeName = (id: string) => nodes.find((n) => n.node.id === id)?.node.name || id;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight">多内核代理与证书中心</h1>
          <p className="text-xs text-zinc-400">
            统一编排 sing-box · Xray-core · Snell 入站、WARP 分流及 ACME 自动化证书
          </p>
        </div>
        <div className="flex gap-2">
          <Button size="sm" variant="secondary" onClick={() => setShowBatch(true)}>
            <Wand2 className="h-3.5 w-3.5" /> 蓝图一键批量部署
          </Button>
          {tab === 'inbounds' && (
            <Button
              size="sm"
              onClick={() => {
                setInbForm({
                  id: '',
                  node_id: nodes[0]?.node.id || '',
                  tag: 'vless-reality-443',
                  kernel_type: 'sing-box',
                  protocol: 'vless-reality',
                  listen_port: 443,
                  public_port: '',
                  cert_id: '',
                  traffic_multiplier: 1.0,
                  settings: '{\n  "server_name": "www.microsoft.com",\n  "flow": "xtls-rprx-vision"\n}',
                  override_json: '{}',
                });
                setShowInbound(true);
              }}
            >
              <Plus className="h-4 w-4" /> 新建入站
            </Button>
          )}
          {tab === 'outbounds' && (
            <Button size="sm" onClick={() => setShowOutbound(true)}>
              <Plus className="h-4 w-4" /> 新建出站/WARP
            </Button>
          )}
          {tab === 'certs' && (
            <Button size="sm" onClick={() => setShowCert(true)}>
              <Plus className="h-4 w-4" /> 添加证书
            </Button>
          )}
        </div>
      </div>

      <div className="flex gap-2 border-b border-zinc-800 pb-2">
        {[
          { k: 'inbounds', label: `代理入站 (${inbounds.length})`, icon: Layers },
          { k: 'outbounds', label: `出站与 WARP 分流 (${outbounds.length})`, icon: Globe },
          { k: 'certs', label: `SSL/TLS 证书 (${certs.length})`, icon: ShieldCheck },
        ].map((t) => (
          <button
            key={t.k}
            onClick={() => setTab(t.k as any)}
            className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium cursor-pointer ${
              tab === t.k ? 'bg-indigo-600 text-white' : 'text-zinc-400 hover:bg-zinc-800'
            }`}
          >
            <t.icon className="h-3.5 w-3.5" /> {t.label}
          </button>
        ))}
      </div>

      {tab === 'inbounds' && (
        <Card className="overflow-x-auto p-0">
          <table className="w-full text-left text-sm">
            <thead className="border-b border-zinc-800 text-xs text-zinc-400">
              <tr>
                <th className="px-4 py-3">节点</th>
                <th className="px-4 py-3">Tag</th>
                <th className="px-4 py-3">内核 / 协议</th>
                <th className="px-4 py-3">监听 / 公网端口</th>
                <th className="px-4 py-3">计费 / 倍率</th>
                <th className="px-4 py-3 text-right">操作</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-zinc-800/80">
              {inbounds.map((inb) => (
                <tr key={inb.id} className="hover:bg-zinc-900/40">
                  <td className="px-4 py-3 font-medium">{nodeName(inb.node_id)}</td>
                  <td className="px-4 py-3 font-mono text-xs">{inb.tag}</td>
                  <td className="px-4 py-3">
                    <Badge tone="indigo">{inb.kernel_type}</Badge>{' '}
                    <Badge tone="zinc">{inb.protocol}</Badge>
                  </td>
                  <td className="px-4 py-3 font-mono">
                    {inb.listen_port}
                    {inb.public_port ? ` → ${inb.public_port}` : ''}
                  </td>
                  <td className="px-4 py-3 text-xs text-zinc-400">
                    {inb.accounting_mode} · {inb.traffic_multiplier}x
                  </td>
                  <td className="px-4 py-3 text-right space-x-1">
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        setInbForm({
                          id: inb.id,
                          node_id: inb.node_id,
                          tag: inb.tag,
                          kernel_type: inb.kernel_type,
                          protocol: inb.protocol,
                          listen_port: inb.listen_port,
                          public_port: inb.public_port ? String(inb.public_port) : '',
                          cert_id: inb.cert_id || '',
                          traffic_multiplier: inb.traffic_multiplier,
                          settings: JSON.stringify(inb.settings, null, 2),
                          override_json: JSON.stringify(inb.override_json || {}, null, 2),
                        });
                        setShowInbound(true);
                      }}
                    >
                      <Pencil className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      size="sm"
                      variant="danger"
                      onClick={async () => {
                        await apiFetch(`/inbounds/${inb.id}`, { method: 'DELETE' });
                        loadAll();
                      }}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </td>
                </tr>
              ))}
              {inbounds.length === 0 && (
                <tr>
                  <td colSpan={6} className="px-4 py-10 text-center text-xs text-zinc-500">
                    暂无入站规则，点击「蓝图一键批量部署」快速下发 Reality / Hysteria2。
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </Card>
      )}

      {tab === 'outbounds' && (
        <div className="grid gap-4 md:grid-cols-2">
          {outbounds.map((ob) => (
            <Card key={ob.id} className="space-y-2">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <Badge tone="indigo">{ob.outbound_type.toUpperCase()}</Badge>
                  <span className="font-semibold">{ob.tag}</span>
                  <span className="text-xs text-zinc-400">@ {nodeName(ob.node_id)}</span>
                </div>
                <Button
                  size="sm"
                  variant="danger"
                  onClick={async () => {
                    await apiFetch(`/outbounds/${ob.id}`, { method: 'DELETE' });
                    loadAll();
                  }}
                >
                  删除
                </Button>
              </div>
              <pre className="overflow-x-auto rounded bg-zinc-950 p-2 text-[11px] text-zinc-300">
                {JSON.stringify(ob.routing_rules, null, 2)}
              </pre>
            </Card>
          ))}
        </div>
      )}

      {tab === 'certs' && (
        <div className="grid gap-4 md:grid-cols-2">
          {certs.map((c) => (
            <Card key={c.id} className="space-y-3">
              <div className="flex items-center justify-between">
                <div>
                  <div className="font-semibold">{c.domain}</div>
                  <div className="text-xs text-zinc-400">
                    提供方：{c.provider} · 到期：{formatDateShort(c.expires_at)}
                  </div>
                </div>
                <Badge tone={c.has_cert ? 'emerald' : 'amber'}>
                  {c.has_cert ? '已签发' : '待签发'}
                </Badge>
              </div>
              {c.last_error && (
                <div className="rounded bg-rose-500/10 p-2 text-xs text-rose-400">{c.last_error}</div>
              )}
              <div className="flex justify-end gap-2">
                {c.provider !== 'custom' && (
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={async () => {
                      await apiFetch(`/certificates/${c.id}/issue`, { method: 'POST' });
                      loadAll();
                    }}
                  >
                    立即签发/续期
                  </Button>
                )}
                <Button
                  size="sm"
                  variant="danger"
                  onClick={async () => {
                    await apiFetch(`/certificates/${c.id}`, { method: 'DELETE' });
                    loadAll();
                  }}
                >
                  删除
                </Button>
              </div>
            </Card>
          ))}
        </div>
      )}

      <Modal open={showBatch} onClose={() => setShowBatch(false)} title="蓝图一键批量部署">
        <form onSubmit={submitBatch} className="space-y-4">
          <Select
            label="选择入站蓝图"
            value={batchForm.template_id}
            onChange={(e) => setBatchForm({ ...batchForm, template_id: e.target.value })}
            required
          >
            <option value="">-- 请选择 --</option>
            {templates.map((t) => (
              <option key={t.id} value={t.id}>{t.name} (默认 {t.default_port})</option>
            ))}
          </Select>
          <div className="grid grid-cols-2 gap-3">
            <Input
              label="监听端口"
              type="number"
              value={batchForm.port_override}
              onChange={(e) => setBatchForm({ ...batchForm, port_override: Number(e.target.value) })}
            />
            <Select
              label="绑定证书（Reality 可留空）"
              value={batchForm.cert_id}
              onChange={(e) => setBatchForm({ ...batchForm, cert_id: e.target.value })}
            >
              <option value="">无证书</option>
              {certs.map((c) => (
                <option key={c.id} value={c.id}>{c.domain}</option>
              ))}
            </Select>
          </div>
          <div className="space-y-1.5">
            <span className="text-xs font-medium text-zinc-400">选择目标节点</span>
            <div className="max-h-40 space-y-1.5 overflow-y-auto rounded-lg border border-zinc-800 p-3">
              {nodes.map((item) => (
                <label key={item.node.id} className="flex items-center gap-2 text-sm">
                  <input
                    type="checkbox"
                    checked={batchForm.node_ids.includes(item.node.id)}
                    onChange={(e) => {
                      const ids = e.target.checked
                        ? [...batchForm.node_ids, item.node.id]
                        : batchForm.node_ids.filter((x) => x !== item.node.id);
                      setBatchForm({ ...batchForm, node_ids: ids });
                    }}
                  />
                  <span>{item.node.flag_emoji} {item.node.name} ({item.node.public_host})</span>
                </label>
              ))}
            </div>
          </div>
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setShowBatch(false)}>取消</Button>
            <Button type="submit">立即批量下发</Button>
          </div>
        </form>
      </Modal>

      <Modal open={showInbound} onClose={() => setShowInbound(false)} title={inbForm.id ? '编辑代理入站' : '新建代理入站'}>
        <form onSubmit={submitInbound} className="space-y-4">
          <div className="grid grid-cols-2 gap-3">
            <Select
              label="目标节点"
              value={inbForm.node_id}
              disabled={!!inbForm.id}
              onChange={(e) => setInbForm({ ...inbForm, node_id: e.target.value })}
              required
            >
              <option value="">-- 选择节点 --</option>
              {nodes.map((n) => (
                <option key={n.node.id} value={n.node.id}>{n.node.name}</option>
              ))}
            </Select>
            <Input
              label="入站 Tag"
              value={inbForm.tag}
              onChange={(e) => setInbForm({ ...inbForm, tag: e.target.value })}
              required
            />
          </div>
          <div className="grid grid-cols-4 gap-3">
            <Select
              label="内核"
              value={inbForm.kernel_type}
              disabled={!!inbForm.id}
              onChange={(e) => setInbForm({ ...inbForm, kernel_type: e.target.value })}
            >
              <option value="sing-box">sing-box</option>
              <option value="xray">xray</option>
              <option value="snell">snell</option>
            </Select>
            <Select
              label="协议"
              value={inbForm.protocol}
              disabled={!!inbForm.id}
              onChange={(e) => setInbForm({ ...inbForm, protocol: e.target.value })}
            >
              <option value="vless-reality">VLESS Reality</option>
              <option value="hy2">Hysteria 2</option>
              <option value="tuic">TUIC v5</option>
              <option value="ss2022">Shadowsocks 2022</option>
              <option value="anytls">AnyTLS</option>
              <option value="trojan">Trojan</option>
              <option value="vmess">VMess</option>
              <option value="snell">Snell</option>
            </Select>
            <Input
              label="监听端口"
              type="number"
              value={inbForm.listen_port}
              onChange={(e) => setInbForm({ ...inbForm, listen_port: Number(e.target.value) })}
            />
            <Input
              label="公网端口 (NAT可选)"
              type="number"
              value={inbForm.public_port}
              onChange={(e) => setInbForm({ ...inbForm, public_port: e.target.value })}
            />
          </div>
          <div className="grid grid-cols-2 gap-3">
            <Select
              label="关联证书"
              value={inbForm.cert_id}
              onChange={(e) => setInbForm({ ...inbForm, cert_id: e.target.value })}
            >
              <option value="">无需证书 (Reality/SS2022)</option>
              {certs.map((c) => (
                <option key={c.id} value={c.id}>{c.domain}</option>
              ))}
            </Select>
            <Input
              label="流量倍率"
              type="number"
              step="0.1"
              value={inbForm.traffic_multiplier}
              onChange={(e) => setInbForm({ ...inbForm, traffic_multiplier: Number(e.target.value) })}
            />
          </div>

          <div className="flex items-center justify-between">
            <span className="text-xs text-zinc-400">协议参数 JSON</span>
            {inbForm.protocol === 'vless-reality' && (
              <Button type="button" size="sm" variant="secondary" onClick={genRealityKeys}>
                <KeyRound className="h-3.5 w-3.5" /> 一键生成 Reality X25519 密钥对
              </Button>
            )}
          </div>
          <Textarea
            rows={5}
            value={inbForm.settings}
            onChange={(e) => setInbForm({ ...inbForm, settings: e.target.value })}
          />
          <Textarea
            label="高级覆盖逃生舱 override_json"
            rows={3}
            value={inbForm.override_json}
            onChange={(e) => setInbForm({ ...inbForm, override_json: e.target.value })}
          />
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setShowInbound(false)}>取消</Button>
            <Button type="submit">保存并下发</Button>
          </div>
        </form>
      </Modal>

      <Modal open={showCert} onClose={() => setShowCert(false)} title="添加 SSL/TLS 证书">
        <form onSubmit={submitCert} className="space-y-4">
          <div className="grid grid-cols-2 gap-3">
            <Input
              label="域名（支持 *.example.com）"
              value={certForm.domain}
              onChange={(e) => setCertForm({ ...certForm, domain: e.target.value })}
              required
            />
            <Select
              label="签发方式"
              value={certForm.provider}
              onChange={(e) => setCertForm({ ...certForm, provider: e.target.value })}
            >
              <option value="cloudflare">Cloudflare DNS-01 (ACME)</option>
              <option value="alidns">AliDNS DNS-01 (ACME)</option>
              <option value="self_signed">一键自签证书 (Hy2/测试)</option>
              <option value="custom">自定义上传 PEM 证书</option>
            </Select>
          </div>
          {certForm.provider === 'cloudflare' && (
            <div className="grid grid-cols-2 gap-3">
              <Input
                label="Cloudflare API Token"
                value={certForm.api_token}
                onChange={(e) => setCertForm({ ...certForm, api_token: e.target.value })}
                required
              />
              <Input
                label="Zone ID (可选，自动解析)"
                value={certForm.zone_id}
                onChange={(e) => setCertForm({ ...certForm, zone_id: e.target.value })}
              />
            </div>
          )}
          {certForm.provider === 'alidns' && (
            <div className="grid grid-cols-2 gap-3">
              <Input
                label="Aliyun AccessKeyId"
                value={certForm.access_key_id}
                onChange={(e) => setCertForm({ ...certForm, access_key_id: e.target.value })}
                required
              />
              <Input
                label="Aliyun AccessKeySecret"
                type="password"
                value={certForm.access_key_secret}
                onChange={(e) => setCertForm({ ...certForm, access_key_secret: e.target.value })}
                required
              />
            </div>
          )}
          {certForm.provider === 'custom' && (
            <>
              <Textarea
                label="证书链 PEM (fullchain.pem)"
                rows={4}
                value={certForm.cert_pem}
                onChange={(e) => setCertForm({ ...certForm, cert_pem: e.target.value })}
                required
              />
              <Textarea
                label="私钥 PEM (privkey.pem，AEAD 加密存储)"
                rows={4}
                value={certForm.key_pem}
                onChange={(e) => setCertForm({ ...certForm, key_pem: e.target.value })}
                required
              />
            </>
          )}
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setShowCert(false)}>取消</Button>
            <Button type="submit">保存证书配置</Button>
          </div>
        </form>
      </Modal>

      <Modal open={showOutbound} onClose={() => setShowOutbound(false)} title="配置出站路由 / WARP">
        <form onSubmit={submitOutbound} className="space-y-4">
          <div className="grid grid-cols-3 gap-3">
            <Select
              label="节点"
              value={obForm.node_id}
              onChange={(e) => setObForm({ ...obForm, node_id: e.target.value })}
              required
            >
              <option value="">-- 选择 --</option>
              {nodes.map((n) => (
                <option key={n.node.id} value={n.node.id}>{n.node.name}</option>
              ))}
            </Select>
            <Input
              label="Tag"
              value={obForm.tag}
              onChange={(e) => setObForm({ ...obForm, tag: e.target.value })}
              required
            />
            <Select
              label="出站类型"
              value={obForm.outbound_type}
              onChange={(e) => setObForm({ ...obForm, outbound_type: e.target.value })}
            >
              <option value="warp">Cloudflare WARP</option>
              <option value="socks">前置 SOCKS5</option>
            </Select>
          </div>
          <Textarea
            label="出站配置 JSON"
            rows={5}
            value={obForm.settings}
            onChange={(e) => setObForm({ ...obForm, settings: e.target.value })}
          />
          <Textarea
            label="匹配分流规则 JSON Array"
            rows={4}
            value={obForm.routing_rules}
            onChange={(e) => setObForm({ ...obForm, routing_rules: e.target.value })}
          />
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={() => setShowOutbound(false)}>取消</Button>
            <Button type="submit">保存并下发</Button>
          </div>
        </form>
      </Modal>
    </div>
  );
}
