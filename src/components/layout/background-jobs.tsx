import { CheckCircle2, Loader2, TriangleAlert, X } from 'lucide-react';

import { useDataServices } from '@/app/providers/data-provider';
import { Button } from '@/components/ui/button';
import { retryDeletion } from '@/services/background-tasks';
import { useBackgroundJobs, type BackgroundJob } from '@/stores/background-jobs';
import { cn } from '@/utils/cn';
import { formatBytes } from '@/utils/format';

function JobCard({ job }: { job: BackgroundJob }) {
  const dismiss = useBackgroundJobs((state) => state.dismiss);
  const services = useDataServices();
  const failedItems = job.task?.items.filter((item) => item.state === 'failed') ?? [];

  const retry = () => {
    if (!job.task) return;
    dismiss(job.id);
    retryDeletion(services, job.task, job.title);
  };

  return (
    <div
      role="status"
      className={cn(
        'pointer-events-auto rounded-xl border bg-popover px-3.5 py-3 text-popover-foreground shadow-xl',
        job.status === 'failed' ? 'border-destructive/50' : 'border-border',
      )}
    >
      <div className="flex items-start gap-2">
        {job.status === 'running' ? (
          <Loader2 className="mt-0.5 size-4 shrink-0 animate-spin text-muted-foreground" aria-hidden />
        ) : job.status === 'done' ? (
          <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-[var(--success)]" aria-hidden />
        ) : (
          <TriangleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />
        )}
        <div className="min-w-0 flex-1">
          <p className="truncate text-[12.5px] font-medium" title={job.title}>
            {job.title}
          </p>
          {job.status === 'running' ? (
            <p className="mt-0.5 text-[11.5px] text-muted-foreground">正在后台处理，可继续使用其他功能…</p>
          ) : null}
          {job.status === 'done' && job.message ? (
            <p className="mt-0.5 break-words text-[11.5px] text-muted-foreground">{job.message}</p>
          ) : null}
          {job.status === 'done' && job.task && job.task.bytes > 0 ? (
            <p className="mt-0.5 text-[11px] text-muted-foreground">释放空间 {formatBytes(job.task.bytes)}</p>
          ) : null}
          {job.status === 'failed' ? (
            <p className="mt-0.5 break-words text-[11.5px] text-destructive">{job.error ?? '操作失败'}</p>
          ) : null}
          {failedItems.length > 0 ? (
            <ul className="mt-1.5 flex max-h-24 flex-col gap-1 overflow-y-auto">
              {failedItems.map((item, index) => (
                <li
                  key={`${item.objectId}:${index}`}
                  className="rounded-md border border-destructive/40 bg-destructive/5 px-2 py-1 text-[11px]"
                >
                  <p className="truncate font-medium">{item.label || item.objectId}</p>
                  {item.error ? <p className="mt-0.5 break-all text-destructive">{item.error}</p> : null}
                </li>
              ))}
            </ul>
          ) : null}
        </div>
        <button
          type="button"
          onClick={() => dismiss(job.id)}
          aria-label="关闭提示"
          title="关闭提示"
          className="shrink-0 rounded p-0.5 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
        >
          <X className="size-3.5" aria-hidden />
        </button>
      </div>
      {failedItems.length > 0 ? (
        <div className="mt-2 flex justify-end">
          <Button variant="outline" size="sm" onClick={retry}>
            重试失败项（{failedItems.length}）
          </Button>
        </div>
      ) : null}
    </div>
  );
}

/**
 * Floating bottom-right stack of background deletion jobs: running progress
 * plus the final result (counts, failures and a retry action). Mounted once
 * in the app shell so the dialogs can close immediately after confirmation.
 */
export function BackgroundJobCenter() {
  const jobs = useBackgroundJobs((state) => state.jobs);
  if (jobs.length === 0) return null;
  return (
    <div className="pointer-events-none fixed bottom-6 right-6 z-[80] flex w-[340px] max-w-[calc(100vw-48px)] flex-col gap-2">
      {jobs.map((job) => (
        <JobCard key={job.id} job={job} />
      ))}
    </div>
  );
}