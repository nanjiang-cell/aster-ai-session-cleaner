import { useEffect, type ReactNode } from 'react';
import { X } from 'lucide-react';

import { Button } from '@/components/ui/button';

/** Centered modal used for object details (Agent / session). No side drawer. */
export function Modal({
  title,
  children,
  onClose,
  width = 560,
}: {
  title: string;
  children: ReactNode;
  onClose: () => void;
  width?: number;
}) {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [onClose]);

  return (
    <div
      className="fixed inset-0 z-[65] flex items-center justify-center bg-black/40 p-4"
      role="dialog"
      aria-modal="true"
      aria-label={title}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        className="flex max-h-[86vh] w-full flex-col overflow-hidden rounded-2xl border border-border bg-popover text-popover-foreground shadow-2xl"
        style={{ maxWidth: width }}
      >
        <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border px-5 py-3">
          <p className="truncate text-[14px] font-semibold">{title}</p>
          <Button variant="ghost" size="icon-sm" onClick={onClose} title="关闭（Esc）" aria-label="关闭">
            <X className="size-4" aria-hidden />
          </Button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">{children}</div>
      </div>
    </div>
  );
}
