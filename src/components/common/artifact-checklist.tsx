import { Check } from 'lucide-react';

import { cn } from '@/utils/cn';
import { formatBytes } from '@/utils/format';
import { artifactFormat, artifactProtectionReason } from '@/utils/artifact-guard';
import type { Artifact } from '@/types';

/**
 * Minimal artifact checklist: checkbox = delete, unchecked = keep.
 * Protected / unattributed artifacts are shown with a 「已保护」 tag and their
 * checkbox is disabled. The list scrolls instead of stretching the dialog.
 */
export function ArtifactChecklist({
  artifacts,
  selected,
  onToggle,
  onSelectAll,
  onClear,
}: {
  artifacts: Artifact[];
  selected: ReadonlySet<string>;
  onToggle: (id: string) => void;
  onSelectAll: () => void;
  onClear: () => void;
}) {
  const deletable = artifacts.filter((artifact) => artifactProtectionReason(artifact) === null);
  const selectedCount = artifacts.filter((artifact) => selected.has(artifact.id)).length;

  return (
    <section>
      <div className="mb-1.5 flex items-center justify-between gap-2">
        <p className="text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">
          产物清单（已选 {selectedCount} / 共 {artifacts.length}）
        </p>
        <span className="flex items-center gap-1">
          <button
            type="button"
            onClick={onSelectAll}
            disabled={deletable.length === 0}
            className="rounded-md px-2 py-0.5 text-[11.5px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-40"
          >
            全选
          </button>
          <button
            type="button"
            onClick={onClear}
            disabled={selectedCount === 0}
            className="rounded-md px-2 py-0.5 text-[11.5px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-40"
          >
            全不选
          </button>
        </span>
      </div>

      {artifacts.length === 0 ? (
        <p className="rounded-lg border border-border px-3 py-2.5 text-[12px] text-muted-foreground">
          该对象暂无可识别的产物文件
        </p>
      ) : (
        <ul className="max-h-60 overflow-y-auto rounded-xl border border-border">
          {artifacts.map((artifact) => {
            const protection = artifactProtectionReason(artifact);
            const blocked = protection !== null;
            const checked = !blocked && selected.has(artifact.id);
            return (
              <li key={artifact.id} className="border-b border-border/50 last:border-b-0">
                <button
                  type="button"
                  role="checkbox"
                  aria-checked={checked}
                  aria-disabled={blocked}
                  disabled={blocked}
                  title={blocked ? `已保护：${protection}，不能删除` : checked ? '取消勾选 = 保留' : '勾选 = 删除'}
                  onClick={() => onToggle(artifact.id)}
                  className={cn(
                    'flex w-full items-center gap-2.5 px-3 py-2 text-left text-[12.5px] transition-colors',
                    blocked ? 'cursor-not-allowed opacity-70' : 'hover:bg-accent/50',
                  )}
                >
                  <span
                    className={cn(
                      'flex size-4 shrink-0 items-center justify-center rounded border transition-colors',
                      blocked
                        ? 'border-muted-foreground/30 bg-muted'
                        : checked
                          ? 'border-primary bg-primary text-primary-foreground'
                          : 'border-muted-foreground/40 bg-background',
                    )}
                  >
                    {checked ? <Check className="size-3" aria-hidden /> : null}
                  </span>
                  <span className="min-w-0 flex-1 truncate" title={artifact.path}>
                    {artifact.name}
                  </span>
                  <span className="shrink-0 text-[11px] text-muted-foreground">{artifactFormat(artifact)}</span>
                  <span className="w-[64px] shrink-0 text-right text-[11px] text-muted-foreground tabular">
                    {formatBytes(artifact.sizeBytes)}
                  </span>
                  {blocked ? (
                    <span
                      className="shrink-0 rounded bg-muted px-1.5 py-0.5 text-[10.5px] text-muted-foreground"
                      title={protection ?? undefined}
                    >
                      已保护
                    </span>
                  ) : null}
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {artifacts.length > 0 && deletable.length === 0 ? (
        <p className="mt-1.5 text-[11px] text-muted-foreground">受保护目录/文件已自动排除，不能勾选。</p>
      ) : null}
    </section>
  );
}
