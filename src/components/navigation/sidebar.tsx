import { NavLink } from 'react-router-dom';
import {
  Activity,
  FileStack,
  FolderTree,
  Gauge,
  HardDrive,
  Link2,
  Moon,
  PanelLeftClose,
  Search,
  Settings,
  ShieldCheck,
  Sun,
  SunMoon,
  Trash2,
  type LucideIcon,
} from 'lucide-react';

import { Button } from '@/components/ui/button';
import { useBackendStore } from '@/stores/backend-store';
import { useUiStore, type ThemePreference } from '@/stores/ui-store';
import { cn } from '@/utils/cn';

export interface NavItem {
  to: string;
  label: string;
  icon: LucideIcon;
}

/** Primary navigation entries, in the order required by the product spec. */
export const NAV_ITEMS: NavItem[] = [
  { to: '/dashboard', label: '概览', icon: Gauge },
  { to: '/agents', label: 'Agent 管理', icon: Activity },
  { to: '/workspaces', label: '工作空间', icon: FolderTree },
  { to: '/artifacts', label: 'AI 产物', icon: FileStack },
  { to: '/relations', label: '文件关联', icon: Link2 },
  { to: '/storage-analysis', label: '空间分析', icon: HardDrive },
  { to: '/quarantine', label: '隔离区', icon: Trash2 },
  { to: '/protection', label: '保护规则', icon: ShieldCheck },
  { to: '/settings', label: '设置', icon: Settings },
];

const THEME_ORDER: ThemePreference[] = ['light', 'dark', 'system'];
const THEME_LABEL: Record<ThemePreference, string> = {
  light: '浅色主题',
  dark: '深色主题',
  system: '跟随系统',
};

function ThemeIcon({ theme }: { theme: ThemePreference }) {
  if (theme === 'light') return <Sun className="size-4" aria-hidden />;
  if (theme === 'dark') return <Moon className="size-4" aria-hidden />;
  return <SunMoon className="size-4" aria-hidden />;
}

/**
 * Left-hand primary navigation sidebar.
 * The top utility row hosts the global search entry, the detail-panel toggle
 * and the theme switch (there is no separate top bar).
 */
export function Sidebar({ className }: { className?: string }) {
  const setSearchOpen = useUiStore((state) => state.setSearchOpen);
  const setSidebarOpen = useUiStore((state) => state.setSidebarOpen);
  const theme = useUiStore((state) => state.theme);
  const setTheme = useUiStore((state) => state.setTheme);
  const backendAvailable = useBackendStore((state) => state.available);

  const cycleTheme = () => {
    const index = THEME_ORDER.indexOf(theme);
    const next = THEME_ORDER[(index + 1) % THEME_ORDER.length] ?? 'system';
    setTheme(next);
  };

  return (
    <nav
      aria-label="主导航"
      className={cn(
        'flex h-full w-[216px] shrink-0 flex-col border-r border-sidebar-border bg-sidebar',
        className,
      )}
    >
      <div className="flex items-center gap-1.5 px-3 pb-2 pt-3">
        <button
          type="button"
          onClick={() => setSearchOpen(true)}
          className="flex h-8 min-w-0 flex-1 items-center gap-1.5 rounded-lg border border-border bg-muted/50 px-2.5 text-[12px] text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground"
          title="全局搜索 (Ctrl+K)"
          aria-label="打开全局搜索"
        >
          <Search className="size-3.5 shrink-0" aria-hidden />
          <span className="truncate">搜索</span>
        </button>
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={cycleTheme}
          title={`当前：${THEME_LABEL[theme]}（点击切换）`}
          aria-label={`切换主题，当前为${THEME_LABEL[theme]}`}
        >
          <ThemeIcon theme={theme} />
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={() => setSidebarOpen(false)}
          title="隐藏侧边栏"
          aria-label="隐藏侧边栏"
        >
          <PanelLeftClose className="size-4" aria-hidden />
        </Button>
      </div>

      <div className="scroll-area flex-1 px-2.5 py-1.5 pb-2">
        <ul className="flex flex-col gap-1">
          {NAV_ITEMS.map((item) => (
            <li key={item.to}>
              <NavLink
                to={item.to}
                className={({ isActive }) =>
                  cn(
                    'flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-[13.5px] text-sidebar-foreground transition-colors',
                    'hover:bg-sidebar-accent hover:text-sidebar-accent-foreground',
                    isActive && 'bg-sidebar-accent font-medium text-sidebar-accent-foreground',
                  )
                }
              >
                <item.icon className="size-4 shrink-0 opacity-80" aria-hidden />
                <span className="truncate">{item.label}</span>
              </NavLink>
            </li>
          ))}
        </ul>
      </div>

      <div className="flex flex-col gap-1 border-t border-sidebar-border px-4 py-3">
        <p
          className="flex items-center gap-1.5 text-[11px] text-muted-foreground"
          title={
            backendAvailable
              ? 'Tauri 后端已连接，正在读取本机扫描结果'
              : '未检测到 Tauri 后端（浏览器预览模式），数据不可用'
          }
        >
          <span
            className={cn(
              'size-1.5 shrink-0 rounded-full',
              backendAvailable ? 'bg-[var(--success)]' : 'bg-muted-foreground',
            )}
            aria-hidden
          />
          {backendAvailable ? '后端已连接' : '仅前端预览'}
        </p>
        <p className="text-[10px] leading-relaxed text-muted-foreground">
          只读扫描本机客户端数据
        </p>
      </div>
    </nav>
  );
}
