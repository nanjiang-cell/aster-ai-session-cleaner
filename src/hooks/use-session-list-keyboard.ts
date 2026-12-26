import { useEffect, useRef, useState } from 'react';

interface SessionKeyboardOptions {
  /** Session ids in display order (the visible list). */
  ids: string[];
  /** Enter on the keyboard-focused row. */
  onActivate: (id: string) => void;
  /** Ctrl+Shift+F on the keyboard-focused row. */
  onToggleFavorite: (id: string) => void;
}

function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
}

/**
 * Arrow keys / Enter / Ctrl+Shift+F for a session list. Arrow keys are ignored
 * while typing in an input so search input keeps normal caret behaviour.
 */
export function useSessionListKeyboard({ ids, onActivate, onToggleFavorite }: SessionKeyboardOptions) {
  const [focusedId, setFocusedId] = useState<string | null>(null);
  const focusedIdRef = useRef<string | null>(null);
  focusedIdRef.current = focusedId;
  const latest = useRef({ ids, onActivate, onToggleFavorite });
  latest.current = { ids, onActivate, onToggleFavorite };

  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      const { ids: currentIds, onActivate: activate, onToggleFavorite: toggleFavorite } = latest.current;

      if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.key.toLowerCase() === 'f') {
        const current = focusedIdRef.current;
        if (current) {
          event.preventDefault();
          toggleFavorite(current);
        }
        return;
      }

      if (isTypingTarget(event.target)) return;

      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        if (currentIds.length === 0) return;
        event.preventDefault();
        setFocusedId((prev) => {
          const index = prev ? currentIds.indexOf(prev) : -1;
          if (event.key === 'ArrowDown') return currentIds[Math.min(index + 1, currentIds.length - 1)] ?? null;
          return currentIds[Math.max(index - 1, 0)] ?? null;
        });
      } else if (event.key === 'Enter') {
        const current = focusedIdRef.current;
        if (current && currentIds.includes(current)) {
          event.preventDefault();
          activate(current);
        }
      } else if (event.key === 'Escape') {
        setFocusedId(null);
      }
    };

    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, []);

  // Drop focus when the focused session is no longer in the visible list.
  useEffect(() => {
    if (focusedId && !ids.includes(focusedId)) setFocusedId(null);
  }, [ids, focusedId]);

  return { focusedId, setFocusedId };
}
