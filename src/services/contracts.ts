/**
 * Data service contracts.
 *
 * Every page depends on these interfaces, never on a concrete data source.
 * The app wires the live implementation (Rust backend scanning the local
 * environment read-only); tests can inject a custom provider.
 *
 * Session listing is deliberately scoped: there is NO cross-agent mixed list
 * API. Sessions are read per agent (`listAgentSessions`) or from the separate
 * unassigned area (`listUnassignedSessions`). Cross-agent lookup happens only
 * through `SearchService`, whose hits keep the original agent/workspace.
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
  SessionRemoveInput,
  Artifact,
  ArtifactQuery,
  AssignSessionInput,
  DashboardSummary,
  FileEventInfo,
  ListQuery,
  LinkWorkspaceInput,
  ProtectionRule,
  QuarantineItem,
  RestoreManyResult,
  Relation,
  SearchHit,
  SessionAttributionChange,
  SessionDetail,
  SessionListOptions,
  SessionSummary,
  StorageSummary,
  Workspace,
  WorkspaceQuery,
} from '@/types';

export interface AgentService {
  listAgents(query?: AgentQuery): Promise<Agent[]>;
  getAgent(id: string): Promise<Agent | null>;
  /** Batch delete of an agent's content (agent itself and client are kept). */
  deleteContent(input: AgentDeleteInput): Promise<void>;
}

export interface SessionService {
  /** Sessions attributed to one agent product. Never returns other agents' sessions. */
  listAgentSessions(agentId: string, options?: SessionListOptions): Promise<SessionSummary[]>;
  /** Sessions whose owning agent could not be determined. Never guessed into an agent. */
  listUnassignedSessions(options?: SessionListOptions): Promise<SessionSummary[]>;
  getSession(id: string): Promise<SessionDetail | null>;
  /** Attribution change history of a session (evidence + who changed it). */
  getAttributionHistory(sessionId: string): Promise<SessionAttributionChange[]>;
  setFavorite(sessionId: string, favorite: boolean): Promise<SessionSummary>;
  setTags(sessionId: string, tags: string[]): Promise<SessionSummary>;
  /** Manually attributes an unassigned session to an agent and records evidence/history. */
  assignToAgent(input: AssignSessionInput): Promise<SessionSummary>;
  /** Manually links a session to an existing workspace and records evidence/history. */
  linkWorkspace(input: LinkWorkspaceInput): Promise<SessionSummary>;
  /**
   * "Deletes" a session by moving its source file(s) into Aster's quarantine
   * folder (recoverable; nothing is permanently deleted). The session disappears
   * from the live snapshot and appears in the quarantine list.
   */
  deleteSession(sessionId: string): Promise<void>;
  /**
   * Removes a session from Aster's own index only — the client's source files
   * are left untouched. The session disappears from the snapshot; a later
   * rescan discovers it again.
   */
  forgetSession(sessionId: string): Promise<void>;
  /** Permanently deletes the session's client-side source files (irreversible). */
  purgeSession(sessionId: string): Promise<void>;
  /** Unified delete: index / client data (keep|quarantine|purge) + artifacts (keep|quarantine|purge). */
  removeSession(input: SessionRemoveInput): Promise<void>;
  /** Recorded file activity (`file_events`) of one session, newest first. */
  listFileEvents(sessionId: string): Promise<FileEventInfo[]>;
}

export interface WorkspaceService {
  listWorkspaces(query?: WorkspaceQuery): Promise<Workspace[]>;
  getWorkspace(id: string): Promise<Workspace | null>;
}

export interface ArtifactService {
  listArtifacts(query?: ArtifactQuery): Promise<Artifact[]>;
  getArtifact(id: string): Promise<Artifact | null>;
  /** Moves the file into Aster's quarantine (protection & in-use checks apply). */
  quarantine(path: string): Promise<void>;
  /** Permanently deletes the file (protection & in-use checks apply). */
  purge(path: string): Promise<void>;
}

export interface RelationService {
  listRelations(query?: ListQuery): Promise<Relation[]>;
}

export interface StorageService {
  getSummary(): Promise<StorageSummary>;
}

export interface DashboardService {
  getSummary(): Promise<DashboardSummary>;
}

export interface ActivityService {
  listRecent(limit?: number): Promise<ActivityEvent[]>;
}

export interface QuarantineService {
  listItems(): Promise<QuarantineItem[]>;
  /** Moves quarantined files back to their original locations. */
  restore(id: string): Promise<void>;
  /** Permanently deletes the quarantined files. */
  purge(id: string): Promise<void>;
  /** Batch restore; conflicting targets are skipped and reported, never overwritten. */
  restoreMany(ids: string[]): Promise<RestoreManyResult>;
}

/** User-registered custom AI clients (fallback for unadapted clients). */
export interface CustomAgentsService {
  list(): Promise<CustomAgentInfo[]>;
  add(input: CustomAgentInput): Promise<CustomAgentInfo[]>;
  remove(id: string): Promise<CustomAgentInfo[]>;
}

/** Unified deletion engine shared by single, batch and agent-level deletion. */
export interface DeletionService {
  /** Real preview computed by the backend from live data. */
  preview(request: DeletionRequest): Promise<DeletionPreview>;
  /** Executes item by item; each result is recorded in the task. */
  execute(request: DeletionRequest): Promise<DeletionTask>;
  /** Retries only the failed items of a task. */
  retry(taskId: string): Promise<DeletionTask>;
  /** Deletion history (latest tasks with items). */
  listTasks(): Promise<DeletionTask[]>;
}

export interface ProtectionRuleInput {
  name: string;
  ruleType: ProtectionRule['ruleType'];
  pattern: string;
  priority?: number;
  description?: string;
}

export interface ProtectionService {
  listRules(): Promise<ProtectionRule[]>;
  /** Adds a custom protection rule; enforced by every later file operation. */
  addRule(input: ProtectionRuleInput): Promise<void>;
  /** Enables or disables one rule. */
  setRuleEnabled(id: string, enabled: boolean): Promise<void>;
  /** Deletes a rule. */
  deleteRule(id: string): Promise<void>;
}

export interface AdapterService {
  listAdapters(): Promise<AdapterInfo[]>;
}

export interface SearchService {
  search(term: string): Promise<SearchHit[]>;
}

/** Bundle of all data services handed to the React tree. */
export interface DataServices {
  kind: 'demo' | 'live';
  /** Forces a rescan of the local environment (live provider). */
  refresh: () => Promise<void>;
  /** Re-reads the backend's latest cached snapshot without forcing a new scan. */
  sync: () => Promise<void>;
  agents: AgentService;
  sessions: SessionService;
  workspaces: WorkspaceService;
  artifacts: ArtifactService;
  relations: RelationService;
  storage: StorageService;
  dashboard: DashboardService;
  activity: ActivityService;
  quarantine: QuarantineService;
  deletion: DeletionService;
  customAgents: CustomAgentsService;
  protection: ProtectionService;
  adapters: AdapterService;
  search: SearchService;
}
