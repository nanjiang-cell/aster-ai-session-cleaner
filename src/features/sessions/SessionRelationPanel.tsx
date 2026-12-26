import { ArrowRight } from 'lucide-react';

import { formatPercent } from '@/utils/format';
import type { Relation, RelationType, SessionDetail, Workspace } from '@/types';
import { ATTRIBUTION_SOURCE_LABEL, WORKSPACE_SOURCE_LABEL } from './session-badges';

const RELATION_LABEL: Record<RelationType, string> = {
  agent_session: 'Agent → 会话',
  session_workspace: '会话 → 工作空间',
  session_artifact: '会话 → 关联文件',
  agent_artifact: 'Agent → 关联文件',
  workspace_artifact: '工作空间 → 关联文件',
  agent_workspace: 'Agent → 工作空间',
  file_event_artifact: '文件事件 → 关联文件',
};

/**
 * Related information section: run instance, workspace path, attribution
 * evidence & confidence, and the verifiable relations stored for the session.
 */
export function SessionRelationPanel({
  session,
  workspace,
  relations,
}: {
  session: SessionDetail;
  workspace: Workspace | null;
  relations: Relation[];
}) {
  return (
    <div className="flex flex-col gap-2">
      <dl className="divide-y divide-border rounded-md border border-border px-2.5 text-[11px]">
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="shrink-0 text-muted-foreground">运行实例</dt>
          <dd className="break-all text-right font-mono text-[10px]">
            {session.instanceId ?? '未确定（保留 Agent 产品级归属）'}
          </dd>
        </div>
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="shrink-0 text-muted-foreground">工作空间路径</dt>
          <dd className="break-all text-right font-mono text-[10px]">
            {workspace ? workspace.path : '未识别工作空间'}
          </dd>
        </div>
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="shrink-0 text-muted-foreground">归属方式</dt>
          <dd>
            {ATTRIBUTION_SOURCE_LABEL[session.attributionSource]} · 可信度{' '}
            {formatPercent(session.attributionConfidence)}
          </dd>
        </div>
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="shrink-0 text-muted-foreground">工作空间关联来源</dt>
          <dd>{WORKSPACE_SOURCE_LABEL[session.workspaceSource]}</dd>
        </div>
      </dl>

      <div>
        <p className="mb-1 text-[11px] text-muted-foreground">关联依据</p>
        {session.attributionEvidence.length === 0 ? (
          <p className="text-[11px] text-muted-foreground">暂无关联依据（未确认归属）。</p>
        ) : (
          <ul className="flex flex-col gap-1">
            {session.attributionEvidence.map((item) => (
              <li key={item} className="rounded bg-muted/60 px-2 py-1 text-[11px] leading-relaxed">
                {item}
              </li>
            ))}
          </ul>
        )}
      </div>

      <div>
        <p className="mb-1 text-[11px] text-muted-foreground">关联关系（{relations.length}）</p>
        {relations.length === 0 ? (
          <p className="text-[11px] text-muted-foreground">暂无额外关联记录。</p>
        ) : (
          <ul className="flex flex-col gap-1">
            {relations.map((relation) => (
              <li key={relation.id} className="rounded border border-border px-2 py-1 text-[11px]">
                <div className="flex items-center gap-1.5">
                  <span className="truncate">{relation.sourceLabel}</span>
                  <ArrowRight className="size-3 shrink-0 text-muted-foreground" aria-hidden />
                  <span className="truncate">{relation.targetLabel}</span>
                </div>
                <p className="mt-0.5 text-[10px] text-muted-foreground">
                  {RELATION_LABEL[relation.relationType]} · 可信度 {formatPercent(relation.confidence)}
                  {relation.evidence.length > 0 ? ` · 依据：${relation.evidence.join('；')}` : ''}
                </p>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
