import * as React from 'react';
import { CheckCircle2, AlertCircle, Info, X } from 'lucide-react';
import { cn } from '../../lib/utils';

type ToastTone = 'success' | 'error' | 'info';

interface ToastItem {
  id: number;
  tone: ToastTone;
  message: string;
}

type Listener = (items: ToastItem[]) => void;

let seq = 1;
let queue: ToastItem[] = [];
const listeners = new Set<Listener>();

function emit() {
  for (const fn of listeners) fn([...queue]);
}

function push(tone: ToastTone, message: string) {
  const id = seq++;
  queue = [...queue.slice(-3), { id, tone, message }];
  emit();
  window.setTimeout(() => {
    dismiss(id);
  }, 3200);
}

function dismiss(id: number) {
  queue = queue.filter((t) => t.id !== id);
  emit();
}

export const toast = {
  success: (msg: string) => push('success', msg),
  error: (msg: string) => push('error', msg),
  info: (msg: string) => push('info', msg),
};

export function Toaster() {
  const [items, setItems] = React.useState<ToastItem[]>([]);

  React.useEffect(() => {
    listeners.add(setItems);
    return () => {
      listeners.delete(setItems);
    };
  }, []);

  if (items.length === 0) return null;

  return (
    <div className="fixed bottom-4 right-4 z-[80] flex flex-col gap-2 max-w-sm w-[calc(100%-2rem)] pointer-events-none">
      {items.map((item) => (
        <div
          key={item.id}
          className={cn(
            'pointer-events-auto flex items-center gap-2.5 rounded-lg border border-divider bg-content1 px-3.5 py-2.5 text-sm text-foreground shadow-lg transition-all',
            item.tone === 'error' && 'border-danger/35',
            item.tone === 'success' && 'border-success/35'
          )}
        >
          {item.tone === 'success' ? (
            <CheckCircle2 className="h-4 w-4 shrink-0 text-success" />
          ) : item.tone === 'error' ? (
            <AlertCircle className="h-4 w-4 shrink-0 text-danger" />
          ) : (
            <Info className="h-4 w-4 shrink-0 text-default-500" />
          )}
          <span className="flex-1 text-xs leading-snug">{item.message}</span>
          <button
            type="button"
            onClick={() => dismiss(item.id)}
            className="rounded p-0.5 text-default-400 hover:bg-default-100 hover:text-foreground cursor-pointer"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      ))}
    </div>
  );
}
