import type { RefObject } from 'react';
import { Star } from 'lucide-react';

import { Input } from '@/components/ui/input';
import { cn } from '@/utils/cn';
import type { SessionSearchScope, SessionStatusFilter } from '@/stores/session-store';
import type { SessionSort, SessionTimeRange } from '@/types';

const FILTERS: Array<{ value: SessionStatusFilter; label: string }> = [
  { value: 'all', label: '全部' },
  { value: 'active', label: '进行中' },
  { value: 'ended', label: '已结束' },
  { value: 'favorite', label: '收藏' },
];

const SORTS: Array<{ value: SessionSort; label: string }> = [
  { value: 'recent', label: '最近活动' },
  { value: 'started', label: '创建时间' },
  { value: 'title', label: '名称' },
  { value: 'workspace', label: '所属工作空间' },
];

const TIMES: Array<{ value: SessionTimeRange; label: string }> = [
  { value: 'all', label: '全部时间' },
  { value: 'today', label: '今天' },
  { value: '7d', label: '近 7 天' },
  { value: '30d', label: '近 30 天' },
];

const selectClass =
  'h-8 rounded-lg border border-input bg-background px-2 text-[12px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';

/**
 * Search + filter + sort toolbar for the session list. The scope toggle only
 * changes how results are displayed; it never changes session ownership.
 */
export function SessionToolbar({
  searchInputRef,
  query,
  onQueryChange,
  scope,
  onScopeChange,
  showScopeToggle = true,
  filter,
  onFilterChange,
  sortMode,
  onSortChange,
  tags,
  tagFilter,
  onTagChange,
  timeRange,
  onTimeRangeChange,
  onReset,
  canReset,
}: {
  searchInputRef: RefObject<HTMLInputElement | null>;
  query: string;
  onQueryChange: (value: string) => void;
  scope: SessionSearchScope;
  onScopeChange: (scope: SessionSearchScope) => void;
  showScopeToggle?: boolean;
  filter: SessionStatusFilter;
  onFilterChange: (filter: SessionStatusFilter) => void;
  sortMode: SessionSort;
  onSortChange: (sort: SessionSort) => void;
  tags: string[];
  tagFilter: string | null;
  onTagChange: (tag: string | null) => void;
  timeRange: SessionTimeRange;
  onTimeRangeChange: (range: SessionTimeRange) => void;
  onReset: () => void;
  canReset: boolean;
}) {
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <Input
          ref={searchInputRef}
          id="session-search-input"
          value={query}
          onChange={(event) => onQueryChange(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Escape') {
              event.preventDefault();
              event.currentTarget.blur();
            }
          }}
          placeholder="搜索会话标题、消息内容、工作空间路径或会话 ID…"
          className="h-9 max-w-[360px] flex-1 rounded-lg px-3 text-[13px]"
          aria-label="搜索会话"
        />
        {showScopeToggle ? (
          <div
            className="flex items-center rounded-lg border border-border p-0.5 text-[12px]"
            role="group"
            aria-label="搜索范围"
          >
            <button
              type="button"
              onClick={() => onScopeChange('agent')}
              aria-pressed={scope === 'agent'}
              className={cn(
                'rounded-md px-2.5 py-1 transition-colors',
                scope === 'agent' ? 'bg-accent font-medium text-accent-foreground' : 'text-muted-foreground hover:text-foreground',
              )}
            >
              当前 Agent
            </button>
            <button
              type="button"
              onClick={() => onScopeChange('global')}
              aria-pressed={scope === 'global'}
              className={cn(
                'rounded-md px-2.5 py-1 transition-colors',
                scope === 'global' ? 'bg-accent font-medium text-accent-foreground' : 'text-muted-foreground hover:text-foreground',
              )}
              title="跨 Agent 搜索；结果保留原始 Agent 与工作空间"
            >
              全局
            </button>
          </div>
        ) : null}
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <div className="flex items-center gap-1" role="group" aria-label="按状态筛选">
          {FILTERS.map((item) => (
            <button
              key={item.value}
              type="button"
              onClick={() => onFilterChange(item.value)}
              aria-pressed={filter === item.value}
              className={cn(
                'inline-flex items-center gap-1 rounded-lg border px-3 py-1 text-[12px] transition-colors',
                filter === item.value
                  ? 'border-primary/40 bg-primary/10 text-primary'
                  : 'border-border text-muted-foreground hover:bg-accent hover:text-accent-foreground',
              )}
            >
              {item.value === 'favorite' ? <Star className="size-3" aria-hidden /> : null}
              {item.label}
            </button>
          ))}
        </div>

        <span className="mx-0.5 h-4 w-px bg-border" aria-hidden />

        <select
          value={sortMode}
          onChange={(event) => onSortChange(event.target.value as SessionSort)}
          aria-label="排序"
          className={selectClass}
        >
          {SORTS.map((item) => (
            <option key={item.value} value={item.value}>
              排序：{item.label}
            </option>
          ))}
        </select>

        <select
          value={timeRange}
          onChange={(event) => onTimeRangeChange(event.target.value as SessionTimeRange)}
          aria-label="时间范围"
          className={selectClass}
        >
          {TIMES.map((item) => (
            <option key={item.value} value={item.value}>
              {item.label}
            </option>
          ))}
        </select>

        {tags.length > 0 ? (
          <select
            value={tagFilter ?? ''}
            onChange={(event) => onTagChange(event.target.value || null)}
            aria-label="标签筛选"
            className={selectClass}
          >
            <option value="">全部标签</option>
            {tags.map((tag) => (
              <option key={tag} value={tag}>
                #{tag}
              </option>
            ))}
          </select>
        ) : null}

        {canReset ? (
          <button
            type="button"
            onClick={onReset}
            className="rounded-md px-2 py-1 text-[12px] text-primary hover:underline"
          >
            清除筛选
          </button>
        ) : null}
      </div>
    </div>
  );
}
