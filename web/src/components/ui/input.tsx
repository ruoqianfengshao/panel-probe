import * as React from 'react';
import { cn } from '../../lib/utils';

function isNumericDraftConsistent(
  draft: string,
  propValue: React.InputHTMLAttributes<HTMLInputElement>['value']
): boolean {
  if (propValue === undefined || propValue === null || Array.isArray(propValue)) {
    return false;
  }
  if (draft === '') {
    return (
      propValue === '' ||
      propValue === 0 ||
      propValue === '0' ||
      (typeof propValue === 'number' && Number.isNaN(propValue))
    );
  }
  if (String(propValue) === draft) return true;
  if (propValue === '') return false;
  const draftNum = Number(draft);
  const propNum = Number(propValue);
  return !Number.isNaN(draftNum) && !Number.isNaN(propNum) && draftNum === propNum;
}

export const Input = React.forwardRef<
  HTMLInputElement,
  React.InputHTMLAttributes<HTMLInputElement> & { label?: string; hint?: string }
>(
  (
    { label, hint, className, type, value, onChange, onFocus, onBlur, ...props },
    ref
  ) => {
    const isControlledNumber = type === 'number' && value !== undefined;
    const [isFocused, setIsFocused] = React.useState(false);
    const [draft, setDraft] = React.useState<string | null>(null);

    const useDraft =
      isControlledNumber &&
      isFocused &&
      draft !== null &&
      isNumericDraftConsistent(draft, value);

    React.useEffect(() => {
      if (
        draft !== null &&
        (!isFocused || !isControlledNumber || !isNumericDraftConsistent(draft, value))
      ) {
        setDraft(null);
      }
    }, [draft, isFocused, isControlledNumber, value]);

    const handleFocus = (e: React.FocusEvent<HTMLInputElement>) => {
      if (isControlledNumber) {
        setIsFocused(true);
      }
      onFocus?.(e);
    };

    const handleBlur = (e: React.FocusEvent<HTMLInputElement>) => {
      if (isControlledNumber) {
        setIsFocused(false);
        setDraft(null);
      }
      onBlur?.(e);
    };

    const handleChange = (e: React.ChangeEvent<HTMLInputElement>) => {
      if (isControlledNumber) {
        setDraft(e.target.value);
      }
      onChange?.(e);
    };

    const inputEl = (
      <input
        ref={ref}
        type={type}
        className={cn(
          'flex h-9 w-full rounded-md border border-input bg-background px-3 py-1 text-sm text-foreground transition-colors',
          'placeholder:text-default-400',
          'focus-visible:outline-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/25',
          'disabled:cursor-not-allowed disabled:opacity-50',
          className
        )}
        onFocus={handleFocus}
        onBlur={handleBlur}
        onChange={handleChange}
        {...(value !== undefined
          ? { value: useDraft ? draft : value }
          : {})}
        {...props}
      />
    );

    if (!label && !hint) return inputEl;

    return (
      <label className="block space-y-1.5">
        {label && (
          <span className="block text-xs font-medium text-default-600">
            {label}
          </span>
        )}
        {inputEl}
        {hint && <span className="block text-[11px] text-default-500">{hint}</span>}
      </label>
    );
  }
);
Input.displayName = 'Input';

export { Select, type SelectOption, type SelectProps } from './select';

export const Textarea = React.forwardRef<
  HTMLTextAreaElement,
  React.TextareaHTMLAttributes<HTMLTextAreaElement> & { label?: string }
>(({ label, className, ...props }, ref) => {
  const areaEl = (
    <textarea
      ref={ref}
      className={cn(
        'flex min-h-[84px] w-full rounded-md border border-input bg-background px-3 py-2 font-mono text-xs text-foreground transition-colors',
        'placeholder:text-default-400',
        'focus-visible:outline-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/25',
        'disabled:cursor-not-allowed disabled:opacity-50',
        className
      )}
      {...props}
    />
  );

  if (!label) return areaEl;

  return (
    <label className="block space-y-1.5">
      <span className="block text-xs font-medium text-default-600">{label}</span>
      {areaEl}
    </label>
  );
});
Textarea.displayName = 'Textarea';

export function Switch({
  checked,
  onCheckedChange,
  label,
  disabled,
  size = 'md',
}: {
  checked: boolean;
  onCheckedChange: (next: boolean) => void;
  label?: string;
  disabled?: boolean;
  size?: 'sm' | 'md';
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={() => onCheckedChange(!checked)}
      className={cn(
        'inline-flex items-center gap-2 cursor-pointer disabled:cursor-not-allowed disabled:opacity-50'
      )}
    >
      <span
        className={cn(
          'relative inline-flex shrink-0 items-center rounded-full border transition-colors',
          size === 'sm' ? 'h-4 w-7' : 'h-5 w-9',
          checked
            ? 'border-primary bg-primary'
            : 'border-divider bg-default-200 dark:bg-default-100'
        )}
      >
        <span
          className={cn(
            'inline-block rounded-full shadow-xs transition-transform',
            size === 'sm' ? 'h-3 w-3' : 'h-3.5 w-3.5',
            checked
              ? cn(
                  'bg-primary-foreground',
                  size === 'sm' ? 'translate-x-3.5' : 'translate-x-4.5'
                )
              : 'translate-x-0.5 bg-foreground/70 dark:bg-default-500'
          )}
        />
      </span>
      {label && <span className="text-xs text-default-700">{label}</span>}
    </button>
  );
}
