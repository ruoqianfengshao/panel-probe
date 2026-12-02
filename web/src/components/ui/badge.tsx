import * as React from 'react';
import { cn } from '../../lib/utils';

export type ChipColor =
  | 'default'
  | 'primary'
  | 'secondary'
  | 'success'
  | 'warning'
  | 'danger';

export type ChipVariant = 'flat' | 'solid' | 'bordered' | 'dot' | 'faded';
export type ChipSize = 'sm' | 'md';

const FLAT_COLOR: Record<ChipColor, string> = {
  default: 'bg-default-100 text-default-700',
  primary: 'bg-primary/15 text-primary-700 dark:text-primary',
  secondary: 'bg-secondary/15 text-secondary-700 dark:text-secondary',
  success: 'bg-success/10 text-success-700 dark:text-success-400',
  warning: 'bg-warning/15 text-warning-700 dark:text-warning-400',
  danger: 'bg-danger/10 text-danger-700 dark:text-danger-400',
};

const SOLID_COLOR: Record<ChipColor, string> = {
  default: 'bg-default-500 text-white',
  primary: 'bg-primary text-primary-foreground',
  secondary: 'bg-secondary text-secondary-foreground',
  success: 'bg-success text-white',
  warning: 'bg-warning text-black',
  danger: 'bg-danger text-white',
};

const BORDERED_COLOR: Record<ChipColor, string> = {
  default: 'border border-divider text-default-700 bg-transparent',
  primary: 'border border-primary/40 text-primary bg-transparent',
  secondary: 'border border-secondary/40 text-secondary bg-transparent',
  success: 'border border-success/40 text-success-600 dark:text-success-400 bg-transparent',
  warning: 'border border-warning/40 text-warning-600 dark:text-warning-400 bg-transparent',
  danger: 'border border-danger/40 text-danger-600 dark:text-danger-400 bg-transparent',
};

const DOT_COLOR: Record<ChipColor, string> = {
  default: 'bg-default-400',
  primary: 'bg-primary',
  secondary: 'bg-secondary',
  success: 'bg-success',
  warning: 'bg-warning',
  danger: 'bg-danger',
};

export interface ChipProps extends React.HTMLAttributes<HTMLSpanElement> {
  color?: ChipColor;
  variant?: ChipVariant;
  size?: ChipSize;
}

export function Chip({
  color = 'default',
  variant = 'flat',
  size = 'sm',
  className,
  children,
  ...props
}: ChipProps) {
  const variantCls =
    variant === 'solid'
      ? SOLID_COLOR[color]
      : variant === 'bordered'
      ? BORDERED_COLOR[color]
      : variant === 'dot'
      ? 'border border-divider bg-content1 text-default-700'
      : variant === 'faded'
      ? cn('border border-divider', FLAT_COLOR[color])
      : FLAT_COLOR[color];

  const sizeCls =
    size === 'sm'
      ? 'h-5 px-2 text-[11px] font-medium'
      : 'h-6 px-2.5 text-xs font-medium';

  return (
    <span
      className={cn(
        'inline-flex items-center gap-1.5 whitespace-nowrap rounded-full transition-colors',
        sizeCls,
        variantCls,
        className
      )}
      {...props}
    >
      {variant === 'dot' && (
        <span className={cn('h-1.5 w-1.5 rounded-full', DOT_COLOR[color])} />
      )}
      {children}
    </span>
  );
}

const TONE_MAP: Record<
  'zinc' | 'emerald' | 'amber' | 'rose' | 'indigo',
  ChipColor
> = {
  zinc: 'default',
  emerald: 'success',
  amber: 'warning',
  rose: 'danger',
  indigo: 'secondary',
};

export function Badge({
  tone = 'zinc',
  color,
  variant = 'flat',
  className,
  children,
}: {
  tone?: 'zinc' | 'emerald' | 'amber' | 'rose' | 'indigo';
  color?: ChipColor;
  variant?: ChipVariant;
  className?: string;
  children: React.ReactNode;
}) {
  return (
    <Chip color={color ?? TONE_MAP[tone]} variant={variant} size="sm" className={className}>
      {children}
    </Chip>
  );
}
