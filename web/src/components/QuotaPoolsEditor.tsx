import React from 'react';
import { Plus, Trash2 } from 'lucide-react';
import { useI18n } from '../lib/i18n';
import { Button } from './ui/button';
import { Input } from './ui/input';
import { cn } from '../lib/utils';

export interface QuotaPoolDraft {
  id?: string;
  name: string;
  node_ids: string[];
  traffic_gb: number | string;
}

export interface NodeOption {
  id: string;
  name: string;
  flag_emoji?: string;
}

const GB = 1024 * 1024 * 1024;

export function poolsToDrafts(pools?: any[]): QuotaPoolDraft[] {
  if (!Array.isArray(pools)) return [];
  return pools.map((p) => ({
    id: p.id,
    name: p.name || '',
    node_ids: Array.isArray(p.node_ids) ? p.node_ids : [],
    traffic_gb:
      p.traffic_limit_bytes > 0
        ? Math.round((p.traffic_limit_bytes / GB) * 100) / 100
        : 0,
  }));
}

export function draftsToPayload(drafts: QuotaPoolDraft[]) {
  return drafts
    .map((d) => ({
      id: d.id || undefined,
      name: (d.name || '').trim(),
      node_ids: d.node_ids,
      traffic_limit_bytes: Math.round(Number(d.traffic_gb || 0) * GB),
    }))
    .filter((d) => d.node_ids.length > 0 && d.traffic_limit_bytes > 0);
}

export function QuotaPoolsEditor({
  label,
  hint,
  nodes,
  value,
  onChange,
}: {
  label: string;
  hint?: string;
  nodes: NodeOption[];
  value: QuotaPoolDraft[];
  onChange: (next: QuotaPoolDraft[]) => void;
}) {
  const { t } = useI18n();

  function addPool() {
    onChange([
      ...value,
      {
        name: '',
        node_ids: [],
        traffic_gb: 50,
      },
    ]);
  }

  function updatePool(idx: number, patch: Partial<QuotaPoolDraft>) {
    onChange(value.map((item, i) => (i === idx ? { ...item, ...patch } : item)));
  }

  function toggleNode(idx: number, nodeId: string) {
    const cur = value[idx]?.node_ids || [];
    const next = cur.includes(nodeId)
      ? cur.filter((id) => id !== nodeId)
      : [...cur, nodeId];
    updatePool(idx, { node_ids: next });
  }

  function removePool(idx: number) {
    onChange(value.filter((_, i) => i !== idx));
  }

  return (
    <div className="space-y-2 rounded-lg border border-divider/80 bg-default-50/40 p-3">
      <div className="flex items-center justify-between gap-2">
        <div>
          <div className="text-xs font-medium text-foreground">{label}</div>
          {hint && <div className="mt-0.5 text-[11px] text-default-500">{hint}</div>}
        </div>
        <Button type="button" size="xs" variant="outline" onClick={addPool}>
          <Plus className="h-3 w-3" />
          <span>{t('添加配额池')}</span>
        </Button>
      </div>

      {value.length > 0 && (
        <div className="space-y-2.5 pt-1">
          {value.map((pool, idx) => (
            <div
              key={idx}
              className="space-y-2 rounded-lg border border-divider bg-content1 p-2.5"
            >
              <div className="grid grid-cols-[1fr_110px_auto] items-end gap-2">
                <Input
                  label={t('配额池名称（可选）')}
                  placeholder={t('如：专线节点池 / 普通节点池')}
                  value={pool.name}
                  onChange={(e) => updatePool(idx, { name: e.target.value })}
                />
                <Input
                  label={t('上限 (GB)')}
                  type="number"
                  min={0}
                  step="any"
                  value={pool.traffic_gb}
                  onChange={(e) => updatePool(idx, { traffic_gb: e.target.value })}
                />
                <Button
                  type="button"
                  size="xs"
                  variant="ghost"
                  className="mb-1 text-default-400 hover:bg-danger/10 hover:text-danger"
                  onClick={() => removePool(idx)}
                  title={t('删除配额池')}
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </Button>
              </div>
              <div>
                <div className="mb-1 text-[11px] text-default-500">
                  {t('选择包含的节点（可多选，共享该池额度）')}
                </div>
                {nodes.length === 0 ? (
                  <div className="text-[11px] text-default-400">{t('暂无节点可选')}</div>
                ) : (
                  <div className="flex flex-wrap gap-1.5">
                    {nodes.map((n) => {
                      const active = pool.node_ids.includes(n.id);
                      return (
                        <button
                          key={n.id}
                          type="button"
                          onClick={() => toggleNode(idx, n.id)}
                          className={cn(
                            'inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[11px] font-medium transition-colors',
                            active
                              ? 'border-primary bg-primary/10 text-primary'
                              : 'border-divider bg-background text-default-600 hover:border-default-400'
                          )}
                        >
                          {n.flag_emoji && <span>{n.flag_emoji}</span>}
                          <span>{n.name}</span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
