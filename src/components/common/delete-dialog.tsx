import { Button } from '@/components/ui/button';
import { cn } from '@/utils/cn';

export type DeleteAction = 'index' | 'quarantine' | 'purge';

export interface DeleteOption {
  value: DeleteAction;
  label: string;
  description: string;
  /** e.g. "可恢复：隔离区可还原到原路径" / "不可恢复" */
  recoverable: string;
}

export interface DeleteDetail {
  label: string;
  value: string;
  mono?: boolean;
}

const CONFIRM_LABEL: Record<DeleteAction, string> = {
  index: '从列表移除',
  quarantine: '移入隔离区',
  purge: '永久删除',
};

/**
 * Unified dialog for dangerous delete operations. The user must explicitly
 * choose an action every time (`value` starts as null); nothing is remembered.
 */
export function DeleteDialog({
  open,
  title,
  description,
  details,
  options,
  value,
  onChange,
  blocked = [],
  error,
  busy = false,
  onCancel,
  onConfirm,
}: {
  open: boolean;
  title: string;
  description?: string;
  details: DeleteDetail[];
  options: DeleteOption[];
  value: DeleteAction | null;
  onChange: (value: DeleteAction) => void;
  blocked?: string[];
  error?: string | null;
  busy?: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  if (!open) return null;
  const confirmLabel = value ? CONFIRM_LABEL[value] : '请选择处理方式';
  return (
    <div
      className="fixed inset-0 z-[70] flex items-center justify-center bg-black/40 p-4"
      role="dialog"
      aria-modal="true"
      aria-label={title}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !busy) onCancel();
      }}
    >
      <div className="flex max-h-[88vh] w-full max-w-[560px] flex-col overflow-hidden rounded-2xl border border-border bg-popover text-popover-foreground shadow-2xl">
        <div className="border-b border-border px-6 py-4">
          <p className="text-[15px] font-semibold">{title}</p>
          {description ? (
            <p className="mt-1 text-[12.5px] leading-relaxed text-muted-foreground">{description}</p>
          ) : null}
        </div>

        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-6 py-4">
          <dl className="grid grid-cols-[92px_1fr] gap-x-3 gap-y-1.5 text-[12.5px]">
            {details.map((detail) => (
              <div key={detail.label} className="contents">
                <dt className="shrink-0 text-muted-foreground">{detail.label}</dt>
                <dd className={cn('min-w-0 break-all', detail.mono && 'font-mono text-[11.5px]')}>
                  {detail.value}
                </dd>
              </div>
            ))}
          </dl>

          {blocked.length > 0 ? (
            <div className="rounded-lg border border-amber-500/40 bg-amber-500/5 px-3 py-2">
              <p className="text-[12px] font-medium text-amber-700 dark:text-amber-400">部分操作被阻止</p>
              <ul className="mt-1 list-disc pl-4 text-[12px] leading-relaxed text-muted-foreground">
                {blocked.map((item) => (
                  <li key={item}>{item}</li>
                ))}
              </ul>
            </div>
          ) : null}

          <div>
            <p className="mb-1.5 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">
              请选择处理方式（每次删除都需重新选择）
            </p>
            <div className="flex flex-col gap-1.5" role="radiogroup" aria-label="处理方式">
              {options.map((option) => {
                const active = value === option.value;
                return (
                  <button
                    key={option.value}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    onClick={() => onChange(option.value)}
                    className={cn(
                      'rounded-lg border px-3 py-2.5 text-left transition-colors',
                      active
                        ? 'border-primary/50 bg-primary/5'
                        : 'border-border hover:bg-accent/60',
                    )}
                  >
                    <span className="flex items-center gap-2 text-[13px] font-medium">
                      <span
                        className={cn(
                          'inline-flex size-3.5 items-center justify-center rounded-full border',
                          active ? 'border-primary' : 'border-muted-foreground/50',
                        )}
                        aria-hidden
                      >
                        {active ? <span className="size-1.5 rounded-full bg-primary" /> : null}
                      </span>
                      {option.label}
                      {option.value === 'purge' ? (
                        <span className="rounded bg-destructive/10 px-1.5 py-0.5 text-[10.5px] text-destructive">不可恢复</span>
                      ) : null}
                    </span>
                    <span className="mt-1 block pl-[22px] text-[11.5px] leading-relaxed text-muted-foreground">
                      {option.description}
                    </span>
                    <span className="mt-0.5 block pl-[22px] text-[11px] text-muted-foreground">后果：{option.recoverable}</span>
                  </button>
                );
              })}
            </div>
          </div>

          {error ? <p className="rounded-lg border border-destructive/40 bg-destructive/5 px-3 py-2 text-[12px] text-destructive">{error}</p> : null}
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-border px-6 py-3.5">
          <Button variant="outline" size="sm" onClick={onCancel} disabled={busy}>
            取消
          </Button>
          <Button
            size="sm"
            onClick={onConfirm}
            disabled={busy || value === null}
            className={
              value === 'purge'
                ? 'bg-destructive text-destructive-foreground hover:bg-destructive/90'
                : value === 'quarantine'
                  ? 'bg-amber-600 text-white hover:bg-amber-600/90'
                  : undefined
            }
          >
            {busy ? '处理中…' : confirmLabel}
          </Button>
        </div>
      </div>
    </div>
  );
}
