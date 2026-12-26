import { useNavigate } from 'react-router-dom';
import { useDataServices } from '@/app/providers/data-provider';
import { useAsync } from '@/hooks/use-async';
import { PageContainer, PageHeader, SectionTitle } from '@/components/common/page';
import { EmptyState, ErrorState, LoadingState } from '@/components/common/states';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { formatBytes, formatNumber, formatPercent } from '@/utils/format';
import type { StorageBucket } from '@/types';

function BucketList({ buckets, total }: { buckets: StorageBucket[]; total: number }) {
  if (buckets.length === 0) {
    return <p className="text-xs text-muted-foreground">暂无数据</p>;
  }
  return (
    <ul className="flex flex-col gap-2">
      {buckets.map((bucket) => {
        const ratio = total > 0 ? bucket.sizeBytes / total : 0;
        return (
          <li key={bucket.key} className="flex flex-col gap-1">
            <div className="flex items-baseline justify-between gap-2 text-xs">
              <span className="min-w-0 truncate">{bucket.label}</span>
              <span className="shrink-0 text-muted-foreground tabular">
                {formatBytes(bucket.sizeBytes)} · {formatPercent(ratio)}
              </span>
            </div>
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-muted">
              <div
                className="h-full rounded-full bg-primary/70"
                style={{ width: `${Math.max(2, Math.round(ratio * 100))}%` }}
                aria-hidden
              />
            </div>
            <p className="text-[11px] text-muted-foreground">{formatNumber(bucket.itemCount)} 个文件</p>
          </li>
        );
      })}
    </ul>
  );
}

/** Storage analysis page: statistical structure only. */
export function StorageAnalysisPage() {
  const services = useDataServices();
  const navigate = useNavigate();
  const { data, loading, error, reload } = useAsync(() => services.storage.getSummary(), [services]);

  return (
    <PageContainer width="wide">
      <PageHeader
        title="空间分析"
        description="按工作空间 / 类型 / 来源统计已识别的 AI 产物；点击卡片或产物可跳转查看。"
      />

      {loading ? (
        <LoadingState />
      ) : error ? (
        <ErrorState message={error} onRetry={reload} />
      ) : !data ? (
        <EmptyState title="暂无空间分析数据" />
      ) : (
        <>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <Card className="cursor-pointer transition-colors hover:bg-accent/50" role="button" tabIndex={0} onClick={() => navigate('/artifacts')} onKeyDown={(e) => { if (e.key === 'Enter') navigate('/artifacts'); }}>
              <CardContent className="pt-3.5">
                <p className="text-[11px] uppercase tracking-wide text-muted-foreground">AI 产物占用</p>
                <p className="mt-1 text-[22px] font-semibold tabular">{formatBytes(data.totalArtifactBytes)}</p>
              </CardContent>
            </Card>
            <Card className="cursor-pointer transition-colors hover:bg-accent/50" role="button" tabIndex={0} onClick={() => navigate('/artifacts')} onKeyDown={(e) => { if (e.key === 'Enter') navigate('/artifacts'); }}>
              <CardContent className="pt-3.5">
                <p className="text-[11px] uppercase tracking-wide text-muted-foreground">AI 产物数量</p>
                <p className="mt-1 text-[22px] font-semibold tabular">{formatNumber(data.artifactCount)}</p>
              </CardContent>
            </Card>
            <Card className="cursor-pointer transition-colors hover:bg-accent/50" role="button" tabIndex={0} onClick={() => navigate('/workspaces')} onKeyDown={(e) => { if (e.key === 'Enter') navigate('/workspaces'); }}>
              <CardContent className="pt-3.5">
                <p className="text-[11px] uppercase tracking-wide text-muted-foreground">工作空间数量</p>
                <p className="mt-1 text-[22px] font-semibold tabular">{formatNumber(data.workspaceCount)}</p>
              </CardContent>
            </Card>
          </div>

          <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
            <Card>
              <CardHeader>
                <CardTitle>按工作空间</CardTitle>
              </CardHeader>
              <CardContent>
                <BucketList buckets={data.byWorkspace} total={data.totalArtifactBytes} />
              </CardContent>
            </Card>
            <Card>
              <CardHeader>
                <CardTitle>按文件类型</CardTitle>
              </CardHeader>
              <CardContent>
                <BucketList buckets={data.byKind} total={data.totalArtifactBytes} />
              </CardContent>
            </Card>
            <Card>
              <CardHeader>
                <CardTitle>按来源</CardTitle>
              </CardHeader>
              <CardContent>
                <BucketList buckets={data.byOrigin} total={data.totalArtifactBytes} />
              </CardContent>
            </Card>
          </div>

          <section>
            <SectionTitle className="mb-2">占用最大的 AI 产物</SectionTitle>
            <Card className="overflow-hidden">
              <ul className="divide-y divide-border">
                {data.largestArtifacts.map((artifact) => (
                  <li key={artifact.id}>
                    <button
                      type="button"
                      onClick={() => {
                        navigate(`/artifacts?selected=${encodeURIComponent(artifact.id)}`);
                      }}
                      title="点击查看该产物"
                      className="flex w-full items-center justify-between gap-3 px-4 py-2 text-left transition-colors hover:bg-accent/50"
                    >
                      <span className="min-w-0">
                        <span className="block truncate text-[13px] font-medium">{artifact.name}</span>
                        <span className="block truncate font-mono text-[11px] text-muted-foreground">{artifact.path}</span>
                      </span>
                      <span className="shrink-0 text-[11px] text-muted-foreground tabular">
                        {formatBytes(artifact.sizeBytes)}
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            </Card>
          </section>
        </>
      )}
    </PageContainer>
  );
}
