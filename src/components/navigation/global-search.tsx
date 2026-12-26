import { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { Loader2, Search, X } from 'lucide-react';

import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { useDataServices } from '@/app/providers/data-provider';
import { useUiStore } from '@/stores/ui-store';
import { formatRelativeTime } from '@/utils/format';
import type { SearchHit } from '@/types';

const CATEGORY_LABEL: Record<SearchHit['category'], string> = {
  page: '页面',
  agent: 'Agent',
  session: '会话',
  workspace: '工作空间',
  artifact: 'AI 产物',
};

/** Global search overlay opened with Ctrl+K. */
export function GlobalSearch() {
  const open = useUiStore((state) => state.searchOpen);
  const setOpen = useUiStore((state) => state.setSearchOpen);
  const services = useDataServices();
  const navigate = useNavigate();

  const [term, setTerm] = useState('');
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        setOpen(true);
      } else if (event.key === 'Escape') {
        setOpen(false);
      }
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [setOpen]);

  useEffect(() => {
    if (!open) {
      setTerm('');
      setHits([]);
      setError(null);
      setActiveIndex(0);
      return;
    }
    const timer = window.setTimeout(() => inputRef.current?.focus(), 0);
    return () => window.clearTimeout(timer);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    setLoading(true);
    setError(null);
    services.search
      .search(term)
      .then((result) => {
        if (cancelled) return;
        setHits(result);
        setActiveIndex(0);
        setLoading(false);
      })
      .catch((reason: unknown) => {
        if (cancelled) return;
        setError(reason instanceof Error ? reason.message : String(reason));
        setHits([]);
        setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open, term, services]);

  const grouped = useMemo(() => {
    const map = new Map<SearchHit['category'], SearchHit[]>();
    for (const hit of hits) {
      const list = map.get(hit.category) ?? [];
      list.push(hit);
      map.set(hit.category, list);
    }
    return [...map.entries()];
  }, [hits]);

  if (!open) return null;

  const openHit = (hit: SearchHit) => {
    navigate(hit.path);
    setOpen(false);
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/30 pt-[12vh] backdrop-blur-[1px]"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) setOpen(false);
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label="全局搜索"
        className="flex w-[560px] max-w-[92vw] flex-col overflow-hidden rounded-xl border border-border bg-popover text-popover-foreground shadow-2xl"
      >
        <div className="flex items-center gap-2 border-b border-border px-3 py-2">
          <Search className="size-4 shrink-0 text-muted-foreground" aria-hidden />
          <Input
            ref={inputRef}
            value={term}
            onChange={(event) => setTerm(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'ArrowDown') {
                event.preventDefault();
                setActiveIndex((index) => Math.min(index + 1, Math.max(hits.length - 1, 0)));
              } else if (event.key === 'ArrowUp') {
                event.preventDefault();
                setActiveIndex((index) => Math.max(index - 1, 0));
              } else if (event.key === 'Enter') {
                const hit = hits[activeIndex];
                if (hit) openHit(hit);
              }
            }}
            placeholder="搜索 Agent、会话、工作空间、AI 产物或页面…"
            className="h-7 border-0 bg-transparent px-0 focus-visible:ring-0"
            aria-label="搜索关键词"
          />
          <button
            type="button"
            onClick={() => setOpen(false)}
            className="rounded p-1 text-muted-foreground hover:bg-accent hover:text-accent-foreground"
            aria-label="关闭搜索"
          >
            <X className="size-4" aria-hidden />
          </button>
        </div>

        <div className="scroll-area max-h-[52vh] min-h-[120px] p-2">
          {loading ? (
            <div className="flex items-center justify-center gap-2 py-8 text-xs text-muted-foreground">
              <Loader2 className="size-4 animate-spin" aria-hidden />
              正在搜索…
            </div>
          ) : error ? (
            <p className="px-2 py-8 text-center text-xs text-destructive">{error}</p>
          ) : hits.length === 0 ? (
            <p className="px-2 py-8 text-center text-xs text-muted-foreground">
              {term.trim() ? '没有匹配结果' : '输入关键词开始搜索'}
            </p>
          ) : (
            grouped.map(([category, list]) => (
              <div key={category} className="mb-2">
                <p className="px-2 py-1 text-[10px] font-semibold uppercase tracking-wide text-muted-foreground">
                  {CATEGORY_LABEL[category]}
                </p>
                <ul>
                  {list.map((hit) => {
                    const index = hits.indexOf(hit);
                    return (
                      <li key={hit.id}>
                        <button
                          type="button"
                          onMouseEnter={() => setActiveIndex(index)}
                          onClick={() => openHit(hit)}
                          className={`flex w-full items-center justify-between gap-3 rounded-md px-2 py-1.5 text-left text-[13px] transition-colors ${
                            index === activeIndex ? 'bg-accent text-accent-foreground' : ''
                          }`}
                        >
                          <span className="min-w-0">
                            <span className="block truncate font-medium">{hit.title}</span>
                            <span className="block truncate text-[11px] text-muted-foreground">
                              {hit.subtitle}
                            </span>
                          </span>
                          <span className="flex shrink-0 flex-col items-end gap-0.5">
                            <Badge variant="muted">{CATEGORY_LABEL[hit.category]}</Badge>
                            {hit.timestamp ? (
                              <span className="text-[10px] text-muted-foreground tabular">
                                {formatRelativeTime(hit.timestamp)}
                              </span>
                            ) : null}
                          </span>
                        </button>
                      </li>
                    );
                  })}
                </ul>
              </div>
            ))
          )}
        </div>

        <div className="flex items-center justify-between border-t border-border px-3 py-1.5 text-[11px] text-muted-foreground">
          <span>↑↓ 选择 · Enter 打开 · Esc 关闭</span>
          <span>搜索本机扫描数据</span>
        </div>
      </div>
    </div>
  );
}
