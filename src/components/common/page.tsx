import type { ReactNode } from 'react';

import { cn } from '@/utils/cn';

/** Uniform page container: consistent max width, padding and vertical rhythm. */
export function PageContainer({
  children,
  className,
  width = 'default',
}: {
  children: ReactNode;
  className?: string;
  width?: 'default' | 'wide';
}) {
  return (
    <div
      className={cn(
        'mx-auto flex w-full flex-col gap-6 px-8 py-7',
        width === 'default' ? 'max-w-[920px]' : 'max-w-[1120px]',
        className,
      )}
    >
      {children}
    </div>
  );
}

/** Page heading block with title, optional description and right-aligned actions. */
export function PageHeader({
  title,
  description,
  actions,
}: {
  title: string;
  description?: string;
  actions?: ReactNode;
}) {
  return (
    <div className="flex items-start justify-between gap-4">
      <div className="min-w-0">
        <h1 className="truncate text-[23px] font-semibold leading-tight tracking-tight">{title}</h1>
        {description ? (
          <p className="mt-1.5 text-[13px] leading-relaxed text-muted-foreground">{description}</p>
        ) : null}
      </div>
      {actions ? <div className="flex shrink-0 items-center gap-2">{actions}</div> : null}
    </div>
  );
}

/** Section heading inside a page. */
export function SectionTitle({
  children,
  action,
  className,
}: {
  children: ReactNode;
  action?: ReactNode;
  className?: string;
}) {
  return (
    <div className={cn('flex items-center justify-between gap-2', className)}>
      <h2 className="text-[12px] font-semibold uppercase tracking-wide text-muted-foreground">
        {children}
      </h2>
      {action}
    </div>
  );
}
