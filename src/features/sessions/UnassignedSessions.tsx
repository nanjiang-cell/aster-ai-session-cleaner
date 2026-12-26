import { useCallback, useMemo, useState, type RefObject } from 'react';

import { useDataServices } from '@/app/providers/data-provider';
import { useAsync } from '@/hooks/use-async';
import { useDebouncedValue } from '@/hooks/use-debounced-value';
import { useSessionListKeyboard } from '@/hooks/use-session-list-keyboard';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { EmptyState, ErrorState, LoadingState } from '@/components/common/states';
import { Modal } from '@/components/common/modal';
import { useSessionStore } from '@/stores/session-store';
import { useDataRevision } from '@/stores/data-revision';
import type { SessionListOptions, SessionSummary } from '@/types';
import { SessionToolbar } from './SessionToolbar';
import { SessionListItem } from './SessionListItem';
import { SessionDetailPanel } from './SessionDetailPanel';
import { RecognitionBadge } from './session-badges';
import { formatNumber } from '@/utils/format';

/**
 * Separate area for sessions whose owning agent cannot be determined.
 * They are never assigned to the currently selected agent and never guessed.
 */
export function UnassignedSessions({
  searchInputRef,
}: {
  searchInputRef: RefObject<HTMLInputElement | null>;
}) {
  const services = useDataServices();
  const revision = useDataRevision((state) => state.revision);
  const bump = useDataRevision((state) => state.bump);

  const selectedSessionId = useSessionStore((state) => state.selectedSessionId);
  const selectSession = useSessionStore((state) => state.selectSession);
  const searchQuery = useSessionStore((state) => state.searchQuery);
  const setSearchQuery = useSessionStore((state) => state.setSearchQuery);
  const statusFilter = useSessionStore((state) => state.statusFilter);
  const setStatusFilter = useSessionStore((state) => state.setStatusFilter);
  const sortMode = useSessionStore((state) => state.sortMode);
  const setSortMode = useSessionStore((state) => state.setSortMode);
  const timeRange = useSessionStore((state) => state.timeRange);
  const setTimeRange = useSessionStore((state) => state.setTimeRange);
  const resetFilters = useSessionStore((state) => state.resetFilters);
  const showNotice = useSessionStore((state) => state.showNotice);

  const [detailId, setDetailId] = useState<string | null>(null);
  const debouncedQuery = useDebouncedValue(searchQuery, 180);

  const options = useMemo<SessionListOptions>(
    () => ({
      search: debouncedQuery,
      sort: sortMode,
      timeRange,
      status: statusFilter === 'active' ? 'active' : statusFilter === 'ended' ? 'ended' : 'all',
      favoriteOnly: statusFilter === 'favorite',
    }),
    [debouncedQuery, sortMode, timeRange, statusFilter],
  );

  const { data, loading, error, reload } = useAsync(
    () => services.sessions.listUnassignedSessions(options),
    [services, revision, options],
  );
  const list = data ?? [];

  const toggleFavorite = useCallback(
    async (session: SessionSummary) => {
      await services.sessions.setFavorite(session.id, !session.isFavorite);
      showNotice(session.isFavorite ? '已取消收藏' : '已收藏');
      bump();
    },
    [services, showNotice, bump],
  );

  const { focusedId } = useSessionListKeyboard({
    ids: list.map((session) => session.id),
    onActivate: (id) => selectSession(id),
    onToggleFavorite: (id) => {
      const session = list.find((item) => item.id === id);
      if (session) void toggleFavorite(session);
    },
  });

  const canReset =
    searchQuery.trim() !== '' || statusFilter !== 'all' || sortMode !== 'recent' || timeRange !== 'all';

  return (
    <div className="flex flex-col gap-4">
      <div>
        <p className="flex items-center gap-2 text-[15px] font-semibold">
          未归属会话
          <Badge variant="warning">未归属</Badge>
        </p>
        <p className="mt-1 text-[12px] leading-relaxed text-muted-foreground">
          这些会话无法确定所属 Agent。系统不会自动猜测归属，也不会把它们放入当前选中的 Agent。请检查来源与识别状态，在详情面板中手动关联。
        </p>
      </div>

      <SessionToolbar
        searchInputRef={searchInputRef}
        query={searchQuery}
        onQueryChange={setSearchQuery}
        scope="agent"
        onScopeChange={() => undefined}
        showScopeToggle={false}
        filter={statusFilter}
        onFilterChange={setStatusFilter}
        sortMode={sortMode}
        onSortChange={setSortMode}
        tags={[]}
        tagFilter={null}
        onTagChange={() => undefined}
        timeRange={timeRange}
        onTimeRangeChange={setTimeRange}
        onReset={resetFilters}
        canReset={canReset}
      />

      {loading ? (
        <LoadingState />
      ) : error ? (
        <ErrorState message={error} onRetry={reload} />
      ) : list.length === 0 ? (
        <EmptyState
          title="没有符合条件的未归属会话"
          description={canReset ? '尝试修改搜索关键词或清除筛选。' : '当前所有已发现会话都有明确的 Agent 归属。'}
          action={
            canReset ? (
              <Button variant="outline" size="sm" onClick={resetFilters}>
                清除筛选
              </Button>
            ) : undefined
          }
        />
      ) : (
        <>
          <p className="text-[12px] text-muted-foreground">共 {formatNumber(list.length)} 条未归属会话</p>
          <section className="overflow-hidden rounded-xl border border-border bg-card">
            <ul className="divide-y divide-border/50 py-1">
              {list.map((session) => (
                <SessionListItem
                  key={session.id}
                  session={session}
                  selected={selectedSessionId === session.id}
                  keyboardFocused={focusedId === session.id}
                  badge={<RecognitionBadge status={session.recognitionStatus} />}
                  onSelect={() => selectSession(session.id)}
                  onOpenDetail={() => {
                    selectSession(session.id);
                    setDetailId(session.id);
                  }}
                  agentName="未归属"
                  onNotify={showNotice}
                  onRequestWorkspaceLink={() => selectSession(session.id)}
                />
              ))}
            </ul>
          </section>
        </>
      )}

      {detailId ? (
        <Modal title="会话详情" onClose={() => setDetailId(null)} width={520}>
          <SessionDetailPanel />
        </Modal>
      ) : null}
    </div>
  );
}
