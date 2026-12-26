import { useEffect, useState } from 'react';

import { useDataServices } from '@/app/providers/data-provider';
import { ArtifactChecklist } from '@/components/common/artifact-checklist';
import { Button } from '@/components/ui/button';
import { startAgentContentRemoval } from '@/services/background-tasks';
import { cn } from '@/utils/cn';
import { isArtifactDeletable } from '@/utils/artifact-guard';
import type { Artifact, DeletionMode, DeletionTarget, SessionSummary } from '@/types';
import type { Agent } from '@/types';

/**
 * Minimal "删除 Agent 内容" dialog — same layout as the other delete dialogs:
 * 删除对象（该 Agent 的会话）→ 产物清单（逐个勾选；已保护不可选）→ 删除方式
 * （默认移入隔离区，永久删除需二次确认）→ 取消 / 确认删除。
 * The Agent itself, its client program/config and its workspaces are kept.
 *
 * Confirmation closes the dialog immediately: the work keeps running in the
 * background and reports progress/result in the floating job center.
 */
export function AgentDeleteDialog({
  agent,
  sessions,
  onClose,
}: {
  agent: Agent;
  sessions: SessionSummary[];
  onClose: () => void;
}) {
  const services = useDataServices();
  const [artifacts, setArtifacts] = useState<Artifact[]>([]);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [mode, setMode] = useState<DeletionMode>('quarantine');
  const [ack, setAck] = useState(false);
  const [keepClient, setKeepClient] = useState(false);

  useEffect(() => {
    let alive = true;
    services.artifacts
      .listArtifacts({ agentId: agent.id })
      .then((list) => {
        if (!alive) return;
        setArtifacts(list);
        setSelected(new Set(list.filter(isArtifactDeletable).map((artifact) => artifact.id)));
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [services, agent.id]);

  const sessionTargets: DeletionTarget[] = sessions.map((session) => ({ kind: 'session', id: session.id }));
  const artifactTargets: DeletionTarget[] = artifacts
    .filter((artifact) => selected.has(artifact.id))
    .map((artifact) => ({ kind: 'artifact', id: artifact.id }));
  const selectedCount = artifactTargets.length;
  const purgeBlocked = mode === 'purge' && !ack && selectedCount > 0;

  const confirm = () => {
    if (purgeBlocked) return;
    // Queue the job and close right away — the user can keep working while
    // the deletion runs; progress and results show in the job center.
    startAgentContentRemoval(services, {
      agentId: agent.id,
      agentName: agent.name,
      keepClient,
      mode,
      sessionTargets,
      artifactTargets,
    });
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

  return (
    <div
      className="fixed inset-0 z-[70] flex items-center justify-center bg-black/40 p-4"
      role="dialog"
      aria-modal="true"
      aria-label="删除 Agent 内容"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div className="flex max-h-[88vh] w-full max-w-[560px] flex-col overflow-hidden rounded-2xl border border-border bg-popover text-popover-foreground shadow-2xl">
        <div className="border-b border-border px-6 py-3.5">
          <p className="text-[15px] font-semibold">删除 Agent 内容</p>
        </div>

        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-6 py-4">
          <section>
            <p className="mb-1.5 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">删除对象</p>
            <dl className="grid grid-cols-[76px_1fr] gap-x-3 gap-y-1 text-[12.5px]">
              <dt className="text-muted-foreground">Agent</dt>
              <dd>{agent.name}</dd>
              <dt className="text-muted-foreground">会话数量</dt>
              <dd className="tabular">{sessions.length}</dd>
              <dt className="text-muted-foreground">保留不动</dt>
              <dd className="text-muted-foreground">Agent 本身、客户端程序与配置、工作区（含工作区文件）</dd>
            </dl>
            <label className="mt-2 flex items-start gap-2 text-[12px] leading-relaxed text-muted-foreground">
              <input
                type="checkbox"
                checked={keepClient}
                onChange={(event) => setKeepClient(event.target.checked)}
                className="mt-0.5 size-3.5"
              />
              <span>仅删除 Aster 索引，保留客户端会话数据（不移动、不删除客户端文件）</span>
            </label>
          </section>

          <ArtifactChecklist
            artifacts={artifacts}
            selected={selected}
            onToggle={toggle}
            onSelectAll={() => setSelected(new Set(artifacts.filter(isArtifactDeletable).map((artifact) => artifact.id)))}
            onClear={() => setSelected(new Set())}
          />

          <section>
            <p className="mb-1.5 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">删除方式</p>
            <div className="flex gap-2" role="radiogroup" aria-label="删除方式">
              <button
                type="button"
                role="radio"
                aria-checked={mode === 'quarantine'}
                onClick={() => {
                  setMode('quarantine');
                  setAck(false);
                }}
                className={cn('flex-1 rounded-lg border px-3 py-2 text-[12.5px] transition-colors', mode === 'quarantine' ? 'border-primary/50 bg-primary/5 font-medium' : 'border-border hover:bg-accent/60')}
              >
                移入隔离区
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={mode === 'purge'}
                onClick={() => {
                  setMode('purge');
                  setAck(false);
                }}
                className={cn('flex-1 rounded-lg border px-3 py-2 text-[12.5px] transition-colors', mode === 'purge' ? 'border-destructive/50 bg-destructive/5 font-medium text-destructive' : 'border-border hover:bg-accent/60')}
              >
                永久删除
              </button>
            </div>
            {mode === 'purge' && selectedCount > 0 ? (
              <label className="mt-2 flex items-start gap-2 rounded-lg border border-destructive/40 bg-destructive/5 px-3 py-2 text-[12px] leading-relaxed">
                <input type="checkbox" checked={ack} onChange={(event) => setAck(event.target.checked)} className="mt-0.5 size-3.5" />
                <span>我确认永久删除：选中的 {selectedCount} 个产物与 {sessions.length} 个会话的客户端数据不可恢复。</span>
              </label>
            ) : null}
          </section>
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-border px-6 py-3.5">
          <Button variant="outline" size="sm" onClick={onClose}>
            取消
          </Button>
          <Button
            size="sm"
            onClick={confirm}
            disabled={purgeBlocked}
            className={mode === 'purge' && !keepClient ? 'bg-destructive text-destructive-foreground hover:bg-destructive/90' : undefined}
          >
            确认删除
          </Button>
        </div>
      </div>
    </div>
  );
}
