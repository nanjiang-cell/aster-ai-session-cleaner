import { useEffect, useMemo, useRef, useState } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';
import { FileStack, FolderOpen, Info, MoreHorizontal, Plus, RefreshCw, Trash2 } from 'lucide-react';

import { useDataServices } from '@/app/providers/data-provider';
import { useAsync } from '@/hooks/use-async';
import { PageContainer, PageHeader } from '@/components/common/page';
import { EmptyState, ErrorState, LoadingState } from '@/components/common/states';
import { AgentStateBadge, AGENT_STATE_PRESENTATION } from '@/components/common/agent-state-badge';
import { AgentIcon } from '@/components/common/agent-icon';
import { Button } from '@/components/ui/button';
import { ContextMenu, isContextMenuKey, useContextMenu, type ContextMenuItem } from '@/components/common/context-menu';
import { Modal } from '@/components/common/modal';
import { Input } from '@/components/ui/input';
import { useDataRevision } from '@/stores/data-revision';
import { UNASSIGNED_AGENT_KEY, useSessionStore } from '@/stores/session-store';
import { AgentSessionsView } from '@/features/sessions/AgentSessionsView';
import { UnassignedSessions } from '@/features/sessions/UnassignedSessions';
import { AgentDeleteDialog } from './AgentDeleteDialog';
import { openPath } from '@/services/tauri';
import { cn } from '@/utils/cn';
import { formatDateTime, formatNumber, formatRelativeTime } from '@/utils/format';
import type { Agent } from '@/types';

/**
 * Agent management page — the main entry for session management.
 *
 * Top: selectable Agent cards (icon, name, state, session/workspace counts).
 * Bottom: the selected agent's own sessions, grouped by workspace. Selecting a
 * card only updates state — it never opens a side panel, drawer or dialog.
 * Details open in a centered modal from the card's "⋯" menu.
 */
export function AgentsPage() {
  const services = useDataServices();
  const location = useLocation();
  const navigate = useNavigate();
  const revision = useDataRevision((state) => state.revision);
  const bump = useDataRevision((state) => state.bump);
  const { data, loading, error, reload } = useAsync(() => services.agents.listAgents(), [services, revision]);
  const unassignedCount = 0;
  void unassignedCount;

  const [rescanning, setRescanning] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [detailAgent, setDetailAgent] = useState<Agent | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [form, setForm] = useState({ name: '', vendor: '', exe: '', dir: '', icon: '' });
  const [formError, setFormError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<{ agent: Agent; sessions: Awaited<ReturnType<typeof services.sessions.listAgentSessions>> } | null>(null);
  const { menu, open, openFromMouse, openFromKeyboard, close } = useContextMenu();
  const searchInputRef = useRef<HTMLInputElement>(null);
  const navRef = useRef<HTMLDivElement>(null);

  // Mouse wheel scrolls the horizontal agent nav sideways — but only while the
  // nav actually overflows; otherwise the page keeps its normal vertical scroll.
  useEffect(() => {
    const el = navRef.current;
    if (!el) return;
    const onWheel = (event: WheelEvent) => {
      if (el.scrollWidth <= el.clientWidth + 1) return;
      if (Math.abs(event.deltaY) <= Math.abs(event.deltaX)) return;
      event.preventDefault();
      el.scrollLeft += event.deltaY;
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, []);

  const selectedAgentId = useSessionStore((state) => state.selectedAgentId);
  const selectAgent = useSessionStore((state) => state.selectAgent);
  const selectSession = useSessionStore((state) => state.selectSession);

  const showNotice = (message: string) => {
    setNotice(message);
    window.setTimeout(() => setNotice((current) => (current === message ? null : current)), 2600);
  };

  // URL → store (deep links: /agents?agent=<id|unassigned>&selected=<sessionId>)
  useEffect(() => {
    const params = new URLSearchParams(location.search);
    const agentParam = params.get('agent');
    const selectedParam = params.get('selected');
    const state = useSessionStore.getState();
    if (agentParam && agentParam !== state.selectedAgentId) state.selectAgent(agentParam);
    if (selectedParam) state.selectSession(selectedParam);
  }, [location.search]);

  const agents = useMemo(() => data ?? [], [data]);
  const activeAgent = useMemo(() => {
    if (!selectedAgentId || selectedAgentId === UNASSIGNED_AGENT_KEY) return undefined;
    return agents.find((agent) => agent.id === selectedAgentId);
  }, [agents, selectedAgentId]);

  // Default selection: first agent (most recent activity), unless unassigned is chosen.
  useEffect(() => {
    if (loading || agents.length === 0) return;
    if (selectedAgentId === null) {
      selectAgent(agents[0]?.id ?? null);
    } else if (selectedAgentId !== UNASSIGNED_AGENT_KEY && !agents.some((agent) => agent.id === selectedAgentId)) {
      selectAgent(agents[0]?.id ?? null);
    }
  }, [agents, loading, selectedAgentId, selectAgent]);

  const chooseAgent = (agentId: string) => {
    if (selectedAgentId !== agentId) {
      selectAgent(agentId);
      selectSession(null);
    }
    navigate(`/agents?agent=${encodeURIComponent(agentId)}`, { replace: true });
  };

  const rescan = async () => {
    if (rescanning) return;
    setRescanning(true);
    try {
      await services.refresh();
      showNotice('已重新扫描本机客户端数据');
    } catch (reason) {
      showNotice(`扫描失败：${reason instanceof Error ? reason.message : String(reason)}`);
    } finally {
      setRescanning(false);
    }
  };

  const openSourceLocation = async (agent: Agent) => {
    if (!agent.executablePath) {
      showNotice('该 Agent 来源位置未知');
      return;
    }
    try {
      await openPath(agent.executablePath);
      showNotice('已在资源管理器中定位来源位置');
    } catch (reason) {
      showNotice(`无法打开来源位置：${reason instanceof Error ? reason.message : String(reason)}`);
    }
  };

  const viewWorkspaces = (agent: Agent) => {
    const first = agent.workspaceIds[0];
    navigate(first ? `/workspaces?selected=${encodeURIComponent(first)}` : '/workspaces');
  };

  const submitCustom = async () => {
    setSaving(true);
    setFormError(null);
    try {
      await services.customAgents.add({
        name: form.name,
        vendor: form.vendor || undefined,
        executablePath: form.exe || undefined,
        dataDir: form.dir || undefined,
        iconPath: form.icon || undefined,
      });
      bump();
      setAddOpen(false);
      setForm({ name: '', vendor: '', exe: '', dir: '', icon: '' });
      showNotice('已登记自定义 AI（未修改任何客户端文件）');
    } catch (reason) {
      setFormError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setSaving(false);
    }
  };

  const removeCustom = async (agent: Agent) => {
    try {
      await services.customAgents.remove(agent.id.slice('custom:'.length));
      if (selectedAgentId === agent.id) selectAgent(agents[0]?.id ?? null);
      bump();
      showNotice('已移除自定义 AI 登记（未删除任何文件）');
    } catch (reason) {
      showNotice(`移除失败：${reason instanceof Error ? reason.message : String(reason)}`);
    }
  };

  const openAgentDelete = async (agent: Agent) => {
    try {
      const sessions = await services.sessions.listAgentSessions(agent.id);
      setDeleteTarget({ agent, sessions });
    } catch (reason) {
      showNotice(`无法读取该 Agent 的会话：${reason instanceof Error ? reason.message : String(reason)}`);
    }
  };

  const agentMenu = (agent: Agent): ContextMenuItem[] => [
    { key: 'detail', label: '查看 Agent 详情', icon: Info, onSelect: () => setDetailAgent(agent) },
    {
      key: 'source',
      label: '打开 Agent 来源位置',
      icon: FolderOpen,
      disabled: !agent.executablePath,
      hint: '该 Agent 来源位置未知',
      onSelect: () => void openSourceLocation(agent),
    },
    {
      key: 'workspaces',
      label: '查看工作空间',
      icon: FolderOpen,
      disabled: agent.workspaceCount === 0,
      hint: '该 Agent 暂无已识别的工作空间',
      onSelect: () => viewWorkspaces(agent),
    },
    { key: 'files', label: '查看关联文件', icon: FileStack, onSelect: () => navigate('/artifacts') },
    { key: 'refresh', label: '刷新扫描', icon: RefreshCw, disabled: rescanning, onSelect: () => void rescan() },
    ...(agent.id.startsWith('custom:')
      ? [
          {
            key: 'remove-custom',
            label: '移除登记（不删除任何文件）',
            icon: Trash2,
            danger: true,
            separatorBefore: true,
            onSelect: () => void removeCustom(agent),
          },
        ]
      : [
          {
            key: 'delete',
            label: '删除内容……',
            icon: Trash2,
            danger: true,
            separatorBefore: true,
            onSelect: () => void openAgentDelete(agent),
          },
        ]),
  ];

  const openCardMenu = (agent: Agent, event: React.MouseEvent<HTMLButtonElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    open(agentMenu(agent), Math.max(8, rect.right - 248), rect.bottom + 6);
  };

  return (
    <PageContainer width="wide">
      <PageHeader
        title="Agent 管理"
        description="以 Agent 为入口管理历史会话与工作空间。单击卡片选中 Agent，下方只展示该 Agent 自己的会话；会话与产物均来自本机客户端文件的只读扫描。"
        actions={
          <div className="flex items-center gap-2">
            <Button variant="outline" size="sm" onClick={() => { setFormError(null); setAddOpen(true); }}>
              <Plus className="size-3.5" aria-hidden />
              添加其他 AI
            </Button>
            <Button variant="outline" size="sm" onClick={() => void rescan()} disabled={rescanning}>
              <RefreshCw className={rescanning ? 'size-3.5 animate-spin' : 'size-3.5'} aria-hidden />
              {rescanning ? '正在扫描…' : '重新扫描'}
            </Button>
          </div>
        }
      />

      {loading ? (
        <LoadingState />
      ) : error ? (
        <ErrorState message={error} onRetry={reload} />
      ) : !data ? (
        <EmptyState title="暂无 Agent 数据" />
      ) : (
        <>
          {/* Top horizontal Agent navigation (single source of agent switching) */}
          <div
            ref={navRef}
            className="agent-nav-scroll -mx-1 flex items-stretch gap-2 overflow-x-auto px-1 pb-2"
            role="tablist"
            aria-label="Agent 导航"
          >
            {agents.map((agent) => {
              const selected = selectedAgentId === agent.id;
              const state = AGENT_STATE_PRESENTATION[agent.activityState];
              return (
                <div
                  key={agent.id}
                  role="tab"
                  aria-selected={selected}
                  onContextMenu={(event) => openFromMouse(agentMenu(agent), event)}
                  className={cn(
                    'group relative flex w-[216px] shrink-0 items-stretch rounded-xl border transition-colors',
                    selected
                      ? 'border-primary/45 bg-primary/[0.045]'
                      : 'border-border bg-card hover:bg-accent/40',
                  )}
                >
                  <button
                    type="button"
                    onClick={() => chooseAgent(agent.id)}
                    onKeyDown={(event) => {
                      if (isContextMenuKey(event)) {
                        event.preventDefault();
                        openFromKeyboard(agentMenu(agent), event.currentTarget);
                      }
                    }}
                    title="单击选中该 Agent；右键或 ⋯ 打开菜单"
                    className="flex min-w-0 flex-1 items-center gap-2.5 rounded-xl py-2.5 pl-3 pr-9 text-left"
                  >
                    <AgentIcon iconKey={agent.iconKey} agentId={agent.id} className="size-8" />
                    <span className="min-w-0 flex-1">
                      <span className="flex min-w-0 items-center gap-1.5">
                        <span className="truncate text-[13px] font-semibold leading-5">{agent.name}</span>
                        <span className="inline-flex shrink-0 items-center gap-1 text-[11px] leading-4 text-muted-foreground">
                          <span className={cn('size-1.5 rounded-full', state.dotClass)} aria-hidden />
                          {state.label}
                        </span>
                      </span>
                      <span className="mt-1 flex items-center gap-2 text-[11px] leading-4 text-muted-foreground tabular">
                        <span>{formatNumber(agent.sessionCount)} 会话</span>
                        <span className="text-border">·</span>
                        <span>{formatNumber(agent.workspaceCount)} 工作空间</span>
                      </span>
                    </span>
                  </button>
                  <button
                    type="button"
                    aria-label={`${agent.name} 的更多操作`}
                    aria-haspopup="menu"
                    title="更多操作（右键同一菜单）"
                    onClick={(event) => openCardMenu(agent, event)}
                    className="absolute right-1.5 top-1.5 rounded-md p-1 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
                  >
                    <MoreHorizontal className="size-4" aria-hidden />
                  </button>
                </div>
              );
            })}

          </div>

          {/* Selected agent: compact stats + sessions */}
          {selectedAgentId === UNASSIGNED_AGENT_KEY ? (
            <div className="flex min-w-0 flex-col gap-4">
              <p className="text-[12px] text-muted-foreground">无法确认归属的会话统一放在这里，不会被归入任何 Agent。</p>
              <UnassignedSessions searchInputRef={searchInputRef} />
            </div>
          ) : activeAgent ? (
            <div className="flex min-w-0 flex-col gap-4">
              <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                <AgentIcon iconKey={activeAgent.iconKey} agentId={activeAgent.id} />
                <div className="min-w-0">
                  <p className="flex items-center gap-2 text-[14px] font-semibold leading-5">
                    {activeAgent.name}
                    <AgentStateBadge state={activeAgent.activityState} />
                  </p>
                  <p className="mt-0.5 text-[11.5px] leading-4 text-muted-foreground tabular">
                    <span className="font-medium text-foreground">{formatNumber(activeAgent.sessionCount)}</span> 历史会话
                    <span className="mx-1.5 text-border">·</span>
                    <span className="font-medium text-foreground">{formatNumber(activeAgent.workspaceCount)}</span> 工作空间
                    <span className="mx-1.5 text-border">·</span>
                    <span className="font-medium text-foreground">{formatNumber(activeAgent.instances.length)}</span> 运行实例
                    {activeAgent.lastActivityAt ? (
                      <>
                        <span className="mx-1.5 text-border">·</span>最近活动 {formatRelativeTime(activeAgent.lastActivityAt)}
                      </>
                    ) : null}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => setDetailAgent(activeAgent)}
                  className="ml-auto rounded-lg px-2.5 py-1 text-[12px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
                >
                  查看详情
                </button>
              </div>
              <AgentSessionsView agent={activeAgent} searchInputRef={searchInputRef} />
            </div>
          ) : (
            <EmptyState title="请选择一个 Agent" description="从上方卡片中选择 Agent，查看它自己的会话。" />
          )}
        </>
      )}

      <ContextMenu menu={menu} onClose={close} />

      {detailAgent ? (
        <Modal title="Agent 详情" onClose={() => setDetailAgent(null)} width={520}>
          <div className="flex flex-col gap-3.5 text-[12.5px]">
            <div className="flex items-center gap-3">
              <AgentIcon iconKey={detailAgent.iconKey} agentId={detailAgent.id} size="lg" />
              <div className="min-w-0">
                <p className="flex items-center gap-2 text-[14px] font-semibold">
                  {detailAgent.name}
                  <AgentStateBadge state={detailAgent.activityState} />
                </p>
                <p className="mt-0.5 text-[12px] text-muted-foreground">{detailAgent.vendor}</p>
              </div>
            </div>
            <p className="leading-relaxed text-muted-foreground">{detailAgent.description}</p>
            <p className="text-[12px] text-muted-foreground">状态说明：{detailAgent.stateReason}</p>
            <dl className="grid grid-cols-[92px_1fr] gap-x-3 gap-y-1.5">
              <dt className="text-muted-foreground">历史会话</dt>
              <dd className="tabular">{formatNumber(detailAgent.sessionCount)}</dd>
              <dt className="text-muted-foreground">工作空间</dt>
              <dd className="tabular">{formatNumber(detailAgent.workspaceCount)}</dd>
              <dt className="text-muted-foreground">运行实例</dt>
              <dd className="tabular">{formatNumber(detailAgent.instances.length)}</dd>
              <dt className="text-muted-foreground">最近活动</dt>
              <dd>{detailAgent.lastActivityAt ? formatDateTime(detailAgent.lastActivityAt) : '未知'}</dd>
              <dt className="text-muted-foreground">来源位置</dt>
              <dd className="break-all font-mono text-[11.5px]">{detailAgent.executablePath ?? '未知'}</dd>
              <dt className="text-muted-foreground">适配器</dt>
              <dd>{detailAgent.adapterId ?? '无'}</dd>
            </dl>
            {detailAgent.instances.length > 0 ? (
              <div>
                <p className="mb-1 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">运行实例</p>
                <ul className="flex flex-col gap-1">
                  {detailAgent.instances.map((instance) => (
                    <li key={instance.instanceId} className="rounded-lg border border-border px-2.5 py-1.5">
                      <p className="flex items-center gap-2 text-[12px] font-medium">
                        <span className="tabular">PID {instance.pid ?? '—'}</span>
                        <AgentStateBadge state={instance.state} />
                      </p>
                      <p className="mt-0.5 break-all font-mono text-[10.5px] text-muted-foreground">{instance.executablePath ?? '路径未知'}</p>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
          </div>
        </Modal>
      ) : null}

      {addOpen ? (
        <Modal
          title="添加其他 AI（自定义登记）"
          onClose={() => {
            if (!saving) {
              setAddOpen(false);
              setFormError(null);
            }
          }}
          width={500}
        >
          <form
            onSubmit={(event) => {
              event.preventDefault();
              void submitCustom();
            }}
            className="flex flex-col gap-3 text-[12.5px]"
          >
            <p className="text-[11.5px] leading-relaxed text-muted-foreground">
              内置适配器识别不到的客户端可在此登记：名称、程序路径（用于运行状态与图标）、数据目录与图标（可选）。登记不会修改或删除任何客户端文件；填写数据目录后，Aster 会只读解析该目录下的会话记录文件（.jsonl / .json / .txt / .md / .log 等），识别到的会话、消息摘要与产出文件会计入该 Agent。
            </p>
            <dl className="grid grid-cols-[84px_1fr] items-center gap-x-3 gap-y-2">
              <dt className="text-muted-foreground">名称 *</dt>
              <dd><Input value={form.name} onChange={(event) => setForm({ ...form, name: event.target.value })} placeholder="例如 Cursor / 通义灵码" /></dd>
              <dt className="text-muted-foreground">厂商</dt>
              <dd><Input value={form.vendor} onChange={(event) => setForm({ ...form, vendor: event.target.value })} placeholder="可选" /></dd>
              <dt className="text-muted-foreground">程序路径</dt>
              <dd><Input value={form.exe} onChange={(event) => setForm({ ...form, exe: event.target.value })} placeholder="C:\...\Client.exe（用于运行状态与图标）" /></dd>
              <dt className="text-muted-foreground">数据目录</dt>
              <dd><Input value={form.dir} onChange={(event) => setForm({ ...form, dir: event.target.value })} placeholder="可选，例如 C:\Users\你\AppData\Roaming\Client" /></dd>
              <dt className="text-muted-foreground">图标文件</dt>
              <dd><Input value={form.icon} onChange={(event) => setForm({ ...form, icon: event.target.value })} placeholder="可选，.ico 或 .png（留空则取程序自身图标）" /></dd>
            </dl>
            {formError ? <p className="text-[12px] text-destructive">{formError}</p> : null}
            <div className="flex justify-end gap-2 pt-1">
              <Button type="button" variant="outline" size="sm" onClick={() => { setAddOpen(false); setFormError(null); }} disabled={saving}>
                取消
              </Button>
              <Button type="submit" size="sm" disabled={saving || !form.name.trim() || (!form.exe.trim() && !form.dir.trim())}>
                {saving ? '保存中…' : '登记'}
              </Button>
            </div>
          </form>
        </Modal>
      ) : null}

      {deleteTarget ? (
        <AgentDeleteDialog
          agent={deleteTarget.agent}
          sessions={deleteTarget.sessions}
          onClose={() => setDeleteTarget(null)}
        />
      ) : null}

      {notice ? (
        <div role="status" className="fixed bottom-6 right-6 z-50 rounded-lg border border-border bg-popover px-4 py-2.5 text-[12.5px] text-popover-foreground shadow-xl">
          {notice}
        </div>
      ) : null}
    </PageContainer>
  );
}
