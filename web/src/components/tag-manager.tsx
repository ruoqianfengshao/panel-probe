import { useEffect, useState } from 'react';
import { Pencil, Plus, Tag, Trash2 } from 'lucide-react';
import { apiFetch } from '../lib/api';
import { useI18n } from '../lib/i18n';
import { Button } from './ui/button';
import { Chip } from './ui/badge';
import { Input } from './ui/input';
import { toast } from './ui/toast';
import { BentoCard } from './page-kit';

interface TagRow {
  id: string;
  name: string;
  usage_count: number;
}

export function TagManagerCard() {
  const { t } = useI18n();
  const [tags, setTags] = useState<TagRow[]>([]);
  const [name, setName] = useState('');
  const [editingId, setEditingId] = useState('');
  const [busy, setBusy] = useState(false);

  async function load() {
    try {
      const res = await apiFetch<{ items: TagRow[] }>('/tags');
      setTags(res.items || []);
    } catch (err: any) {
      toast.error(err.message || t('加载标签失败'));
    }
  }

  useEffect(() => {
    load();
  }, []);

  function reset() {
    setName('');
    setEditingId('');
  }

  async function save(e: React.FormEvent) {
    e.preventDefault();
    if (!name.trim()) return;
    setBusy(true);
    try {
      await apiFetch('/tags', {
        method: 'POST',
        body: JSON.stringify({ id: editingId || undefined, name }),
      });
      toast.success(editingId ? t('标签已更新，引用已同步') : t('标签已创建'));
      reset();
      await load();
    } catch (err: any) {
      toast.error(err.message || t('保存标签失败'));
    } finally {
      setBusy(false);
    }
  }

  async function remove(tag: TagRow) {
    if (!confirm(t('确认删除标签 #{name}？', { name: tag.name }))) return;
    try {
      await apiFetch(`/tags/${tag.id}`, { method: 'DELETE' });
      toast.success(t('标签已删除'));
      if (editingId === tag.id) reset();
      await load();
    } catch (err: any) {
      toast.error(err.message || t('删除标签失败'));
    }
  }

  return (
    <BentoCard
      title={
        <span className="inline-flex items-center gap-1.5">
          <Tag className="h-3.5 w-3.5 text-default-500" />
          <span>{t('标签基础数据')}</span>
        </span>
      }
      subtitle={t('节点、套餐和车友共用统一标签；重命名会自动同步所有引用，使用中的标签不可删除')}
    >
      <div className="space-y-3">
        <form onSubmit={save} className="flex flex-wrap items-end gap-2">
          <div className="min-w-[220px] flex-1">
            <Input
              label={editingId ? t('编辑标签名称') : t('新增标签名称')}
              placeholder={t('例如：流媒体 / 家宽 / 高倍率')}
              value={name}
              onChange={(e) => setName(e.target.value)}
              maxLength={64}
              required
            />
          </div>
          <Button type="submit" size="sm" disabled={busy || !name.trim()}>
            {editingId ? <Pencil className="h-3.5 w-3.5" /> : <Plus className="h-3.5 w-3.5" />}
            <span>{editingId ? t('保存修改') : t('创建标签')}</span>
          </Button>
          {editingId && (
            <Button type="button" size="sm" variant="ghost" onClick={reset}>
              {t('取消')}
            </Button>
          )}
        </form>

        <div className="divide-y divide-divider/60 overflow-hidden rounded-lg border border-divider/70">
          {tags.length === 0 ? (
            <div className="px-3 py-5 text-center text-xs text-default-400">
              {t('暂无标签，先创建后即可在节点、套餐和车友配置中选择')}
            </div>
          ) : (
            tags.map((tag) => (
              <div key={tag.id} className="flex items-center justify-between gap-2 px-3 py-2">
                <div className="flex min-w-0 items-center gap-2">
                  <span className="font-mono text-xs text-foreground">#{tag.name}</span>
                  <Chip color={tag.usage_count > 0 ? 'secondary' : 'default'} size="sm">
                    {tag.usage_count > 0 ? t('{count} 处引用', { count: tag.usage_count }) : t('未使用')}
                  </Chip>
                </div>
                <div className="flex items-center gap-1">
                  <Button
                    size="xs"
                    variant="ghost"
                    onClick={() => {
                      setEditingId(tag.id);
                      setName(tag.name);
                    }}
                    title={t('编辑标签')}
                  >
                    <Pencil className="h-3.5 w-3.5" />
                  </Button>
                  <Button
                    size="xs"
                    variant="ghost"
                    className="text-default-400 hover:bg-danger/10 hover:text-danger"
                    onClick={() => remove(tag)}
                    title={tag.usage_count > 0 ? t('仍被使用，不能删除') : t('删除标签')}
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </Button>
                </div>
              </div>
            ))
          )}
        </div>
      </div>
    </BentoCard>
  );
}
