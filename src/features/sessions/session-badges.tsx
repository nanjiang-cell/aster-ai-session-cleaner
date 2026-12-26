import type { ReactNode } from 'react';

import { Badge, type BadgeProps } from '@/components/ui/badge';
import type {
  AttributionSource,
  SessionAttribution,
  SessionRecognitionStatus,
  SessionSourceStatus,
  SessionStatus,
  WorkspaceLinkSource,
} from '@/types';

/** Labels & styles for session attribution-related badges (shared by pages and detail panel). */
export const SESSION_STATUS_LABEL: Record<SessionStatus, string> = {
  active: '进行中',
  idle: '空闲',
  ended: '已结束',
  unknown: '未知',
};

export const SESSION_STATUS_VARIANT: Record<SessionStatus, NonNullable<BadgeProps['variant']>> = {
  active: 'success',
  idle: 'muted',
  ended: 'outline',
  unknown: 'outline',
};

export const ATTRIBUTION_LABEL: Record<SessionAttribution, string> = {
  attributed: '已归属',
  unassigned: '未归属',
};

export const ATTRIBUTION_SOURCE_LABEL: Record<AttributionSource, string> = {
  adapter: '适配器识别',
  manual: '用户手动关联',
  unknown: '未知',
};

export const WORKSPACE_SOURCE_LABEL: Record<WorkspaceLinkSource, string> = {
  metadata: '会话元数据',
  manual: '用户手动指定',
  unknown: '未确定',
};

export const RECOGNITION_LABEL: Record<SessionRecognitionStatus, string> = {
  recognized: '已识别',
  ambiguous: '来源不明确',
  unsupported_format: '格式不受支持',
  unrecognized: '未识别',
};

export const RECOGNITION_VARIANT: Record<SessionRecognitionStatus, NonNullable<BadgeProps['variant']>> = {
  recognized: 'muted',
  ambiguous: 'warning',
  unsupported_format: 'warning',
  unrecognized: 'outline',
};

export const HISTORY_ACTION_LABEL: Record<
  'assigned' | 'reassigned' | 'unassigned' | 'workspace_linked' | 'workspace_unlinked',
  string
> = {
  assigned: '关联到 Agent',
  reassigned: '改归属到其他 Agent',
  unassigned: '标记为未归属',
  workspace_linked: '关联工作空间',
  workspace_unlinked: '解除工作空间关联',
};

export const SOURCE_STATUS_LABEL: Record<SessionSourceStatus, string> = {
  available: '来源可用',
  missing: '源文件不存在',
  unreadable: '源文件无法读取',
  unsupported: '来源格式不支持',
  unknown: '来源状态未知',
};

export const SOURCE_STATUS_HINT: Record<SessionSourceStatus, string> = {
  available: '来源文件可读取。',
  missing: '来源文件不存在或已被移动。',
  unreadable: '来源文件存在但当前无法读取。',
  unsupported: '来源格式不被任何已配置适配器支持。',
  unknown: '无法确认来源状态。',
};

export const CONTENT_SUPPORT_LABEL: Record<'supported' | 'unsupported' | 'unavailable', string> = {
  supported: '支持内容解析',
  unsupported: '当前客户端格式暂不支持内容解析',
  unavailable: '来源不可用，无法读取消息内容',
};

/** Session lifecycle badge. */
export function SessionStatusBadge({ status }: { status: SessionStatus }) {
  return (
    <Badge variant={SESSION_STATUS_VARIANT[status]}>
      {SESSION_STATUS_LABEL[status]}
    </Badge>
  );
}

/** Attribution badge: 已归属 / 未归属. */
export function AttributionBadge({ attribution }: { attribution: SessionAttribution }) {
  return (
    <Badge variant={attribution === 'attributed' ? 'info' : 'warning'}>
      {ATTRIBUTION_LABEL[attribution]}
    </Badge>
  );
}

/** Recognition status badge for sessions whose source is unclear. */
export function RecognitionBadge({ status }: { status: SessionRecognitionStatus }) {
  return <Badge variant={RECOGNITION_VARIANT[status]}>{RECOGNITION_LABEL[status]}</Badge>;
}

/** Source availability badge; hidden hint only when not `available`. */
export function SourceStatusBadge({ status }: { status: SessionSourceStatus }) {
  if (status === 'available') return null;
  return (
    <Badge variant="warning" title={SOURCE_STATUS_HINT[status]}>
      {SOURCE_STATUS_LABEL[status]}
    </Badge>
  );
}

/** Small labelled key/value block used in detail panels. */
export function DetailField({
  label,
  children,
  mono = false,
}: {
  label: string;
  children: ReactNode;
  mono?: boolean;
}) {
  return (
    <div className="py-1.5">
      <dt className="text-[11px] uppercase tracking-wide text-muted-foreground">{label}</dt>
      <dd className={mono ? 'break-all font-mono text-[11px]' : 'text-xs leading-relaxed'}>{children}</dd>
    </div>
  );
}
