import React, { useEffect, useState } from 'react';
import {
  Check,
  Copy,
  Download,
  Globe,
  Pencil,
  Plus,
  Share2,
  Trash2,
} from 'lucide-react';
import { apiFetch } from '../lib/api';
import { copyText, formatBytes } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { Button } from '../components/ui/button';
import { Chip } from '../components/ui/badge';
import { Modal } from '../components/ui/dialog';
import { Input, Select } from '../components/ui/input';
import { toast } from '../components/ui/toast';
import {
  BentoCard,
  EmptyHint,
  PageHeader,
  PageShell,
  PaginationBar,
} from '../components/page-kit';

export function FederationPage() {
  const { t } = useI18n();
  const [items, setItems] = useState<any[]>([]);
  const [total, setTotal] = useState(0);
  const [page, setPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);
  const [nodes, setNodes] = useState<any[]>([]);
  const [showModal, setShowModal] = useState(false);
  const [issuedToken, setIssuedToken] = useState('');
  const [remotePreview, setRemotePreview] = useState<{
    title: string;
    data: any;
  } | null>(null);
  const [form, setForm] = useState({
    id: '',
    name: '',
    direction: 'outbound',
    peer_url: '',
    remote_token: '',
    quota_gb: 500,
    allowed_node_ids: [] as string[],
    notes: '',
  });

  async function load(targetPage = page, targetPageSize = pageSize) {
    const qs = new URLSearchParams({
      page: String(targetPage),
      page_size: String(targetPageSize),
    });
    const [fRes, nRes] = await Promise.all([
      apiFetch<{ items: any[]; total?: number }>(`/federation?${qs.toString()}`),
      apiFetch<{ items: any[] }>('/nodes').catch(() => ({ items: [] })),
    ]);
    setItems(fRes.items || []);
    setTotal(fRes.total ?? (fRes.items || []).length);
    setNodes(nRes.items || []);
  }

  useEffect(() => {
    load(page, pageSize);
  }, [page, pageSize]);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    try {
      const res = await apiFetch<{ ok: boolean; share_token?: string }>(
        '/federation',
        {
          method: 'POST',
          body: JSON.stringify({
            id: form.id || undefined,
            name: form.name,
            direction: form.direction,
            peer_url: form.peer_url,
            remote_token: form.remote_token,
            quota_bytes: Math.round(Number(form.quota_gb || 0) * 1024 * 1024 * 1024),
            allowed_node_ids: form.allowed_node_ids,
            notes: form.notes,
          }),
        }
      );
      if (res.share_token) {
        setIssuedToken(res.share_token);
      }
      setShowModal(false);
      toast.success(t('联邦共享配置已保存'));
      load();
    } catch (err: any) {
      toast.error(err.message || t('保存失败'));
    }
  }

  async function fetchRemote(item: any) {
    try {
      const res = await apiFetch(`/federation/${item.id}/fetch`);
      setRemotePreview({ title: item.name, data: res });
    } catch (err: any) {
      toast.error(err.message || t('拉取远端面板节点失败'));
    }
  }

  function openShare(item?: any) {
    setForm({
      id: item?.id || '',
      name: item?.name || '',
      direction: item?.direction || 'outbound',
      peer_url: item?.peer_url || '',
      remote_token: '',
      quota_gb: item?.quota_bytes
        ? Number(item.quota_bytes) / 1024 / 1024 / 1024
        : item
        ? 0
        : 500,
      allowed_node_ids: Array.isArray(item?.allowed_node_ids)
        ? item.allowed_node_ids
        : [],
      notes: item?.notes || '',
    });
    setShowModal(true);
  }

  return (
    <PageShell>
      <PageHeader
        title={t('跨面板联邦共享')}
        subtitle={t('将本面板节点端口与配额共享给好友面板，或挂载远端面板共享过来的节点资源')}
        count={items.length}
        actions={
          <Button
            size="sm"
            onClick={() => openShare()}
          >
            <Plus className="h-3.5 w-3.5" />
            <span>{t('新增联邦共享')}</span>
          </Button>
        }
      />

      {issuedToken && (
        <BentoCard
          title={t('对外共享密钥已生成（仅显示一次）')}
          action={
            <div className="flex gap-1.5">
              <Button
                size="xs"
                onClick={async () => {
                  if (await copyText(issuedToken)) {
                    toast.success(t('已复制 Token'));
                  }
                }}
              >
                <Copy className="h-3.5 w-3.5" />
                <span>{t('复制 Token')}</span>
              </Button>
              <Button
                size="xs"
                variant="ghost"
                onClick={() => setIssuedToken('')}
              >
                {t('关闭')}
              </Button>
            </div>
          }
        >
          <div className="space-y-1.5 text-xs">
            <div className="text-default-500">
              {t('对方在「联邦共享 → 导入远端面板」填入本面板地址与以下 Bearer Token 即可接入：')}
            </div>
            <pre className="rounded-lg border border-divider bg-background p-2.5 font-mono text-success-600 dark:text-success-400">
              {issuedToken}
            </pre>
          </div>
        </BentoCard>
      )}

      {items.length === 0 ? (
        <EmptyHint
          icon={<Share2 className="h-4 w-4" />}
          title={t('暂无联邦共享条目')}
          description={t('可创建「对外输出凭证」共享自己的节点，或导入好友面板地址')}
        />
      ) : (
        <div className="grid gap-4 md:grid-cols-2">
          {items.map((item) => (
            <BentoCard
              key={item.id}
              title={
                <span className="flex items-center gap-2">
                  <span>{item.name}</span>
                  <Chip
                    color={
                      item.direction === 'outbound' ? 'secondary' : 'success'
                    }
                    size="sm"
                  >
                    {item.direction === 'outbound' ? t('对外共享') : t('导入远端')}
                  </Chip>
                </span>
              }
              subtitle={
                item.direction === 'outbound'
                  ? t('配额：{quota} · 允许节点：{nodes}', {
                      quota:
                        item.quota_bytes > 0
                          ? formatBytes(item.quota_bytes)
                          : t('不限'),
                      nodes: item.allowed_node_ids?.length || t('全部'),
                    })
                  : item.peer_url
              }
              action={
                <div className="flex items-center gap-1">
                  <Button
                    size="xs"
                    variant="ghost"
                    onClick={() => openShare(item)}
                    title={t('编辑联邦共享')}
                  >
                    <Pencil className="h-3.5 w-3.5" />
                  </Button>
                  {item.direction === 'inbound' && (
                    <Button
                      size="xs"
                      variant="outline"
                      onClick={() => fetchRemote(item)}
                    >
                      <Download className="h-3.5 w-3.5" />
                      <span>{t('拉取节点')}</span>
                    </Button>
                  )}
                  <Button
                    size="xs"
                    variant="ghost"
                    className="text-default-400 hover:bg-danger/10 hover:text-danger"
                    onClick={async () => {
                      await apiFetch(`/federation/${item.id}`, {
                        method: 'DELETE',
                      });
                      toast.success(t('已删除'));
                      load();
                    }}
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </Button>
                </div>
              }
            >
              <div className="text-xs text-default-500">
                {item.notes ||
                  (item.direction === 'outbound'
                    ? t('接口端点：GET /api/federation/v1/nodes')
                    : t('点击右上角实时探测远端暴露的节点端口'))}
              </div>
            </BentoCard>
          ))}
        </div>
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

      {remotePreview && (
        <BentoCard
          title={t('远端共享节点预览 · {title}', { title: remotePreview.title })}
          action={
            <Button
              size="xs"
              variant="ghost"
              onClick={() => setRemotePreview(null)}
            >
              {t('关闭')}
            </Button>
          }
        >
          <div className="space-y-2">
            {(remotePreview.data?.nodes || []).map((n: any) => (
              <div
                key={n.id}
                className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-divider/60 bg-background px-3 py-2 text-xs"
              >
                <div className="flex items-center gap-2">
                  <Globe className="h-3.5 w-3.5 text-default-400" />
                  <span className="font-medium text-foreground">
                    {n.flag_emoji} {n.name}
                  </span>
                  <span className="font-mono text-default-400">
                    {n.public_host}
                  </span>
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {(n.inbounds || []).map((i: any) => (
                    <Chip key={i.id} size="sm">
                      {i.protocol}:{i.port}
                    </Chip>
                  ))}
                </div>
              </div>
            ))}
          </div>
        </BentoCard>
      )}

      <Modal
        open={showModal}
        onClose={() => setShowModal(false)}
        title={form.id ? t('编辑跨面板联邦共享') : t('配置跨面板联邦共享')}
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
            <Button type="submit">{t('保存')}</Button>
          </>
        }
      >
        <div className="grid grid-cols-2 gap-3">
          <Input
            label={t('共享名称')}
            value={form.name}
            onChange={(e) => setForm({ ...form, name: e.target.value })}
            required
          />
          <Select
            label={t('方向')}
            value={form.direction}
            onChange={(e) => setForm({ ...form, direction: e.target.value })}
          >
            <option value="outbound">{t('对外输出（给好友面板使用）')}</option>
            <option value="inbound">{t('导入远端面板共享资源')}</option>
          </Select>
        </div>

        {form.direction === 'outbound' ? (
          <>
            <Input
              label={t('限制共享流量配额 (GB, 0=不限)')}
              type="number"
              value={form.quota_gb}
              onChange={(e) =>
                setForm({ ...form, quota_gb: Number(e.target.value) })
              }
            />
            <div className="space-y-1.5">
              <span className="block text-xs font-medium text-default-600">
                {t('允许访问的本方节点（不勾选表示全部开放）')}
              </span>
              <div className="max-h-36 space-y-1.5 overflow-y-auto rounded-lg border border-divider bg-background p-2.5">
                {nodes.map((item) => (
                  <label
                    key={item.node.id}
                    className="flex items-center gap-2 text-xs text-foreground cursor-pointer"
                  >
                    <input
                      type="checkbox"
                      checked={form.allowed_node_ids.includes(item.node.id)}
                      onChange={(e) => {
                        const ids = e.target.checked
                          ? [...form.allowed_node_ids, item.node.id]
                          : form.allowed_node_ids.filter(
                              (x) => x !== item.node.id
                            );
                        setForm({ ...form, allowed_node_ids: ids });
                      }}
                    />
                    <span>
                      {item.node.flag_emoji} {item.node.name} (
                      {item.node.public_host})
                    </span>
                  </label>
                ))}
              </div>
            </div>
          </>
        ) : (
          <>
            <Input
              label={t('远端面板地址')}
              placeholder="https://peer.example.com"
              value={form.peer_url}
              onChange={(e) => setForm({ ...form, peer_url: e.target.value })}
              required
            />
            <Input
              label={t('对方颁发的 Bearer Token')}
              placeholder="fed_..."
              value={form.remote_token}
              onChange={(e) =>
                setForm({ ...form, remote_token: e.target.value })
              }
              required={!form.id}
              hint={form.id ? t('留空则保留现有 Token') : undefined}
            />
          </>
        )}

        <Input
          label={t('备注')}
          value={form.notes}
          onChange={(e) => setForm({ ...form, notes: e.target.value })}
        />
      </Modal>
    </PageShell>
  );
}
