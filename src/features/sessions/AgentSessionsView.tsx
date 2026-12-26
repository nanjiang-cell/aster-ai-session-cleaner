/**
 * Sessions view of ONE agent — embedded in the Agent management page.
 * Shows the agent header, search/filter toolbar, workspace groups (collapsible),
 * session rows and the delete-confirmation dialog.
 */
import { useCallback, useEffect, useMemo, useState, type RefObject } from 'react';
import { useNavigate } from 'react-router-dom';

import { useDataServices } from '@/app/providers/data-provider';
import { useAsync } from '@/hooks/use-async';
import { useDebouncedValue } from '@/hooks/use-debounced-value';
import { useSessionListKeyboard } from '@/hooks/use-session-list-keyboard';
import { EmptyState, ErrorState, LoadingState } from '@/components/common/states';
import { Modal } from '@/components/common/modal';
import { DeletionDialog } from '@/components/common/deletion-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { SessionToolbar } from './SessionToolbar';
import { WorkspaceGroup } from './WorkspaceGroup';
import { SessionDetailPanel } from './SessionDetailPanel';
import { useSessionStore } from '@/stores/session-store';
import { useDataRevision } from '@/stores/data-revision';
import type { Agent, DeletionMode, DeletionTarget, SessionListOptions, SessionSummary } from '@/types';
import { formatDateTime, formatNumber, formatRelativeTime } from '@/utils/format';

const PAGE_SIZE = 20;
export function AgentSessionsView({
  agent,
  searchInputRef,
}: {
  agent: Agent;
  searchInputRef: RefObject<HTMLInputElement | null>;
}) {
  const services = useDataServices();
  const revision = useDataRevision((state) => state.revision);
  const bump = useDataRevision((state) => state.bump);
  const navigate = useNavigate();

  const selectedSessionId = useSessionStore((state) => state.selectedSessionId);
  const selectSession = useSessionStore((state) => state.selectSession);
  const searchQuery = useSessionStore((state) => state.searchQuery);
  const setSearchQuery = useSessionStore((state) => state.setSearchQuery);
  const searchScope = useSessionStore((state) => state.searchScope);
  const setSearchScope = useSessionStore((state) => state.setSearchScope);
  const statusFilter = useSessionStore((state) => state.statusFilter);
  const setStatusFilter = useSessionStore((state) => state.setStatusFilter);
  const sortMode = useSessionStore((state) => state.sortMode);
  const setSortMode = useSessionStore((state) => state.setSortMode);
  const tagFilter = useSessionStore((state) => state.tagFilter);
  const setTagFilter = useSessionStore((state) => state.setTagFilter);
  const timeRange = useSessionStore((state) => state.timeRange);
  const setTimeRange = useSessionStore((state) => state.setTimeRange);
  const resetFilters = useSessionStore((state) => state.resetFilters);
  const collapsedKeys = useSessionStore((state) => state.collapsedWorkspaceKeys);
  const toggleGroup = useSessionStore((state) => state.toggleWorkspaceGroup);
  const setGroupsCollapsed = useSessionStore((state) => state.setWorkspaceGroupsCollapsed);
  const showNotice = useSessionStore((state) => state.showNotice);

  const debouncedQuery = useDebouncedValue(searchQuery, 180);
  const trimmedQuery = debouncedQuery.trim();
  const globalMode = searchScope === 'global' && trimmedQuery.length > 0;

  const { data: allSessions } = useAsync(
    () => services.sessions.listAgentSessions(agent.id),
    [services, agent.id, revision],
  );
  const { data: workspaces } = useAsync(
    () => services.workspaces.listWorkspaces({ agentId: agent.id }),
    [services, agent.id, revision],
  );

  const options = useMemo<SessionListOptions>(
    () => ({
      search: globalMode ? undefined : debouncedQuery,
      sort: sortMode,
      timeRange,
      tag: tagFilter ?? undefined,
      status: statusFilter === 'active' ? 'active' : statusFilter === 'ended' ? 'ended' : 'all',
      favoriteOnly: statusFilter === 'favorite',
    }),
    [globalMode, debouncedQuery, sortMode, timeRange, tagFilter, statusFilter],
  );

  const { data: sessions, loading, error, reload } = useAsync(
    () => services.sessions.listAgentSessions(agent.id, options),
    [services, agent.id, revision, options],
  );

  // Global scope: results of all agents, each keeping its original agent/workspace.
  const { data: globalHits, loading: globalLoading, error: globalError } = useAsync(
    () => (globalMode ? services.search.search(trimmedQuery) : Promise.resolve([])),
    [services, globalMode, trimmedQuery, revision],
  );
  const sessionHits = useMemo(
    () => (globalHits ?? []).filter((hit) => hit.category === 'session'),
    [globalHits],
  );

  const tags = useMemo(() => {
    const set = new Set<string>();
    for (const session of allSessions ?? []) for (const tag of session.tags) set.add(tag);
    return [...set].sort((a, b) => a.localeCompare(b, 'zh-CN'));
  }, [allSessions]);

  const list = sessions ?? [];
  const [limit, setLimit] = useState(PAGE_SIZE);
  const [detailId, setDetailId] = useState<string | null>(null);
  const [batch, setBatch] = useState<ReadonlySet<string>>(new Set());
  const [batchDialog, setBatchDialog] = useState<{ targets: DeletionTarget[]; mode: DeletionMode } | null>(null);
  useEffect(() => {
    setBatch(new Set());
  }, [agent.id]);
  const toggleBatch = useCallback((id: string) => {
    setBatch((previous) => {
      const next = new Set(previous);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);
  const openBatchDialog = (mode: DeletionMode) => {
    setBatchDialog({ targets: [...batch].map((id) => ({ kind: 'session' as const, id })), mode });
  };
  useEffect(() => {
    setLimit(PAGE_SIZE);
  }, [agent.id, debouncedQuery, statusFilter, sortMode, tagFilter, timeRange, searchScope]);
  const visible = useMemo(() => list.slice(0, limit), [list, limit]);

  const groups = useMemo(() => {
    const map = new Map<string, SessionSummary[]>();
    for (const session of visible) {
      const key = session.workspaceId ?? '__none__';
      const bucket = map.get(key);
      if (bucket) bucket.push(session);
      else map.set(key, [session]);
    }
    return [...map.entries()].map(([key, items]) => ({ key, items }));
  }, [visible]);

  const workspaceById = useMemo(
    () => new Map((workspaces ?? []).map((workspace) => [workspace.id, workspace])),
    [workspaces],
  );
  const groupKeys = useMemo(() => groups.map((group) => `${agent.id}::${group.key}`), [groups, agent.id]);
  const allCollapsed = groupKeys.length > 0 && groupKeys.every((key) => collapsedKeys[key] === true);

  const canReset =
    searchQuery.trim() !== '' ||
    searchScope !== 'agent' ||
    statusFilter !== 'all' ||
    sortMode !== 'recent' ||
    tagFilter !== null ||
    timeRange !== 'all';

  const toggleFavorite = useCallback(
    async (session: SessionSummary) => {
      await services.sessions.setFavorite(session.id, !session.isFavorite);
      showNotice(session.isFavorite ? '已取消收藏' : '已收藏');
      bump();
    },
    [services, showNotice, bump],
  );

  const { focusedId } = useSessionListKeyboard({
    ids: visible.map((session) => session.id),
    onActivate: (id) => selectSession(id),
    onToggleFavorite: (id) => {
      const session = list.find((item) => item.id === id);
      if (session) void toggleFavorite(session);
    },
  });

  const emptyTitle =
    list.length === 0 && allSessions && allSessions.length > 0
      ? '没有找到匹配的会话'
      : statusFilter === 'favorite'
        ? '还没有收藏的会话'
        : '该 Agent 暂无会话';
  const emptyDescription =
    list.length === 0 && allSessions && allSessions.length > 0
      ? '尝试修改搜索关键词或清除筛选条件。'
      : '该 Agent 暂无历史会话。';

  return (
    <div className="flex min-w-0 flex-col gap-4">
      <SessionToolbar
        searchInputRef={searchInputRef}
        query={searchQuery}
        onQueryChange={setSearchQuery}
        scope={searchScope}
        onScopeChange={setSearchScope}
        filter={statusFilter}
        onFilterChange={setStatusFilter}
        sortMode={sortMode}
        onSortChange={setSortMode}
        tags={tags}
        tagFilter={tagFilter}
        onTagChange={setTagFilter}
        timeRange={timeRange}
        onTimeRangeChange={setTimeRange}
        onReset={resetFilters}
        canReset={canReset}
      />

      {batch.size > 0 ? (
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1.5 rounded-xl border border-border bg-card px-3.5 py-2 text-[12px]">
          <span className="text-muted-foreground">
            已选择 <span className="font-medium text-foreground tabular">{batch.size}</span> 项（切换筛选不丢失）
          </span>
          <button type="button" className="rounded-md px-2 py-1 text-muted-foreground hover:bg-accent hover:text-foreground" onClick={() => setBatch(new Set(visible.map((session) => session.id)))}>全选当前页</button>
          <button type="button" className="rounded-md px-2 py-1 text-muted-foreground hover:bg-accent hover:text-foreground" onClick={() => setBatch(new Set(list.map((session) => session.id)))}>全选筛选结果</button>
          <button type="button" className="rounded-md px-2 py-1 text-muted-foreground hover:bg-accent hover:text-foreground" onClick={() => setBatch((previous) => { const next = new Set(previous); for (const session of visible) { if (next.has(session.id)) next.delete(session.id); else next.add(session.id); } return next; })}>反选当前页</button>
          <button type="button" className="rounded-md px-2 py-1 text-muted-foreground hover:bg-accent hover:text-foreground" onClick={() => setBatch(new Set())}>清空</button>
          <span className="ml-auto flex items-center gap-1.5">
            <button type="button" className="rounded-lg bg-amber-600 px-2.5 py-1 text-[12px] text-white hover:bg-amber-600/90" onClick={() => openBatchDialog('quarantine')}>移入隔离区</button>
            <button type="button" className="rounded-lg bg-destructive px-2.5 py-1 text-[12px] text-destructive-foreground hover:bg-destructive/90" onClick={() => openBatchDialog('purge')}>永久删除</button>
          </span>
        </div>
      ) : null}

      {globalMode ? (
        <section className="overflow-hidden rounded-lg border border-border bg-card">
          <p className="border-b border-border/60 px-3 py-1.5 text-[11px] text-muted-foreground">
            全局搜索（所有 Agent）· 结果保留原始 Agent 与工作空间，不会改变会话归属
          </p>
          {globalLoading ? (
            <LoadingState />
          ) : globalError ? (
            <ErrorState message={globalError} />
          ) : sessionHits.length === 0 ? (
            <EmptyState
              title="没有找到匹配的会话"
              description="所有 Agent 中都没有与搜索词匹配的会话。"
              className="border-0"
            />
          ) : (
            <ul className="divide-y divide-border/60">
              {sessionHits.map((hit) => (
                <li key={hit.id}>
                  <button
                    type="button"
                    onClick={() => navigate(hit.path)}
                    className="flex w-full flex-col gap-1 px-3 py-2 text-left transition-colors hover:bg-accent/60"
                  >
                    <span className="flex min-w-0 items-baseline gap-2">
                      <span className="truncate text-[13px] font-medium">{hit.title}</span>
                      <span
                        className="ml-auto shrink-0 text-[11px] text-muted-foreground tabular"
                        title={hit.timestamp ? formatDateTime(hit.timestamp) : undefined}
                      >
                        {formatRelativeTime(hit.timestamp)}
                      </span>
                    </span>
                    <span className="flex flex-wrap items-center gap-1.5 text-[11px] text-muted-foreground">
                      <Badge variant={hit.agentName ? 'muted' : 'warning'}>
                        {hit.agentName ?? '未归属'}
                      </Badge>
                      <span>{hit.workspaceName ?? '未识别工作空间'}</span>
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      ) : loading ? (
        <LoadingState />
      ) : error ? (
        <ErrorState message={error} onRetry={reload} />
      ) : list.length === 0 ? (
        <EmptyState
          title={emptyTitle}
          description={emptyDescription}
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
          <div className="flex items-center justify-between gap-2">
            <p className="text-[12px] text-muted-foreground">
              共 {formatNumber(list.length)} 个会话 · {formatNumber(groups.length)} 个工作空间分组
              {workspaces && workspaces.length === 0 ? ' · 该 Agent 暂无已识别的工作空间' : ''}
            </p>
            <button
              type="button"
              onClick={() => setGroupsCollapsed(groupKeys, !allCollapsed)}
              className="rounded-lg px-2.5 py-1 text-[12px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
            >
              {allCollapsed ? '全部展开' : '全部折叠'}
            </button>
          </div>

          <div className="flex flex-col gap-2.5">
            {groups.map((group) => {
              const key = `${agent.id}::${group.key}`;
              return (
                <WorkspaceGroup
                  key={key}
                  groupKey={key}
                  workspace={group.key === '__none__' ? null : (workspaceById.get(group.key) ?? null)}
                  sessions={group.items}
                  collapsed={collapsedKeys[key] === true}
                  onToggle={() => toggleGroup(key)}
                  selectedSessionId={selectedSessionId}
                  focusedSessionId={focusedId}
                  onSelectSession={(id) => selectSession(id)}
                  agentName={agent.name}
                  onNotify={showNotice}
                  onRequestWorkspaceLink={(id) => selectSession(id)}
                  onOpenDetail={(id) => {
                    selectSession(id);
                    setDetailId(id);
                  }}
                  batchSelected={batch}
                  onToggleBatch={toggleBatch}
                />
              );
            })}
          </div>

          {list.length > visible.length ? (
            <div className="flex justify-center">
              <button
                type="button"
                onClick={() => setLimit((value) => value + PAGE_SIZE)}
                className="rounded-lg border border-border px-3.5 py-1.5 text-[12px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
              >
                显示更多（还有 {formatNumber(list.length - visible.length)} 个会话）
              </button>
            </div>
          ) : null}
        </>
      )}

      {detailId ? (
        <Modal title="会话详情" onClose={() => setDetailId(null)} width={520}>
          <SessionDetailPanel />
        </Modal>
      ) : null}

      {batchDialog ? (
        <DeletionDialog
          title={`删除 ${batchDialog.targets.length} 个会话`}
          targets={batchDialog.targets}
          initialMode={batchDialog.mode}
          onClose={() => setBatchDialog(null)}
          onStarted={() => setBatch(new Set())}
        />
      ) : null}
    </div>
  );
}
