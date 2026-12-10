import * as React from 'react';
import { X } from 'lucide-react';
import { cn } from '../../lib/utils';
import { useI18n } from '../../lib/i18n';

export function Modal({
  open,
  onClose,
  title,
  description,
  children,
  footer,
  onSubmit,
  maxWidth = 'max-w-xl',
  bodyClassName,
}: {
  open: boolean;
  onClose: () => void;
  title: React.ReactNode;
  description?: React.ReactNode;
  children: React.ReactNode;
  footer?: React.ReactNode;
  onSubmit?: React.FormEventHandler<HTMLFormElement>;
  maxWidth?: string;
  bodyClassName?: string;
}) {
  const { t } = useI18n();
  React.useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  const bodyEl = (
    <div
      className={cn(
        'min-h-0 flex-1 overflow-y-auto px-5 py-4 sm:px-6 desktop-scrollbar',
        bodyClassName
      )}
    >
      {children}
    </div>
  );

  const footerEl = footer ? (
    <div className="shrink-0 flex flex-wrap items-center justify-end gap-2 border-t border-divider/70 bg-default-50/40 px-5 py-3.5 sm:px-6">
      {footer}
    </div>
  ) : null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-[2px]"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        className={cn(
          'relative flex max-h-[88vh] w-full flex-col overflow-hidden rounded-xl border border-divider bg-content1 text-foreground shadow-2xl',
          maxWidth
        )}
      >
        {/* Fixed Header */}
        <div className="shrink-0 flex items-start justify-between gap-4 border-b border-divider/70 px-5 py-4 sm:px-6">
          <div className="min-w-0">
            <h3 className="text-base font-semibold leading-tight text-foreground">
              {title}
            </h3>
            {description && (
              <p className="mt-1 text-xs text-default-500">{description}</p>
            )}
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t('关闭')}
            className="shrink-0 rounded-md p-1 text-default-400 transition-colors hover:bg-default-100 hover:text-foreground cursor-pointer"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Scrollable Middle + Fixed Footer */}
        {onSubmit ? (
          <form
            onSubmit={onSubmit}
            className="flex min-h-0 flex-1 flex-col overflow-hidden"
          >
            {bodyEl}
            {footerEl}
          </form>
        ) : (
          <>
            {bodyEl}
            {footerEl}
          </>
        )}
      </div>
    </div>
  );
}

export function Drawer({
  open,
  onClose,
  title,
  description,
  children,
  footer,
  maxWidth = 'max-w-2xl',
}: {
  open: boolean;
  onClose: () => void;
  title: React.ReactNode;
  description?: React.ReactNode;
  children: React.ReactNode;
  footer?: React.ReactNode;
  maxWidth?: string;
}) {
  const { t } = useI18n();
  React.useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex justify-end bg-black/45 backdrop-blur-[2px]"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        className={cn(
          'flex h-full w-full flex-col overflow-hidden border-l border-divider bg-content1 text-foreground shadow-2xl',
          maxWidth
        )}
      >
        {/* Fixed Header */}
        <div className="shrink-0 flex items-start justify-between gap-4 border-b border-divider/70 px-6 py-4">
          <div className="min-w-0">
            <h3 className="text-base font-semibold text-foreground">{title}</h3>
            {description && (
              <p className="mt-0.5 text-xs text-default-500">{description}</p>
            )}
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t('关闭')}
            className="shrink-0 rounded-md p-1.5 text-default-400 transition-colors hover:bg-default-100 hover:text-foreground cursor-pointer"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Scrollable Middle */}
        <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5 desktop-scrollbar">
          {children}
        </div>

        {/* Fixed Footer */}
        {footer && (
          <div className="shrink-0 flex flex-wrap items-center justify-between gap-2 border-t border-divider/70 bg-default-50/40 px-6 py-3.5">
            {footer}
          </div>
        )}
      </div>
    </div>
  );
}
