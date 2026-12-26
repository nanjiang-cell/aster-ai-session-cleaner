import { Bot, Code2, Layers, MessageSquare, Terminal } from 'lucide-react';

import { useAgentLogos } from '@/stores/agent-logos';
import { cn } from '@/utils/cn';
import type { AgentIconKey } from '@/types';
import workbuddyLogo from '@/assets/agent-logos/workbuddy.png';

/**
 * Bundled fallback logos: the client's OWN artwork copied from its install
 * folder (WorkBuddy → `Assets\Square44x44Logo.scale-200.png`). Used only when
 * the runtime icon extraction could not read the client's folder.
 */
const BUNDLED_LOGOS: Record<string, string> = {
  workbuddy: workbuddyLogo,
};

const SIZE_CLASS = { sm: 'size-7', md: 'size-9', lg: 'size-12' } as const;
const GLYPH_CLASS = { sm: 'size-4', md: 'size-5', lg: 'size-7' } as const;

/**
 * Agent product logo. Uses the real icon extracted from the client's own
 * executable (see `useAgentLogos`) — no invented brand marks. When no icon
 * could be extracted the generic glyph for the icon category is shown.
 */
export function AgentIcon({
  iconKey,
  agentId,
  size = 'md',
  className,
}: {
  iconKey: AgentIconKey;
  /** Agent product id — used to look up the client's own logo. */
  agentId?: string;
  size?: 'sm' | 'md' | 'lg';
  className?: string;
}) {
  const runtimeLogo = useAgentLogos((state) => (agentId ? state.logos[agentId] : undefined));
  const logo = runtimeLogo ?? (agentId ? BUNDLED_LOGOS[agentId] : undefined);

  if (logo) {
    return (
      <span
        className={cn('inline-flex shrink-0 items-center justify-center overflow-hidden', SIZE_CLASS[size], className)}
        aria-hidden
        data-agent-logo={agentId}
      >
        <img src={logo} alt="" className="h-full w-full object-contain" draggable={false} />
      </span>
    );
  }

  const Glyph =
    iconKey === 'terminal'
      ? Terminal
      : iconKey === 'chat'
        ? MessageSquare
        : iconKey === 'batch'
          ? Layers
          : iconKey === 'code'
            ? Code2
            : Bot;

  return (
    <span className={cn('inline-flex shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground', SIZE_CLASS[size], className)} aria-hidden>
      <Glyph className={GLYPH_CLASS[size]} />
    </span>
  );
}
