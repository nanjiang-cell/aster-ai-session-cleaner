/**
 * Live data services.
 *
 * All state comes from one `EnvironmentSnapshot` produced by the Rust scanner
 * (real local files, read-only) and persisted user overrides in SQLite.
 * Scoping rules match the contracts:
 *  - sessions are only ever read per agent or from the unassigned area;
 *  - search keeps the original agent / workspace (never re-assigns);
 *  - favorites / tags / manual attribution are persisted by the backend.
 */

import type {
  ActivityEvent,
  AdapterInfo,
  Agent,
  AgentDeleteInput,
  AgentQuery,
  DeletionPreview,
  DeletionRequest,
  DeletionTask,
  CustomAgentInfo,
  CustomAgentInput,
  RestoreManyResult,
  Artifact,
  ArtifactQuery,
  AssignSessionInput,
  DashboardSummary,
  EnvironmentSnapshot,
  FileEventInfo,
  LinkWorkspaceInput,
  ListQuery,
  ProtectionRule,
  QuarantineItem,
  Relation,
  SearchHit,
  SessionAttributionChange,
  SessionDetail,
  SessionListOptions,
  SessionRemoveInput,
  SessionSort,
  SessionSummary,
  StorageBucket,
  StorageSummary,
  Workspace,
  WorkspaceQuery,
} from '@/types';
import type { DataServices, ProtectionRuleInput } from '../contracts';
import { useAgentLogos } from '@/stores/agent-logos';

/** Transport used by the live services (Tauri IPC in the app, fake in tests). */
export interface LiveBackend {
  scan(force?: boolean): Promise<EnvironmentSnapshot>;
  setFavorite(sessionId: string, favorite: boolean): Promise<EnvironmentSnapshot>;
  setTags(sessionId: string, tags: string[]): Promise<EnvironmentSnapshot>;
  assign(input: AssignSessionInput): Promise<EnvironmentSnapshot>;
  linkWorkspace(input: LinkWorkspaceInput): Promise<EnvironmentSnapshot>;
  deleteSession(sessionId: string): Promise<EnvironmentSnapshot>;
  forgetSession(sessionId: string): Promise<EnvironmentSnapshot>;
  purgeSession(sessionId: string): Promise<EnvironmentSnapshot>;
  removeSession(input: SessionRemoveInput): Promise<EnvironmentSnapshot>;
  agentDeleteContent(input: AgentDeleteInput): Promise<EnvironmentSnapshot>;
  restoreQuarantine(id: string): Promise<EnvironmentSnapshot>;
  restoreQuarantineMany(ids: string[]): Promise<RestoreManyResult>;
  purgeQuarantine(id: string): Promise<EnvironmentSnapshot>;
  deletionPreview(request: DeletionRequest): Promise<DeletionPreview>;
  deletionExecute(request: DeletionRequest): Promise<DeletionTask>;
  deletionRetry(taskId: string): Promise<DeletionTask>;
  deletionTasks(): Promise<DeletionTask[]>;
  customAgentsList(): Promise<CustomAgentInfo[]>;
  customAgentAdd(input: CustomAgentInput): Promise<CustomAgentInfo[]>;
  customAgentRemove(id: string): Promise<CustomAgentInfo[]>;
  fileAction(path: string, mode: 'quarantine' | 'purge'): Promise<EnvironmentSnapshot>;
  history(sessionId: string): Promise<SessionAttributionChange[]>;
  fileEvents(sessionId: string): Promise<FileEventInfo[]>;
  protectionAddRule(input: ProtectionRuleInput): Promise<EnvironmentSnapshot>;
  protectionSetRuleEnabled(id: string, enabled: boolean): Promise<EnvironmentSnapshot>;
  protectionDeleteRule(id: string): Promise<EnvironmentSnapshot>;
}

export interface LiveDataServices extends DataServices {
  /** Forces a rescan of the local environment. */
  refresh: () => Promise<void>;
}

const PAGE_HITS: Array<{ title: string; description: string; path: string; keywords: string }> = [
  { title: '概览', description: '总览与最近活动', path: '/', keywords: 'overview dashboard 概览 总览' },
  { title: 'Agent 管理', description: 'Agent 产品与运行实例，含历史会话与工作空间', path: '/agents', keywords: 'agent agents 代理 管理 会话 session sessions 历史' },
  { title: '工作空间', description: '工作空间目录', path: '/workspaces', keywords: 'workspace workspaces 工作空间 目录' },
  { title: 'AI 产物', description: 'AI 生成与修改的文件', path: '/artifacts', keywords: 'artifact artifacts 产物 文件' },
  { title: '文件关联', description: '实体关联与证据', path: '/relations', keywords: 'relations 关联 证据' },
  { title: '空间分析', description: '存储占用分析', path: '/storage', keywords: 'storage 空间 分析 占用' },
  { title: '隔离区', description: '隔离的文件', path: '/quarantine', keywords: 'quarantine 隔离' },
  { title: '保护规则', description: '内置保护规则', path: '/protection', keywords: 'protection 保护 规则' },
  { title: '设置', description: '数据路径、适配器与备份', path: '/settings', keywords: 'settings 设置 偏好' },
];

function matches(text: string, needle: string): boolean {
  return text.toLowerCase().includes(needle);
}

function toSummary(session: SessionDetail): SessionSummary {
  const { messages: _messages, ...summary } = session;
  return summary;
}

function timeRangeStart(now: number, range: NonNullable<SessionListOptions['timeRange']>): number | null {
  switch (range) {
    case 'today': {
      const start = new Date(now);
      start.setHours(0, 0, 0, 0);
      return start.getTime();
    }
    case '7d':
      return now - 7 * 24 * 60 * 60 * 1000;
    case '30d':
      return now - 30 * 24 * 60 * 60 * 1000;
    case 'all':
    default:
      return null;
  }
}

function sessionMatchesTimeRange(iso: string, range: NonNullable<SessionListOptions['timeRange']> | undefined): boolean {
  if (!range || range === 'all') return true;
  const start = timeRangeStart(Date.now(), range);
  if (start === null) return true;
  const value = new Date(iso).getTime();
  return Number.isFinite(value) && value >= start;
}

function sortSessions(
  list: SessionSummary[],
  sort: SessionSort | undefined,
  workspaceNameOf: (workspaceId: string | null) => string,
): SessionSummary[] {
  const copy = [...list];
  switch (sort) {
    case 'started':
      return copy.sort((a, b) => b.startedAt.localeCompare(a.startedAt));
    case 'title':
      return copy.sort((a, b) => a.title.localeCompare(b.title, 'zh-CN'));
    case 'messages':
      return copy.sort((a, b) => b.messageCount - a.messageCount);
    case 'workspace':
      return copy.sort((a, b) => {
        const byWorkspace = workspaceNameOf(a.workspaceId).localeCompare(workspaceNameOf(b.workspaceId), 'zh-CN');
        return byWorkspace !== 0 ? byWorkspace : b.lastActivityAt.localeCompare(a.lastActivityAt);
      });
    case 'recent':
    default:
      return copy.sort((a, b) => b.lastActivityAt.localeCompare(a.lastActivityAt));
  }
}

/** Creates live data services bound to one backend transport. */
export function createLiveServices(backend: LiveBackend): LiveDataServices {
  let cache: EnvironmentSnapshot | null = null;
  let pending: Promise<EnvironmentSnapshot> | null = null;

  async function load(force = false): Promise<EnvironmentSnapshot> {
    if (!force && cache) return cache;
    if (!force && pending) return pending;
    pending = backend
      .scan(force)
      .then((snapshot) => {
        cache = snapshot;
        pending = null;
        useAgentLogos.getState().setLogos(snapshot.logos ?? {});
        return snapshot;
      })
      .catch((error) => {
        pending = null;
        throw error;
      });
    return pending;
  }

  function apply(snapshot: EnvironmentSnapshot): EnvironmentSnapshot {
    cache = snapshot;
    useAgentLogos.getState().setLogos(snapshot.logos ?? {});
    return snapshot;
  }

  function workspaceNameOf(snapshot: EnvironmentSnapshot, workspaceId: string | null): string {
    if (!workspaceId) return '未识别工作空间';
    return snapshot.workspaces.find((workspace) => workspace.id === workspaceId)?.name ?? '未识别工作空间';
  }

  function filterSessions(
    snapshot: EnvironmentSnapshot,
    details: SessionDetail[],
    options?: SessionListOptions,
  ): SessionSummary[] {
    const needle = options?.search?.trim().toLowerCase() ?? '';
    const workspacePaths = new Map(snapshot.workspaces.map((workspace) => [workspace.id, workspace.path]));
    const filtered = details.filter((session) => {
      if (options?.workspaceId !== undefined && session.workspaceId !== options.workspaceId) return false;
      if (options?.status && options.status !== 'all' && session.status !== options.status) return false;
      if (options?.favoriteOnly && !session.isFavorite) return false;
      if (options?.tag && !session.tags.includes(options.tag)) return false;
      if (!sessionMatchesTimeRange(session.lastActivityAt, options?.timeRange)) return false;
      if (!needle) return true;
      if (
        matches(session.title, needle) ||
        matches(session.id, needle) ||
        matches(session.sourceSessionId ?? '', needle) ||
        matches(session.sourceFormat, needle) ||
        matches(session.sourcePath ?? '', needle) ||
        matches(workspacePaths.get(session.workspaceId ?? '') ?? '', needle) ||
        session.tags.some((tag) => matches(tag, needle))
      ) {
        return true;
      }
      // Message content search is only possible when the adapter parsed content.
      if (session.contentSupport === 'supported') {
        return session.messages.some((message) => matches(message.excerpt, needle));
      }
      return false;
    });
    const summaries = filtered.map(toSummary);
    return sortSessions(summaries, options?.sort, (workspaceId) => workspaceNameOf(snapshot, workspaceId));
  }

  function requireSession(snapshot: EnvironmentSnapshot, sessionId: string): SessionDetail {
    const session = snapshot.sessions.find((item) => item.id === sessionId);
    if (!session) throw new Error(`会话不存在：${sessionId}`);
    return session;
  }

  const services: LiveDataServices = {
    kind: 'live',

    refresh: async () => {
      cache = null;
      await load(true);
    },

    sync: async () => {
      // The backend keeps its own snapshot cache (refreshed by background
      // monitoring); re-reading it picks up changes without a forced rescan.
      cache = null;
      await load(false);
    },

    agents: {
      async listAgents(query?: AgentQuery): Promise<Agent[]> {
        const snapshot = await load();
        const needle = query?.search?.trim().toLowerCase() ?? '';
        return snapshot.agents.filter((agent) => {
          if (query?.state && query.state !== 'all' && agent.activityState !== query.state) return false;
          if (!needle) return true;
          return (
            matches(agent.name, needle) ||
            matches(agent.vendor, needle) ||
            matches(agent.description, needle)
          );
        });
      },
      async getAgent(id: string): Promise<Agent | null> {
        const snapshot = await load();
        return snapshot.agents.find((agent) => agent.id === id) ?? null;
      },
      async deleteContent(input: AgentDeleteInput): Promise<void> {
        apply(await backend.agentDeleteContent(input));
      },
    },

    sessions: {
      async listAgentSessions(agentId: string, options?: SessionListOptions): Promise<SessionSummary[]> {
        const snapshot = await load();
        if (!snapshot.agents.some((agent) => agent.id === agentId)) return [];
        const details = snapshot.sessions.filter(
          (session) => session.attribution === 'attributed' && session.agentId === agentId,
        );
        return filterSessions(snapshot, details, options);
      },
      async listUnassignedSessions(options?: SessionListOptions): Promise<SessionSummary[]> {
        const snapshot = await load();
        const details = snapshot.sessions.filter(
          (session) => session.attribution === 'unassigned' && session.agentId === null,
        );
        return filterSessions(snapshot, details, options);
      },
      async getSession(id: string): Promise<SessionDetail | null> {
        const snapshot = await load();
        return snapshot.sessions.find((session) => session.id === id) ?? null;
      },
      getAttributionHistory(sessionId: string): Promise<SessionAttributionChange[]> {
        return backend.history(sessionId);
      },
      async setFavorite(sessionId: string, favorite: boolean): Promise<SessionSummary> {
        const snapshot = apply(await backend.setFavorite(sessionId, favorite));
        return toSummary(requireSession(snapshot, sessionId));
      },
      async setTags(sessionId: string, tags: string[]): Promise<SessionSummary> {
        const snapshot = apply(await backend.setTags(sessionId, tags));
        return toSummary(requireSession(snapshot, sessionId));
      },
      async assignToAgent(input: AssignSessionInput): Promise<SessionSummary> {
        const snapshot = apply(await backend.assign(input));
        return toSummary(requireSession(snapshot, input.sessionId));
      },
      async linkWorkspace(input: LinkWorkspaceInput): Promise<SessionSummary> {
        const snapshot = apply(await backend.linkWorkspace(input));
        return toSummary(requireSession(snapshot, input.sessionId));
      },
      async deleteSession(sessionId: string): Promise<void> {
        apply(await backend.deleteSession(sessionId));
      },
      async forgetSession(sessionId: string): Promise<void> {
        apply(await backend.forgetSession(sessionId));
      },
      async purgeSession(sessionId: string): Promise<void> {
        apply(await backend.purgeSession(sessionId));
      },
      async removeSession(input: SessionRemoveInput): Promise<void> {
        apply(await backend.removeSession(input));
      },
      listFileEvents(sessionId: string): Promise<FileEventInfo[]> {
        return backend.fileEvents(sessionId);
      },
    },

    workspaces: {
      async listWorkspaces(query?: WorkspaceQuery): Promise<Workspace[]> {
        const snapshot = await load();
        const needle = query?.search?.trim().toLowerCase() ?? '';
        return snapshot.workspaces
          .filter((workspace) => {
            if (query?.agentId && !workspace.agentIds.includes(query.agentId)) return false;
            if (!needle) return true;
            return matches(workspace.name, needle) || matches(workspace.path, needle);
          })
          .sort((a, b) => b.lastSeenAt.localeCompare(a.lastSeenAt));
      },
      async getWorkspace(id: string): Promise<Workspace | null> {
        const snapshot = await load();
        return snapshot.workspaces.find((workspace) => workspace.id === id) ?? null;
      },
    },

    artifacts: {
      async listArtifacts(query?: ArtifactQuery): Promise<Artifact[]> {
        const snapshot = await load();
        const needle = query?.search?.trim().toLowerCase() ?? '';
        return snapshot.artifacts.filter((artifact) => {
          if (query?.sessionId && artifact.sessionId !== query.sessionId) return false;
          if (query?.agentId && artifact.agentId !== query.agentId) return false;
          if (query?.workspaceId && artifact.workspaceId !== query.workspaceId) return false;
          if (!needle) return true;
          return matches(artifact.name, needle) || matches(artifact.path, needle);
        });
      },
      async getArtifact(id: string): Promise<Artifact | null> {
        const snapshot = await load();
        return snapshot.artifacts.find((artifact) => artifact.id === id) ?? null;
      },
      async quarantine(path: string): Promise<void> {
        apply(await backend.fileAction(path, 'quarantine'));
      },
      async purge(path: string): Promise<void> {
        apply(await backend.fileAction(path, 'purge'));
      },
    },

    relations: {
      async listRelations(query?: ListQuery): Promise<Relation[]> {
        const snapshot = await load();
        const needle = query?.search?.trim().toLowerCase() ?? '';
        if (!needle) return snapshot.relations;
        return snapshot.relations.filter(
          (relation) =>
            matches(relation.sourceLabel, needle) ||
            matches(relation.targetLabel, needle) ||
            relation.evidence.some((item) => matches(item, needle)),
        );
      },
    },

    storage: {
      async getSummary(): Promise<StorageSummary> {
        const snapshot = await load();
        const artifacts = snapshot.artifacts;
        const bucket = (key: string, label: string, items: Artifact[]): StorageBucket => ({
          key,
          label,
          sizeBytes: items.reduce((sum, artifact) => sum + artifact.sizeBytes, 0),
          itemCount: items.length,
        });
        const byWorkspace: StorageBucket[] = snapshot.workspaces
          .map((workspace) =>
            bucket(
              workspace.id,
              workspace.name,
              artifacts.filter((artifact) => artifact.workspaceId === workspace.id),
            ),
          )
          .filter((item) => item.itemCount > 0);
        const groupBy = (field: 'kind' | 'origin', labels: Record<string, string>): StorageBucket[] => {
          const keys = [...new Set(artifacts.map((artifact) => String(artifact[field])))];
          return keys
            .map((key) =>
              bucket(
                key,
                labels[key] ?? key,
                artifacts.filter((artifact) => String(artifact[field]) === key),
              ),
            )
            .filter((item) => item.itemCount > 0);
        };
        const KIND_LABEL: Record<string, string> = {
          document: '文档',
          image: '图片',
          code: '代码',
          data: '数据',
          archive: '压缩包',
          other: '其他',
        };
        const ORIGIN_LABEL: Record<string, string> = {
          ai_generated: 'AI 生成',
          ai_modified: 'AI 修改',
          ai_deleted: 'AI 删除',
          unknown: '未知',
        };
        return {
          totalArtifactBytes: artifacts.reduce((sum, artifact) => sum + artifact.sizeBytes, 0),
          artifactCount: artifacts.length,
          workspaceCount: snapshot.workspaces.length,
          byWorkspace,
          byKind: groupBy('kind', KIND_LABEL),
          byOrigin: groupBy('origin', ORIGIN_LABEL),
          largestArtifacts: [...artifacts].sort((a, b) => b.sizeBytes - a.sizeBytes).slice(0, 5),
        };
      },
    },

    dashboard: {
      async getSummary(): Promise<DashboardSummary> {
        const snapshot = await load();
        const today = new Date();
        today.setHours(0, 0, 0, 0);
        const todayStart = today.getTime();
        const todayActivityCount = snapshot.activity.filter(
          (event) => new Date(event.timestamp).getTime() >= todayStart,
        ).length;
        return {
          agentTotal: snapshot.agents.length,
          agentActive: snapshot.agents.filter((agent) => agent.instances.length > 0).length,
          sessionCount: snapshot.sessions.length,
          unassignedSessionCount: snapshot.sessions.filter((session) => session.attribution === 'unassigned').length,
          workspaceCount: snapshot.workspaces.length,
          artifactCount: snapshot.artifacts.length,
          artifactTotalBytes: snapshot.artifacts.reduce((sum, artifact) => sum + artifact.sizeBytes, 0),
          todayActivityCount,
          recentActivity: snapshot.activity.slice(0, 8),
        };
      },
    },

    activity: {
      async listRecent(limit = 8): Promise<ActivityEvent[]> {
        const snapshot = await load();
        return snapshot.activity.slice(0, limit);
      },
    },

    quarantine: {
      async listItems(): Promise<QuarantineItem[]> {
        const snapshot = await load();
        return snapshot.quarantine;
      },
      async restore(id: string): Promise<void> {
        apply(await backend.restoreQuarantine(id));
      },
      async purge(id: string): Promise<void> {
        apply(await backend.purgeQuarantine(id));
      },
      async restoreMany(ids: string[]): Promise<RestoreManyResult> {
        const result = await backend.restoreQuarantineMany(ids);
        apply(await backend.scan(false));
        return result;
      },
    },

    deletion: {
      async preview(request: DeletionRequest): Promise<DeletionPreview> {
        return backend.deletionPreview(request);
      },
      async execute(request: DeletionRequest): Promise<DeletionTask> {
        const task = await backend.deletionExecute(request);
        apply(await backend.scan(false));
        return task;
      },
      async retry(taskId: string): Promise<DeletionTask> {
        const task = await backend.deletionRetry(taskId);
        apply(await backend.scan(false));
        return task;
      },
      async listTasks(): Promise<DeletionTask[]> {
        return backend.deletionTasks();
      },
    },

    customAgents: {
      async list(): Promise<CustomAgentInfo[]> {
        return backend.customAgentsList();
      },
      async add(input: CustomAgentInput): Promise<CustomAgentInfo[]> {
        const list = await backend.customAgentAdd(input);
        apply(await backend.scan(false));
        return list;
      },
      async remove(id: string): Promise<CustomAgentInfo[]> {
        const list = await backend.customAgentRemove(id);
        apply(await backend.scan(false));
        return list;
      },
    },

    protection: {
      async listRules(): Promise<ProtectionRule[]> {
        const snapshot = await load();
        return snapshot.protectionRules;
      },
      async addRule(input: ProtectionRuleInput): Promise<void> {
        apply(await backend.protectionAddRule(input));
      },
      async setRuleEnabled(id: string, enabled: boolean): Promise<void> {
        apply(await backend.protectionSetRuleEnabled(id, enabled));
      },
      async deleteRule(id: string): Promise<void> {
        apply(await backend.protectionDeleteRule(id));
      },
    },

    adapters: {
      async listAdapters(): Promise<AdapterInfo[]> {
        const snapshot = await load();
        return snapshot.adapters;
      },
    },

    search: {
      async search(term: string): Promise<SearchHit[]> {
        const needle = term.trim().toLowerCase();
        if (!needle) return [];
        const snapshot = await load();
        const hits: SearchHit[] = [];
        const agentNames = new Map(snapshot.agents.map((agent) => [agent.id, agent.name]));
        const workspaceNames = new Map(snapshot.workspaces.map((workspace) => [workspace.id, workspace.name]));

        for (const agent of snapshot.agents) {
          if (matches(agent.name, needle) || matches(agent.vendor, needle) || matches(agent.description, needle)) {
            hits.push({
              id: `search-agent-${agent.id}`,
              category: 'agent',
              title: agent.name,
              subtitle: `Agent 产品 · ${agent.vendor} · ${agent.sessionCount} 个会话`,
              path: `/agents?selected=${agent.id}`,
            });
          }
        }

        for (const session of snapshot.sessions) {
          const messageMatch =
            session.contentSupport === 'supported' &&
            session.messages.some((message) => matches(message.excerpt, needle));
          if (!matches(session.title, needle) && !session.tags.some((tag) => matches(tag, needle)) && !messageMatch) {
            continue;
          }
          const agentName = session.agentId ? (agentNames.get(session.agentId) ?? '未知 Agent') : null;
          const workspaceName = session.workspaceId ? (workspaceNames.get(session.workspaceId) ?? '未知工作空间') : null;
          hits.push({
            id: `search-session-${session.id}`,
            category: 'session',
            title: session.title,
            subtitle: agentName
              ? `会话 · ${agentName} · ${workspaceName ?? '未识别工作空间'} · ${session.messageCount} 条消息`
              : `未归属会话 · 来源 ${session.sourceFormat} · ${session.messageCount} 条消息`,
            path: session.agentId
              ? `/agents?agent=${session.agentId}&selected=${session.id}`
              : `/agents?agent=unassigned&selected=${session.id}`,
            sessionId: session.id,
            agentName,
            workspaceName,
            timestamp: session.lastActivityAt,
          });
        }

        for (const workspace of snapshot.workspaces) {
          if (matches(workspace.name, needle) || matches(workspace.path, needle)) {
            hits.push({
              id: `search-workspace-${workspace.id}`,
              category: 'workspace',
              title: workspace.name,
              subtitle: `工作空间 · ${workspace.path} · ${workspace.sessionCount} 个会话`,
              path: `/workspaces?selected=${workspace.id}`,
            });
          }
        }

        for (const artifact of snapshot.artifacts) {
          if (matches(artifact.name, needle) || matches(artifact.path, needle)) {
            hits.push({
              id: `search-artifact-${artifact.id}`,
              category: 'artifact',
              title: artifact.name,
              subtitle: `AI 产物 · ${artifact.path}`,
              path: `/artifacts?selected=${artifact.id}`,
            });
          }
        }

        for (const page of PAGE_HITS) {
          if (matches(page.title, needle) || matches(page.description, needle) || matches(page.keywords, needle)) {
            hits.push({
              id: `search-page-${page.path}`,
              category: 'page',
              title: page.title,
              subtitle: `页面 · ${page.description}`,
              path: page.path,
            });
          }
        }

        // Agents first, then sessions, workspaces, artifacts, pages.
        const order: Record<SearchHit['category'], number> = { agent: 0, session: 1, workspace: 2, artifact: 3, page: 4 };
        hits.sort((a, b) => order[a.category] - order[b.category]);
        return hits.slice(0, 24);
      },
    },
  };

  return services;
}
