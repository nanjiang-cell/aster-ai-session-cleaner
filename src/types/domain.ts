/**
 * Domain data contracts shared by the UI and every data service.
 *
 * Product hierarchy (see docs/ARCHITECTURE.md):
 *   Agent 产品 (Agent) → 运行实例 (AgentInstance) → 工作空间 (Workspace)
 *   → 会话 (Session) → 会话消息 (MessagePreview) 及关联文件 (Artifact)
 *
 * A session always belongs to at most one agent (`agentId`); sessions whose
 * agent cannot be determined have `agentId === null` and
 * `attribution === 'unassigned'`. They are shown in a separate area and are
 * never guessed into an agent.
 *
 * P1 ships with a demo data provider implementing these interfaces. A future
 * real backend will implement the same interfaces, so pages never need to be
 * rewritten when real data replaces demo data.
 */

/** Activity state of an AI agent. Mirrors `AgentActivityState` in Rust. */
export type AgentActivityState =
  | 'foreground'
  | 'background'
  | 'file_active'
  | 'suspected_working'
  | 'idle_candidate'
  | 'exited'
  | 'unknown';

/** Visual category of an agent client, selects the client icon. */
export type AgentIconKey = 'code' | 'chat' | 'terminal' | 'batch' | 'generic';

/** How strongly a file is attributed to AI activity. */
export type ArtifactOrigin = 'ai_generated' | 'ai_modified' | 'ai_deleted' | 'unknown';

/** Lifecycle state of a quarantined file record. */
export type QuarantineState = 'quarantined' | 'restored' | 'purged';

/** File category used for grouping in the artifact views. */
export type ArtifactKind = 'document' | 'image' | 'code' | 'data' | 'archive' | 'other';

/** Session lifecycle state. */
export type SessionStatus = 'active' | 'idle' | 'ended' | 'unknown';

/** Whether a session is attributed to an agent. */
export type SessionAttribution = 'attributed' | 'unassigned';

/** How an attribution (session → agent) was established. */
export type AttributionSource = 'adapter' | 'manual' | 'unknown';

/** How a workspace link (session → workspace) was established. */
export type WorkspaceLinkSource = 'metadata' | 'manual' | 'unknown';

/** Result of trying to recognise the source of a session file. */
export type SessionRecognitionStatus = 'recognized' | 'ambiguous' | 'unsupported_format' | 'unrecognized';

/** Availability of the session source file. */
export type SessionSourceStatus = 'available' | 'missing' | 'unreadable' | 'unsupported' | 'unknown';

/** Whether the client adapter can parse message content for this session. */
export type SessionContentSupport = 'supported' | 'unsupported' | 'unavailable';

/** Time window filter for session lists. */
export type SessionTimeRange = 'all' | 'today' | '7d' | '30d';

/** Sort order for session lists. */
export type SessionSort = 'recent' | 'started' | 'title' | 'messages' | 'workspace';

/** Input for manually linking a session to a workspace. */
export interface LinkWorkspaceInput {
  sessionId: string;
  workspaceId: string;
  evidence: string;
}

/** Kind of entity that can participate in a relation. */
export type EntityType = 'agent' | 'session' | 'workspace' | 'artifact' | 'process' | 'file_event';

/** Relation types between entities. */
export type RelationType =
  | 'agent_session'
  | 'session_workspace'
  | 'session_artifact'
  | 'agent_artifact'
  | 'workspace_artifact'
  | 'agent_workspace'
  | 'file_event_artifact';

/**
 * One running (or ended) instance of an agent product.
 *
 * A PID is never a permanent identifier: the instance is identified by its
 * internal `instanceId` and correlated by `(pid, startedAt)`.
 */
export interface AgentInstance {
  instanceId: string;
  /** Agent product this instance belongs to. */
  agentId: string;
  pid: number;
  startedAt: string;
  endedAt: string | null;
  isForeground: boolean;
  executablePath: string | null;
  windowTitle: string | null;
  state: AgentActivityState;
  /** Reason behind the current state; shown in the detail panel. */
  stateReason: string;
  lastActivityAt: string | null;
}

/**
 * An AI agent product. One product can have several running instances
 * (`instances`); historical sessions stay attached to the product even after
 * every instance has exited.
 */
export interface Agent {
  id: string;
  name: string;
  vendor: string;
  /** Client icon category, rendered as a client icon in the list. */
  iconKey: AgentIconKey;
  adapterId: string | null;
  executablePath: string | null;
  description: string;
  instances: AgentInstance[];
  /** Aggregated activity state across instances. */
  activityState: AgentActivityState;
  stateReason: string;
  lastActivityAt: string | null;
  sessionCount: number;
  workspaceCount: number;
  artifactCount: number;
  /** Distinct workspace ids linked through this agent's sessions. */
  workspaceIds: string[];
}

/** One message preview inside a session. */
export interface MessagePreview {
  id: string;
  sequence: number;
  role: 'user' | 'assistant' | 'system' | 'tool' | 'document';
  createdAt: string;
  excerpt: string;
  tokenCount: number | null;
}

/** A session summary row. */
export interface SessionSummary {
  id: string;
  /**
   * Stable client-side session id (e.g. from the client's session metadata).
   * Used with `sourceFormat` to de-duplicate sessions; never a PID.
   */
  sourceSessionId: string | null;
  /** Owning agent product; `null` when the session is unassigned. */
  agentId: string | null;
  /** Run instance that produced the session, when known. */
  instanceId: string | null;
  /** Linked workspace, when known or manually assigned. */
  workspaceId: string | null;
  title: string;
  sourceFormat: string;
  sourcePath: string | null;
  /** Availability of the source file (missing / unreadable / unsupported …). */
  sourceStatus: SessionSourceStatus;
  sourceStatusReason: string;
  /** Whether message content can be parsed for this source format. */
  contentSupport: SessionContentSupport;
  /** Excerpt of the last message; `null` when content is not available. */
  lastMessagePreview: string | null;
  startedAt: string;
  lastActivityAt: string;
  messageCount: number;
  tokenCount: number | null;
  tags: string[];
  isFavorite: boolean;
  status: SessionStatus;
  attribution: SessionAttribution;
  attributionSource: AttributionSource;
  /** 0.0–1.0 confidence of the session → agent attribution. */
  attributionConfidence: number;
  /** Evidence explaining the session → agent attribution. */
  attributionEvidence: string[];
  workspaceSource: WorkspaceLinkSource;
  recognitionStatus: SessionRecognitionStatus;
  recognitionReason: string;
}

/** A session with message previews. */
export interface SessionDetail extends SessionSummary {
  messages: MessagePreview[];
}

/** One entry in the attribution change history of a session. */
export interface SessionAttributionChange {
  id: string;
  sessionId: string;
  timestamp: string;
  actor: 'system' | 'user';
  action: 'assigned' | 'reassigned' | 'unassigned' | 'workspace_linked' | 'workspace_unlinked';
  previousAgentId: string | null;
  newAgentId: string | null;
  previousWorkspaceId: string | null;
  newWorkspaceId: string | null;
  evidence: string[];
}

/** A workspace directory. */
export interface Workspace {
  id: string;
  name: string;
  path: string;
  /** Whether the path is currently accessible on disk. */
  pathAccessible: boolean;
  firstSeenAt: string;
  lastSeenAt: string;
  sessionCount: number;
  artifactCount: number;
  totalSizeBytes: number;
  agentIds: string[];
}

/** An AI artifact (file generated or modified by an agent). */
export interface Artifact {
  id: string;
  name: string;
  path: string;
  kind: ArtifactKind;
  workspaceId: string | null;
  sessionId: string | null;
  agentId: string | null;
  sizeBytes: number;
  createdAt: string;
  modifiedAt: string;
  origin: ArtifactOrigin;
  confidence: number;
  evidence: string[];
}

/** A relation between two entities with evidence and confidence. */
export interface Relation {
  id: string;
  sourceType: EntityType;
  sourceId: string;
  sourceLabel: string;
  targetType: EntityType;
  targetId: string;
  targetLabel: string;
  relationType: RelationType;
  confidence: number;
  evidence: string[];
  createdAt: string;
}

/** A timeline activity entry. */
export interface ActivityEvent {
  id: string;
  timestamp: string;
  type: 'agent_started' | 'agent_state_changed' | 'session_updated' | 'artifact_created' | 'artifact_modified' | 'workspace_added';
  title: string;
  description: string;
  agentId: string | null;
  sessionId: string | null;
  workspaceId: string | null;
  artifactId: string | null;
}

/** Aggregate counts shown on the overview page. */
export interface DashboardSummary {
  agentTotal: number;
  agentActive: number;
  sessionCount: number;
  unassignedSessionCount: number;
  workspaceCount: number;
  artifactCount: number;
  artifactTotalBytes: number;
  todayActivityCount: number;
  recentActivity: ActivityEvent[];
}

/** One slice of storage statistics. */
export interface StorageBucket {
  key: string;
  label: string;
  sizeBytes: number;
  itemCount: number;
}

/** Storage analysis summary. */
export interface StorageSummary {
  totalArtifactBytes: number;
  artifactCount: number;
  workspaceCount: number;
  byWorkspace: StorageBucket[];
  byKind: StorageBucket[];
  byOrigin: StorageBucket[];
  largestArtifacts: Artifact[];
}

/** A quarantine record. P1 always returns an empty list. */
export interface QuarantineItem {
  id: string;
  originalPath: string;
  quarantinePath: string;
  sizeBytes: number;
  reason: string;
  state: QuarantineState;
  quarantinedAt: string;
  restoredAt: string | null;
}

/** A protection rule. P1 is read-only. */
export interface ProtectionRule {
  id: string;
  name: string;
  ruleType: 'path_prefix' | 'extension' | 'glob' | 'workspace';
  pattern: string;
  enabled: boolean;
  priority: number;
  description: string;
  createdAt: string;
  updatedAt: string;
}

/** An adapter descriptor shown in settings. */
export interface AdapterInfo {
  id: string;
  name: string;
  description: string;
  status: 'available' | 'planned' | 'disabled';
  clientVersions: string[];
}

/** A global search hit. */
export interface SearchHit {
  id: string;
  category: 'agent' | 'session' | 'workspace' | 'artifact' | 'page';
  title: string;
  subtitle: string;
  /** Route path to navigate to when the hit is opened. */
  path: string;
  /** For session hits: the session id (original session, never re-assigned by search). */
  sessionId?: string;
  /** For session hits: owning agent name, or `null` when unassigned. */
  agentName?: string | null;
  /** For session hits: linked workspace name, when known. */
  workspaceName?: string | null;
  /** For session hits: last activity timestamp (ISO-8601), when known. */
  timestamp?: string;
}

/** Standard list query options. */
export interface ListQuery {
  search?: string;
}

/** Agent list query. */
export interface AgentQuery extends ListQuery {
  state?: AgentActivityState | 'all';
}

/** Workspace list query. */
export interface WorkspaceQuery extends ListQuery {
  /** Only workspaces linked to this agent product (through its sessions). */
  agentId?: string;
}

/** Artifact list query. */
export interface ArtifactQuery extends ListQuery {
  sessionId?: string;
  agentId?: string;
  workspaceId?: string;
}

/** Session list options used inside one agent scope or the unassigned area. */
export interface SessionListOptions extends ListQuery {
  workspaceId?: string;
  status?: SessionStatus | 'all';
  favoriteOnly?: boolean;
  tag?: string;
  timeRange?: SessionTimeRange;
  sort?: SessionSort;
}

/** Scope selection for "删除 Agent 内容". Selected fresh on every dialog open. */
export type AgentDeleteScope = 'sessions' | 'files' | 'both';
/** How sessions are handled by a delete operation. */
export type SessionDeleteMode = 'index' | 'quarantine' | 'purge';
/** How session artifacts are handled by a session delete. */
export type ArtifactDeleteMode = 'keep' | 'quarantine' | 'purge';
/** Input for unified session deletion (index + client data + artifacts). */
export interface SessionRemoveInput {
  sessionId: string;
  sessionMode: SessionDeleteMode;
  artifactMode: ArtifactDeleteMode;
  /** IDs of the session artifacts the user checked for deletion (others are kept). */
  artifactIds: string[];
}
/** Input for the agent content delete dialog. */
export interface AgentDeleteInput {
  agentId: string;
  scope: AgentDeleteScope;
  sessionMode: SessionDeleteMode;
}
/** Input for manually attributing a session to an agent. */
export interface AssignSessionInput {  sessionId: string;
  agentId: string;
  /** Optional workspace to link at the same time; `null`/omitted = leave unlinked. */
  workspaceId?: string | null;
  /** Required human-readable evidence for the manual link. */
  evidence: string;
}

/** Stable identifier for the data source currently in use. */
export type DataSourceKind = 'demo' | 'live';

/**
 * Complete snapshot of the local environment as produced by the Rust scanner
 * (live index + persisted user overrides). There is no demo dataset in the app.
 */
export interface EnvironmentSnapshot {
  scannedAt: string;
  agents: Agent[];
  workspaces: Workspace[];
  sessions: SessionDetail[];
  artifacts: Artifact[];
  relations: Relation[];
  activity: ActivityEvent[];
  adapters: AdapterInfo[];
  protectionRules: ProtectionRule[];
  /** Files currently in Aster's quarantine (moved here by "delete session"). */
  quarantine: QuarantineItem[];
  /** Agent product logos extracted from the clients' own executables. */
  logos?: Record<string, string>;
}

/* ------------------------------------------------------------------ */
/* Unified deletion engine (preview / execute / history / batch restore) */
/* ------------------------------------------------------------------ */

export type DeletionTargetKind = 'session' | 'artifact' | 'workspace' | 'agent';
export type DeletionMode = 'quarantine' | 'purge';

export interface DeletionTarget {
  kind: DeletionTargetKind;
  id: string;
  agentId?: string | null;
}

export interface DeletionRequest {
  targets: DeletionTarget[];
  includeArtifacts: boolean;
  mode: DeletionMode;
}

export interface DeletionItem {
  objectType: DeletionTargetKind;
  objectId: string;
  label: string;
  agentId: string | null;
  agentName: string | null;
  workspaceId: string | null;
  workspaceName: string | null;
  path: string | null;
  mode: string;
  /** ready | excluded (preview) · pending | done | failed | excluded | cancelled (task) */
  state: string;
  error: string | null;
  sizeBytes: number;
  fileCount: number;
}

export interface DeletionPreview {
  mode: string;
  sessionCount: number;
  artifactCount: number;
  workspaceCount: number;
  fileCount: number;
  bytes: number;
  readyCount: number;
  excludedCount: number;
  items: DeletionItem[];
  warnings: string[];
}

export interface DeletionTask {
  id: string;
  kind: string;
  mode: string;
  /** running | completed | partially_completed | failed */
  status: string;
  createdAt: string;
  finishedAt: string | null;
  total: number;
  completed: number;
  failed: number;
  excluded: number;
  bytes: number;
  message: string | null;
  items: DeletionItem[];
}

export interface RestoreConflict {
  id: string;
  reason: string;
}

export interface RestoreManyResult {
  restored: string[];
  conflicts: RestoreConflict[];
  failed: RestoreConflict[];
}
/* User-registered custom AI clients (fallback for unadapted clients). */
export interface CustomAgentInfo {
  id: string;
  name: string;
  vendor: string;
  executablePath: string | null;
  dataDir: string | null;
  iconPath: string | null;
  createdAt: string;
}

export interface CustomAgentInput {
  name: string;
  vendor?: string | null;
  executablePath?: string | null;
  dataDir?: string | null;
  iconPath?: string | null;
}