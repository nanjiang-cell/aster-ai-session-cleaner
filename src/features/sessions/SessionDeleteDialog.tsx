import { useEffect, useState } from 'react';

import { useDataServices } from '@/app/providers/data-provider';
import { ArtifactChecklist } from '@/components/common/artifact-checklist';
import { Button } from '@/components/ui/button';
import { startSessionRemoval } from '@/services/background-tasks';
import { useSessionStore } from '@/stores/session-store';
import { cn } from '@/utils/cn';
import { isArtifactDeletable } from '@/utils/artifact-guard';
import type { Artifact, DeletionMode, SessionSummary } from '@/types';

/** Source formats whose storage layout & delete semantics are verified. */
export const VERIFIED_SESSION_FORMATS = [
  'codex-rollout-jsonl',
  'workbuddy-jsonl',
  'dsh-session-cache',
  'claude-code-jsonl',
  'doubao-chat',
  'doubao-agent-session',
  'custom-file',
];

const MODE_OPTIONS: Array<{ value: DeletionMode; label: string }> = [
  { value: 'quarantine', label: '移入隔离区' },
  { value: 'purge', label: '永久删除' },
];

/**
 * Minimal delete-session dialog: object info → artifact checklist (checked =
 * delete, unchecked = keep; protected items locked) → delete method
 * (quarantine default / permanent with extra confirmation) → confirm.
 * The client session data keeps its previous handling (index only / move /
 * permanent); the workspace is never touched.
 *
 * Confirmation closes the dialog immediately: the removal keeps running in
 * the background and reports progress/result in the floating job center.
 */
export function SessionDeleteDialog({
  session,
  agentName,
  onClose,
}: {
  session: SessionSummary;
  agentName: string;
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
      .listArtifacts({ sessionId: session.id })
      .then((list) => {
        if (!alive) return;
        setArtifacts(list);
        setSelected(new Set(list.filter(isArtifactDeletable).map((artifact) => artifact.id)));
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [services, session.id]);

  const canFileOps = VERIFIED_SESSION_FORMATS.includes(session.sourceFormat) && Boolean(session.sourcePath);
  const sessionMode = keepClient || !canFileOps ? 'index' : mode;
  const artifactMode = selected.size > 0 ? mode : 'keep';
  const selectedCount = artifacts.filter((artifact) => selected.has(artifact.id)).length;
  const purgeEffective = mode === 'purge' && (sessionMode === 'purge' || selectedCount > 0);

  const confirm = () => {
    if (purgeEffective && !ack) return;
    const doneMessage =
      sessionMode === 'index'
        ? '已从 Aster 移除会话索引（客户端会话数据已保留）'
        : sessionMode === 'quarantine'
          ? '已将会话数据移入隔离区（可在「隔离区」恢复）'
          : '已永久删除客户端会话数据';
    if (useSessionStore.getState().selectedSessionId === session.id) {
      useSessionStore.getState().selectSession(null);
    }
    // Close right away and let the deletion run in the background: long
    // deletes must never freeze the dialog or block the rest of the app.
    startSessionRemoval(
      services,
      {
        sessionId: session.id,
        sessionMode,
        artifactMode,
        artifactIds: [...selected],
      },
      { title: `删除会话「${session.title}」`, doneMessage },
    );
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
      aria-label="删除会话"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div className="flex max-h-[88vh] w-full max-w-[560px] flex-col overflow-hidden rounded-2xl border border-border bg-popover text-popover-foreground shadow-2xl">
        <div className="border-b border-border px-6 py-3.5">
          <p className="text-[15px] font-semibold">删除会话</p>
        </div>

        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-6 py-4">
          <section>
            <p className="mb-1.5 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">删除对象</p>
            <dl className="grid grid-cols-[76px_1fr] gap-x-3 gap-y-1 text-[12.5px]">
              <dt className="text-muted-foreground">会话名称</dt>
              <dd className="break-words">{session.title}</dd>
              <dt className="text-muted-foreground">所属 Agent</dt>
              <dd>{agentName}</dd>
              <dt className="text-muted-foreground">会话 ID</dt>
              <dd className="break-all font-mono text-[11.5px]">{session.id}</dd>
              <dt className="text-muted-foreground">客户端</dt>
              <dd className="break-all">{session.sourceFormat} · {session.sourcePath ?? '路径未知'}</dd>
            </dl>
            <p className="mt-1.5 text-[11.5px] leading-relaxed text-muted-foreground">
              「删除方式」同时作用于：会话记录、客户端会话文件（未勾选「仅删索引」时）与勾选的产物；未勾选的产物保留不动；工作区不受影响。
            </p>
            <label className="mt-1.5 flex items-start gap-2 text-[12px] leading-relaxed text-muted-foreground">
              <input
                type="checkbox"
                checked={keepClient}
                onChange={(event) => setKeepClient(event.target.checked)}
                className="mt-0.5 size-3.5"
              />
              <span>仅删除 Aster 索引，保留客户端会话数据（不移动、不删除客户端文件）</span>
            </label>
          </section>

          <section>
            <p className="mb-1.5 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">删除方式</p>
            <div className="flex gap-2" role="radiogroup" aria-label="删除方式">
              {MODE_OPTIONS.map((option) => {
                const active = mode === option.value;
                return (
                  <button
                    key={option.value}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    onClick={() => {
                      setMode(option.value);
                      setAck(false);
                    }}
                    className={cn(
                      'flex-1 rounded-lg border px-3 py-2 text-[12.5px] transition-colors',
                      active ? 'border-primary/50 bg-primary/5 font-medium' : 'border-border hover:bg-accent/60',
                      option.value === 'purge' && active && 'border-destructive/50 bg-destructive/5 text-destructive',
                    )}
                  >
                    {option.label}
                  </button>
                );
              })}
            </div>
            {purgeEffective ? (
              <label className="mt-2 flex items-start gap-2 rounded-lg border border-destructive/40 bg-destructive/5 px-3 py-2 text-[12px] leading-relaxed">
                <input type="checkbox" checked={ack} onChange={(event) => setAck(event.target.checked)} className="mt-0.5 size-3.5" />
                <span>
                  我确认永久删除：{selectedCount > 0 ? `选中的 ${selectedCount} 个产物` : ''}
                  {selectedCount > 0 && sessionMode === 'purge' ? '与' : ''}
                  {sessionMode === 'purge' ? '客户端会话数据' : ''}不可恢复。
                </span>
              </label>
            ) : null}
          </section>

          <ArtifactChecklist
            artifacts={artifacts}
            selected={selected}
            onToggle={toggle}
            onSelectAll={() => setSelected(new Set(artifacts.filter(isArtifactDeletable).map((artifact) => artifact.id)))}
            onClear={() => setSelected(new Set())}
          />
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-border px-6 py-3.5">
          <Button variant="outline" size="sm" onClick={onClose}>
            取消
          </Button>
          <Button
            size="sm"
            onClick={confirm}
            disabled={purgeEffective && !ack}
            className={purgeEffective ? 'bg-destructive text-destructive-foreground hover:bg-destructive/90' : undefined}
          >
            确认删除
          </Button>
        </div>
      </div>
    </div>
  );
}
