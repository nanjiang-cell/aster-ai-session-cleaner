import { useState } from 'react';
import { RotateCcw, ShieldOff, Trash2 } from 'lucide-react';

import { useDataServices } from '@/app/providers/data-provider';
import { useAsync } from '@/hooks/use-async';
import { PageContainer, PageHeader } from '@/components/common/page';
import { EmptyState, ErrorState, LoadingState } from '@/components/common/states';
import { ConfirmDialog } from '@/components/common/confirm-dialog';
import { ContextMenu, isContextMenuKey, useContextMenu, type ContextMenuItem } from '@/components/common/context-menu';
import { Card } from '@/components/ui/card';
import { Badge } from '@/components/ui/badge';
import { startQuarantinePurge, startQuarantineRestore } from '@/services/background-tasks';
import { useDataRevision } from '@/stores/data-revision';
import { formatBytes, formatDateTime } from '@/utils/format';
import type { QuarantineItem, QuarantineState } from '@/types';

const STATE_LABEL: Record<QuarantineState, string> = {
  quarantined: '已隔离',
  restored: '已恢复',
  purged: '已永久删除',
};

const STATE_VARIANT: Record<QuarantineState, 'warning' | 'success' | 'muted'> = {
  quarantined: 'warning',
  restored: 'success',
  purged: 'muted',
};

/**
 * Quarantine page: deleted session/file data lands here. Quarantined records
 * can be restored to their original paths or permanently removed (right-click
 * menu or Shift+F10).
 */
export function QuarantinePage() {
  const services = useDataServices();
  const revision = useDataRevision((state) => state.revision);
  const { data, loading, error, reload } = useAsync(
    () => services.quarantine.listItems(),
    [services, revision],
  );
  const { menu, openFromMouse, openFromKeyboard, close } = useContextMenu();
  const [pendingPurge, setPendingPurge] = useState<QuarantineItem | null>(null);

  // Restore / permanent delete run as background jobs: the menu and the
  // dialog close immediately, and the floating job card reports the result.
  const restore = (item: QuarantineItem) => {
    startQuarantineRestore(services, item);
  };

  const purge = () => {
    if (!pendingPurge) return;
    const item = pendingPurge;
    setPendingPurge(null);
    startQuarantinePurge(services, item);
  };

  const buildMenu = (item: QuarantineItem): ContextMenuItem[] => {
    const quarantined = item.state === 'quarantined';
    return [
      {
        key: 'restore',
        label: '恢复（移回原路径）',
        icon: RotateCcw,
        disabled: !quarantined,
        hint: quarantined ? undefined : '只有「已隔离」的记录可以恢复',
        onSelect: () => restore(item),
      },
      {
        key: 'purge',
        label: '永久删除隔离文件……',
        icon: Trash2,
        danger: true,
        separatorBefore: true,
        disabled: !quarantined,
        hint: quarantined ? undefined : '只有「已隔离」的记录可以永久删除',
        onSelect: () => setPendingPurge(item),
      },
    ];
  };

  return (
    <PageContainer>
      <PageHeader
        title="隔离区"
        description="删除会话时，来源文件会被移入这里（不会永久删除）。右键记录可恢复（移回原路径）或永久删除；恢复与永久删除都需要确认，永久删除不可恢复。"
      />

      {loading ? (
        <LoadingState />
      ) : error ? (
        <ErrorState message={error} onRetry={reload} />
      ) : !data || data.length === 0 ? (
        <EmptyState
          className="border-0"
          icon={<ShieldOff className="size-4" aria-hidden />}
          title="隔离区为空"
          description="在会话的右键菜单或「更多」中选择「删除会话…… → 移入隔离区」后，来源文件会出现在这里。"
        />
      ) : (
        <Card className="overflow-hidden rounded-xl">
          <ul className="divide-y divide-border/50">
            {data.map((item) => (
              <li
                key={item.id}
                onContextMenu={(event) => openFromMouse(buildMenu(item), event)}
                onKeyDown={(event) => {
                  if (isContextMenuKey(event)) {
                    event.preventDefault();
                    openFromKeyboard(buildMenu(item), event.currentTarget as HTMLElement);
                  }
                }}
                tabIndex={0}
                className="flex items-start justify-between gap-3 px-5 py-3 outline-none transition-colors hover:bg-accent/40 focus-visible:bg-accent/40"
                title="右键或 Shift+F10 打开菜单"
              >
                <div className="min-w-0">
                  <p className="truncate text-[13px] font-medium">{item.originalPath}</p>
                  <p className="truncate font-mono text-[11px] text-muted-foreground">{item.quarantinePath}</p>
                  {item.reason ? <p className="mt-0.5 truncate text-[11.5px] text-muted-foreground">{item.reason}</p> : null}
                </div>
                <div className="shrink-0 text-right text-[11.5px] text-muted-foreground">
                  <Badge variant={STATE_VARIANT[item.state]}>{STATE_LABEL[item.state]}</Badge>
                  <p className="mt-1 tabular">{formatBytes(item.sizeBytes)}</p>
                  <p className="tabular">{formatDateTime(item.quarantinedAt)}</p>
                </div>
              </li>
            ))}
          </ul>
        </Card>
      )}

      <ContextMenu menu={menu} onClose={close} />

      <ConfirmDialog
        open={pendingPurge !== null}
        title="永久删除隔离文件"
        description={`将永久删除「${pendingPurge?.originalPath ?? ''}」的隔离副本，不可恢复。`}
        confirmLabel="永久删除"
        onCancel={() => setPendingPurge(null)}
        onConfirm={purge}
      />
    </PageContainer>
  );
}
