import * as React from 'react';
import {
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  LayoutGrid,
  List as ListIcon,
  Search,
  X,
} from 'lucide-react';
import { cn } from '../lib/utils';
import { useI18n } from '../lib/i18n';
import { Select } from './ui/select';

export function PageShell({
  children,
  className,
}: {
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        'mx-auto w-full max-w-6xl space-y-5 px-4 pb-6 pt-3 lg:px-6',
        className
      )}
    >
      {children}
    </div>
  );
}

export function PageHeader({
  title,
  subtitle,
  count,
  badge,
  actions,
}: {
  title: React.ReactNode;
  subtitle?: React.ReactNode;
  count?: number;
  badge?: React.ReactNode;
  actions?: React.ReactNode;
}) {
  return (
    <div className="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
      <div className="min-w-0">
        <div className="flex flex-wrap items-center gap-2">
          <h1 className="truncate text-[22px] font-semibold tracking-tight text-foreground">
            {title}
          </h1>
          {count !== undefined && (
            <span className="inline-flex h-5 items-center rounded-md bg-default-100 px-2 text-[11px] font-mono tabular-nums text-default-600">
              {count}
            </span>
          )}
          {badge}
        </div>
        {subtitle && (
          <p className="mt-1 text-xs text-default-500">{subtitle}</p>
        )}
      </div>
      {actions && (
        <div className="flex shrink-0 flex-wrap items-center gap-2">
          {actions}
        </div>
      )}
    </div>
  );
}

export interface PageTabItem<T extends string = string> {
  id: T;
  label: React.ReactNode;
  count?: number;
  icon?: React.ReactNode;
}

export function PageTabs<T extends string>({
  items,
  active,
  onChange,
  right,
  className,
}: {
  items: PageTabItem<T>[];
  active: T;
  onChange: (id: T) => void;
  right?: React.ReactNode;
  className?: string;
}) {
  const navRef = React.useRef<HTMLDivElement>(null);
  const tabRefs = React.useRef<Record<string, HTMLButtonElement | null>>({});
  const [indicator, setIndicator] = React.useState<{
    left: number;
    width: number;
  } | null>(null);

  const measure = React.useCallback(() => {
    const nav = navRef.current;
    const el = tabRefs.current[active];
    if (!nav || !el) {
      setIndicator(null);
      return;
    }
    const navRect = nav.getBoundingClientRect();
    const elRect = el.getBoundingClientRect();
    setIndicator({
      left: elRect.left - navRect.left + nav.scrollLeft,
      width: elRect.width,
    });
  }, [active]);

  React.useLayoutEffect(() => {
    measure();
  }, [measure, items]);

  React.useEffect(() => {
    const nav = navRef.current;
    if (!nav || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measure);
    ro.observe(nav);
    return () => ro.disconnect();
  }, [measure]);

  return (
    <div
      className={cn(
        'flex flex-wrap items-center justify-between gap-2 border-b border-divider',
        className
      )}
    >
      <div
        ref={navRef}
        className="relative flex items-center gap-1 overflow-x-auto no-scrollbar"
      >
        {indicator && (
          <div
            aria-hidden="true"
            className="page-tabs-indicator"
            style={{
              width: `${indicator.width}px`,
              transform: `translate3d(${indicator.left}px, 0, 0)`,
            }}
          />
        )}
        {items.map((item) => {
          const isActive = item.id === active;
          return (
            <button
              key={item.id}
              ref={(el) => {
                tabRefs.current[item.id] = el;
              }}
              type="button"
              onClick={() => onChange(item.id)}
              className={cn(
                'relative inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap px-3 py-2.5 text-sm font-medium transition-colors cursor-pointer',
                isActive
                  ? 'text-foreground'
                  : 'text-default-500 hover:text-foreground'
              )}
            >
              {item.icon}
              <span>{item.label}</span>
              {item.count !== undefined && (
                <span
                  className={cn(
                    'rounded px-1.5 py-0.5 text-[10px] font-mono tabular-nums',
                    isActive
                      ? 'bg-default-200/80 text-foreground'
                      : 'bg-default-100 text-default-500'
                  )}
                >
                  {item.count}
                </span>
              )}
            </button>
          );
        })}
      </div>
      {right && <div className="flex items-center gap-2 pb-1.5">{right}</div>}
    </div>
  );
}

export function PageToolbar({
  search,
  onSearchChange,
  searchPlaceholder,
  left,
  right,
  primaryAction,
  className,
}: {
  search?: string;
  onSearchChange?: (val: string) => void;
  searchPlaceholder?: string;
  left?: React.ReactNode;
  right?: React.ReactNode;
  primaryAction?: React.ReactNode;
  className?: string;
}) {
  const { t } = useI18n();
  const resolvedPlaceholder = searchPlaceholder ?? t('搜索名称、地址或备注...');
  return (
    <div
      className={cn(
        'flex flex-wrap items-center justify-between gap-2.5',
        className
      )}
    >
      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
        {onSearchChange !== undefined && (
          <div className="relative w-full sm:w-64">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-default-400" />
            <input
              value={search ?? ''}
              onChange={(e) => onSearchChange(e.target.value)}
              placeholder={resolvedPlaceholder}
              className="h-8 w-full rounded-md border border-input bg-content1 pl-8 pr-7 text-xs text-foreground placeholder:text-default-400 outline-none transition-colors focus:border-ring focus:ring-2 focus:ring-ring/20"
            />
            {search && (
              <button
                type="button"
                onClick={() => onSearchChange('')}
                className="absolute right-2 top-1/2 -translate-y-1/2 text-default-400 hover:text-foreground cursor-pointer"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            )}
          </div>
        )}
        {left}
      </div>
      {(right || primaryAction) && (
        <div className="flex flex-wrap items-center gap-2">
          {right}
          {primaryAction}
        </div>
      )}
    </div>
  );
}

export function FilterPills<T extends string>({
  items,
  active,
  onChange,
  size = 'sm',
}: {
  items: { id: T; label: string; count?: number }[];
  active: T;
  onChange: (id: T) => void;
  size?: 'sm' | 'md';
}) {
  return (
    <div
      className={cn(
        'inline-flex flex-wrap items-center gap-0.5 rounded-md border border-input bg-default-100/90 p-0.5 dark:bg-default-100/50',
        size === 'md' ? 'min-h-9' : 'min-h-8'
      )}
    >
      {items.map((item) => {
        const isActive = item.id === active;
        return (
          <button
            key={item.id}
            type="button"
            onClick={() => onChange(item.id)}
            className={cn(
              'inline-flex items-center gap-1.5 rounded-[4px] font-medium transition-all cursor-pointer',
              size === 'md' ? 'h-[30px] px-3 text-xs' : 'h-[26px] px-2.5 text-xs',
              isActive
                ? 'bg-content1 text-foreground shadow-2xs dark:bg-default-200'
                : 'text-default-500 hover:text-foreground'
            )}
          >
            <span>{item.label}</span>
            {item.count !== undefined && (
              <span className="font-mono text-[10px] tabular-nums opacity-70">
                {item.count}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}

export function ViewModeSwitch({
  mode,
  onChange,
}: {
  mode: 'cards' | 'list';
  onChange: (m: 'cards' | 'list') => void;
}) {
  const { t } = useI18n();
  return (
    <div className="inline-flex h-8 items-center gap-0.5 rounded-md border border-input bg-default-100/90 p-0.5 dark:bg-default-100/50">
      <button
        type="button"
        onClick={() => onChange('cards')}
        title={t('卡片视图')}
        className={cn(
          'inline-flex h-[26px] w-7 items-center justify-center rounded-[4px] transition-all cursor-pointer',
          mode === 'cards'
            ? 'bg-content1 text-foreground shadow-2xs dark:bg-default-200'
            : 'text-default-500 hover:text-foreground'
        )}
      >
        <LayoutGrid className="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        onClick={() => onChange('list')}
        title={t('列表视图')}
        className={cn(
          'inline-flex h-[26px] w-7 items-center justify-center rounded-[4px] transition-all cursor-pointer',
          mode === 'list'
            ? 'bg-content1 text-foreground shadow-2xs dark:bg-default-200'
            : 'text-default-500 hover:text-foreground'
        )}
      >
        <ListIcon className="h-3.5 w-3.5" />
      </button>
    </div>
  );
}

export function ListGroup({
  title,
  count,
  right,
  children,
  className,
}: {
  title?: React.ReactNode;
  count?: number;
  right?: React.ReactNode;
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        'overflow-hidden rounded-xl border border-divider bg-content1',
        className
      )}
    >
      {(title || right) && (
        <div className="flex items-center justify-between gap-3 border-b border-divider/70 bg-default-50/50 px-4 py-2.5">
          <div className="flex items-center gap-2 text-xs font-medium text-default-600">
            {title}
            {count !== undefined && (
              <span className="rounded bg-default-100 px-1.5 py-0.5 font-mono text-[10px] tabular-nums text-default-500">
                {count}
              </span>
            )}
          </div>
          {right}
        </div>
      )}
      <div className="divide-y divide-divider/70">{children}</div>
    </div>
  );
}

const STATUS_DOT: Record<
  'success' | 'warning' | 'danger' | 'muted',
  string
> = {
  success: 'bg-success',
  warning: 'bg-warning',
  danger: 'bg-danger',
  muted: 'bg-default-300',
};

export function ListRow({
  status,
  leading,
  title,
  badges,
  meta,
  footer,
  right,
  onClick,
  className,
}: {
  status?: 'success' | 'warning' | 'danger' | 'muted';
  leading?: React.ReactNode;
  title: React.ReactNode;
  badges?: React.ReactNode;
  meta?: React.ReactNode;
  footer?: React.ReactNode;
  right?: React.ReactNode;
  onClick?: () => void;
  className?: string;
}) {
  return (
    <div
      onClick={onClick}
      className={cn(
        'list-row flex items-center justify-between gap-4 px-4 py-3 transition-colors',
        onClick && 'cursor-pointer',
        className
      )}
    >
      <div className="flex min-w-0 flex-1 items-start gap-3">
        {leading && <div className="mt-0.5 shrink-0">{leading}</div>}
        {status && !leading && (
          <span
            className={cn(
              'mt-2 h-2 w-2 shrink-0 rounded-full',
              STATUS_DOT[status]
            )}
          />
        )}
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-1.5">
            {status && leading && (
              <span
                className={cn(
                  'h-1.5 w-1.5 shrink-0 rounded-full',
                  STATUS_DOT[status]
                )}
              />
            )}
            <span className="truncate text-sm font-medium text-foreground">
              {title}
            </span>
            {badges}
          </div>
          {meta && (
            <div className="mt-0.5 flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-default-500">
              {meta}
            </div>
          )}
          {footer && <div className="mt-2">{footer}</div>}
        </div>
      </div>
      {right && (
        <div
          className="flex shrink-0 items-center gap-1.5"
          onClick={(e) => e.stopPropagation()}
        >
          {right}
        </div>
      )}
    </div>
  );
}

export function BentoCard({
  title,
  subtitle,
  action,
  children,
  className,
  contentClassName,
}: {
  title?: React.ReactNode;
  subtitle?: React.ReactNode;
  action?: React.ReactNode;
  children: React.ReactNode;
  className?: string;
  contentClassName?: string;
}) {
  return (
    <div
      className={cn(
        'flex flex-col overflow-hidden rounded-xl border border-divider/80 bg-content1',
        className
      )}
    >
      {(title || action) && (
        <div className="flex items-center justify-between gap-2 border-b border-divider/70 px-4 py-3">
          <div className="min-w-0">
            <h3 className="truncate text-xs font-semibold text-foreground">
              {title}
            </h3>
            {subtitle && (
              <p className="mt-0.5 truncate text-[11px] text-default-500">
                {subtitle}
              </p>
            )}
          </div>
          {action && <div className="shrink-0">{action}</div>}
        </div>
      )}
      <div className={cn('p-4', contentClassName)}>{children}</div>
    </div>
  );
}

export function MetricBar({
  children,
  cols = 4,
  className,
}: {
  children: React.ReactNode;
  cols?: 2 | 3 | 4;
  className?: string;
}) {
  const colCls =
    cols === 2
      ? 'grid-cols-1 sm:grid-cols-2'
      : cols === 3
      ? 'grid-cols-1 sm:grid-cols-3'
      : 'grid-cols-2 lg:grid-cols-4';
  return (
    <div
      className={cn(
        'grid gap-px overflow-hidden rounded-xl border border-divider/80 bg-divider/70',
        colCls,
        className
      )}
    >
      {children}
    </div>
  );
}

export function MetricCell({
  label,
  value,
  sub,
  tone,
}: {
  label: React.ReactNode;
  value: React.ReactNode;
  sub?: React.ReactNode;
  tone?: 'default' | 'success' | 'warning' | 'danger';
}) {
  const valCls =
    tone === 'success'
      ? 'text-success'
      : tone === 'warning'
      ? 'text-warning'
      : tone === 'danger'
      ? 'text-danger'
      : 'text-foreground';
  return (
    <div className="flex flex-col justify-between bg-content1 px-4 py-3.5">
      <span className="text-[11px] font-medium text-default-500">{label}</span>
      <span
        className={cn(
          'mt-1.5 font-mono text-2xl font-semibold tracking-tight tabular-nums',
          valCls
        )}
      >
        {value}
      </span>
      {sub && <span className="mt-1 text-[11px] text-default-500">{sub}</span>}
    </div>
  );
}

export function EmptyHint({
  icon,
  title,
  description,
  action,
  className,
}: {
  icon?: React.ReactNode;
  title: string;
  description?: string;
  action?: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        'flex flex-col items-center justify-center rounded-xl border border-dashed border-divider bg-content1/60 px-6 py-12 text-center',
        className
      )}
    >
      {icon && (
        <div className="mb-3 flex h-10 w-10 items-center justify-center rounded-full bg-default-100 text-default-500">
          {icon}
        </div>
      )}
      <p className="text-sm font-medium text-foreground">{title}</p>
      {description && (
        <p className="mt-1 max-w-sm text-xs text-default-500">{description}</p>
      )}
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

export function PaginationBar({
  page,
  pageSize,
  total,
  onPageChange,
  onPageSizeChange,
  pageSizeOptions = [10, 20, 50, 100],
  className,
}: {
  page: number;
  pageSize: number;
  total: number;
  onPageChange: (page: number) => void;
  onPageSizeChange?: (pageSize: number) => void;
  pageSizeOptions?: number[];
  className?: string;
}) {
  const { t } = useI18n();
  const totalPages = Math.ceil(total / Math.max(1, pageSize));
  if (totalPages <= 1) return null;

  const current = Math.min(Math.max(1, page), totalPages);
  const pages: (number | '...')[] = [];
  if (totalPages <= 7) {
    for (let i = 1; i <= totalPages; i++) pages.push(i);
  } else {
    pages.push(1);
    if (current > 3) pages.push('...');
    const start = Math.max(2, current - 1);
    const end = Math.min(totalPages - 1, current + 1);
    for (let i = start; i <= end; i++) pages.push(i);
    if (current < totalPages - 2) pages.push('...');
    pages.push(totalPages);
  }

  return (
    <div
      className={cn(
        'sticky bottom-2 z-20 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-divider/90 bg-content1/92 px-3.5 py-2 shadow-lg backdrop-blur-md',
        className
      )}
    >
      <div className="flex items-center gap-2.5 text-xs text-default-500">
        <span className="tabular-nums">
          {t('共 {total} 条 · 第 {page}/{pages} 页', {
            total,
            page: current,
            pages: totalPages,
          })}
        </span>
        {onPageSizeChange && (
          <div className="w-28">
            <Select
              size="sm"
              value={String(pageSize)}
              onValueChange={(val) => onPageSizeChange(Number(val))}
              options={pageSizeOptions.map((s) => ({
                value: String(s),
                label: t('{n} 条/页', { n: s }),
              }))}
            />
          </div>
        )}
      </div>

      <div className="flex items-center gap-1">
        <button
          type="button"
          disabled={current <= 1}
          onClick={() => onPageChange(current - 1)}
          className="inline-flex h-7 w-7 items-center justify-center rounded-md border border-divider bg-background text-default-600 transition-colors hover:bg-default-100 disabled:pointer-events-none disabled:opacity-40 cursor-pointer"
          aria-label={t('上一页')}
        >
          <ChevronLeft className="h-3.5 w-3.5" />
        </button>
        {pages.map((p, idx) =>
          p === '...' ? (
            <span
              key={`ellipsis-${idx}`}
              className="px-1.5 text-xs text-default-400 select-none"
            >
              ...
            </span>
          ) : (
            <button
              key={p}
              type="button"
              onClick={() => onPageChange(p)}
              className={cn(
                'inline-flex h-7 min-w-[28px] items-center justify-center rounded-md px-2 text-xs font-mono tabular-nums transition-colors cursor-pointer',
                p === current
                  ? 'bg-primary text-primary-foreground font-semibold'
                  : 'border border-divider bg-background text-default-600 hover:bg-default-100'
              )}
            >
              {p}
            </button>
          )
        )}
        <button
          type="button"
          disabled={current >= totalPages}
          onClick={() => onPageChange(current + 1)}
          className="inline-flex h-7 w-7 items-center justify-center rounded-md border border-divider bg-background text-default-600 transition-colors hover:bg-default-100 disabled:pointer-events-none disabled:opacity-40 cursor-pointer"
          aria-label={t('下一页')}
        >
          <ChevronRight className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}

export interface MultiSelectOption {
  value: string;
  label: string;
  sub?: string;
}

export function MultiSelectDropdown({
  label,
  options,
  selected,
  onChange,
  placeholder,
  searchable = true,
  size = 'md',
  className,
}: {
  label: string;
  options: MultiSelectOption[];
  selected: string[];
  onChange: (next: string[]) => void;
  placeholder?: string;
  searchable?: boolean;
  size?: 'sm' | 'md';
  className?: string;
}) {
  const { t } = useI18n();
  const [open, setOpen] = React.useState(false);
  const [filterText, setFilterText] = React.useState('');
  const wrapRef = React.useRef<HTMLDivElement>(null);

  React.useEffect(() => {
    if (!open) return;
    function onDocClick(e: MouseEvent) {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    }
    document.addEventListener('mousedown', onDocClick);
    return () => document.removeEventListener('mousedown', onDocClick);
  }, [open]);

  const selectedSet = React.useMemo(() => new Set(selected), [selected]);
  const visibleOptions = React.useMemo(() => {
    const kw = filterText.trim().toLowerCase();
    if (!kw) return options;
    return options.filter(
      (o) =>
        o.label.toLowerCase().includes(kw) ||
        o.value.toLowerCase().includes(kw) ||
        (o.sub && o.sub.toLowerCase().includes(kw))
    );
  }, [options, filterText]);

  const toggleValue = (val: string) => {
    if (selectedSet.has(val)) {
      onChange(selected.filter((v) => v !== val));
    } else {
      onChange([...selected, val]);
    }
  };

  return (
    <div ref={wrapRef} className={cn('relative', className)}>
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className={cn(
          'flex items-center gap-2 rounded-md border px-3 transition-colors cursor-pointer',
          'focus-visible:outline-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/25',
          size === 'sm' ? 'h-8 px-2.5 text-xs' : 'h-9 text-sm',
          open && 'border-ring ring-2 ring-ring/25',
          selected.length > 0
            ? 'border-primary/50 bg-primary/10 text-primary'
            : 'border-input bg-background text-foreground hover:border-default-300'
        )}
      >
        <span className="truncate max-w-[180px]">
          {selected.length > 0
            ? `${label} (${selected.length})`
            : placeholder || label}
        </span>
        {selected.length > 0 ? (
          <span
            role="button"
            tabIndex={0}
            onClick={(e) => {
              e.stopPropagation();
              onChange([]);
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.stopPropagation();
                onChange([]);
              }
            }}
            className="rounded-full p-0.5 hover:bg-primary/20"
            title={t('清空')}
          >
            <X className="h-3.5 w-3.5" />
          </span>
        ) : (
          <ChevronDown className="h-3.5 w-3.5 text-default-400" />
        )}
      </button>

      {open && (
        <div
          className={cn(
            'absolute left-0 z-40 w-64 rounded-xl border border-divider bg-content1 p-2 shadow-xl',
            size === 'sm' ? 'top-9' : 'top-10'
          )}
        >
          {searchable && (
            <div className="relative mb-1.5">
              <Search className="pointer-events-none absolute left-2 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-default-400" />
              <input
                type="text"
                value={filterText}
                onChange={(e) => setFilterText(e.target.value)}
                placeholder={t('筛选...')}
                className="h-7 w-full rounded-md border border-divider bg-background pl-7 pr-2 text-xs text-foreground outline-none focus:border-primary/50"
              />
            </div>
          )}
          <div className="mb-1.5 flex items-center justify-between px-1 text-[11px] text-default-500">
            <span>{t('已选 {n} 项', { n: selected.length })}</span>
            <div className="flex items-center gap-2">
              {options.length > 0 && (
                <button
                  type="button"
                  onClick={() => onChange(options.map((o) => o.value))}
                  className="hover:text-foreground cursor-pointer"
                >
                  {t('全选')}
                </button>
              )}
              {selected.length > 0 && (
                <button
                  type="button"
                  onClick={() => onChange([])}
                  className="hover:text-danger cursor-pointer"
                >
                  {t('清空')}
                </button>
              )}
            </div>
          </div>
          <div className="max-h-56 space-y-0.5 overflow-y-auto desktop-scrollbar">
            {visibleOptions.length === 0 ? (
              <div className="py-4 text-center text-xs text-default-400">
                {t('暂无可选项')}
              </div>
            ) : (
              visibleOptions.map((opt) => {
                const checked = selectedSet.has(opt.value);
                return (
                  <button
                    key={opt.value}
                    type="button"
                    onClick={() => toggleValue(opt.value)}
                    className={cn(
                      'flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-xs transition-colors cursor-pointer',
                      checked
                        ? 'bg-primary/10 text-foreground'
                        : 'text-default-700 hover:bg-default-100'
                    )}
                  >
                    <span
                      className={cn(
                        'flex h-3.5 w-3.5 shrink-0 items-center justify-center rounded border',
                        checked
                          ? 'border-primary bg-primary text-primary-foreground'
                          : 'border-default-300 bg-background'
                      )}
                    >
                      {checked && <Check className="h-2.5 w-2.5" />}
                    </span>
                    <span className="min-w-0 flex-1 truncate">{opt.label}</span>
                    {opt.sub && (
                      <span className="shrink-0 font-mono text-[10px] text-default-400">
                        {opt.sub}
                      </span>
                    )}
                  </button>
                );
              })
            )}
          </div>
        </div>
      )}
    </div>
  );
}
