import { useMemo, useState } from 'react';
import { ArrowRight, Link2 } from 'lucide-react';

import { useDataServices } from '@/app/providers/data-provider';
import { useAsync } from '@/hooks/use-async';
import { PageContainer, PageHeader } from '@/components/common/page';
import { EmptyState, ErrorState, LoadingState } from '@/components/common/states';
import { Badge } from '@/components/ui/badge';
import { Input } from '@/components/ui/input';
import { Card } from '@/components/ui/card';
import { useUiStore } from '@/stores/ui-store';
import { cn } from '@/utils/cn';
import { formatPercent, formatRelativeTime } from '@/utils/format';
import type { Relation, RelationType } from '@/types';

const RELATION_LABEL: Record<RelationType, string> = {
  agent_session: 'Agent → 会话',
  session_workspace: '会话 → 工作空间',
  session_artifact: '会话 → AI 产物',
  agent_artifact: 'Agent → AI 产物',
  workspace_artifact: '工作空间 → AI 产物',
  agent_workspace: 'Agent → 工作空间',
  file_event_artifact: '文件事件 → AI 产物',
};

/** Relations page: agent / session / workspace / artifact associations. */
export function RelationsPage() {
  const services = useDataServices();
  const { data, loading, error, reload } = useAsync(() => services.relations.listRelations(), [services]);
  const [term, setTerm] = useState('');
  const selectedId = useUiStore((state) => state.selectedId);
  const select = useUiStore((state) => state.select);

  const relations = useMemo(() => {
    const needle = term.trim().toLowerCase();
    return (data ?? []).filter(
      (relation) =>
        !needle ||
        relation.sourceLabel.toLowerCase().includes(needle) ||
        relation.targetLabel.toLowerCase().includes(needle) ||
        relation.relationType.toLowerCase().includes(needle),
    );
  }, [data, term]);

  return (
    <PageContainer>
      <PageHeader
        title="文件关联"
        description="展示 Agent、会话、工作空间与文件之间的关联关系。每条关联都保留证据与置信度。"
      />

      <Input
        value={term}
        onChange={(event) => setTerm(event.target.value)}
        placeholder="搜索关联对象或关系类型…"
        className="max-w-[280px]"
        aria-label="搜索关联关系"
      />

      {loading ? (
        <LoadingState />
      ) : error ? (
        <ErrorState message={error} onRetry={reload} />
      ) : relations.length === 0 ? (
        <EmptyState
          title="没有符合条件的关联关系"
          icon={<Link2 className="size-4" aria-hidden />}
          description="尝试清除搜索关键词。"
        />
      ) : (
        <Card className="overflow-hidden">
          <ul className="divide-y divide-border">
            {relations.map((relation) => (
              <li key={relation.id}>
                <button
                  type="button"
                  onClick={() => select(selectedId === relation.id ? null : relation.id)}
                  aria-pressed={selectedId === relation.id}
                  className={cn(
                    'flex w-full flex-col gap-1 px-4 py-2.5 text-left transition-colors hover:bg-accent/60',
                    selectedId === relation.id && 'bg-accent',
                  )}
                >
                  <div className="flex items-center gap-2 text-[13px]">
                    <span className="truncate font-medium">{relation.sourceLabel}</span>
                    <ArrowRight className="size-3.5 shrink-0 text-muted-foreground" aria-hidden />
                    <span className="truncate font-medium">{relation.targetLabel}</span>
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-muted-foreground">
                    <Badge variant="muted">{RELATION_LABEL[relation.relationType]}</Badge>
                    <span>置信度 {formatPercent(relation.confidence)}</span>
                    <span aria-hidden>·</span>
                    <span>{formatRelativeTime(relation.createdAt)}</span>
                  </div>
                </button>
              </li>
            ))}
          </ul>
        </Card>
      )}
    </PageContainer>
  );
}

/** Detail panel content for the selected relation. */
export function RelationDetailPanel() {
  const services = useDataServices();
  const selectedId = useUiStore((state) => state.selectedId);
  const { data, loading, error } = useAsync(
    () => services.relations.listRelations(),
    [services],
  );

  if (!selectedId) {
    return <p className="text-xs text-muted-foreground">从列表中选择一条关联查看详情。</p>;
  }
  if (loading) return <LoadingState />;
  if (error) return <ErrorState message={error} />;

  const relation: Relation | undefined = (data ?? []).find((item) => item.id === selectedId);
  if (!relation) {
    return <p className="text-xs text-muted-foreground">未找到该关联。</p>;
  }

  return (
    <div className="flex flex-col gap-3">
      <div>
        <p className="text-[13px] font-semibold">{RELATION_LABEL[relation.relationType]}</p>
        <p className="text-xs text-muted-foreground">
          {relation.sourceLabel} → {relation.targetLabel}
        </p>
      </div>

      <div className="flex items-center gap-1.5">
        <Badge variant="muted">置信度 {formatPercent(relation.confidence)}</Badge>
        <Badge variant="muted">{formatRelativeTime(relation.createdAt)}</Badge>
      </div>

      <div>
        <p className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
          证据
        </p>
        <ul className="flex flex-col gap-1">
          {relation.evidence.map((item) => (
            <li key={item} className="rounded-md bg-muted/60 px-2 py-1 text-xs leading-relaxed">
              {item}
            </li>
          ))}
        </ul>
      </div>

      <dl className="divide-y divide-border text-xs">
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="text-muted-foreground">源类型</dt>
          <dd className="font-mono">{relation.sourceType}</dd>
        </div>
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="text-muted-foreground">目标类型</dt>
          <dd className="font-mono">{relation.targetType}</dd>
        </div>
      </dl>
    </div>
  );
}
