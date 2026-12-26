import { useEffect, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { FolderOpen, Star, X } from 'lucide-react';

import { useDataServices } from '@/app/providers/data-provider';
import { useAsync } from '@/hooks/use-async';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { ErrorState, LoadingState } from '@/components/common/states';
import { useSessionStore } from '@/stores/session-store';
import { useDataRevision } from '@/stores/data-revision';
import { openPath } from '@/services/tauri';
import { cn } from '@/utils/cn';
import { formatBytes, formatDateTime, formatNumber, formatPercent } from '@/utils/format';
import type { ArtifactKind, ArtifactOrigin } from '@/types';
import { SessionMessagePreview } from './SessionMessagePreview';
import { SessionRelationPanel } from './SessionRelationPanel';
import {
  ATTRIBUTION_SOURCE_LABEL,
  CONTENT_SUPPORT_LABEL,
  DetailField,
  HISTORY_ACTION_LABEL,
  RECOGNITION_LABEL,
  SOURCE_STATUS_HINT,
  SOURCE_STATUS_LABEL,
  SESSION_STATUS_LABEL,
  WORKSPACE_SOURCE_LABEL,
  SessionStatusBadge,
} from './session-badges';

const ORIGIN_LABEL: Record<ArtifactOrigin, string> = {
  ai_generated: 'AI 生成',
  ai_modified: 'AI 修改',
  ai_deleted: 'AI 删除',
  unknown: '未知',
};

const ORIGIN_VARIANT: Record<ArtifactOrigin, 'success' | 'info' | 'destructive' | 'muted'> = {
  ai_generated: 'success',
  ai_modified: 'info',
  ai_deleted: 'destructive',
  unknown: 'muted',
};

const KIND_LABEL: Record<ArtifactKind, string> = {
  document: '文档',
  image: '图片',
  code: '代码',
  data: '数据',
  archive: '压缩包',
  other: '其他',
};

const FILE_EVENT_LABEL: Record<string, string> = {
  modified: '文件修改',
  quarantined: '移入隔离区',
  purged: '永久删除',
};

const selectClass =
  'h-8 w-full rounded-md border border-input bg-background px-2 text-[12px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';

/**
 * Detail panel for one session (selected in the session store).
 * Sections: basic info, source/content availability, attribution & manual
 * linking, related info (instance / workspace / evidence / relations),
 * message preview, related files, attribution history.
 */
export function SessionDetailPanel() {
  const services = useDataServices();
  const navigate = useNavigate();
  const selectedId = useSessionStore((state) => state.selectedSessionId);
  const showNotice = useSessionStore((state) => state.showNotice);
  const revision = useDataRevision((state) => state.revision);
  const bump = useDataRevision((state) => state.bump);

  const { data: session, loading, error } = useAsync(
    () => (selectedId ? services.sessions.getSession(selectedId) : Promise.resolve(null)),
    [services, selectedId, revision],
  );
  const { data: agents } = useAsync(() => services.agents.listAgents(), [services, revision]);
  const { data: workspaces } = useAsync(() => services.workspaces.listWorkspaces(), [services, revision]);
  const { data: history } = useAsync(
    () => (selectedId ? services.sessions.getAttributionHistory(selectedId) : Promise.resolve([])),
    [services, selectedId, revision],
  );
  const { data: artifacts } = useAsync(
    () => (selectedId ? services.artifacts.listArtifacts({ sessionId: selectedId }) : Promise.resolve([])),
    [services, selectedId, revision],
  );
  const { data: allRelations } = useAsync(() => services.relations.listRelations(), [services, revision]);
  const { data: fileEvents } = useAsync(
    () => (selectedId ? services.sessions.listFileEvents(selectedId) : Promise.resolve([])),
    [services, selectedId, revision],
  );

  const [tagInput, setTagInput] = useState('');
  const [linkAgentId, setLinkAgentId] = useState('');
  const [linkWorkspaceId, setLinkWorkspaceId] = useState('');
  const [linkEvidence, setLinkEvidence] = useState('');
  const [linkError, setLinkError] = useState<string | null>(null);
  const [linkBusy, setLinkBusy] = useState(false);
  const [wsLinkWorkspaceId, setWsLinkWorkspaceId] = useState('');
  const [wsLinkEvidence, setWsLinkEvidence] = useState('');
  const [wsLinkError, setWsLinkError] = useState<string | null>(null);
  const [wsLinkBusy, setWsLinkBusy] = useState(false);

  useEffect(() => {
    setTagInput('');
    setLinkAgentId('');
    setLinkWorkspaceId('');
    setLinkEvidence('');
    setLinkError(null);
    setLinkBusy(false);
    setWsLinkWorkspaceId('');
    setWsLinkEvidence('');
    setWsLinkError(null);
    setWsLinkBusy(false);
  }, [selectedId]);

  if (!selectedId) {
    return <p className="text-xs text-muted-foreground">从列表中选择一个会话查看详情。</p>;
  }
  if (loading) return <LoadingState />;
  if (error) return <ErrorState message={error} />;
  if (!session) {
    return <p className="text-xs text-muted-foreground">未找到该会话。</p>;
  }

  const agentName = session.agentId
    ? ((agents ?? []).find((agent) => agent.id === session.agentId)?.name ?? session.agentId)
    : null;
  const workspace = session.workspaceId
    ? ((workspaces ?? []).find((item) => item.id === session.workspaceId) ?? null)
    : null;
  const agentById = new Map((agents ?? []).map((agent) => [agent.id, agent.name]));
  const workspaceById = new Map((workspaces ?? []).map((item) => [item.id, item.name]));
  const relations = (allRelations ?? []).filter(
    (relation) =>
      (relation.sourceType === 'session' && relation.sourceId === session.id) ||
      (relation.targetType === 'session' && relation.targetId === session.id),
  );

  const toggleFavorite = async () => {
    await services.sessions.setFavorite(session.id, !session.isFavorite);
    showNotice(session.isFavorite ? '已取消收藏' : '已收藏');
    bump();
  };

  const reveal = async (path: string) => {
    try {
      await openPath(path);
      showNotice('已在资源管理器中打开');
    } catch (reason) {
      showNotice(`无法打开：${reason instanceof Error ? reason.message : String(reason)}`);
    }
  };

  const addTag = async () => {
    const value = tagInput.trim();
    if (!value) return;
    await services.sessions.setTags(session.id, [...session.tags, value]);
    setTagInput('');
    showNotice('已添加标签（仅修改 Aster 本地索引）');
    bump();
  };

  const removeTag = async (tag: string) => {
    await services.sessions.setTags(
      session.id,
      session.tags.filter((item) => item !== tag),
    );
    showNotice('已移除标签');
    bump();
  };

  const submitManualAgentLink = async () => {
    setLinkError(null);
    if (!linkAgentId) {
      setLinkError('请选择要关联的 Agent');
      return;
    }
    if (!linkEvidence.trim()) {
      setLinkError('请填写关联依据（必填）');
      return;
    }
    setLinkBusy(true);
    try {
      await services.sessions.assignToAgent({
        sessionId: session.id,
        agentId: linkAgentId,
        workspaceId: linkWorkspaceId || null,
        evidence: linkEvidence.trim(),
      });
      showNotice('已手动关联到 Agent，并记录关联依据');
      setLinkAgentId('');
      setLinkWorkspaceId('');
      setLinkEvidence('');
      bump();
    } catch (reason) {
      setLinkError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setLinkBusy(false);
    }
  };

  const submitWorkspaceLink = async () => {
    setWsLinkError(null);
    if (!wsLinkWorkspaceId) {
      setWsLinkError('请选择要关联的工作空间');
      return;
    }
    if (!wsLinkEvidence.trim()) {
      setWsLinkError('请填写关联依据（必填）');
      return;
    }
    setWsLinkBusy(true);
    try {
      await services.sessions.linkWorkspace({
        sessionId: session.id,
        workspaceId: wsLinkWorkspaceId,
        evidence: wsLinkEvidence.trim(),
      });
      showNotice('已关联工作空间，并记录修改历史');
      setWsLinkWorkspaceId('');
      setWsLinkEvidence('');
      bump();
    } catch (reason) {
      setWsLinkError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setWsLinkBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-4">
      {/* Title + favorite */}
      <div>
        <div className="flex items-start justify-between gap-2">
          <p className="min-w-0 flex-1 break-words text-[15px] font-semibold leading-6">{session.title}</p>
          <button
            type="button"
            onClick={() => void toggleFavorite()}
            aria-label={session.isFavorite ? '取消收藏' : '收藏'}
            aria-pressed={session.isFavorite}
            title={session.isFavorite ? '取消收藏' : '收藏'}
            className="rounded p-1 text-muted-foreground hover:bg-accent hover:text-amber-500"
          >
            <Star
              className={cn('size-4', session.isFavorite && 'fill-amber-400 text-amber-500')}
              aria-hidden
            />
          </button>
        </div>
        <div className="mt-1 flex flex-wrap items-center gap-1.5">
          <SessionStatusBadge status={session.status} />
          <Badge variant="muted">{session.sourceFormat}</Badge>
          <Badge variant={session.attribution === 'attributed' ? 'info' : 'warning'}>
            {session.attribution === 'attributed' ? '已归属' : '未归属'}
          </Badge>
          {session.isFavorite ? <Badge variant="warning">已收藏</Badge> : null}
        </div>
      </div>

      {/* Basic info */}
      <section>
        <h3 className="mb-2 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">
          基本信息
        </h3>
        <dl className="divide-y divide-border text-xs">
          <DetailField label="所属 Agent">
            {session.agentId ? (
              <button
                type="button"
                onClick={() => navigate(`/agents?selected=${session.agentId}`)}
                className="font-medium hover:underline"
              >
                {agentName}
              </button>
            ) : (
              <span className="text-amber-700 dark:text-amber-400">未归属（无法确定 Agent）</span>
            )}
          </DetailField>
          <DetailField label="所属工作空间">
            {session.workspaceId ? (
              <span className="inline-flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => navigate(`/workspaces?selected=${session.workspaceId}`)}
                  className="font-medium hover:underline"
                >
                  {workspace?.name ?? session.workspaceId}
                </button>
                {workspace ? (
                  <button
                    type="button"
                    onClick={() => void reveal(workspace.path)}
                    title="在资源管理器中打开文件夹"
                    aria-label="在资源管理器中打开工作空间文件夹"
                    className="inline-flex items-center gap-1 rounded-md border border-border px-1.5 py-0.5 text-[11px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
                  >
                    <FolderOpen className="size-3.5" aria-hidden />
                    打开文件夹
                  </button>
                ) : null}
              </span>
            ) : (
              <span className="text-muted-foreground">未识别工作空间</span>
            )}
          </DetailField>
          <DetailField label="会话 ID" mono>
            {session.id}
          </DetailField>
          <DetailField label="来源客户端">
            {session.sourceFormat}
            {session.sourceSessionId ? (
              <span className="text-muted-foreground"> · source id {session.sourceSessionId}</span>
            ) : null}
          </DetailField>
          <DetailField label="创建时间">{formatDateTime(session.startedAt)}</DetailField>
          <DetailField label="最后活动时间">{formatDateTime(session.lastActivityAt)}</DetailField>
          <DetailField label="消息数量">
            {formatNumber(session.messageCount)}
            {session.tokenCount !== null ? (
              <span className="text-muted-foreground"> · ≈ {formatNumber(session.tokenCount)} tokens</span>
            ) : null}
          </DetailField>
          <DetailField label="会话状态">{SESSION_STATUS_LABEL[session.status]}</DetailField>
          <DetailField label="来源路径" mono>
            <span className="inline-flex flex-wrap items-center gap-1.5">
              <span className="break-all">{session.sourcePath ?? '—'}</span>
              {session.sourcePath ? (
                <button
                  type="button"
                  onClick={() => void reveal(session.sourcePath as string)}
                  title="在资源管理器中定位来源文件"
                  aria-label="打开来源文件位置"
                  className="inline-flex items-center gap-1 rounded-md border border-border px-1.5 py-0.5 font-sans text-[11px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
                >
                  <FolderOpen className="size-3.5" aria-hidden />
                  打开位置
                </button>
              ) : null}
            </span>
          </DetailField>
        </dl>
      </section>

      {/* Source status / content support */}
      {session.sourceStatus !== 'available' || session.contentSupport !== 'supported' ? (
        <section className="rounded-md border border-amber-500/40 bg-amber-500/5 px-2.5 py-2">
          <p className="text-[12px] font-medium text-amber-700 dark:text-amber-400">
            来源与内容状态
          </p>
          <p className="mt-0.5 text-[11px] leading-relaxed text-muted-foreground">
            来源状态：{SOURCE_STATUS_LABEL[session.sourceStatus]} ——{' '}
            {session.sourceStatusReason || SOURCE_STATUS_HINT[session.sourceStatus]}
          </p>
          <p className="mt-0.5 text-[11px] leading-relaxed text-muted-foreground">
            {CONTENT_SUPPORT_LABEL[session.contentSupport]}
          </p>
        </section>
      ) : null}

      {/* Tags */}
      <section>
        <h3 className="mb-2 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">标签</h3>
        <div className="flex flex-wrap items-center gap-1">
          {session.tags.length === 0 ? (
            <span className="text-[11px] text-muted-foreground">暂无标签</span>
          ) : (
            session.tags.map((tag) => (
              <span
                key={tag}
                className="inline-flex items-center gap-1 rounded-md bg-muted px-1.5 py-0.5 text-[11px]"
              >
                #{tag}
                <button
                  type="button"
                  onClick={() => void removeTag(tag)}
                  aria-label={`移除标签 ${tag}`}
                  className="rounded text-muted-foreground hover:text-destructive"
                >
                  <X className="size-3" aria-hidden />
                </button>
              </span>
            ))
          )}
        </div>
        <form
          className="mt-1.5 flex gap-1.5"
          onSubmit={(event) => {
            event.preventDefault();
            void addTag();
          }}
        >
          <Input
            value={tagInput}
            onChange={(event) => setTagInput(event.target.value)}
            placeholder="添加标签…"
            className="h-7 text-[12px]"
            aria-label="添加标签"
          />
          <Button type="submit" variant="outline" size="sm" disabled={!tagInput.trim()}>
            添加
          </Button>
        </form>
        <p className="mt-1 text-[10px] text-muted-foreground">
          标签与收藏只保存在 Aster 自身的数据库中，不会修改客户端原始会话。
        </p>
      </section>

      {/* Unassigned: manual agent attribution */}
      {session.attribution === 'unassigned' ? (
        <section className="rounded-md border border-amber-500/40 bg-amber-500/5 px-2.5 py-2">
          <h3 className="mb-2 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">
            未归属会话 · 手动关联
          </h3>
          <p className="mb-1 text-[11px] leading-relaxed text-muted-foreground">
            识别状态：{RECOGNITION_LABEL[session.recognitionStatus]}
            {session.recognitionReason ? ` —— ${session.recognitionReason}` : ''}
          </p>
          <p className="mb-1.5 text-[11px] leading-relaxed text-muted-foreground">
            系统不会自动猜测所属 Agent。确认归属后会保留关联依据与修改历史；该操作只修改 Aster 自己的数据库，不会修改客户端文件。
          </p>
          <div className="flex flex-col gap-1.5">
            <label className="text-[11px] text-muted-foreground" htmlFor="manual-link-agent">
              目标 Agent（必选）
            </label>
            <select
              id="manual-link-agent"
              value={linkAgentId}
              onChange={(event) => setLinkAgentId(event.target.value)}
              className={selectClass}
            >
              <option value="">请选择 Agent…</option>
              {(agents ?? []).map((agent) => (
                <option key={agent.id} value={agent.id}>
                  {agent.name}
                </option>
              ))}
            </select>
            <label className="text-[11px] text-muted-foreground" htmlFor="manual-link-workspace">
              工作空间（可选）
            </label>
            <select
              id="manual-link-workspace"
              value={linkWorkspaceId}
              onChange={(event) => setLinkWorkspaceId(event.target.value)}
              className={selectClass}
            >
              <option value="">不指定工作空间</option>
              {(workspaces ?? []).map((item) => (
                <option key={item.id} value={item.id}>
                  {item.name}
                </option>
              ))}
            </select>
            <label className="text-[11px] text-muted-foreground" htmlFor="manual-link-evidence">
              关联依据（必填）
            </label>
            <Input
              id="manual-link-evidence"
              value={linkEvidence}
              onChange={(event) => setLinkEvidence(event.target.value)}
              placeholder="例如：文件名与我使用的编码助手会话目录一致"
              className="h-8 text-[12px]"
            />
            {linkError ? <p className="text-[11px] text-destructive">{linkError}</p> : null}
            <Button type="button" size="sm" disabled={linkBusy} onClick={() => void submitManualAgentLink()}>
              {linkBusy ? '正在关联…' : '确认关联到 Agent'}
            </Button>
          </div>
        </section>
      ) : null}

      {/* Attributed but no workspace: manual workspace link */}
      {session.attribution === 'attributed' && session.workspaceId === null ? (
        <section className="rounded-md border border-border bg-card px-2.5 py-2">
          <h3 className="mb-2 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">
            未识别工作空间 · 手动关联
          </h3>
          <p className="mb-1.5 text-[11px] leading-relaxed text-muted-foreground">
            无法从会话元数据确认项目目录。请手动关联已有工作空间；修改会记录到归属历史。
          </p>
          <div className="flex flex-col gap-1.5">
            <label className="text-[11px] text-muted-foreground" htmlFor="manual-ws-link">
              目标工作空间
            </label>
            <select
              id="manual-ws-link"
              value={wsLinkWorkspaceId}
              onChange={(event) => setWsLinkWorkspaceId(event.target.value)}
              className={selectClass}
            >
              <option value="">请选择工作空间…</option>
              {(workspaces ?? []).map((item) => (
                <option key={item.id} value={item.id}>
                  {item.name} — {item.path}
                </option>
              ))}
            </select>
            <label className="text-[11px] text-muted-foreground" htmlFor="manual-ws-evidence">
              关联依据（必填）
            </label>
            <Input
              id="manual-ws-evidence"
              value={wsLinkEvidence}
              onChange={(event) => setWsLinkEvidence(event.target.value)}
              placeholder="例如：会话记录的工作目录路径"
              className="h-8 text-[12px]"
            />
            {wsLinkError ? <p className="text-[11px] text-destructive">{wsLinkError}</p> : null}
            <Button type="button" size="sm" disabled={wsLinkBusy} onClick={() => void submitWorkspaceLink()}>
              {wsLinkBusy ? '正在关联…' : '确认关联工作空间'}
            </Button>
          </div>
        </section>
      ) : null}

      {/* Related info: instance, workspace, evidence, relations */}
      <section>
        <h3 className="mb-2 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">
          关联信息
        </h3>
        <SessionRelationPanel session={session} workspace={workspace} relations={relations} />
      </section>

      {/* Message preview */}
      <section>
        <h3 className="mb-2 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">
          会话内容
        </h3>
        <SessionMessagePreview session={session} />
      </section>

      {/* Related files */}
      <section>
        <h3 className="mb-2 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">
          关联文件（{artifacts?.length ?? 0}）
        </h3>
        {!artifacts || artifacts.length === 0 ? (
          <p className="text-[11px] text-muted-foreground">
            暂无关联文件。没有可靠证据时，不会把文件标记为该会话生成。
          </p>
        ) : (
          <ul className="flex flex-col gap-1.5">
            {artifacts.map((artifact) => (
              <li key={artifact.id} className="rounded-md border border-border px-2 py-1.5">
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => navigate(`/artifacts?selected=${artifact.id}`)}
                    className="min-w-0 flex-1 truncate text-left text-[12px] font-medium hover:underline"
                  >
                    {artifact.name}
                  </button>
                  <Badge variant="muted">{KIND_LABEL[artifact.kind]}</Badge>
                  <Badge variant={ORIGIN_VARIANT[artifact.origin]}>{ORIGIN_LABEL[artifact.origin]}</Badge>
                </div>
                <p className="mt-0.5 break-all font-mono text-[10px] text-muted-foreground">{artifact.path}</p>
                <p className="mt-0.5 text-[10px] text-muted-foreground tabular">
                  {formatBytes(artifact.sizeBytes)} · 创建 {formatDateTime(artifact.createdAt)} · 修改{' '}
                  {formatDateTime(artifact.modifiedAt)} · 置信度 {formatPercent(artifact.confidence)}
                </p>
                {artifact.evidence.length > 0 ? (
                  <p className="mt-0.5 text-[10px] leading-relaxed text-muted-foreground">
                    关联依据：{artifact.evidence.join('；')}
                  </p>
                ) : null}
              </li>
            ))}
          </ul>
        )}
        <div className="mt-2">
          <p className="mb-1 text-[11px] font-medium text-muted-foreground">
            文件活动记录（{fileEvents?.length ?? 0}）
          </p>
          {!fileEvents || fileEvents.length === 0 ? (
            <p className="text-[10px] leading-relaxed text-muted-foreground">
              暂无文件活动记录。后台监测发现会话相关文件变化，或清理该会话文件时，会自动记录在这里。
            </p>
          ) : (
            <ul className="flex flex-col gap-1">
              {fileEvents.map((event) => (
                <li key={event.id} className="rounded-md border border-border px-2 py-1 text-[10px]">
                  <div className="flex items-baseline justify-between gap-2">
                    <span className="font-medium">{FILE_EVENT_LABEL[event.eventType] ?? event.eventType}</span>
                    <span className="text-muted-foreground tabular">{formatDateTime(event.occurredAt)}</span>
                  </div>
                  <p className="break-all font-mono text-muted-foreground">{event.path}</p>
                  {event.evidence.length > 0 ? (
                    <p className="text-muted-foreground">依据：{event.evidence.join('；')}</p>
                  ) : null}
                </li>
              ))}
            </ul>
          )}
        </div>
      </section>

      {/* Attribution history */}
      <section>
        <h3 className="mb-2 text-[11.5px] font-semibold uppercase tracking-wide text-muted-foreground">
          归属修改历史
        </h3>
        {!history || history.length === 0 ? (
          <p className="text-[11px] text-muted-foreground">暂无记录。</p>
        ) : (
          <ul className="flex flex-col gap-1.5">
            {history.map((entry) => (
              <li key={entry.id} className="rounded-md border border-border px-2 py-1.5 text-[11px]">
                <div className="flex items-baseline justify-between gap-2">
                  <span className="font-medium">{HISTORY_ACTION_LABEL[entry.action]}</span>
                  <span className="text-muted-foreground tabular">{formatDateTime(entry.timestamp)}</span>
                </div>
                <p className="mt-0.5 text-muted-foreground">
                  操作者：{entry.actor === 'user' ? '用户' : '系统'} · Agent：
                  {entry.previousAgentId ? (agentById.get(entry.previousAgentId) ?? entry.previousAgentId) : '未归属'}
                  {' → '}
                  {entry.newAgentId ? (agentById.get(entry.newAgentId) ?? entry.newAgentId) : '未归属'}
                  {entry.newWorkspaceId || entry.previousWorkspaceId ? (
                    <>
                      {' '}
                      · 工作空间：
                      {entry.previousWorkspaceId
                        ? (workspaceById.get(entry.previousWorkspaceId) ?? entry.previousWorkspaceId)
                        : '未指定'}
                      {' → '}
                      {entry.newWorkspaceId
                        ? (workspaceById.get(entry.newWorkspaceId) ?? entry.newWorkspaceId)
                        : '未指定'}
                    </>
                  ) : null}
                </p>
                {entry.evidence.length > 0 ? (
                  <p className="mt-0.5 leading-relaxed">依据：{entry.evidence.join('；')}</p>
                ) : null}
              </li>
            ))}
          </ul>
        )}
      </section>

      <p className="text-[10px] leading-relaxed text-muted-foreground">
        归属方式：{ATTRIBUTION_SOURCE_LABEL[session.attributionSource]} · 工作空间关联：
        {WORKSPACE_SOURCE_LABEL[session.workspaceSource]}。数据来自本机客户端文件的只读扫描；手动关联保存在 Aster 自己的数据库中。
      </p>
    </div>
  );
}
