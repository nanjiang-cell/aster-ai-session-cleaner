/**
 * Background deletion tasks.
 *
 * Delete dialogs close immediately after confirmation; the actual IPC call
 * keeps running to completion and reports progress/result through the
 * `useBackgroundJobs` store (rendered by <BackgroundJobCenter />), so the
 * window stays usable while Aster removes files.
 */

import type { DataServices } from '@/services';
import { useBackgroundJobs, type BackgroundJobKind } from '@/stores/background-jobs';
import { useDataRevision } from '@/stores/data-revision';
import { formatBytes } from '@/utils/format';
import type {
  DeletionMode,
  DeletionRequest,
  DeletionTarget,
  DeletionTask,
  QuarantineItem,
  SessionRemoveInput,
} from '@/types';

function newJobId(): string {
  return `job-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

function errorMessage(reason: unknown): string {
  return reason instanceof Error ? reason.message : String(reason);
}

/** One-line result summary, with the first failed items appended. */
function summarizeDeletion(task: DeletionTask, prefix: string): string {
  const head = `${prefix}：成功 ${task.completed}，失败 ${task.failed}，排除 ${task.excluded}`;
  const failed = task.items.filter((item) => item.state === 'failed');
  if (failed.length === 0) return head;
  const detail = failed
    .slice(0, 2)
    .map((item) => `${item.label || item.objectId}（${item.error ?? '未知错误'}）`)
    .join('；');
  return `${head}；失败：${detail}${failed.length > 2 ? ` 等 ${failed.length} 项` : ''}`;
}

function startJob(
  kind: BackgroundJobKind,
  title: string,
  run: () => Promise<{ message: string; task?: DeletionTask }>,
): void {
  const id = newJobId();
  useBackgroundJobs.getState().add({
    id,
    kind,
    title,
    status: 'running',
    message: null,
    error: null,
    task: null,
    startedAt: Date.now(),
  });
  void (async () => {
    try {
      const outcome = await run();
      // The live services already applied the new snapshot to their cache;
      // bumping the revision makes every list reload from it.
      useDataRevision.getState().bump();
      useBackgroundJobs.getState().finish(id, {
        status: 'done',
        message: outcome.message,
        task: outcome.task ?? null,
      });
    } catch (reason) {
      // A partial failure (e.g. session removed, artifact kept) still changed
      // data, so refresh the lists in both cases.
      useDataRevision.getState().bump();
      useBackgroundJobs.getState().finish(id, { status: 'failed', error: errorMessage(reason) });
    }
  })();
}

/** Removes one session (index / client data / artifacts) without blocking the UI. */
export function startSessionRemoval(
  services: DataServices,
  input: SessionRemoveInput,
  options: { title: string; doneMessage: string },
): void {
  startJob('session-remove', options.title, async () => {
    await services.sessions.removeSession(input);
    return { message: options.doneMessage };
  });
}

/** Runs the unified deletion engine (batch sessions / artifacts / workspaces) in the background. */
export function startDeletion(services: DataServices, request: DeletionRequest, title: string): void {
  startJob('deletion', title, async () => {
    const task = await services.deletion.execute(request);
    return { message: summarizeDeletion(task, '删除完成'), task };
  });
}

/** Retries the failed items of a finished deletion task in the background. */
export function retryDeletion(services: DataServices, task: DeletionTask, title: string): void {
  startJob('deletion-retry', title, async () => {
    const next = await services.deletion.retry(task.id);
    return { message: summarizeDeletion(next, '重试完成'), task: next };
  });
}

/** Short human label for a quarantine record (file name of the first path). */
function quarantineLabel(item: QuarantineItem): string {
  const first = item.originalPath.split(' | ')[0] ?? item.originalPath;
  const parts = first.replace(/\\/g, '/').split('/');
  const name = parts[parts.length - 1] || first;
  return name.length > 26 ? `${name.slice(0, 25)}…` : name;
}

/** Restores a quarantined item back to its original path without blocking the UI. */
export function startQuarantineRestore(services: DataServices, item: QuarantineItem): void {
  startJob('quarantine-restore', `恢复「${quarantineLabel(item)}」`, async () => {
    await services.quarantine.restore(item.id);
    return { message: '已恢复：文件已移回原路径并重新扫描' };
  });
}

/** Permanently deletes a quarantined copy (irreversible) in the background. */
export function startQuarantinePurge(services: DataServices, item: QuarantineItem): void {
  startJob('quarantine-purge', `永久删除隔离文件「${quarantineLabel(item)}」`, async () => {
    await services.quarantine.purge(item.id);
    return { message: `已永久删除隔离文件（${formatBytes(item.sizeBytes)}）` };
  });
}

/**
 * "删除 Agent 内容": either all sessions (+ checked artifacts) through the
 * deletion engine, or index-only removal of the sessions plus checked
 * artifacts. Runs in the background like the other delete dialogs.
 */
export function startAgentContentRemoval(
  services: DataServices,
  input: {
    agentId: string;
    agentName: string;
    keepClient: boolean;
    mode: DeletionMode;
    sessionTargets: DeletionTarget[];
    artifactTargets: DeletionTarget[];
  },
): void {
  const title = `删除「${input.agentName}」的 Agent 内容`;
  const doneMessage = `已处理「${input.agentName}」的 ${input.sessionTargets.length} 个会话${
    input.artifactTargets.length > 0 ? `与 ${input.artifactTargets.length} 个产物` : ''
  }`;
  startJob('agent-remove', title, async () => {
    if (input.keepClient) {
      if (input.sessionTargets.length > 0) {
        await services.agents.deleteContent({ agentId: input.agentId, scope: 'sessions', sessionMode: 'index' });
      }
      if (input.artifactTargets.length === 0) return { message: doneMessage };
      const task = await services.deletion.execute({
        targets: input.artifactTargets,
        includeArtifacts: false,
        mode: input.mode,
      });
      return { message: summarizeDeletion(task, doneMessage), task };
    }
    const task = await services.deletion.execute({
      targets: [...input.sessionTargets, ...input.artifactTargets],
      includeArtifacts: false,
      mode: input.mode,
    });
    return { message: summarizeDeletion(task, doneMessage), task };
  });
}