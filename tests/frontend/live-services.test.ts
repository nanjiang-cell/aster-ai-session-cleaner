/**
 * Tests for the live data services over a fake backend + fixture snapshot.
 * The fixture is a small hand-written snapshot (no demo dataset in the app).
 */
import { describe, expect, it } from 'vitest';

import { createLiveServices, type LiveBackend } from '@/services/live';
import type {
  Agent,
  AssignSessionInput,
  EnvironmentSnapshot,
  LinkWorkspaceInput,
  SessionAttributionChange,
  SessionDetail,
  Workspace,
} from '@/types';

const NOW = '2026-06-10T12:00:00.000Z';

function makeAgent(overrides: Partial<Agent> & { id: string; name: string }): Agent {
  return {
    vendor: 'TestVendor',
    iconKey: 'terminal',
    adapterId: overrides.id,
    executablePath: null,
    description: `${overrides.name} 测试产品`,
    instances: [],
    activityState: 'exited',
    stateReason: '未检测到运行中的进程',
    lastActivityAt: '2026-06-10T09:00:00.000Z',
    sessionCount: 0,
    workspaceCount: 0,
    artifactCount: 0,
    workspaceIds: [],
    ...overrides,
  };
}

function makeSession(overrides: Partial<SessionDetail> & { id: string; title: string }): SessionDetail {
  return {
    sourceSessionId: overrides.id,
    agentId: 'codex',
    instanceId: null,
    workspaceId: 'ws-order',
    sourceFormat: 'codex-rollout-jsonl',
    sourcePath: `C:\\fake\\sessions\\${overrides.id}.jsonl`,
    sourceStatus: 'available',
    sourceStatusReason: '',
    contentSupport: 'supported',
    lastMessagePreview: null,
    startedAt: '2026-06-10T08:00:00.000Z',
    lastActivityAt: '2026-06-10T08:05:00.000Z',
    messageCount: 2,
    tokenCount: 100,
    tags: [],
    isFavorite: false,
    status: 'active',
    attribution: 'attributed',
    attributionSource: 'adapter',
    attributionConfidence: 1,
    attributionEvidence: ['由 Codex 适配器只读解析'],
    workspaceSource: 'metadata',
    recognitionStatus: 'recognized',
    recognitionReason: '',
    messages: [],
    ...overrides,
  };
}

function makeWorkspace(overrides: Partial<Workspace> & { id: string; name: string }): Workspace {
  return {
    path: `C:\\work\\${overrides.name}`,
    pathAccessible: true,
    firstSeenAt: '2026-06-10T08:00:00.000Z',
    lastSeenAt: '2026-06-10T09:00:00.000Z',
    sessionCount: 0,
    artifactCount: 0,
    totalSizeBytes: 0,
    agentIds: [],
    ...overrides,
  };
}

function buildSnapshot(): EnvironmentSnapshot {
  const sessions: SessionDetail[] = [
    makeSession({
      id: 'codex:s1',
      title: '重构订单创建流程',
      workspaceId: 'ws-order',
      lastActivityAt: '2026-06-10T11:55:00.000Z',
      tags: ['重构', '后端'],
      isFavorite: true,
      messageCount: 12,
      tokenCount: 4200,
      messages: [
        {
          id: 'm1',
          sequence: 1,
          role: 'assistant',
          createdAt: '2026-06-10T11:55:00.000Z',
          excerpt: '已接入 mock 数据源并补齐测试',
          tokenCount: 120,
        },
      ],
      lastMessagePreview: '已接入 mock 数据源并补齐测试',
    }),
    makeSession({
      id: 'codex:s2',
      title: '为看板新增留存率图表',
      workspaceId: 'ws-board',
      lastActivityAt: '2026-06-09T10:00:00.000Z',
      status: 'ended',
      messageCount: 4,
    }),
    makeSession({
      id: 'codex:s3',
      title: '源文件缺失的历史会话',
      workspaceId: 'ws-order',
      sourceStatus: 'missing',
      sourceStatusReason: '来源文件不存在或已被移动',
      contentSupport: 'unavailable',
      messages: [],
      lastMessagePreview: null,
      lastActivityAt: '2026-06-01T08:00:00.000Z',
      status: 'ended',
    }),
    makeSession({
      id: 'workbuddy:w1',
      title: '生成 API 参考文档',
      sourceFormat: 'workbuddy-jsonl',
      sourceSessionId: 'w1',
      agentId: 'workbuddy',
      workspaceId: 'ws-docs',
      attributionEvidence: ['由 WorkBuddy 适配器只读解析'],
      lastActivityAt: '2026-06-10T07:00:00.000Z',
      status: 'idle',
      tags: ['文档'],
    }),
    makeSession({
      id: 'unassigned:u1',
      title: '来源不明的会话',
      sourceFormat: 'unknown-format',
      sourceSessionId: null,
      sourcePath: 'C:\\Inbox\\session-unknown.dat',
      agentId: null,
      workspaceId: null,
      attribution: 'unassigned',
      attributionSource: 'unknown',
      attributionConfidence: 0,
      attributionEvidence: ['来源文件缺少 Agent 标识'],
      workspaceSource: 'unknown',
      contentSupport: 'unsupported',
      recognitionStatus: 'unsupported_format',
      recognitionReason: '来源格式无法识别',
      status: 'unknown',
      messageCount: 1,
      messages: [
        {
          id: 'mu1',
          sequence: 1,
          role: 'user',
          createdAt: '2026-06-09T08:00:00.000Z',
          excerpt: '不应被内容搜索命中的片段',
          tokenCount: null,
        },
      ],
      lastActivityAt: '2026-06-09T08:00:00.000Z',
    }),
  ];

  const workspaces: Workspace[] = [
    makeWorkspace({
      id: 'ws-order',
      name: '订单服务',
      path: 'C:\\work\\order-service',
      sessionCount: 2,
      agentIds: ['codex'],
      lastSeenAt: '2026-06-10T11:55:00.000Z',
    }),
    makeWorkspace({
      id: 'ws-board',
      name: '数据看板',
      path: 'C:\\work\\board',
      sessionCount: 1,
      agentIds: ['codex'],
      lastSeenAt: '2026-06-09T10:00:00.000Z',
    }),
    makeWorkspace({
      id: 'ws-docs',
      name: '文档站点',
      path: 'C:\\work\\docs',
      sessionCount: 1,
      agentIds: ['workbuddy'],
      lastSeenAt: '2026-06-10T07:00:00.000Z',
    }),
  ];

  const agents: Agent[] = [
    makeAgent({
      id: 'codex',
      name: 'Codex',
      vendor: 'OpenAI',
      sessionCount: 3,
      workspaceCount: 2,
      workspaceIds: ['ws-order', 'ws-board'],
      instances: [
        {
          instanceId: 'codex-4242-1000',
          agentId: 'codex',
          pid: 4242,
          startedAt: '2026-06-10T09:00:00.000Z',
          endedAt: null,
          isForeground: true,
          executablePath: 'C:\\fake\\codex.exe',
          windowTitle: 'Codex',
          state: 'foreground',
          stateReason: '检测到正在前台运行的进程',
          lastActivityAt: '2026-06-10T09:00:00.000Z',
        },
      ],
      activityState: 'foreground',
      lastActivityAt: '2026-06-10T11:55:00.000Z',
    }),
    makeAgent({
      id: 'workbuddy',
      name: 'WorkBuddy',
      vendor: 'WorkBuddy',
      iconKey: 'batch',
      sessionCount: 1,
      workspaceCount: 1,
      workspaceIds: ['ws-docs'],
      lastActivityAt: '2026-06-10T07:00:00.000Z',
    }),
  ];

  return {
    scannedAt: NOW,
    agents,
    workspaces,
    sessions,
    artifacts: [],
    relations: [
      {
        id: 'rel-agent-codex:s1',
        sourceType: 'agent',
        sourceId: 'codex',
        sourceLabel: 'Codex',
        targetType: 'session',
        targetId: 'codex:s1',
        targetLabel: '重构订单创建流程',
        relationType: 'agent_session',
        confidence: 1,
        evidence: ['由 Codex 适配器只读解析'],
        createdAt: '2026-06-10T11:55:00.000Z',
      },
    ],
    activity: [
      {
        id: 'act-codex:s1',
        timestamp: '2026-06-10T11:55:00.000Z',
        type: 'session_updated',
        title: '会话更新：重构订单创建流程',
        description: 'Codex · 订单服务',
        agentId: 'codex',
        sessionId: 'codex:s1',
        workspaceId: 'ws-order',
        artifactId: null,
      },
    ],
    adapters: [
      {
        id: 'codex',
        name: 'Codex',
        description: '已检测到 Codex 数据目录',
        status: 'available',
        clientVersions: ['0.154.0'],
      },
    ],
    quarantine: [],
    protectionRules: [
      {
        id: 'rule-windows',
        name: 'Windows 系统目录',
        ruleType: 'path_prefix',
        pattern: 'C:\\Windows',
        enabled: true,
        priority: 10,
        description: '禁止触碰 Windows 系统目录',
        createdAt: NOW,
        updatedAt: NOW,
      },
    ],
  };
}

/** In-memory backend that mimics the Rust commands (snapshot + mutations). */
function createFakeBackend() {
  let snapshot = buildSnapshot();
  let scanCount = 0;
  let history: SessionAttributionChange[] = [];

  const backend: LiveBackend = {
    async scan(force?: boolean) {
      scanCount += 1;
      void force;
      return snapshot;
    },
    async setFavorite(sessionId, favorite) {
      snapshot.sessions = snapshot.sessions.map((session) =>
        session.id === sessionId ? { ...session, isFavorite: favorite } : session,
      );
      return snapshot;
    },
    async setTags(sessionId, tags) {
      snapshot.sessions = snapshot.sessions.map((session) =>
        session.id === sessionId ? { ...session, tags } : session,
      );
      return snapshot;
    },
    async assign(input: AssignSessionInput) {
      snapshot.sessions = snapshot.sessions.map((session) =>
        session.id === input.sessionId
          ? {
              ...session,
              agentId: input.agentId,
              attribution: 'attributed',
              attributionSource: 'manual',
              attributionConfidence: 1,
              attributionEvidence: [input.evidence],
              workspaceId: input.workspaceId ?? session.workspaceId,
              workspaceSource: input.workspaceId ? 'manual' : session.workspaceSource,
            }
          : session,
      );
      history = [
        ...history,
        {
          id: `hist-${history.length + 1}`,
          sessionId: input.sessionId,
          timestamp: NOW,
          actor: 'user',
          action: 'assigned',
          previousAgentId: null,
          newAgentId: input.agentId,
          previousWorkspaceId: null,
          newWorkspaceId: input.workspaceId ?? null,
          evidence: [input.evidence],
        },
      ];
      return snapshot;
    },
    async linkWorkspace(input: LinkWorkspaceInput) {
      snapshot.sessions = snapshot.sessions.map((session) =>
        session.id === input.sessionId
          ? { ...session, workspaceId: input.workspaceId, workspaceSource: 'manual' }
          : session,
      );
      history = [
        ...history,
        {
          id: `hist-${history.length + 1}`,
          sessionId: input.sessionId,
          timestamp: NOW,
          actor: 'user',
          action: 'workspace_linked',
          previousAgentId: null,
          newAgentId: null,
          previousWorkspaceId: null,
          newWorkspaceId: input.workspaceId,
          evidence: [input.evidence],
        },
      ];
      return snapshot;
    },
    async deleteSession(sessionId) {
      snapshot.sessions = snapshot.sessions.filter((session) => session.id !== sessionId);
      snapshot.quarantine = [
        ...snapshot.quarantine,
        {
          id: `q-${sessionId}`,
          originalPath: `C:\\fake\\${sessionId}.jsonl`,
          quarantinePath: `C:\\quarantine\\${sessionId}`,
          sizeBytes: 10,
          reason: '用户删除会话',
          state: 'quarantined',
          quarantinedAt: NOW,
          restoredAt: null,
        },
      ];
      return snapshot;
    },
    async forgetSession(sessionId) {
      snapshot.sessions = snapshot.sessions.filter((session) => session.id !== sessionId);
      return snapshot;
    },
    async purgeSession(sessionId) {
      snapshot.sessions = snapshot.sessions.filter((session) => session.id !== sessionId);
      return snapshot;
    },
    async removeSession(input) {
      snapshot.sessions = snapshot.sessions.filter((session) => session.id !== input.sessionId);
      return snapshot;
    },
    async agentDeleteContent(input) {
      snapshot.sessions = snapshot.sessions.filter((session) => session.agentId !== input.agentId);
      return snapshot;
    },
    async restoreQuarantine(id) {
      snapshot.quarantine = snapshot.quarantine.map((item) =>
        item.id === id ? { ...item, state: 'restored', restoredAt: NOW } : item,
      );
      return snapshot;
    },
    async restoreQuarantineMany(ids) {
      const restored: string[] = [];
      snapshot.quarantine = snapshot.quarantine.map((item) => {
        if (ids.includes(item.id) && item.state === 'quarantined') {
          restored.push(item.id);
          return { ...item, state: 'restored', restoredAt: NOW };
        }
        return item;
      });
      return { restored, conflicts: [], failed: [] };
    },
    async deletionPreview(request) {
      const sessions = snapshot.sessions.filter((session) =>
        request.targets.some((target) => target.kind === 'session' && target.id === session.id),
      );
      return {
        mode: request.mode,
        sessionCount: sessions.length,
        artifactCount: 0,
        workspaceCount: 0,
        fileCount: sessions.length,
        bytes: sessions.length * 10,
        readyCount: sessions.length,
        excludedCount: 0,
        items: sessions.map((session) => ({
          objectType: 'session' as const,
          objectId: session.id,
          label: session.title,
          agentId: session.agentId,
          agentName: null,
          workspaceId: session.workspaceId,
          workspaceName: null,
          path: session.sourcePath,
          mode: request.mode,
          state: 'ready',
          error: null,
          sizeBytes: 10,
          fileCount: 1,
        })),
        warnings: [],
      };
    },
    async deletionExecute(request) {
      const ids = request.targets.filter((target) => target.kind === 'session').map((target) => target.id);
      snapshot.sessions = snapshot.sessions.filter((session) => !ids.includes(session.id));
      return {
        id: 'del-test',
        kind: 'batch',
        mode: request.mode,
        status: 'completed',
        createdAt: NOW,
        finishedAt: NOW,
        total: ids.length,
        completed: ids.length,
        failed: 0,
        excluded: 0,
        bytes: ids.length * 10,
        message: null,
        items: [],
      };
    },
    async deletionRetry() {
      return {
        id: 'del-retry',
        kind: 'batch',
        mode: 'quarantine',
        status: 'completed',
        createdAt: NOW,
        finishedAt: NOW,
        total: 0,
        completed: 0,
        failed: 0,
        excluded: 0,
        bytes: 0,
        message: null,
        items: [],
      };
    },
    async deletionTasks() {
      return [];
    },
    async customAgentsList() {
      return [];
    },
    async customAgentAdd() {
      return [];
    },
    async customAgentRemove() {
      return [];
    },
    async purgeQuarantine(id) {
      snapshot.quarantine = snapshot.quarantine.map((item) =>
        item.id === id ? { ...item, state: 'purged' } : item,
      );
      return snapshot;
    },
    async fileAction(path, mode) {
      void path;
      void mode;
      return snapshot;
    },
    async history(sessionId) {
      return history.filter((entry) => entry.sessionId === sessionId);
    },
    async fileEvents(sessionId) {
      return [
        {
          id: 1,
          sessionId,
          agentId: 'codex',
          path: 'C:\\work\\order-service\\src\\order.ts',
          eventType: 'modified',
          occurredAt: NOW,
          evidence: ['后台监测发现文件修改'],
        },
      ];
    },
    async protectionAddRule(input) {
      snapshot.protectionRules = [
        ...snapshot.protectionRules,
        {
          id: `rule-custom-${snapshot.protectionRules.length + 1}`,
          name: input.name,
          ruleType: input.ruleType,
          pattern: input.pattern,
          enabled: true,
          priority: input.priority ?? 50,
          description: input.description ?? '',
          createdAt: NOW,
          updatedAt: NOW,
        },
      ];
      return snapshot;
    },
    async protectionSetRuleEnabled(id, enabled) {
      snapshot.protectionRules = snapshot.protectionRules.map((rule) =>
        rule.id === id ? { ...rule, enabled } : rule,
      );
      return snapshot;
    },
    async protectionDeleteRule(id) {
      snapshot.protectionRules = snapshot.protectionRules.filter((rule) => rule.id !== id);
      return snapshot;
    },
  };

  return { backend, scanCount: () => scanCount };
}

describe('legacy-codex scoping', () => {
  it('lists only the sessions of the requested agent (no cross-agent mix)', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    const codex = await services.sessions.listAgentSessions('codex');
    expect(codex.map((session) => session.id).sort()).toEqual(['codex:s1', 'codex:s2', 'codex:s3']);

    const workbuddy = await services.sessions.listAgentSessions('workbuddy');
    expect(workbuddy.map((session) => session.id)).toEqual(['workbuddy:w1']);

    expect(await services.sessions.listAgentSessions('missing-agent')).toEqual([]);
    expect('listSessions' in services.sessions).toBe(false);
  });

  it('keeps unassigned sessions out of every agent and never guesses', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    const unassigned = await services.sessions.listUnassignedSessions();
    expect(unassigned.map((session) => session.id)).toEqual(['unassigned:u1']);
    expect(unassigned[0]!.agentId).toBeNull();
    expect(unassigned[0]!.attribution).toBe('unassigned');
    expect(unassigned[0]!.attributionConfidence).toBe(0);

    for (const agent of await services.agents.listAgents()) {
      const list = await services.sessions.listAgentSessions(agent.id);
      expect(list.some((session) => session.id === 'unassigned:u1')).toBe(false);
    }
  });
});

describe('legacy-per-agent features', () => {
  it('supports search, filters, sorting inside one agent', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    const byTitle = await services.sessions.listAgentSessions('codex', { search: '留存率' });
    expect(byTitle.map((session) => session.id)).toEqual(['codex:s2']);

    const byMessage = await services.sessions.listAgentSessions('codex', { search: 'mock 数据源' });
    expect(byMessage.map((session) => session.id)).toEqual(['codex:s1']);

    const byWorkspacePath = await services.sessions.listAgentSessions('codex', { search: 'order-service' });
    expect(byWorkspacePath.every((session) => session.workspaceId === 'ws-order')).toBe(true);
    expect(byWorkspacePath.length).toBe(2);

    const favorites = await services.sessions.listAgentSessions('codex', { favoriteOnly: true });
    expect(favorites.map((session) => session.id)).toEqual(['codex:s1']);

    const tagged = await services.sessions.listAgentSessions('codex', { tag: '后端' });
    expect(tagged.map((session) => session.id)).toEqual(['codex:s1']);

    const ended = await services.sessions.listAgentSessions('codex', { status: 'ended' });
    expect(ended.map((session) => session.id).sort()).toEqual(['codex:s2', 'codex:s3']);

    const byMessages = await services.sessions.listAgentSessions('codex', { sort: 'messages' });
    expect(byMessages[0]!.id).toBe('codex:s1');

    const byWorkspace = await services.sessions.listAgentSessions('codex', { sort: 'workspace' });
    const workspaceNames = new Map((await services.workspaces.listWorkspaces()).map((w) => [w.id, w.name]));
    const order = byWorkspace.map((session) => workspaceNames.get(session.workspaceId ?? '') ?? '');
    expect(order).toEqual([...order].sort((a, b) => a.localeCompare(b, 'zh-CN')));
  });

  it('searches message content only when contentSupport is supported', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    // codex:s3 has contentSupport unavailable / no messages; codex:s1 has supported.
    const supported = await services.sessions.listAgentSessions('codex', { search: 'mock 数据源' });
    expect(supported.some((session) => session.id === 'codex:s1')).toBe(true);

    // Unassigned session u1 has contentSupport unsupported → its excerpt is not searchable.
    const unsupported = await services.sessions.listUnassignedSessions({ search: '不应被内容搜索命中' });
    expect(unsupported).toEqual([]);
  });

  it('persists favorite and tags through the backend', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    const toggled = await services.sessions.setFavorite('codex:s1', false);
    expect(toggled.isFavorite).toBe(false);
    const after = await services.sessions.listAgentSessions('codex', { favoriteOnly: true });
    expect(after).toEqual([]);

    const tagged = await services.sessions.setTags('codex:s2', ['新标签']);
    expect(tagged.tags).toEqual(['新标签']);
    const filtered = await services.sessions.listAgentSessions('codex', { tag: '新标签' });
    expect(filtered.map((session) => session.id)).toEqual(['codex:s2']);
  });

  it('assigns an unassigned session manually with evidence + history', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    const evidence = '用户确认：该会话属于 Codex';
    const updated = await services.sessions.assignToAgent({
      sessionId: 'unassigned:u1',
      agentId: 'codex',
      workspaceId: 'ws-order',
      evidence,
    });
    expect(updated.agentId).toBe('codex');
    expect(updated.attribution).toBe('attributed');
    expect(updated.attributionSource).toBe('manual');
    expect(updated.attributionEvidence).toEqual([evidence]);
    expect(updated.workspaceId).toBe('ws-order');
    expect(updated.workspaceSource).toBe('manual');

    const codex = await services.sessions.listAgentSessions('codex');
    expect(codex.some((session) => session.id === 'unassigned:u1')).toBe(true);
    expect(await services.sessions.listUnassignedSessions()).toEqual([]);

    const history = await services.sessions.getAttributionHistory('unassigned:u1');
    expect(history).toHaveLength(1);
    expect(history[0]!.actor).toBe('user');
    expect(history[0]!.newAgentId).toBe('codex');
    expect(history[0]!.evidence).toEqual([evidence]);
  });

  it('links a session to a workspace manually and records history', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    const updated = await services.sessions.linkWorkspace({
      sessionId: 'codex:s1',
      workspaceId: 'ws-docs',
      evidence: '用户确认：工作目录在文档站点',
    });
    expect(updated.workspaceId).toBe('ws-docs');
    expect(updated.workspaceSource).toBe('manual');

    const history = await services.sessions.getAttributionHistory('codex:s1');
    expect(history[0]!.action).toBe('workspace_linked');
    expect(history[0]!.newWorkspaceId).toBe('ws-docs');
  });
});

describe('legacy-global search and aggregates', () => {
  it('search hits keep agent and workspace ownership', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    const hits = await services.search.search('订单');
    const hit = hits.find((item) => item.category === 'session' && item.sessionId === 'codex:s1');
    expect(hit).toBeTruthy();
    expect(hit!.agentName).toBe('Codex');
    expect(hit!.workspaceName).toBe('订单服务');
    expect(hit!.timestamp).toBe('2026-06-10T11:55:00.000Z');
    expect(hit!.path).toContain('agent=codex');
    expect(hit!.path).toContain('selected=codex:s1');

    const session = await services.sessions.getSession('codex:s1');
    expect(session!.agentId).toBe('codex');
    expect(session!.workspaceId).toBe('ws-order');

    const unassignedHits = await services.search.search('来源不明');
    const unassignedHit = unassignedHits.find((item) => item.category === 'session');
    expect(unassignedHit!.agentName).toBeNull();
    expect(unassignedHit!.path).toContain('agent=unassigned');
    expect((await services.sessions.getSession('unassigned:u1'))!.agentId).toBeNull();

    expect(await services.search.search('   ')).toEqual([]);
  });

  it('derives dashboard counts from the snapshot', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    const summary = await services.dashboard.getSummary();
    expect(summary.agentTotal).toBe(2);
    expect(summary.agentActive).toBe(1);
    expect(summary.sessionCount).toBe(5);
    expect(summary.unassignedSessionCount).toBe(1);
    expect(summary.workspaceCount).toBe(3);
    expect(summary.artifactCount).toBe(0);
    expect(summary.recentActivity.length).toBe(1);
  });

  it('lists workspaces per agent and pass-through adapters/rules', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    const codexWorkspaces = await services.workspaces.listWorkspaces({ agentId: 'codex' });
    expect(codexWorkspaces.map((workspace) => workspace.id).sort()).toEqual(['ws-board', 'ws-order']);

    expect((await services.adapters.listAdapters())[0]!.name).toBe('Codex');
    expect((await services.protection.listRules())[0]!.id).toBe('rule-windows');
    expect(await services.quarantine.listItems()).toEqual([]);
    expect(await services.agents.getAgent('codex')).toBeTruthy();
  });

  it('deleteSession removes the session from the snapshot and adds it to quarantine', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    await services.sessions.deleteSession('codex:s2');
    const list = await services.sessions.listAgentSessions('codex');
    expect(list.some((session) => session.id === 'codex:s2')).toBe(false);
    const quarantine = await services.quarantine.listItems();
    expect(quarantine.some((item) => item.id === 'q-codex:s2' && item.state === 'quarantined')).toBe(true);
  });
  it('adds, toggles and deletes protection rules through the backend', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    await services.protection.addRule({
      name: '重要资料',
      ruleType: 'path_prefix',
      pattern: 'D:\\资料',
      priority: 60,
      description: '不要删除',
    });
    let rules = await services.protection.listRules();
    const added = rules.find((rule) => rule.name === '重要资料');
    expect(added).toBeTruthy();
    expect(added!.enabled).toBe(true);

    await services.protection.setRuleEnabled(added!.id, false);
    rules = await services.protection.listRules();
    expect(rules.find((rule) => rule.id === added!.id)!.enabled).toBe(false);

    await services.protection.deleteRule(added!.id);
    rules = await services.protection.listRules();
    expect(rules.some((rule) => rule.id === added!.id)).toBe(false);
    expect(rules.some((rule) => rule.id === 'rule-windows')).toBe(true);
  });

  it('lists file activity events of a session', async () => {
    const { backend } = createFakeBackend();
    const services = createLiveServices(backend);

    const events = await services.sessions.listFileEvents('codex:s1');
    expect(events).toHaveLength(1);
    expect(events[0]!.eventType).toBe('modified');
    expect(events[0]!.path).toContain('order.ts');
  });

  it('caches the snapshot until refresh forces a rescan', async () => {
    const { backend, scanCount } = createFakeBackend();
    const services = createLiveServices(backend);

    await services.agents.listAgents();
    await services.sessions.listAgentSessions('codex');
    expect(scanCount()).toBe(1);

    await services.refresh();
    expect(scanCount()).toBe(2);
  });
});
