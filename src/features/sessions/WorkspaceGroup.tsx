import { useState, type ReactNode } from 'react';
import { useNavigate } from 'react-router-dom';
import {
  ChevronDown,
  ChevronRight,
  Copy,
  FolderOpen,
  FolderTree,
  Trash2,
  Unlink,
} from 'lucide-react';

import { ContextMenu, isContextMenuKey, useContextMenu, type ContextMenuItem } from '@/components/common/context-menu';
import { SessionListItem } from './SessionListItem';
import { DeletionDialog } from '@/components/common/deletion-dialog';
import { openPath } from '@/services/tauri';
import { cn } from '@/utils/cn';
import { formatNumber, formatRelativeTime } from '@/utils/format';
import type { SessionSummary, Workspace } from '@/types';

/**
 * One workspace group inside an agent's session list (macOS-style airy card).
 * `workspace === null` renders the "未识别工作空间" group (never guessed).
 */
export function WorkspaceGroup({
  workspace,
  groupKey,
  sessions,
  collapsed,
  onToggle,
  selectedSessionId,
  focusedSessionId,
  onSelectSession,
  onOpenDetail,
  onRequestWorkspaceLink,
  agentName,
  onNotify,
  badgeOf,
  batchSelected,
  onToggleBatch,
}: {
  workspace: Workspace | null;
  groupKey: string;
  sessions: SessionSummary[];
  collapsed: boolean;
  onToggle: () => void;
  selectedSessionId: string | null;
  focusedSessionId: string | null;
  onSelectSession: (id: string) => void;
  onOpenDetail?: (id: string) => void;
  onRequestWorkspaceLink?: (sessionId: string) => void;
  agentName?: string;
  onNotify?: (message: string) => void;
  badgeOf?: (session: SessionSummary) => ReactNode;
  /** Batch selection set (session ids) — checkbox selection is independent of filters. */
  batchSelected?: ReadonlySet<string>;
  onToggleBatch?: (sessionId: string) => void;
}) {
  const navigate = useNavigate();
  const [deleteOpen, setDeleteOpen] = useState(false);
  const { menu, openFromMouse, openFromKeyboard, close } = useContextMenu();
  const name = workspace ? workspace.name : '未识别工作空间';
  const lastActivity = sessions[0]?.lastActivityAt ?? workspace?.lastSeenAt ?? null;

  const notify = (message: string) => onNotify?.(message);

  const reveal = async (path: string) => {
    try {
      await openPath(path);
    } catch (reason) {
      notify(`无法打开文件夹：${reason instanceof Error ? reason.message : String(reason)}`);
    }
  };

  const copyPath = async (path: string) => {
    try {
      await navigator.clipboard.writeText(path);
      notify('已复制路径');
    } catch {
      notify('复制路径失败');
    }
  };

  const buildItems = (): ContextMenuItem[] => {
    if (!workspace) return [];
    return [
      {
        key: 'open',
        label: '打开文件夹',
        icon: FolderOpen,
        onSelect: () => void reveal(workspace.path),
      },
      {
        key: 'detail',
        label: '查看工作空间详情',
        icon: FolderTree,
        onSelect: () => navigate(`/workspaces?selected=${workspace.id}`),
      },
      {
        key: 'copy',
        label: '复制路径',
        icon: Copy,
        onSelect: () => void copyPath(workspace.path),
      },
      {
        key: 'delete',
        label: '删除工作区……',
        icon: Trash2,
        danger: true,
        separatorBefore: true,
        onSelect: () => setDeleteOpen(true),
      },
    ];
  };

  return (
    <section data-workspace-group={groupKey} className="rounded-xl border border-border bg-card">
      <div
        className={cn(
          'flex items-center gap-2 border-b border-border/50 px-2.5 py-2.5',
          collapsed && 'border-b-0',
        )}
        onContextMenu={(event) => {
          if (!workspace) return;
          openFromMouse(buildItems(), event);
        }}
      >
        <button
          type="button"
          onClick={onToggle}
          aria-expanded={!collapsed}
          aria-label={`${collapsed ? '展开' : '折叠'}工作空间 ${name}`}
          title={collapsed ? '展开' : '折叠'}
          className="shrink-0 rounded-md p-1 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
        >
          {collapsed ? <ChevronRight className="size-4" aria-hidden /> : <ChevronDown className="size-4" aria-hidden />}
        </button>

        {workspace ? (
          <FolderTree className="size-4 shrink-0 text-muted-foreground" aria-hidden />
        ) : (
          <Unlink className="size-4 shrink-0 text-amber-600 dark:text-amber-400" aria-hidden />
        )}

        <div className="flex min-w-0 flex-1 items-baseline gap-2.5">
          {workspace ? (
            <button
              type="button"
              onClick={() => navigate(`/workspaces?selected=${workspace.id}`)}
              onKeyDown={(event) => {
                if (isContextMenuKey(event)) {
                  event.preventDefault();
                  openFromKeyboard(buildItems(), event.currentTarget);
                }
              }}
              title="查看工作空间详情（右键管理）"
              className="shrink-0 text-left text-[13px] font-medium hover:underline"
            >
              {workspace.name}
            </button>
          ) : (
            <span className="shrink-0 text-[13px] font-medium text-foreground">{name}</span>
          )}
          <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-muted-foreground" title={workspace ? workspace.path : '无法确认项目目录'}>
            {workspace ? workspace.path : '无法确认项目目录，可手动关联工作空间'}
          </span>
          {workspace && !workspace.pathAccessible ? (
            <span
              className="shrink-0 rounded-md border border-amber-500/40 px-1.5 py-0.5 text-[10px] text-amber-600 dark:text-amber-400"
              title="工作空间路径当前无法访问"
            >
              路径不可访问
            </span>
          ) : null}
        </div>

        {workspace ? (
          <button
            type="button"
            onClick={() => void reveal(workspace.path)}
            aria-label={`在资源管理器中打开 ${name} 文件夹`}
            title="在资源管理器中打开文件夹"
            className="shrink-0 rounded-md p-1.5 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          >
            <FolderOpen className="size-4" aria-hidden />
          </button>
        ) : null}

        <span className="shrink-0 text-[11px] text-muted-foreground tabular">{formatNumber(sessions.length)} 个会话</span>
        <span className="hidden shrink-0 text-[11px] text-muted-foreground tabular md:inline" title="最近活动">
          {formatRelativeTime(lastActivity)}
        </span>
      </div>

      <ContextMenu menu={menu} onClose={close} />

      {deleteOpen && workspace ? (
        <DeletionDialog
          title={`删除工作区「${workspace.name}」`}
          targets={[{ kind: 'workspace', id: workspace.id }]}
          onClose={() => setDeleteOpen(false)}
        />
      ) : null}

      {collapsed ? null : (
        <ul className="divide-y divide-border/50 py-1">
          {sessions.map((session) => (
            <SessionListItem
              key={session.id}
              session={session}
              selected={selectedSessionId === session.id}
              keyboardFocused={focusedSessionId === session.id}
              badge={badgeOf?.(session)}
              workspacePath={workspace?.path ?? null}
              agentName={agentName}
              onSelect={() => onSelectSession(session.id)}
              onOpenDetail={onOpenDetail ? () => onOpenDetail(session.id) : undefined}
              onRequestWorkspaceLink={onRequestWorkspaceLink ? () => onRequestWorkspaceLink(session.id) : undefined}
              onNotify={onNotify}
              batchChecked={batchSelected?.has(session.id)}
              batchActive={(batchSelected?.size ?? 0) > 0}
              onToggleBatch={onToggleBatch ? () => onToggleBatch(session.id) : undefined}
            />
          ))}
        </ul>
      )}
    </section>
  );
}
