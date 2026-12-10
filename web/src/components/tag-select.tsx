import { useMemo, useState } from 'react';
import { X } from 'lucide-react';
import { Input } from './ui/input';
import { useI18n } from '../lib/i18n';

export interface TagOption {
  id: string;
  name: string;
  usage_count?: number;
}

export function TagMultiSelect({
  label,
  tags,
  value,
  onChange,
  hint,
}: {
  label: string;
  tags: TagOption[];
  value: string[];
  onChange: (next: string[]) => void;
  hint?: string;
}) {
  const { t } = useI18n();
  const [query, setQuery] = useState('');
  const selected = useMemo(() => new Set(value), [value]);
  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return tags;
    return tags.filter((tag) => tag.name.toLowerCase().includes(q));
  }, [tags, query]);

  function toggle(name: string) {
    onChange(
      selected.has(name)
        ? value.filter((item) => item !== name)
        : [...value, name]
    );
  }

  return (
    <div className="space-y-1.5">
      <span className="block text-xs font-medium text-default-600">{label}</span>
      {value.length > 0 && (
        <div className="flex flex-wrap gap-1.5">
          {value.map((name) => (
            <button
              key={name}
              type="button"
              onClick={() => toggle(name)}
              className="inline-flex items-center gap-1 rounded-md border border-primary/30 bg-primary/8 px-2 py-1 text-[11px] font-medium text-foreground hover:bg-primary/12 cursor-pointer"
            >
              <span>#{name}</span>
              <X className="h-3 w-3 text-default-500" />
            </button>
          ))}
        </div>
      )}
      <div className="overflow-hidden rounded-lg border border-divider bg-background">
        <div className="border-b border-divider/60 p-2">
          <Input
            placeholder={t('搜索标签...')}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="h-7 border-0 px-2 text-xs shadow-none focus-visible:ring-0"
          />
        </div>
        <div className="max-h-36 overflow-y-auto p-2 desktop-scrollbar">
          {visible.length === 0 ? (
            <div className="px-1 py-2 text-[11px] text-default-400">
              {tags.length === 0
                ? t('暂无标签，请先在「设置 → 基础信息 → 标签管理」创建')
                : t('没有匹配的标签')}
            </div>
          ) : (
            <div className="grid gap-1 sm:grid-cols-2">
              {visible.map((tag) => (
                <label
                  key={tag.id}
                  className="flex items-center gap-2 rounded-md px-1.5 py-1 text-xs text-foreground hover:bg-default-50 cursor-pointer"
                >
                  <input
                    type="checkbox"
                    checked={selected.has(tag.name)}
                    onChange={() => toggle(tag.name)}
                  />
                  <span>#{tag.name}</span>
                </label>
              ))}
            </div>
          )}
        </div>
      </div>
      {hint && <span className="block text-[11px] text-default-500">{hint}</span>}
    </div>
  );
}
