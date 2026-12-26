import { useMemo, useState } from 'react';
import { FileStack, FolderOpen, LayoutGrid, List } from 'lucide-react';

import { useDataServices } from '@/app/providers/data-provider';
import { openPath } from '@/services/tauri';
import { useAsync } from '@/hooks/use-async';
import { PageContainer, PageHeader } from '@/components/common/page';
import { EmptyState, ErrorState, LoadingState } from '@/components/common/states';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Card } from '@/components/ui/card';
import { useUiStore } from '@/stores/ui-store';
import { cn } from '@/utils/cn';
import { formatBytes, formatDateTime, formatPercent, formatRelativeTime } from '@/utils/format';
import type { Artifact, ArtifactOrigin } from '@/types';

const ORIGIN_LABEL: Record<ArtifactOrigin, string> = {
  ai_generated: 'AI 生成',
  ai_modified: 'AI 修改',
  ai_deleted: 'AI 删除',
  unknown: '未知',
};

const ORIGIN_VARIANT: Record<ArtifactOrigin, 'success' | 'info' | 'destructive' | 'muted'> = {
  ai_generated: 'success',
  ai_modified: 'info',
  ai_deleted: 'destructive',
  unknown: 'muted',
};

/** Artifacts page: list view and grid view of AI-generated/modified files. */
export function ArtifactsPage() {
  const services = useDataServices();
  const { data, loading, error, reload } = useAsync(() => services.artifacts.listArtifacts(), [services]);
  const [term, setTerm] = useState('');
  const [view, setView] = useState<'list' | 'grid'>('list');
  const selectedId = useUiStore((state) => state.selectedId);
  const select = useUiStore((state) => state.select);

  const artifacts = useMemo(() => {
    const needle = term.trim().toLowerCase();
    return (data ?? []).filter(
      (artifact) =>
        !needle ||
        artifact.name.toLowerCase().includes(needle) ||
        artifact.path.toLowerCase().includes(needle) ||
        artifact.kind.toLowerCase().includes(needle),
    );
  }, [data, term]);

  return (
    <PageContainer width="wide">
      <PageHeader
        title="AI 产物"
        description="AI 生成与修改的文件，来自对各 Agent 工作空间的真实只读扫描与文件活动记录。"
      />

      <div className="flex flex-wrap items-center justify-between gap-2">
        <Input
          value={term}
          onChange={(event) => setTerm(event.target.value)}
          placeholder="搜索文件名、路径或类型…"
          className="max-w-[280px]"
          aria-label="搜索 AI 产物"
        />
        <div className="flex items-center gap-1" role="group" aria-label="视图切换">
          <Button
            variant={view === 'list' ? 'secondary' : 'ghost'}
            size="icon-sm"
            onClick={() => setView('list')}
            title="列表视图"
            aria-label="列表视图"
            aria-pressed={view === 'list'}
          >
            <List className="size-4" aria-hidden />
          </Button>
          <Button
            variant={view === 'grid' ? 'secondary' : 'ghost'}
            size="icon-sm"
            onClick={() => setView('grid')}
            title="网格视图"
            aria-label="网格视图"
            aria-pressed={view === 'grid'}
          >
            <LayoutGrid className="size-4" aria-hidden />
          </Button>
        </div>
      </div>

      {loading ? (
        <LoadingState />
      ) : error ? (
        <ErrorState message={error} onRetry={reload} />
      ) : artifacts.length === 0 ? (
        <EmptyState
          title="没有符合条件的 AI 产物"
          icon={<FileStack className="size-4" aria-hidden />}
          description="尝试清除搜索关键词。"
        />
      ) : view === 'list' ? (
        <Card className="overflow-hidden">
          <ul className="divide-y divide-border">
            {artifacts.map((artifact) => (
              <li key={artifact.id}>
                <button
                  type="button"
                  onClick={() => select(selectedId === artifact.id ? null : artifact.id)}
                  aria-pressed={selectedId === artifact.id}
                  className={cn(
                    'flex w-full items-center gap-3 px-4 py-2.5 text-left transition-colors hover:bg-accent/60',
                    selectedId === artifact.id && 'bg-accent',
                  )}
                >
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-[13px] font-medium">{artifact.name}</p>
                    <p className="truncate font-mono text-[11px] text-muted-foreground">{artifact.path}</p>
                  </div>
                  <Badge variant={ORIGIN_VARIANT[artifact.origin]}>{ORIGIN_LABEL[artifact.origin]}</Badge>
                  <span className="w-[74px] shrink-0 text-right text-[11px] text-muted-foreground tabular">
                    {formatBytes(artifact.sizeBytes)}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </Card>
      ) : (
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-3">
          {artifacts.map((artifact) => (
            <ArtifactCard
              key={artifact.id}
              artifact={artifact}
              selected={selectedId === artifact.id}
              onSelect={() => select(selectedId === artifact.id ? null : artifact.id)}
            />
          ))}
        </div>
      )}
    </PageContainer>
  );
}

function ArtifactCard({
  artifact,
  selected,
  onSelect,
}: {
  artifact: Artifact;
  selected: boolean;
  onSelect: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onSelect}
      aria-pressed={selected}
      className={cn(
        'flex flex-col gap-1.5 rounded-lg border border-border bg-card p-3 text-left transition-colors hover:bg-accent/40',
        selected && 'border-primary/50 bg-accent',
      )}
    >
      <div className="flex items-start justify-between gap-2">
        <p className="min-w-0 flex-1 truncate text-[13px] font-medium">{artifact.name}</p>
        <Badge variant={ORIGIN_VARIANT[artifact.origin]}>{ORIGIN_LABEL[artifact.origin]}</Badge>
      </div>
      <p className="truncate font-mono text-[11px] text-muted-foreground">{artifact.path}</p>
      <div className="flex items-center justify-between text-[11px] text-muted-foreground tabular">
        <span>{formatBytes(artifact.sizeBytes)}</span>
        <span>{formatRelativeTime(artifact.modifiedAt)}</span>
      </div>
    </button>
  );
}

/** Detail panel content for the selected artifact. */
export function ArtifactDetailPanel() {
  const services = useDataServices();
  const selectedId = useUiStore((state) => state.selectedId);
  const [notice, setNotice] = useState<string | null>(null);
  const { data: artifact, loading, error } = useAsync(
    () => (selectedId ? services.artifacts.getArtifact(selectedId) : Promise.resolve(null)),
    [services, selectedId],
  );

  const flash = (message: string) => {
    setNotice(message);
    window.setTimeout(() => setNotice((current) => (current === message ? null : current)), 2600);
  };

  const openFile = async () => {
    if (!artifact) return;
    try {
      await openPath(artifact.path);
    } catch (reason) {
      flash(`无法打开文件：${reason instanceof Error ? reason.message : String(reason)}`);
    }
  };

  const openFolder = async () => {
    if (!artifact) return;
    const parent = artifact.path.replace(/\\/g, '/').split('/').slice(0, -1).join('\\');
    try {
      await openPath(parent);
    } catch (reason) {
      flash(`无法打开文件夹：${reason instanceof Error ? reason.message : String(reason)}`);
    }
  };

  if (!selectedId) {
    return <p className="text-xs text-muted-foreground">从列表中选择一个 AI 产物查看详情。</p>;
  }
  if (loading) return <LoadingState />;
  if (error) return <ErrorState message={error} />;
  if (!artifact) {
    return <p className="text-xs text-muted-foreground">未找到该 AI 产物。</p>;
  }

  return (
    <div className="flex flex-col gap-3">
      <div>
        <p className="break-all text-[13px] font-semibold">{artifact.name}</p>
        <p className="break-all font-mono text-[11px] text-muted-foreground">{artifact.path}</p>
      </div>

      <div className="flex items-center gap-1.5">
        <Button variant="outline" size="sm" onClick={() => void openFile()}>
          打开文件
        </Button>
        <Button variant="outline" size="sm" onClick={() => void openFolder()}>
          <FolderOpen className="size-3.5" aria-hidden />
          所在文件夹
        </Button>
        <Button
          variant="outline"
          size="sm"
          onClick={() =>
            navigator.clipboard
              .writeText(artifact.path)
              .then(() => flash('已复制路径'))
              .catch(() => flash('复制失败'))
          }
        >
          复制路径
        </Button>
      </div>

      <div className="flex items-center gap-1.5">
        <Badge variant={ORIGIN_VARIANT[artifact.origin]}>{ORIGIN_LABEL[artifact.origin]}</Badge>
        <Badge variant="muted">置信度 {formatPercent(artifact.confidence)}</Badge>
      </div>

      <dl className="divide-y divide-border text-xs">
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="text-muted-foreground">文件大小</dt>
          <dd className="tabular">{formatBytes(artifact.sizeBytes)}</dd>
        </div>
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="text-muted-foreground">文件类型</dt>
          <dd>{artifact.kind}</dd>
        </div>
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="text-muted-foreground">创建时间</dt>
          <dd>{formatDateTime(artifact.createdAt)}</dd>
        </div>
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="text-muted-foreground">修改时间</dt>
          <dd>{formatDateTime(artifact.modifiedAt)}</dd>
        </div>
      </dl>

      <div>
        <p className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
          关联证据
        </p>
        <ul className="flex flex-col gap-1">
          {artifact.evidence.map((item) => (
            <li key={item} className="rounded-md bg-muted/60 px-2 py-1 text-xs leading-relaxed">
              {item}
            </li>
          ))}
        </ul>
      </div>

      <p className="text-[11px] leading-relaxed text-muted-foreground">
        置信度反映关联推断的可靠程度；无直接写入证据时不会被标记为确定归属。
      </p>
      {notice ? <p role="status" className="text-[12px] text-primary">{notice}</p> : null}
    </div>
  );
}
