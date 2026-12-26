import type { ReactNode } from 'react';
import { PanelRightClose, PanelRightOpen } from 'lucide-react';

import { Button } from '@/components/ui/button';
import { Separator } from '@/components/ui/separator';
import { ScrollArea } from '@/components/ui/scroll-area';
import { useUiStore } from '@/stores/ui-store';
import { cn } from '@/utils/cn';

/**
 * Right-hand detail panel. Shows a title, optional subtitle, optional actions
 * and free-form content. When nothing is selected, the caller renders a
 * guidance state inside it.
 */
export function DetailPanel({
  title,
  subtitle,
  actions,
  children,
  className,
}: {
  title?: string;
  subtitle?: string;
  actions?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <div className={cn('flex h-full min-h-0 flex-col bg-background', className)}>
      {title ? (
        <>
          <div className="flex items-start justify-between gap-2 px-5 py-4">
            <div className="min-w-0">
              <p className="truncate text-[14px] font-semibold">{title}</p>
              {subtitle ? (
                <p className="mt-0.5 truncate text-xs text-muted-foreground" title={subtitle}>
                  {subtitle}
                </p>
              ) : null}
            </div>
            {actions ? <div className="flex shrink-0 items-center gap-1">{actions}</div> : null}
          </div>
          <Separator />
        </>
      ) : null}
      <ScrollArea className="min-h-0 flex-1 px-5 py-4">{children}</ScrollArea>
    </div>
  );
}

/** Key/value row used inside the detail panel. */
export function DetailRow({
  label,
  children,
  mono = false,
}: {
  label: string;
  children: ReactNode;
  mono?: boolean;
}) {
  return (
    <div className="flex flex-col gap-0.5 py-1.5">
      <dt className="text-[11px] uppercase tracking-wide text-muted-foreground">{label}</dt>
      <dd className={cn('break-words text-[13px]', mono && 'font-mono text-xs')}>{children}</dd>
    </div>
  );
}

/** Section wrapper inside the detail panel. */
export function DetailSection({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mb-4">
      <h3 className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
        {title}
      </h3>
      <div>{children}</div>
    </section>
  );
}

/** Guidance shown in the detail panel when nothing is selected. */
export function DetailEmpty({ text = '从列表中选择一项查看详细信息' }: { text?: string }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-2 px-6 text-center">
      <p className="text-xs leading-relaxed text-muted-foreground">{text}</p>
    </div>
  );
}

/** Collapse/expand control for the detail panel (icon button in the sidebar). */
export function DetailPanelToggle() {
  const open = useUiStore((state) => state.detailPanelOpen);
  const setOpen = useUiStore((state) => state.setDetailPanelOpen);
  return (
    <Button
      variant="ghost"
      size="icon-sm"
      onClick={() => setOpen(!open)}
      aria-pressed={open}
      title={open ? '隐藏详情面板' : '显示详情面板'}
      aria-label={open ? '隐藏详情面板' : '显示详情面板'}
    >
      {open ? (
        <PanelRightClose className="size-4" aria-hidden />
      ) : (
        <PanelRightOpen className="size-4" aria-hidden />
      )}
    </Button>
  );
}
