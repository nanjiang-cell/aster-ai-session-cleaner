import { useState } from 'react';
import { useNavigate } from 'react-router-dom';

import { useDataServices } from '@/app/providers/data-provider';
import { useAsync } from '@/hooks/use-async';
import { PageContainer, PageHeader, SectionTitle } from '@/components/common/page';
import { EmptyState, ErrorState, LoadingState } from '@/components/common/states';
import { ContextMenu, isContextMenuKey, useContextMenu } from '@/components/common/context-menu';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Badge } from '@/components/ui/badge';
import { useDataRevision } from '@/stores/data-revision';
import { formatBytes, formatNumber, formatRelativeTime, truncate } from '@/utils/format';
import type { ActivityEvent, SessionSummary } from '@/types';
import { SessionDeleteDialog } from '@/features/sessions/SessionDeleteDialog';

function SummaryTile({ label, value, hint, onClick }: { label: string; value: string; hint?: string; onClick?: () => void }) {
  return (
    <Card
      className={onClick ? 'cursor-pointer transition-colors hover:bg-accent/50' : undefined}
      onClick={onClick}
      role={onClick ? 'button' : undefined}
      tabIndex={onClick ? 0 : undefined}
      onKeyDown={(event) => {
        if (onClick && (event.key === 'Enter' || event.key === ' ')) {
          event.preventDefault();
          onClick();
        }
      }}
    >
      <CardContent className="pt-3.5">
        <p className="text-[11px] uppercase tracking-wide text-muted-foreground">{label}</p>
        <p className="mt-1 text-[22px] font-semibold leading-tight tabular">{value}</p>
        {hint ? <p className="mt-0.5 text-[11px] text-muted-foreground">{hint}</p> : null}
      </CardContent>
    </Card>
  );
}

function sessionPath(event: ActivityEvent): string | null {
  if (!event.sessionId) return null;
  return `/agents?agent=${encodeURIComponent(event.agentId ?? 'unassigned')}&selected=${encodeURIComponent(event.sessionId)}`;
}

/** Overview: counts + recent activity; rows are clickable and right-clickable. */
export function DashboardPage() {
  const services = useDataServices();
  const navigate = useNavigate();
  const revision = useDataRevision((state) => state.revision);
  const { data, loading, error, reload } = useAsync(() => services.dashboard.getSummary(), [services, revision]);
  const { menu, openFromMouse, openFromKeyboard, close } = useContextMenu();
  const [deleteTarget, setDeleteTarget] = useState<{ session: SessionSummary; agentName: string } | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const flash = (message: string) => {
    setNotice(message);
    window.setTimeout(() => setNotice((current) => (current === message ? null : current)), 2600);
  };

  const openEvent = (event: ActivityEvent) => {
    const path = sessionPath(event);
    if (path) {
      navigate(path);
      return;
    }
    if (event.workspaceId) {
      navigate(`/workspaces?selected=${encodeURIComponent(event.workspaceId)}`);
      return;
    }
    navigate('/agents');
  };

  const openDelete = async (event: ActivityEvent) => {
    if (!event.sessionId) return;
    try {
      const session = await services.sessions.getSession(event.sessionId);
      if (!session) {
        flash('会话已不存在');
        return;
      }
      const agent = event.agentId ? await services.agents.getAgent(event.agentId) : null;
      setDeleteTarget({ session, agentName: agent?.name ?? '未归属' });
    } catch (reason) {
      flash(`无法读取会话：${reason instanceof Error ? reason.message : String(reason)}`);
    }
  };

  const buildMenu = (event: ActivityEvent) => {
    const hasSession = Boolean(event.sessionId);
    return [
      {
        key: 'open',
        label: '打开会话',
        disabled: !hasSession,
        hint: '该活动没有关联会话',
        onSelect: () => openEvent(event),
      },
      {
        key: 'delete',
        label: '删除会话……',
        danger: true,
        separatorBefore: true,
        disabled: !hasSession,
        hint: '该活动没有关联会话',
        onSelect: () => void openDelete(event),
      },
    ];
  };

  return (
    <PageContainer width="wide">
      <PageHeader
        title="概览"
        description="本机 AI Agent 工作环境的总览。数据来自本机客户端文件的只读扫描；点击卡片或最近活动可跳转，右键活动可删除会话。"
      />

      {loading ? (
        <LoadingState />
      ) : error ? (
        <ErrorState message={error} onRetry={reload} />
      ) : !data ? (
        <EmptyState title="暂无概览数据" />
      ) : (
        <>
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <SummaryTile label="Agent 数量" value={formatNumber(data.agentTotal)} hint={`Agent 产品 · ${data.agentActive} 个存在活动信号`} onClick={() => navigate('/agents')} />
            <SummaryTile label="会话数量" value={formatNumber(data.sessionCount)} hint={`其中 ${formatNumber(data.unassignedSessionCount)} 条未归属`} onClick={() => navigate('/agents')} />
            <SummaryTile label="工作空间数量" value={formatNumber(data.workspaceCount)} onClick={() => navigate('/workspaces')} />
            <SummaryTile label="AI 产物数量" value={formatNumber(data.artifactCount)} hint={`合计 ${formatBytes(data.artifactTotalBytes)}`} onClick={() => navigate('/artifacts')} />
          </div>

          <div className="grid grid-cols-1 gap-4 lg:grid-cols-[1fr_260px]">
            <section className="min-w-0">
              <SectionTitle className="mb-2">最近活动（点击打开，右键可删除）</SectionTitle>
              <Card className="overflow-hidden">
                {data.recentActivity.length === 0 ? (
                  <EmptyState title="暂无活动记录" description="当本机客户端会话发生变化后，这里会出现活动记录。" className="border-0" />
                ) : (
                  <ul className="divide-y divide-border">
                    {data.recentActivity.map((event) => (
                      <li
                        key={event.id}
                        onContextMenu={(mouseEvent) => openFromMouse(buildMenu(event), mouseEvent)}
                        onKeyDown={(keyEvent) => {
                          if (isContextMenuKey(keyEvent)) {
                            keyEvent.preventDefault();
                            openFromKeyboard(buildMenu(event), keyEvent.currentTarget as HTMLElement);
                          }
                        }}
                      >
                        <button
                          type="button"
                          onClick={() => openEvent(event)}
                          className="flex w-full items-start gap-3 px-4 py-3 text-left transition-colors hover:bg-accent/50 focus-visible:bg-accent/50"
                        >
                          <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-primary/70" aria-hidden />
                          <span className="min-w-0 flex-1">
                            <span className="flex items-baseline justify-between gap-2">
                              <span className="truncate text-[13.5px] font-medium">{event.title}</span>
                              <span className="shrink-0 text-[12px] text-muted-foreground tabular">{formatRelativeTime(event.timestamp)}</span>
                            </span>
                            <span className="mt-0.5 block truncate text-[12px] text-muted-foreground">{event.description}</span>
                          </span>
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </Card>
            </section>

            <section className="min-w-0">
              <SectionTitle className="mb-2">今日活动</SectionTitle>
              <Card>
                <CardHeader>
                  <CardTitle>活动计数</CardTitle>
                </CardHeader>
                <CardContent>
                  <p className="text-[26px] font-semibold tabular">{formatNumber(data.todayActivityCount)}</p>
                  <p className="text-[11px] text-muted-foreground">条今日事件（本机会话最近活动）</p>
                  <div className="mt-3 flex flex-wrap gap-1.5">
                    <Badge variant="muted">只读扫描</Badge>
                    <Badge variant="muted">本机客户端数据</Badge>
                  </div>
                  <p className="mt-3 text-[11px] leading-relaxed text-muted-foreground">
                    {truncate('会话、工作空间与运行实例来自本机客户端文件的只读扫描；Aster 不会修改客户端原始文件。', 120)}
                  </p>
                </CardContent>
              </Card>
            </section>
          </div>
        </>
      )}

      <ContextMenu menu={menu} onClose={close} />

      {deleteTarget ? (
        <SessionDeleteDialog
          session={deleteTarget.session}
          agentName={deleteTarget.agentName}
          onClose={() => setDeleteTarget(null)}
        />
      ) : null}

      {notice ? (
        <div role="status" className="fixed bottom-6 right-6 z-50 rounded-lg border border-border bg-popover px-4 py-2.5 text-[12.5px] text-popover-foreground shadow-xl">
          {notice}
        </div>
      ) : null}
    </PageContainer>
  );
}
