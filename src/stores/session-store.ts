import { create } from 'zustand';

import type { SessionSort, SessionTimeRange } from '@/types';
import { useUiStore } from './ui-store';

/** Value of the agent selector that opens the separate unassigned area. */
export const UNASSIGNED_AGENT_KEY = 'unassigned';

/** Primary filter chips of the session view: 全部 / 进行中 / 已结束 / 收藏. */
export type SessionStatusFilter = 'all' | 'active' | 'ended' | 'favorite';

/** Search scope: only the current agent, or all agents (results keep ownership). */
export type SessionSearchScope = 'agent' | 'global';

interface SessionUiState {
  /** Selected agent product id, or `UNASSIGNED_AGENT_KEY` for the unassigned area. */
  selectedAgentId: string | null;
  /** Selected session (original session id; never changed by search). */
  selectedSessionId: string | null;
  /**
   * Workspace groups that are explicitly collapsed.
   * Key format: `<agentId>::<workspaceId | __none__>`.
   * A key that is absent means "expanded".
   */
  collapsedWorkspaceKeys: Record<string, boolean>;
  searchQuery: string;
  searchScope: SessionSearchScope;
  statusFilter: SessionStatusFilter;
  sortMode: SessionSort;
  tagFilter: string | null;
  timeRange: SessionTimeRange;
  /** Lightweight, auto-dismissing feedback message. */
  notice: string | null;

  selectAgent: (agentId: string | null) => void;
  selectSession: (sessionId: string | null) => void;
  toggleWorkspaceGroup: (key: string) => void;
  setWorkspaceGroupsCollapsed: (keys: string[], collapsed: boolean) => void;
  setSearchQuery: (query: string) => void;
  setSearchScope: (scope: SessionSearchScope) => void;
  setStatusFilter: (filter: SessionStatusFilter) => void;
  setSortMode: (sort: SessionSort) => void;
  setTagFilter: (tag: string | null) => void;
  setTimeRange: (range: SessionTimeRange) => void;
  resetFilters: () => void;
  showNotice: (message: string) => void;
  clearNotice: () => void;
}

const DEFAULT_FILTERS = {
  searchQuery: '',
  searchScope: 'agent' as SessionSearchScope,
  statusFilter: 'all' as SessionStatusFilter,
  sortMode: 'recent' as SessionSort,
  tagFilter: null as string | null,
  timeRange: 'all' as SessionTimeRange,
};

export const useSessionStore = create<SessionUiState>((set) => ({
  selectedAgentId: null,
  selectedSessionId: null,
  collapsedWorkspaceKeys: {},
  ...DEFAULT_FILTERS,
  notice: null,

  selectAgent: (agentId) => {
    set({ selectedAgentId: agentId, selectedSessionId: null });
    // The detail panel target of other pages lives in ui-store; clear it so a
    // stale selection from another page is never shown.
    useUiStore.setState({ selectedId: null });
  },

  selectSession: (sessionId) => {
    set({ selectedSessionId: sessionId });
    // Opening a session automatically shows the detail panel.
    if (sessionId) useUiStore.getState().setDetailPanelOpen(true);
  },

  toggleWorkspaceGroup: (key) =>
    set((state) => ({
      collapsedWorkspaceKeys: {
        ...state.collapsedWorkspaceKeys,
        [key]: !state.collapsedWorkspaceKeys[key],
      },
    })),

  setWorkspaceGroupsCollapsed: (keys, collapsed) =>
    set((state) => {
      const next = { ...state.collapsedWorkspaceKeys };
      for (const key of keys) {
        if (collapsed) next[key] = true;
        else delete next[key];
      }
      return { collapsedWorkspaceKeys: next };
    }),

  setSearchQuery: (searchQuery) => set({ searchQuery }),
  setSearchScope: (searchScope) => set({ searchScope }),
  setStatusFilter: (statusFilter) => set({ statusFilter }),
  setSortMode: (sortMode) => set({ sortMode }),
  setTagFilter: (tagFilter) => set({ tagFilter }),
  setTimeRange: (timeRange) => set({ timeRange }),
  resetFilters: () => set({ ...DEFAULT_FILTERS }),
  showNotice: (message) => set({ notice: message }),
  clearNotice: () => set((state) => (state.notice === null ? state : { notice: null })),
}));
