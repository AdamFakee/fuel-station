import * as React from 'react';
import { cn } from '@/lib/utils';

export type StatTone = 'neutral' | 'primary' | 'success' | 'danger' | 'warning' | 'info' | 'error';

const TONE_CLASSES: Record<StatTone, { icon: string; value: string }> = {
  neutral: { icon: 'bg-muted text-muted-foreground', value: 'text-foreground' },
  primary: { icon: 'bg-primary/10 text-primary', value: 'text-foreground' },
  success: { icon: 'bg-emerald-500/10 text-emerald-600', value: 'text-foreground' },
  danger: { icon: 'bg-red-500/10 text-red-600', value: 'text-foreground' },
  error: { icon: 'bg-red-500/10 text-red-600', value: 'text-foreground' },
  warning: { icon: 'bg-amber-500/10 text-amber-600', value: 'text-foreground' },
  info: { icon: 'bg-sky-500/10 text-sky-600', value: 'text-foreground' },
};

interface StatCardProps {
  label?: string;
  /** Tên cũ của `label`. */
  title?: string;
  /** Dòng nhỏ dưới số. */
  subtitle?: string;
  value: React.ReactNode;
  /** Component icon, hoặc phần tử đã dựng sẵn (`<Server />`). */
  icon: React.ComponentType<{ className?: string }> | React.ReactElement;
  tone?: StatTone;
  className?: string;
}

/** Thẻ số liệu dùng chung: nhãn nhỏ ở trên, số lớn ở dưới, icon trong ô màu nhạt bên phải. Màu chỉ nằm ở icon, số luôn đọc rõ. */
export function StatCard({ label, title, subtitle, value, icon, tone = 'neutral', className }: StatCardProps) {
  const classes = TONE_CLASSES[tone];
  return (
    <div className={cn('flex items-center justify-between gap-3 rounded-xl border bg-card px-5 py-4 shadow-xs', className)}>
      <div className="min-w-0">
        <p className="text-xs font-medium leading-snug text-muted-foreground">{label ?? title}</p>
        <p className={cn('mt-1 truncate text-2xl font-bold tabular-nums tracking-tight', classes.value)}>{value}</p>
        {subtitle && <p className="text-xs leading-snug text-muted-foreground">{subtitle}</p>}
      </div>
      <div className={cn('flex h-10 w-10 shrink-0 items-center justify-center rounded-lg', classes.icon)}>
        {React.isValidElement(icon) ? icon : React.createElement(icon as React.ComponentType<{ className?: string }>, { className: 'h-5 w-5' })}
      </div>
    </div>
  );
}
