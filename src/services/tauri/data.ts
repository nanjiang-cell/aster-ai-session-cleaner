/**
 * Tauri transport for the live data services.
 *
 * Every call goes through `invokeCommand`, so backend failures surface as
 * `IpcError` with a stable code. The backend scans the local environment
 * read-only and persists favorite / tags / manual attribution in Aster's own
 * SQLite database.
 */

import type {
  DeletionPreview,
  DeletionTask,
  CustomAgentInfo,
  EnvironmentSnapshot,
  FileEventInfo,
  RestoreManyResult,
  AssignSessionInput,
  LinkWorkspaceInput,
} from '@/types';
import type { ProtectionRuleInput } from '@/services/contracts';
import { createLiveServices, type LiveBackend } from '@/services/live';
import { invokeCommand } from './ipc';

const tauriBackend: LiveBackend = {
  scan: (force) => invokeCommand<EnvironmentSnapshot>('scan_environment', { force: force ?? false }),
  setFavorite: (sessionId, favorite) =>
    invokeCommand<EnvironmentSnapshot>('session_set_favorite', { sessionId, favorite }),
  setTags: (sessionId, tags) =>
    invokeCommand<EnvironmentSnapshot>('session_set_tags', { sessionId, tags }),
  assign: (input: AssignSessionInput) =>
    invokeCommand<EnvironmentSnapshot>('session_assign_to_agent', { request: input }),
  linkWorkspace: (input: LinkWorkspaceInput) =>
    invokeCommand<EnvironmentSnapshot>('session_link_workspace', { request: input }),
  deleteSession: (sessionId) =>
    invokeCommand<EnvironmentSnapshot>('session_delete', { sessionId }),
  forgetSession: (sessionId) =>
    invokeCommand<EnvironmentSnapshot>('session_forget', { sessionId }),
  purgeSession: (sessionId) =>
    invokeCommand<EnvironmentSnapshot>('session_purge', { sessionId }),
  removeSession: (input) =>
    invokeCommand<EnvironmentSnapshot>('session_remove', {
      sessionId: input.sessionId,
      sessionMode: input.sessionMode,
      artifactMode: input.artifactMode,
      artifactIds: input.artifactIds,
    }),
  agentDeleteContent: (input) =>
    invokeCommand<EnvironmentSnapshot>('agent_delete_content', { agentId: input.agentId, scope: input.scope, sessionMode: input.sessionMode }),
  restoreQuarantine: (id) => invokeCommand<EnvironmentSnapshot>('quarantine_restore', { id }),
  restoreQuarantineMany: (ids) => invokeCommand<RestoreManyResult>('quarantine_restore_many', { ids }),
  deletionPreview: (request) => invokeCommand<DeletionPreview>('deletion_preview', { request }),
  deletionExecute: (request) => invokeCommand<DeletionTask>('deletion_execute', { request }),
  deletionRetry: (taskId) => invokeCommand<DeletionTask>('deletion_retry', { taskId }),
  deletionTasks: () => invokeCommand<DeletionTask[]>('deletion_tasks'),
  customAgentsList: () => invokeCommand<CustomAgentInfo[]>('custom_agents_list'),
  customAgentAdd: (input) => invokeCommand<CustomAgentInfo[]>('custom_agent_add', { input }),
  customAgentRemove: (id) => invokeCommand<CustomAgentInfo[]>('custom_agent_remove', { id }),
  purgeQuarantine: (id) => invokeCommand<EnvironmentSnapshot>('quarantine_purge', { id }),
  fileAction: (path, mode) => invokeCommand<EnvironmentSnapshot>('file_action', { path, mode }),
  history: (sessionId) =>
    invokeCommand('session_attribution_history', { sessionId }),
  fileEvents: (sessionId) => invokeCommand<FileEventInfo[]>('session_file_events', { sessionId }),
  protectionAddRule: (input: ProtectionRuleInput) =>
    invokeCommand<EnvironmentSnapshot>('protection_add_rule', {
      name: input.name,
      ruleType: input.ruleType,
      pattern: input.pattern,
      priority: input.priority ?? null,
      description: input.description ?? null,
    }),
  protectionSetRuleEnabled: (id, enabled) =>
    invokeCommand<EnvironmentSnapshot>('protection_set_rule_enabled', { id, enabled }),
  protectionDeleteRule: (id) => invokeCommand<EnvironmentSnapshot>('protection_delete_rule', { id }),
};

/** Live data services wired to the Rust backend (the only provider in the app). */
export const liveDataServices = createLiveServices(tauriBackend);
