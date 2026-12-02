import { cn } from '../../lib/utils';

export { cn } from '../../lib/utils';
export { Button } from './button';
export { Card, CardHeader, CardTitle, CardDescription, CardContent, CardFooter } from './card';
export { Badge, Chip } from './badge';
export { Input, Select, Textarea, Switch } from './input';
export { Modal, Drawer } from './dialog';
export { Table, TableHeader, TableBody, TableRow, TableHead, TableCell } from './table';

export function ProgressBar({ value, max }: { value: number; max: number }) {
  const pct = max > 0 ? Math.min(100, Math.round((value / max) * 100)) : 0;
  const color =
    pct >= 90 ? 'bg-danger' : pct >= 75 ? 'bg-warning' : 'bg-foreground/75';
  return (
    <div className="h-1.5 w-full overflow-hidden rounded-full bg-default-200 dark:bg-default-100">
      <div
        className={cn('h-full rounded-full transition-all duration-300', color)}
        style={{ width: `${pct}%` }}
      />
    </div>
  );
}
