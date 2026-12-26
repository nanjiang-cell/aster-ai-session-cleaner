import type { AgentActivityState } from '@/types';
import { Badge, type BadgeProps } from '@/components/ui/badge';
import { cn } from '@/utils/cn';

interface StatePresentation {
  label: string;
  variant: NonNullable<BadgeProps['variant']>;
  dotClass: string;
  description: string;
}

/**
 * Presentation for every agent activity state. Process liveness is NOT the
 * same as the agent working; each state explains what was observed.
 */
export const AGENT_STATE_PRESENTATION: Record<AgentActivityState, StatePresentation> = {
  foreground: {
    label: '前台运行',
    variant: 'success',
    dotClass: 'bg-[var(--success)]',
    description: 'Agent 窗口位于前台。',
  },
  background: {
    label: '后台运行',
    variant: 'info',
    dotClass: 'bg-[var(--info)]',
    description: '进程在运行，但窗口不在前台。',
  },
  file_active: {
    label: '文件活动中',
    variant: 'info',
    dotClass: 'bg-[var(--info)]',
    description: '最近观察到归属该 Agent 的文件变化。',
  },
  suspected_working: {
    label: '疑似工作中',
    variant: 'warning',
    dotClass: 'bg-[var(--warning)]',
    description: '存在间接信号，尚不能确认正在工作。',
  },
  idle_candidate: {
    label: '空闲候选',
    variant: 'muted',
    dotClass: 'bg-muted-foreground',
    description: '较长时间没有可归属的活动。',
  },
  exited: {
    label: '已退出',
    variant: 'outline',
    dotClass: 'bg-transparent border border-muted-foreground',
    description: '进程实例已经退出。',
  },
  unknown: {
    label: '未知',
    variant: 'outline',
    dotClass: 'bg-transparent border border-dashed border-muted-foreground',
    description: '信息不足，无法判断。',
  },
};

/** Status badge for an agent activity state. */
export function AgentStateBadge({
  state,
  showDot = true,
  className,
}: {
  state: AgentActivityState;
  showDot?: boolean;
  className?: string;
}) {
  const presentation = AGENT_STATE_PRESENTATION[state];
  return (
    <Badge variant={presentation.variant} className={cn('gap-1.5', className)} title={presentation.description}>
      {showDot ? <span className={cn('size-1.5 rounded-full', presentation.dotClass)} aria-hidden /> : null}
      {presentation.label}
    </Badge>
  );
}
