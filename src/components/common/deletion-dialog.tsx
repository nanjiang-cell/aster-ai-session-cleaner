import { useEffect, useState } from 'react';

import { useDataServices } from '@/app/providers/data-provider';
import { ArtifactChecklist } from '@/components/common/artifact-checklist';
import { Button } from '@/components/ui/button';
import { startDeletion } from '@/services/background-tasks';
import { cn } from '@/utils/cn';
import { isArtifactDeletable } from '@/utils/artifact-guard';
import type { Artifact, DeletionMode, DeletionTarget } from '@/types';

const KIND_LABEL: Record<string, string> = {
  session: '会话',
  artifact: '产物',
  workspace: '工作区',
  agent: 'Agent',
};

/**
 * Minimal batch-deletion dialog (same layout as single-session delete):
 * 删除对象 → 产物清单（逐个勾选；已保护不可选）→ 删除方式（默认移入隔离区，
 * 永久删除需二次确认）→ 取消 / 确认删除。Checked artifacts become explicit
 * `artifact` targets of the unified deletion engine; sessions keep their
 * client-data handling.
 *
 * Confirmation closes the dialog immediately: the batch keeps running in the
 * background and reports progress/result (with a retry action for failed
 * items) in the floating job center.
 */
export function DeletionDialog({
  title,
  targets,
  initialMode,
  onClose,
  onStarted,
}: {
  title: string;
  targets: DeletionTarget[];
  initialMode?: DeletionMode;
  onClose: () => void;
  /** Called once the background job was queued (before the dialog closes). */
  onStarted?: () => void;
}) {
  const services = useDataServices();
  const [mode, setMode] = useState<DeletionMode>(initialMode ?? 'quarantine');
  const [ack, setAck] = useState(false);
  const [artifacts, setArtifacts] = useState<Artifact[]>([]);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [artifactsLoading, setArtifactsLoading] = useState(true);

  const sessionKey = targets
    .filter((target) => target.kind === 'session')
    .map((target) => target.id)
    .join(',');

  useEffect(() => {
    let alive = true;
    setArtifactsLoading(true);
    const sessionIds = sessionKey ? sessionKey.split(',') : [];
    Promise.all(sessionIds.map((sessionId) => services.artifacts.listArtifacts({ sessionId })))
      .then((lists) => {
        if (!alive) return;
        const merged = new Map<string, Artifact>();
        for (const list of lists) for (const artifact of list) merged.set(artifact.id, artifact);
        const all = [...merged.values()];
        setArtifacts(all);
        setSelected(new Set(all.filter(isArtifactDeletable).map((artifact) => artifact.id)));
        setArtifactsLoading(false);
      })
      .catch(() => {
        if (alive) setArtifactsLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [services, sessionKey]);

  const counts = targets.reduce<Record<string, number>>((acc, target) => {
    acc[target.kind] = (acc[target.kind] ?? 0) + 1;
    return acc;
  }, {});
  const artifactTargets: DeletionTarget[] = artifacts
    .filter((artifact) => selected.has(artifact.id))
    .map((artifact) => ({ kind: 'artifact', id: artifact.id }));
  const selectedCount = artifactTargets.length;
  const purgeBlocked = mode === 'purge' && !ack;
  const sessionTargets = targets.filter((target) => target.kind === 'session');
  const showChecklist = artifactsLoading || artifacts.length > 0 || sessionTargets.length > 0;

  const execute = () => {
    if (purgeBlocked) return;
    // Queue the job and close right away — the user can keep working while
    // the deletion engine runs; progress and results show in the job center.
    startDeletion(
      services,
      { targets: [...targets, ...artifactTargets], includeArtifacts: false, mode },
      title,
    );
    onStarted?.();
    onClose();
  };

  const toggle = (id: string) => {
    setSelected((previous) => {
      const next = new Set(previous);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const optionClass = (active: boolean, purge = false) =>
    cn(
      'flex-1 rounded-lg border px-3 py-2 text-[12.5px] transition-colors',
      active ? 'border-primary/50 bg-primary/5 font-medium' : 'border-border hover:bg-accent/60',
      purge && active && 'border-destructive/50 bg-destructive/5 text-destructive',
    );

  return (
    <div
      className="fixed inset-0 z-[70] flex items-center justify-center bg-black/40 p-4"
      role="dialog"
      aria-modal="true"
      aria-label={title}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div className="flex max-h-[88vh] w-full max-w-[560px] flex-col overflow-hidden rounded-2xl border border-border bg-popover text-popover-foreground shadow-2xl">
        <div className="border-b border-border px-6 py-3.5">
          <p className="text-[15px] font-semibold">{title}</p>
        </div>

        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-6 py-4">
          <section>
            <p className="mb-1.5 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">删除对象</p>
            <p className="text-[12.5px]">
              {Object.entries(counts).map(([kind, count]) => `${count} 个${KIND_LABEL[kind] ?? kind}`).join(' · ')}
              {selectedCount > 0 ? ` · 已勾选 ${selectedCount} 个产物` : ''}
            </p>
            {counts.workspace ? (
              <p className="mt-1 text-[11.5px] leading-relaxed text-muted-foreground">
                工作区按下方「删除方式」整体处理（含目录内全部文件，含非 AI 文件）；未勾选的会话产物保留不动。
              </p>
            ) : null}
          </section>

          {showChecklist ? (
            artifactsLoading ? (
              <p className="text-[12px] text-muted-foreground">正在读取产物清单…</p>
            ) : (
              <ArtifactChecklist
                artifacts={artifacts}
                selected={selected}
                onToggle={toggle}
                onSelectAll={() => setSelected(new Set(artifacts.filter(isArtifactDeletable).map((artifact) => artifact.id)))}
                onClear={() => setSelected(new Set())}
              />
            )
          ) : null}

          <section>
            <p className="mb-1.5 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">删除方式</p>
            <div className="flex gap-2" role="radiogroup" aria-label="删除方式">
              <button type="button" role="radio" aria-checked={mode === 'quarantine'} onClick={() => { setMode('quarantine'); setAck(false); }} className={optionClass(mode === 'quarantine')}>
                移入隔离区
              </button>
              <button type="button" role="radio" aria-checked={mode === 'purge'} onClick={() => { setMode('purge'); setAck(false); }} className={optionClass(mode === 'purge', true)}>
                永久删除
              </button>
            </div>
            {mode === 'purge' ? (
              <label className="mt-2 flex items-start gap-2 rounded-lg border border-destructive/40 bg-destructive/5 px-3 py-2 text-[12px] leading-relaxed">
                <input type="checkbox" checked={ack} onChange={(event) => setAck(event.target.checked)} className="mt-0.5 size-3.5" />
                <span>
                  我确认永久删除：{targets.length} 个对象{selectedCount > 0 ? `、${selectedCount} 个勾选产物` : ''}不可恢复
                  {counts.workspace ? '；包含工作区，将删除整个目录及其全部文件' : ''}。
                </span>
              </label>
            ) : null}
          </section>
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-border px-6 py-3.5">
          <Button variant="outline" size="sm" onClick={onClose}>取消</Button>
          <Button size="sm" onClick={execute} disabled={purgeBlocked} className={mode === 'purge' ? 'bg-destructive text-destructive-foreground hover:bg-destructive/90' : undefined}>
            确认删除
          </Button>
        </div>
      </div>
    </div>
  );
}