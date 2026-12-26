import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import type { LucideIcon } from 'lucide-react';

import { cn } from '@/utils/cn';

export interface ContextMenuItem {
  key: string;
  label: string;
  icon?: LucideIcon;
  /** Destructive action — rendered in restrained red at the bottom. */
  danger?: boolean;
  disabled?: boolean;
  /** Tooltip shown when disabled (why the action is unavailable). */
  hint?: string;
  separatorBefore?: boolean;
  onSelect?: () => void;
}

export interface ContextMenuState {
  items: ContextMenuItem[];
  x: number;
  y: number;
}

/** True for the keyboard context-menu shortcuts (Shift+F10 / ContextMenu key). */
export function isContextMenuKey(event: React.KeyboardEvent): boolean {
  return event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10');
}

/**
 * Unified context menu state. `open` positions the menu at the pointer;
 * `openFromKeyboard` anchors it to the focused element (Shift+F10 / menu key).
 * Closing moves focus back to the element that opened the menu.
 */
export function useContextMenu() {
  const [menu, setMenu] = useState<ContextMenuState | null>(null);
  const triggerRef = useRef<HTMLElement | null>(null);

  const open = useCallback((items: ContextMenuItem[], x: number, y: number) => {
    triggerRef.current = document.activeElement as HTMLElement | null;
    setMenu({ items, x, y });
  }, []);

  const openFromMouse = useCallback(
    (items: ContextMenuItem[], event: { clientX: number; clientY: number; preventDefault: () => void }) => {
      event.preventDefault();
      open(items, event.clientX, event.clientY);
    },
    [open],
  );

  const openFromKeyboard = useCallback((items: ContextMenuItem[], target?: HTMLElement | null) => {
    const element = target ?? (document.activeElement as HTMLElement | null);
    triggerRef.current = element;
    const rect = element?.getBoundingClientRect();
    setMenu({
      items,
      x: rect ? rect.left + 24 : 48,
      y: rect ? Math.min(rect.bottom, window.innerHeight - 24) : 48,
    });
  }, []);

  const close = useCallback((restoreFocus = true) => {
    setMenu(null);
    if (restoreFocus) {
      const element = triggerRef.current;
      requestAnimationFrame(() => {
        if (element && typeof element.focus === 'function') element.focus();
      });
    }
  }, []);

  return { menu, open, openFromMouse, openFromKeyboard, close };
}

/**
 * Global context menu: positioned at the pointer, flips at the right/bottom
 * window edges, closes on outside click / Esc / blur / scroll / resize,
 * supports ↑ ↓ Enter and returns focus to the trigger on close.
 */
export function ContextMenu({ menu, onClose }: { menu: ContextMenuState | null; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  const [activeIndex, setActiveIndex] = useState(-1);

  const enabled = menu
    ? menu.items.map((item, index) => (!item.disabled && item.onSelect ? index : -1)).filter((index) => index >= 0)
    : [];

  useLayoutEffect(() => {
    if (!menu || !ref.current) {
      setPos(null);
      return;
    }
    const rect = ref.current.getBoundingClientRect();
    const margin = 8;
    let left = menu.x;
    let top = menu.y;
    if (left + rect.width > window.innerWidth - margin) left = Math.max(margin, menu.x - rect.width);
    if (top + rect.height > window.innerHeight - margin) top = Math.max(margin, window.innerHeight - rect.height - margin);
    setPos({ left, top });
    const first = menu.items.findIndex((item) => !item.disabled && item.onSelect);
    setActiveIndex(first);
    ref.current.focus();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [menu]);

  useEffect(() => {
    if (!menu) return;
    const onPointerDown = (event: MouseEvent) => {
      if (ref.current && !ref.current.contains(event.target as Node)) onClose();
    };
    const onBlur = () => onClose();
    const onScrollOrResize = () => onClose();
    document.addEventListener('mousedown', onPointerDown, true);
    window.addEventListener('blur', onBlur);
    window.addEventListener('resize', onScrollOrResize);
    window.addEventListener('scroll', onScrollOrResize, true);
    return () => {
      document.removeEventListener('mousedown', onPointerDown, true);
      window.removeEventListener('blur', onBlur);
      window.removeEventListener('resize', onScrollOrResize);
      window.removeEventListener('scroll', onScrollOrResize, true);
    };
  }, [menu, onClose]);

  if (!menu) return null;

  const move = (direction: 1 | -1) => {
    if (enabled.length === 0) return;
    const current = enabled.indexOf(activeIndex);
    const next = enabled[(current + direction + enabled.length) % enabled.length] ?? enabled[0];
    if (next !== undefined) setActiveIndex(next);
  };

  const activate = (index: number) => {
    const item = menu.items[index];
    if (!item || item.disabled || !item.onSelect) return;
    onClose();
    item.onSelect();
  };

  return createPortal(
    <div
      ref={ref}
      role="menu"
      tabIndex={-1}
      style={{ left: (pos ?? { left: menu.x, top: menu.y }).left, top: (pos ?? { left: menu.x, top: menu.y }).top, visibility: pos ? 'visible' : 'hidden' }}
      className="fixed z-[80] w-[248px] rounded-xl border border-border bg-popover p-1.5 text-popover-foreground shadow-xl outline-none"
      onContextMenu={(event) => event.preventDefault()}
      onKeyDown={(event) => {
        if (event.key === 'ArrowDown') {
          event.preventDefault();
          move(1);
        } else if (event.key === 'ArrowUp') {
          event.preventDefault();
          move(-1);
        } else if (event.key === 'Enter') {
          event.preventDefault();
          activate(activeIndex);
        } else if (event.key === 'Escape' || event.key === 'Tab') {
          event.preventDefault();
          onClose();
        }
      }}
    >
      {menu.items.map((item, index) => (
        <div key={item.key}>
          {item.separatorBefore ? <div className="my-1.5 h-px bg-border" role="separator" /> : null}
          <button
            type="button"
            role="menuitem"
            disabled={item.disabled}
            title={item.disabled ? (item.hint ?? '暂不可用') : undefined}
            onMouseEnter={() => {
              if (!item.disabled) setActiveIndex(index);
            }}
            onClick={() => activate(index)}
            className={cn(
              'flex w-full items-center gap-2 rounded-md px-2.5 py-2 text-left text-[12.5px] transition-colors',
              item.disabled
                ? 'cursor-not-allowed text-muted-foreground/55'
                : item.danger
                  ? 'text-destructive hover:bg-destructive/10'
                  : 'text-foreground hover:bg-accent',
              activeIndex === index && !item.disabled && 'bg-accent',
            )}
          >
            {item.icon ? <item.icon className="size-4 shrink-0" aria-hidden /> : <span className="size-4 shrink-0" />}
            <span className="truncate">{item.label}</span>
          </button>
        </div>
      ))}
    </div>,
    document.body,
  );
}
