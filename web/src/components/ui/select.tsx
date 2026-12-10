import * as React from 'react';
import { createPortal } from 'react-dom';
import { Check, ChevronDown, Search, X } from 'lucide-react';
import { cn } from '../../lib/utils';
import { useI18n } from '../../lib/i18n';

export interface SelectOption {
  value: string;
  label: string;
  description?: string;
  disabled?: boolean;
  group?: string;
}

export interface SelectProps {
  value?: string | number | readonly string[];
  defaultValue?: string;
  onChange?: (event: React.ChangeEvent<HTMLSelectElement>) => void;
  onValueChange?: (value: string) => void;
  label?: React.ReactNode;
  hint?: React.ReactNode;
  placeholder?: string;
  options?: SelectOption[];
  children?: React.ReactNode;
  disabled?: boolean;
  required?: boolean;
  searchable?: boolean;
  clearable?: boolean;
  name?: string;
  id?: string;
  className?: string;
  popoverClassName?: string;
  size?: 'sm' | 'md';
}

function extractText(node: React.ReactNode): string {
  if (node === null || node === undefined || typeof node === 'boolean') {
    return '';
  }
  if (typeof node === 'string' || typeof node === 'number') {
    return String(node);
  }
  if (Array.isArray(node)) {
    return node.map(extractText).join('');
  }
  if (React.isValidElement(node)) {
    return extractText((node.props as { children?: React.ReactNode }).children);
  }
  return '';
}

function parseChildrenOptions(
  nodes: React.ReactNode,
  groupName?: string,
  out: SelectOption[] = []
): SelectOption[] {
  React.Children.forEach(nodes, (child) => {
    if (child === null || child === undefined || typeof child === 'boolean') {
      return;
    }
    if (Array.isArray(child)) {
      parseChildrenOptions(child, groupName, out);
      return;
    }
    if (!React.isValidElement(child)) return;

    if (child.type === React.Fragment) {
      parseChildrenOptions(
        (child.props as { children?: React.ReactNode }).children,
        groupName,
        out
      );
      return;
    }

    if (child.type === 'optgroup') {
      const p = child.props as { label?: string; children?: React.ReactNode };
      parseChildrenOptions(p.children, p.label, out);
      return;
    }

    if (child.type === 'option') {
      const p = child.props as React.OptionHTMLAttributes<HTMLOptionElement> & {
        'data-description'?: string;
      };
      const label = extractText(p.children).trim();
      const val =
        p.value !== undefined && p.value !== null ? String(p.value) : label;
      out.push({
        value: val,
        label: label || val,
        description: p['data-description'],
        disabled: Boolean(p.disabled),
        group: groupName,
      });
    }
  });
  return out;
}

export const Select = React.forwardRef<HTMLButtonElement, SelectProps>(
  (
    {
      value,
      defaultValue,
      onChange,
      onValueChange,
      label,
      hint,
      placeholder,
      options: propOptions,
      children,
      disabled = false,
      required = false,
      searchable,
      clearable = false,
      name,
      id,
      className,
      popoverClassName,
      size = 'md',
    },
    ref
  ) => {
    const generatedId = React.useId();
    const { t } = useI18n();
    const resolvedPlaceholder = placeholder ?? t('请选择...');
    const controlId = id || generatedId;

    const triggerRef = React.useRef<HTMLButtonElement | null>(null);
    const popoverRef = React.useRef<HTMLDivElement | null>(null);
    const searchInputRef = React.useRef<HTMLInputElement | null>(null);
    const optionRefs = React.useRef<Array<HTMLButtonElement | null>>([]);

    const setMergedRef = React.useCallback(
      (node: HTMLButtonElement | null) => {
        triggerRef.current = node;
        if (typeof ref === 'function') ref(node);
        else if (ref) (ref as React.MutableRefObject<HTMLButtonElement | null>).current = node;
      },
      [ref]
    );

    const allOptions = React.useMemo(() => {
      if (propOptions && propOptions.length > 0) return propOptions;
      return parseChildrenOptions(children);
    }, [propOptions, children]);

    const isControlled = value !== undefined;
    const [internalVal, setInternalVal] = React.useState(defaultValue ?? '');
    const currentValue = isControlled ? String(value ?? '') : internalVal;

    const [open, setOpen] = React.useState(false);
    const [query, setQuery] = React.useState('');
    const [highlighted, setHighlighted] = React.useState<number>(-1);
    const [coords, setCoords] = React.useState<{
      top?: number;
      bottom?: number;
      left: number;
      width: number;
      maxWidth: number;
      maxHeight: number;
      placement: 'bottom' | 'top';
    } | null>(null);

    const showSearch = searchable ?? allOptions.length >= 8;

    const visibleOptions = React.useMemo(() => {
      const q = query.trim().toLowerCase();
      if (!q) return allOptions;
      return allOptions.filter(
        (opt) =>
          opt.label.toLowerCase().includes(q) ||
          opt.value.toLowerCase().includes(q) ||
          (opt.description && opt.description.toLowerCase().includes(q))
      );
    }, [allOptions, query]);

    const selectedOption = React.useMemo(
      () => allOptions.find((o) => o.value === currentValue),
      [allOptions, currentValue]
    );

    const updatePosition = React.useCallback(() => {
      const btn = triggerRef.current;
      if (!btn) return;
      const rect = btn.getBoundingClientRect();
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const spaceBelow = vh - rect.bottom - 10;
      const spaceAbove = rect.top - 10;
      const preferredMax = 280;

      const openUp = spaceBelow < 180 && spaceAbove > spaceBelow;
      const maxHeight = Math.max(
        120,
        Math.min(preferredMax, openUp ? spaceAbove : spaceBelow)
      );

      const minWidth = Math.max(rect.width, 144);
      const maxWidth = Math.max(minWidth, Math.min(vw - 16, 420));
      const clampedLeft = Math.min(Math.max(8, rect.left), vw - minWidth - 8);

      if (openUp) {
        setCoords({
          bottom: vh - rect.top + 4,
          left: clampedLeft,
          width: minWidth,
          maxWidth,
          maxHeight,
          placement: 'top',
        });
      } else {
        setCoords({
          top: rect.bottom + 4,
          left: clampedLeft,
          width: minWidth,
          maxWidth,
          maxHeight,
          placement: 'bottom',
        });
      }
    }, []);

    React.useLayoutEffect(() => {
      if (!open) return;
      updatePosition();
      const idx = visibleOptions.findIndex(
        (o) => o.value === currentValue && !o.disabled
      );
      setHighlighted(
        idx >= 0 ? idx : visibleOptions.findIndex((o) => !o.disabled)
      );
    }, [open, updatePosition]);

    React.useEffect(() => {
      if (!open) {
        setQuery('');
        return;
      }

      if (showSearch) {
        requestAnimationFrame(() => searchInputRef.current?.focus());
      }

      const onPointerDown = (e: MouseEvent | TouchEvent) => {
        const target = e.target as Node | null;
        if (!target) return;
        if (
          triggerRef.current?.contains(target) ||
          popoverRef.current?.contains(target)
        ) {
          return;
        }
        setOpen(false);
      };

      const onScrollOrResize = (e: Event) => {
        if (
          e.type === 'scroll' &&
          popoverRef.current &&
          e.target instanceof Node &&
          popoverRef.current.contains(e.target)
        ) {
          return;
        }
        updatePosition();
      };

      document.addEventListener('mousedown', onPointerDown);
      document.addEventListener('touchstart', onPointerDown);
      window.addEventListener('resize', onScrollOrResize);
      window.addEventListener('scroll', onScrollOrResize, true);
      return () => {
        document.removeEventListener('mousedown', onPointerDown);
        document.removeEventListener('touchstart', onPointerDown);
        window.removeEventListener('resize', onScrollOrResize);
        window.removeEventListener('scroll', onScrollOrResize, true);
      };
    }, [open, showSearch, updatePosition]);

    React.useEffect(() => {
      if (!open || highlighted < 0) return;
      optionRefs.current[highlighted]?.scrollIntoView({ block: 'nearest' });
    }, [open, highlighted]);

    const commitValue = (nextVal: string) => {
      if (!isControlled) setInternalVal(nextVal);
      onValueChange?.(nextVal);
      if (onChange) {
        const syntheticEvent = {
          target: { value: nextVal, name: name ?? '' },
          currentTarget: { value: nextVal, name: name ?? '' },
        } as unknown as React.ChangeEvent<HTMLSelectElement>;
        onChange(syntheticEvent);
      }
      setOpen(false);
      requestAnimationFrame(() => triggerRef.current?.focus());
    };

    const moveHighlight = (delta: 1 | -1) => {
      if (visibleOptions.length === 0) return;
      let next = highlighted;
      for (let i = 0; i < visibleOptions.length; i++) {
        next =
          (next + delta + visibleOptions.length) % visibleOptions.length;
        if (!visibleOptions[next].disabled) {
          setHighlighted(next);
          return;
        }
      }
    };

    const handleKeyDown = (e: React.KeyboardEvent) => {
      if (disabled) return;
      if (!open) {
        if (
          e.key === 'ArrowDown' ||
          e.key === 'ArrowUp' ||
          e.key === 'Enter' ||
          e.key === ' '
        ) {
          e.preventDefault();
          setOpen(true);
        }
        return;
      }

      if (e.key === 'Escape') {
        e.preventDefault();
        setOpen(false);
        triggerRef.current?.focus();
      } else if (e.key === 'Tab') {
        setOpen(false);
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        moveHighlight(1);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        moveHighlight(-1);
      } else if (e.key === 'Home') {
        e.preventDefault();
        setHighlighted(visibleOptions.findIndex((o) => !o.disabled));
      } else if (e.key === 'End') {
        e.preventDefault();
        for (let i = visibleOptions.length - 1; i >= 0; i--) {
          if (!visibleOptions[i].disabled) {
            setHighlighted(i);
            break;
          }
        }
      } else if (e.key === 'Enter') {
        e.preventDefault();
        const item = visibleOptions[highlighted];
        if (item && !item.disabled) commitValue(item.value);
      }
    };

    // Group visible options cleanly while preserving flat indices for keyboard navigation
    let lastGroup: string | undefined;

    const triggerEl = (
      <div className="relative">
        {/* Hidden input preserves native HTML5 `required` form validation */}
        {required && (
          <input
            tabIndex={-1}
            aria-hidden="true"
            required
            value={currentValue}
            onChange={() => {}}
            className="pointer-events-none absolute inset-x-0 bottom-0 h-0 w-full opacity-0"
          />
        )}

        <button
          ref={setMergedRef}
          id={controlId}
          type="button"
          role="combobox"
          aria-expanded={open}
          aria-haspopup="listbox"
          disabled={disabled}
          onClick={() => !disabled && setOpen((v) => !v)}
          onKeyDown={handleKeyDown}
          className={cn(
            'flex w-full items-center justify-between gap-2 rounded-md border border-input bg-background px-3 text-left text-sm text-foreground transition-colors cursor-pointer',
            size === 'sm' ? 'h-8 text-xs' : 'h-9',
            'hover:border-default-300',
            'focus-visible:outline-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/25',
            open && 'border-ring ring-2 ring-ring/25',
            'disabled:cursor-not-allowed disabled:opacity-50',
            className
          )}
        >
          <span
            className={cn(
              'min-w-0 flex-1 truncate',
              !selectedOption && 'text-default-400',
              selectedOption?.value === '' && 'text-default-500'
            )}
          >
            {selectedOption ? selectedOption.label : resolvedPlaceholder}
          </span>

          <span className="flex shrink-0 items-center gap-1">
            {clearable && currentValue && !disabled && (
              <span
                role="button"
                tabIndex={-1}
                onMouseDown={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  commitValue('');
                }}
                className="rounded p-0.5 text-default-400 hover:bg-default-100 hover:text-foreground"
              >
                <X className="h-3 w-3" />
              </span>
            )}
            <ChevronDown
              className={cn(
                'h-4 w-4 shrink-0 text-default-400 transition-transform duration-150',
                open && 'rotate-180 text-foreground'
              )}
            />
          </span>
        </button>

        {open &&
          coords &&
          typeof document !== 'undefined' &&
          createPortal(
            <div
              ref={popoverRef}
              role="listbox"
              onKeyDown={handleKeyDown}
              style={{
                position: 'fixed',
                top: coords.top,
                bottom: coords.bottom,
                left: coords.left,
                minWidth: coords.width,
                maxWidth: coords.maxWidth,
                zIndex: 70,
              }}
              className={cn(
                'flex flex-col overflow-hidden rounded-lg border border-divider bg-content1 text-foreground shadow-xl',
                'ui-fade-in',
                popoverClassName
              )}
            >
              {showSearch && (
                <div className="shrink-0 flex items-center gap-1.5 border-b border-divider/70 px-2.5 py-2">
                  <Search className="h-3.5 w-3.5 shrink-0 text-default-400" />
                  <input
                    ref={searchInputRef}
                    value={query}
                    onChange={(e) => {
                      setQuery(e.target.value);
                      setHighlighted(0);
                    }}
                    placeholder={t('筛选选项...')}
                    className="h-5 w-full bg-transparent text-xs text-foreground placeholder:text-default-400 outline-none"
                  />
                  {query && (
                    <button
                      type="button"
                      onClick={() => setQuery('')}
                      className="text-default-400 hover:text-foreground cursor-pointer"
                    >
                      <X className="h-3 w-3" />
                    </button>
                  )}
                </div>
              )}

              <div
                style={{ maxHeight: coords.maxHeight }}
                className="overflow-y-auto p-1 desktop-scrollbar"
              >
                {visibleOptions.length === 0 ? (
                  <div className="px-3 py-4 text-center text-xs text-default-400">
                    {t('无匹配选项')}
                  </div>
                ) : (
                  visibleOptions.map((opt, idx) => {
                    const isSelected = opt.value === currentValue;
                    const isHighlighted = idx === highlighted;
                    const showGroupHeader =
                      opt.group && opt.group !== lastGroup;
                    if (opt.group) lastGroup = opt.group;

                    return (
                      <React.Fragment key={`${opt.value}-${idx}`}>
                        {showGroupHeader && (
                          <div className="px-2.5 pb-1 pt-2 text-[10px] font-semibold uppercase tracking-wider text-default-400">
                            {opt.group}
                          </div>
                        )}
                        <button
                          ref={(el) => {
                            optionRefs.current[idx] = el;
                          }}
                          type="button"
                          role="option"
                          aria-selected={isSelected}
                          disabled={opt.disabled}
                          onMouseEnter={() =>
                            !opt.disabled && setHighlighted(idx)
                          }
                          onClick={() => !opt.disabled && commitValue(opt.value)}
                          className={cn(
                            'flex w-full items-center justify-between gap-2 rounded-md px-2.5 py-1.5 text-left text-xs sm:text-[13px] transition-colors',
                            opt.disabled
                              ? 'cursor-not-allowed opacity-45'
                              : 'cursor-pointer',
                            isHighlighted &&
                              !opt.disabled &&
                              'bg-default-100 text-foreground',
                            isSelected && 'font-medium text-foreground',
                            !isSelected && !isHighlighted && 'text-default-700'
                          )}
                        >
                          <span className="min-w-0 flex-1">
                            <span className="block truncate">{opt.label}</span>
                            {opt.description && (
                              <span className="block truncate text-[11px] font-normal text-default-400">
                                {opt.description}
                              </span>
                            )}
                          </span>
                          <Check
                            className={cn(
                              'h-3.5 w-3.5 shrink-0 transition-opacity',
                              isSelected
                                ? 'opacity-100 text-foreground'
                                : 'opacity-0'
                            )}
                          />
                        </button>
                      </React.Fragment>
                    );
                  })
                )}
              </div>
            </div>,
            document.body
          )}
      </div>
    );

    if (!label && !hint) return triggerEl;

    return (
      <div className="space-y-1.5">
        {label && (
          <label
            htmlFor={controlId}
            className="block text-xs font-medium text-default-600"
          >
            {label}
          </label>
        )}
        {triggerEl}
        {hint && (
          <span className="block text-[11px] text-default-500">{hint}</span>
        )}
      </div>
    );
  }
);
Select.displayName = 'Select';
