import { useMemo, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { Bot, Copy, FileStack, FolderOpen, FolderTree, Info, MessagesSquare, Trash2 } from 'lucide-react';

import { useDataServices } from '@/app/providers/data-provider';
import { useAsync } from '@/hooks/use-async';
import { PageContainer, PageHeader } from '@/components/common/page';
import { EmptyState, ErrorState, LoadingState } from '@/components/common/states';
import { Button } from '@/components/ui/button';
import { ContextMenu, isContextMenuKey, useContextMenu, type ContextMenuItem } from '@/components/common/context-menu';
import { DeletionDialog } from '@/components/common/deletion-dialog';
import { Input } from '@/components/ui/input';
import { Card } from '@/components/ui/card';
import { openPath } from '@/services/tauri';
import { useUiStore } from '@/stores/ui-store';
import { cn } from '@/utils/cn';
import { formatBytes, formatDateTime, formatNumber, formatRelativeTime } from '@/utils/format';
import type { Workspace } from '@/types';

function errorText(reason: unknown): string {
  return reason instanceof Error ? reason.message : String(reason);
}

/** Workspaces page: list and path information. */
export function WorkspacesPage() {
  const services = useDataServices();
  const { data, loading, error, reload } = useAsync(() => services.workspaces.listWorkspaces(), [services]);
  const [term, setTerm] = useState('');
  const [notice, setNotice] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<Workspace | null>(null);
  const navigate = useNavigate();
  const { menu, openFromMouse, openFromKeyboard, close } = useContextMenu();
  const selectedId = useUiStore((state) => state.selectedId);
  const select = useUiStore((state) => state.select);

  const buildMenu = (workspace: Workspace): ContextMenuItem[] => {
    const firstAgent = workspace.agentIds[0];
    return [
      { key: 'open', label: '打开工作空间', icon: FolderOpen, onSelect: () => void reveal(workspace.path) },
      { key: 'detail', label: '查看详情', icon: Info, onSelect: () => select(workspace.id) },
      {
        key: 'agents',
        label: '查看关联 Agent',
        icon: Bot,
        disabled: !firstAgent,
        hint: '该工作空间暂无关联 Agent',
        onSelect: () => firstAgent && navigate(`/agents?agent=${encodeURIComponent(firstAgent)}`),
      },
      {
        key: 'sessions',
        label: '查看关联会话',
        icon: MessagesSquare,
        disabled: !firstAgent,
        hint: '该工作空间暂无关联会话',
        onSelect: () => firstAgent && navigate(`/agents?agent=${encodeURIComponent(firstAgent)}`),
      },
      { key: 'files', label: '查看文件', icon: FileStack, onSelect: () => navigate('/artifacts') },
      { key: 'copy', label: '复制路径', icon: Copy, onSelect: () => void copyPath(workspace.path) },
      {
        key: 'delete',
        label: '删除工作区……',
        icon: Trash2,
        danger: true,
        separatorBefore: true,
        onSelect: () => setDeleteTarget(workspace),
      },
    ];
  };
  const flash = (message: string) => {
    setNotice(message);
    window.setTimeout(() => setNotice((current) => (current === message ? null : current)), 2600);
  };

  const copyPath = async (path: string) => {
    try {
      await navigator.clipboard.writeText(path);
      flash('已复制路径');
    } catch {
      flash('复制失败');
    }
  };

  const reveal = async (path: string) => {
    try {
      await openPath(path);
    } catch (reason) {
      flash(`无法打开文件夹：${errorText(reason)}`);
    }
  };

  const workspaces = useMemo(() => {
    const needle = term.trim().toLowerCase();
    return (data ?? []).filter(
      (workspace) =>
        !needle ||
        workspace.name.toLowerCase().includes(needle) ||
        workspace.path.toLowerCase().includes(needle),
    );
  }, [data, term]);

  return (
    <PageContainer>
      <PageHeader
        title="工作空间"
        description="工作空间来自客户端会话记录的工作目录；Aster 只读解析，不扫描磁盘，也不会修改目录下的任何文件。"
      />

      <Input
        value={term}
        onChange={(event) => setTerm(event.target.value)}
        placeholder="搜索工作空间名称或路径…"
        className="h-9 max-w-[320px] rounded-lg text-[13px]"
        aria-label="搜索工作空间"
      />

      {loading ? (
        <LoadingState />
      ) : error ? (
        <ErrorState message={error} onRetry={reload} />
      ) : workspaces.length === 0 ? (
        <EmptyState
          title="没有符合条件的工作空间"
          icon={<FolderTree className="size-4" aria-hidden />}
          description="尝试清除搜索关键词。"
        />
      ) : (
        <Card className="overflow-hidden rounded-xl">
          <ul className="divide-y divide-border/50">
            {workspaces.map((workspace) => (
              <li
                key={workspace.id}
                className="group flex items-center gap-2 pr-3"
                onContextMenu={(event) => openFromMouse(buildMenu(workspace), event)}

              >
                <button
                  type="button"
                  onClick={() => select(selectedId === workspace.id ? null : workspace.id)}
                  aria-pressed={selectedId === workspace.id}
                  onKeyDown={(event) => {
                    if (isContextMenuKey(event)) {
                      event.preventDefault();
                      openFromKeyboard(buildMenu(workspace), event.currentTarget);
                    }
                  }}
                  className={cn(
                    'flex min-w-0 flex-1 items-center gap-3 px-5 py-3.5 text-left transition-colors hover:bg-accent/50',
                    selectedId === workspace.id && 'bg-accent/80',
                  )}
                >
                  <FolderTree className="size-4 shrink-0 text-muted-foreground" aria-hidden />
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-[14px] font-medium leading-6">{workspace.name}</p>
                    <p className="mt-0.5 truncate font-mono text-[12px] text-muted-foreground">{workspace.path}</p>
                  </div>
                  <div className="shrink-0 text-right text-[12px] text-muted-foreground tabular">
                    <p>{formatNumber(workspace.sessionCount)} 会话</p>
                    <p className="mt-0.5">{formatRelativeTime(workspace.lastSeenAt)}</p>
                  </div>
                </button>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onClick={() => void reveal(workspace.path)}
                  title="在资源管理器中打开文件夹"
                  aria-label={`在资源管理器中打开 ${workspace.name} 文件夹`}
                  className="shrink-0 text-muted-foreground"
                >
                  <FolderOpen className="size-4" aria-hidden />
                </Button>
              </li>
            ))}
          </ul>
        </Card>
      )}

      <ContextMenu menu={menu} onClose={close} />

      {deleteTarget ? (
        <DeletionDialog
          title={`删除工作区「${deleteTarget.name}」`}
          targets={[{ kind: 'workspace', id: deleteTarget.id }]}
          onClose={() => setDeleteTarget(null)}
        />
      ) : null}

      {notice ? (
        <div
          role="status"
          className="fixed bottom-5 right-5 z-50 rounded-lg border border-border bg-popover px-3.5 py-2 text-[12.5px] text-popover-foreground shadow-lg"
        >
          {notice}
        </div>
      ) : null}
    </PageContainer>
  );
}

/** Detail panel content for the selected workspace. */
export function WorkspaceDetailPanel() {
  const services = useDataServices();
  const selectedId = useUiStore((state) => state.selectedId);
  const { data: workspace, loading, error } = useAsync(
    () => (selectedId ? services.workspaces.getWorkspace(selectedId) : Promise.resolve(null)),
    [services, selectedId],
  );

  if (!selectedId) {
    return <p className="text-xs text-muted-foreground">从列表中选择一个工作空间查看详情。</p>;
  }
  if (loading) return <LoadingState />;
  if (error) return <ErrorState message={error} />;
  if (!workspace) {
    return <p className="text-xs text-muted-foreground">未找到该工作空间。</p>;
  }

  return <WorkspaceDetail workspace={workspace} />;
}

function WorkspaceDetail({ workspace }: { workspace: Workspace }) {
  return (
    <div className="flex flex-col gap-4">
      <div>
        <p className="text-[14px] font-semibold">{workspace.name}</p>
        <p className="mt-1 break-all font-mono text-[12px] text-muted-foreground">{workspace.path}</p>
        <Button
          variant="outline"
          size="sm"
          className="mt-3"
          onClick={() => void openPath(workspace.path).catch(() => undefined)}
        >
          <FolderOpen className="size-3.5" aria-hidden />
          打开文件夹
        </Button>
      </div>

      <dl className="divide-y divide-border text-xs">
        <div className="flex justify-between gap-2 py-2">
          <dt className="text-muted-foreground">路径状态</dt>
          <dd className={workspace.pathAccessible ? undefined : 'text-amber-600 dark:text-amber-400'}>
            {workspace.pathAccessible ? '可访问' : '不可访问'}
          </dd>
        </div>
        <div className="flex justify-between gap-2 py-2">
          <dt className="text-muted-foreground">首次发现</dt>
          <dd>{formatDateTime(workspace.firstSeenAt)}</dd>
        </div>
        <div className="flex justify-between gap-2 py-2">
          <dt className="text-muted-foreground">最近活跃</dt>
          <dd>{formatRelativeTime(workspace.lastSeenAt)}</dd>
        </div>
        <div className="flex justify-between gap-2 py-2">
          <dt className="text-muted-foreground">会话数量</dt>
          <dd className="tabular">{formatNumber(workspace.sessionCount)}</dd>
        </div>
        <div className="flex justify-between gap-2 py-2">
          <dt className="text-muted-foreground">AI 产物</dt>
          <dd className="tabular">{formatNumber(workspace.artifactCount)}</dd>
        </div>
        <div className="flex justify-between gap-2 py-2">
          <dt className="text-muted-foreground">占用空间</dt>
          <dd className="tabular">{formatBytes(workspace.totalSizeBytes)}</dd>
        </div>
        <div className="flex justify-between gap-2 py-2">
          <dt className="text-muted-foreground">关联 Agent</dt>
          <dd className="tabular">{workspace.agentIds.length}</dd>
        </div>
      </dl>

      <p className="text-[11.5px] leading-relaxed text-muted-foreground">
        路径来自会话记录的工作目录；Aster 不会修改该目录下的任何文件。
      </p>
    </div>
  );
}
