import { useEffect, type ReactNode } from 'react';
import { ChevronRight, Search, X } from 'lucide-react';

import { Sidebar } from '@/components/navigation/sidebar';
import { GlobalSearch } from '@/components/navigation/global-search';
import { BackgroundJobCenter } from '@/components/layout/background-jobs';
import { Button } from '@/components/ui/button';
import { ScrollArea } from '@/components/ui/scroll-area';
import { useUiStore } from '@/stores/ui-store';

/**
 * Desktop shell: [ primary navigation | main content ] + on-demand detail
 * drawer. There is no persistent right-hand sidebar or rail — the detail panel
 * only appears as an overlay drawer while something is selected, and closes
 * via its × button, backdrop click or Esc.
 */
export function AppShell({
  children,
  detail,
}: {
  children: ReactNode;
  detail: ReactNode;
}) {
  const detailOpen = useUiStore((state) => state.detailPanelOpen);
  const setDetailPanelOpen = useUiStore((state) => state.setDetailPanelOpen);
  const sidebarOpen = useUiStore((state) => state.sidebarOpen);
  const setSidebarOpen = useUiStore((state) => state.setSidebarOpen);
  const setSearchOpen = useUiStore((state) => state.setSearchOpen);

  useEffect(() => {
    if (!detailOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setDetailPanelOpen(false);
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [detailOpen, setDetailPanelOpen]);

  return (
    <div className="flex h-full w-full overflow-hidden bg-background text-foreground">
      {sidebarOpen ? (
        <Sidebar className="hidden md:flex" />
      ) : (
        <aside
          aria-label="侧边栏已收起"
          className="hidden w-[48px] shrink-0 flex-col items-center gap-1.5 border-r border-sidebar-border bg-sidebar py-3 md:flex"
        >
          <Button
            variant="ghost"
            size="icon-sm"
            onClick={() => setSidebarOpen(true)}
            title="展开侧边栏"
            aria-label="展开侧边栏"
          >
            <ChevronRight className="size-4" aria-hidden />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            onClick={() => setSearchOpen(true)}
            title="全局搜索 (Ctrl+K)"
            aria-label="打开全局搜索"
          >
            <Search className="size-4" aria-hidden />
          </Button>
        </aside>
      )}

      <main className="min-w-0 flex-1 bg-background">
        <ScrollArea className="h-full">{children}</ScrollArea>
      </main>

      {detailOpen && detail ? (
        <div className="fixed inset-0 z-40 flex justify-end">
          <div
            className="absolute inset-0 bg-black/25"
            aria-hidden
            onMouseDown={() => setDetailPanelOpen(false)}
          />
          <aside
            aria-label="详情"
            className="relative flex h-full w-[min(440px,92vw)] flex-col border-l border-border bg-background shadow-2xl"
          >
            <div className="flex h-10 shrink-0 items-center justify-end border-b border-border px-2">
              <Button
                variant="ghost"
                size="icon-sm"
                onClick={() => setDetailPanelOpen(false)}
                title="关闭详情（Esc）"
                aria-label="关闭详情"
              >
                <X className="size-4" aria-hidden />
              </Button>
            </div>
            <div className="min-h-0 flex-1">{detail}</div>
          </aside>
        </div>
      ) : null}

      <GlobalSearch />
      <BackgroundJobCenter />
    </div>
  );
}
