import * as React from 'react';
import { cn } from '../../lib/utils';

export type ButtonVariant =
  | 'default'
  | 'primary'
  | 'destructive'
  | 'danger'
  | 'outline'
  | 'secondary'
  | 'ghost'
  | 'link'
  | 'light'
  | 'flat';

export type ButtonSize = 'default' | 'md' | 'sm' | 'xs' | 'lg' | 'icon' | 'icon-sm';

const VARIANT_CLASSES: Record<ButtonVariant, string> = {
  default:
    'bg-primary text-primary-foreground hover:bg-primary/90',
  primary:
    'bg-primary text-primary-foreground hover:bg-primary/90',
  destructive:
    'bg-danger text-white hover:bg-danger/90 focus-visible:ring-danger/30',
  danger:
    'bg-danger/10 text-danger-600 dark:text-danger-400 border border-danger/25 hover:bg-danger hover:text-white',
  outline:
    'border border-divider bg-background shadow-none hover:bg-default-100 hover:text-foreground',
  secondary:
    'border border-divider bg-content1 text-foreground hover:bg-default-100',
  ghost:
    'text-default-700 hover:bg-default-100 hover:text-foreground',
  link:
    'text-primary underline-offset-4 hover:underline',
  light:
    'bg-transparent text-default-700 hover:bg-default-100 hover:text-foreground',
  flat:
    'bg-default-100 text-foreground hover:bg-default-200',
};

const SIZE_CLASSES: Record<ButtonSize, string> = {
  default: 'h-9 px-4 py-2 text-sm',
  md: 'h-9 px-3.5 py-2 text-sm',
  sm: 'h-8 rounded-md px-3 text-xs',
  xs: 'h-7 rounded-md px-2.5 text-xs',
  lg: 'h-10 rounded-md px-6 text-sm',
  icon: 'h-9 w-9 p-0',
  'icon-sm': 'h-7 w-7 rounded-md p-0',
};

export interface ButtonProps
  extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
}

export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant = 'default', size = 'default', type = 'button', ...props }, ref) => {
    return (
      <button
        ref={ref}
        type={type}
        className={cn(
          'inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-md font-medium cursor-pointer transition-all duration-150',
          'disabled:pointer-events-none disabled:opacity-50',
          'outline-none focus-visible:ring-2 focus-visible:ring-ring/25',
          'active:scale-[0.97]',
          '[&_svg]:pointer-events-none [&_svg]:shrink-0',
          VARIANT_CLASSES[variant],
          SIZE_CLASSES[size],
          className
        )}
        {...props}
      />
    );
  }
);
Button.displayName = 'Button';
