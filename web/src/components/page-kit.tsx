import * as React from 'react';
import { LayoutGrid, List as ListIcon, Search, X } from 'lucide-react';
import { cn } from '../lib/utils';
import { useI18n } from '../lib/i18n';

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
