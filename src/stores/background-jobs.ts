import { create } from 'zustand';

import type { DeletionTask } from '@/types';

export type BackgroundJobStatus = 'running' | 'done' | 'failed';
export type BackgroundJobKind =
  | 'session-remove'
  | 'deletion'
  | 'deletion-retry'
  | 'agent-remove'
  | 'quarantine-restore'
  | 'quarantine-purge';

/** One background deletion tracked by the floating job center. */
export interface BackgroundJob {
  id: string;
  kind: BackgroundJobKind;
  /** Short object label, e.g. 删除会话「xxx」. */
  title: string;
  status: BackgroundJobStatus;
  /** Final summary shown when the job succeeds. */
  message: string | null;
  /** Failure reason when the job fails. */
  error: string | null;
  /** Unified deletion-engine result (deletion jobs only). */
  task: DeletionTask | null;
  startedAt: number;
}

interface BackgroundJobsState {
  jobs: BackgroundJob[];
  add: (job: BackgroundJob) => void;
  finish: (
    id: string,
    patch: { status: 'done' | 'failed'; message?: string | null; error?: string | null; task?: DeletionTask | null },
  ) => void;
  dismiss: (id: string) => void;
}

/** Successful jobs stay visible briefly, then clear themselves. */
const DONE_AUTO_DISMISS_MS = 12000;

export const useBackgroundJobs = create<BackgroundJobsState>((set) => ({
  jobs: [],
  add: (job) => set((state) => ({ jobs: [...state.jobs, job] })),
  finish: (id, patch) => {
    set((state) => ({
      jobs: state.jobs.map((job) => (job.id === id ? { ...job, ...patch } : job)),
    }));
    if (patch.status === 'done') {
      globalThis.setTimeout(() => {
        useBackgroundJobs.getState().dismiss(id);
      }, DONE_AUTO_DISMISS_MS);
    }
  },
  dismiss: (id) => set((state) => ({ jobs: state.jobs.filter((job) => job.id !== id) })),
}));