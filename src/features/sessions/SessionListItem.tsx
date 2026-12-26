import { useState, type MouseEvent as ReactMouseEvent, type ReactNode } from 'react';
import { useNavigate } from 'react-router-dom';
import {
  Check,
  Copy,
  Eye,
  FolderOpen,
  Link2,
  MoreHorizontal,
  Star,
  Trash2,
} from 'lucide-react';

import { useDataServices } from '@/app/providers/data-provider';
import { ContextMenu, isContextMenuKey, useContextMenu, type ContextMenuItem } from '@/components/common/context-menu';
import { CONTENT_SUPPORT_LABEL, SourceStatusBadge } from './session-badges';
import { SessionDeleteDialog } from './SessionDeleteDialog';
import { useDataRevision } from '@/stores/data-revision';
import { openPath } from '@/services/tauri';
import { cn } from '@/utils/cn';
import { formatDateTime, formatRelativeTime } from '@/utils/format';
import type { SessionSummary } from '@/types';

function copySummaryText(session: SessionSummary): string {
  if (session.lastMessagePreview) return session.lastMessagePreview;
  if (session.contentSupport === 'supported') return '暂无消息摘要';
  return CONTENT_SUPPORT_LABEL[session.contentSupport];
}

/**
 * One session row (compact two-line list item with the unified context menu).
 * Right click / "⋯" / Shift+F10 / menu key all open the same menu.
 */
export function SessionListItem({
  session,
  selected,
  keyboardFocused = false,
  badge,
  workspacePath,
  agentName,
  onSelect,
  onOpenDetail,
  onRequestWorkspaceLink,
  onNotify,
  batchChecked,
  batchActive,
  onToggleBatch,
}: {
  session: SessionSummary;
  selected: boolean;
  keyboardFocused?: boolean;
  badge?: ReactNode;
  workspacePath?: string | null;
  agentName?: string;
  onSelect: () => void;
  /** Opens the centered session detail modal. Falls back to select when absent. */
  onOpenDetail?: () => void;
  onRequestWorkspaceLink?: () => void;
  onNotify?: (message: string) => void;
  /** Batch selection checkbox state (hidden until hover/selection). */
  batchChecked?: boolean;
  batchActive?: boolean;
  onToggleBatch?: () => void;
}) {
  const services = useDataServices();
  const navigate = useNavigate();
  const bump = useDataRevision((state) => state.bump);
  const { menu, open, openFromMouse, openFromKeyboard, close } = useContextMenu();
  const [deleteOpen, setDeleteOpen] = useState(false);

  const notify = (message: string) => onNotify?.(message);

  const toggleFavorite = async () => {
    try {
      await services.sessions.setFavorite(session.id, !session.isFavorite);
      notify(session.isFavorite ? '已取消收藏' : '已收藏');
      bump();
    } catch (reason) {
      notify(`操作失败：${reason instanceof Error ? reason.message : String(reason)}`);
    }
  };

  const copy = async (text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      notify(`已复制${label}`);
    } catch {
      notify(`复制${label}失败`);
    }
  };

  const reveal = async (path: string, label: string) => {
    try {
      await openPath(path);
    } catch (reason) {
      notify(`无法打开${label}：${reason instanceof Error ? reason.message : String(reason)}`);
    }
  };

  const buildItems = (): ContextMenuItem[] => {
    const openDetail = onOpenDetail ?? onSelect;
    const items: ContextMenuItem[] = [
      { key: 'detail', label: '查看详情', icon: Eye, onSelect: openDetail },
      {
        key: 'workspace',
        label: '打开工作文件夹',
        icon: FolderOpen,
        disabled: !workspacePath,
        hint: '未归入工作空间或路径未知',
        onSelect: () => workspacePath && void reveal(workspacePath, '工作文件文件夹'),
      },
      {
        key: 'source',
        label: '打开来源文件位置',
        icon: FolderOpen,
        disabled: !session.sourcePath,
        hint: '无法确认客户端来源文件路径',
        onSelect: () => session.sourcePath && void reveal(session.sourcePath, '来源文件位置'),
      },
      {
        key: 'ws-detail',
        label: '查看工作空间详情',
        icon: FolderOpen,
        disabled: !session.workspaceId,
        hint: '未归入工作空间',
        onSelect: () => session.workspaceId && navigate(`/workspaces?selected=${session.workspaceId}`),
      },
      { key: 'copy-id', label: '复制会话 ID', icon: Copy, onSelect: () => void copy(session.id, '会话 ID') },
      {
        key: 'copy-path',
        label: '复制来源路径',
        icon: Copy,
        disabled: !session.sourcePath,
        hint: '无法确认客户端来源文件路径',
        onSelect: () => session.sourcePath && void copy(session.sourcePath, '来源路径'),
      },
      { key: 'favorite', label: session.isFavorite ? '取消收藏' : '收藏', icon: Star, onSelect: () => void toggleFavorite() },
    ];
    if (!session.workspaceId && onRequestWorkspaceLink) {
      items.push({ key: 'link-ws', label: '关联工作空间…', icon: Link2, onSelect: onRequestWorkspaceLink });
    }
    items.push({
      key: 'delete',
      label: '删除会话……',
      icon: Trash2,
      danger: true,
      separatorBefore: true,
      onSelect: () => setDeleteOpen(true),
    });
    return items;
  };

  const openMenuFromButton = (event: ReactMouseEvent<HTMLButtonElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    open(buildItems(), Math.max(8, rect.right - 248), rect.bottom + 6);
  };

  return (
    <li
      className={cn(
        'group relative transition-colors',
        selected && 'bg-accent/80',
        keyboardFocused && 'ring-1 ring-inset ring-primary/40',
      )}
      data-session-id={session.id}
      onContextMenu={(event) => openFromMouse(buildItems(), event)}
      onKeyDown={(event) => {
        if (isContextMenuKey(event)) {
          event.preventDefault();
          openFromKeyboard(buildItems(), event.currentTarget as HTMLElement);
        }
      }}
    >
      <div className="flex items-start gap-2 py-2.5 pl-5 pr-2">
        {onToggleBatch ? (
          <button
            type="button"
            role="checkbox"
            aria-checked={batchChecked === true}
            aria-label={`选择会话 ${session.title}`}
            title="加入/移出批量选择"
            onClick={onToggleBatch}
            className={cn(
              'mt-1 flex size-4 shrink-0 items-center justify-center rounded border transition-colors',
              batchChecked
                ? 'border-primary bg-primary text-primary-foreground'
                : 'border-muted-foreground/40 bg-background hover:border-primary/60',
              !batchChecked && !batchActive && 'opacity-0 group-hover:opacity-100 focus-visible:opacity-100',
            )}
          >
            {batchChecked ? <Check className="size-3" aria-hidden /> : null}
          </button>
        ) : null}
        <button type="button" onClick={onSelect} aria-pressed={selected} className="min-w-0 flex-1 rounded-lg text-left">
          <span className="flex min-w-0 items-baseline gap-3">
            <span className="truncate text-[14px] font-medium leading-6">{session.title}</span>
            <span className="ml-auto shrink-0 text-[12px] text-muted-foreground tabular" title={formatDateTime(session.lastActivityAt)}>
              {formatRelativeTime(session.lastActivityAt)}
            </span>
          </span>
          <span className="mt-1 flex min-w-0 items-center gap-2 text-[12px] leading-5 text-muted-foreground">
            {badge}
            <SourceStatusBadge status={session.sourceStatus} />
            <span className="truncate">{copySummaryText(session)}</span>
          </span>
        </button>

        <div className="flex shrink-0 items-center gap-0.5 pt-0.5">
          <button
            type="button"
            onClick={() => void toggleFavorite()}
            aria-label={session.isFavorite ? `取消收藏 ${session.title}` : `收藏 ${session.title}`}
            aria-pressed={session.isFavorite}
            title={session.isFavorite ? '取消收藏' : '收藏'}
            className={cn(
              'rounded-md p-1.5 transition-colors hover:bg-accent hover:text-amber-500',
              session.isFavorite
                ? 'text-amber-500'
                : 'text-muted-foreground opacity-0 group-hover:opacity-100 focus-visible:opacity-100 group-focus-within:opacity-100',
            )}
          >
            <Star className={cn('size-4', session.isFavorite && 'fill-amber-400 text-amber-500')} aria-hidden />
          </button>
          <button
            type="button"
            data-session-menu-trigger
            onClick={openMenuFromButton}
            aria-label={`更多操作 ${session.title}`}
            aria-haspopup="menu"
            aria-expanded={menu !== null}
            title="更多操作（右键同一菜单）"
            className={cn(
              'rounded-md p-1.5 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground',
              menu ? 'opacity-100' : 'opacity-0 group-hover:opacity-100 focus-visible:opacity-100 group-focus-within:opacity-100',
            )}
          >
            <MoreHorizontal className="size-4" aria-hidden />
          </button>
        </div>
      </div>

      <ContextMenu menu={menu} onClose={close} />

      {deleteOpen ? (
        <SessionDeleteDialog
          session={session}
          agentName={agentName ?? '未归属'}
          onClose={() => setDeleteOpen(false)}
        />
      ) : null}
    </li>
  );
}
