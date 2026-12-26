import { formatDateTime } from '@/utils/format';
import type { MessagePreview, SessionDetail } from '@/types';

const ROLE_LABEL: Record<MessagePreview['role'], string> = {
  user: '用户',
  assistant: 'AI 回复',
  system: '系统',
  tool: '工具调用',
  document: '文档内容',
};

/**
 * Message preview section of the detail panel. When the adapter does not
 * support parsing this format (or the source is unavailable) an explicit
 * notice is shown instead of fabricated content.
 */
export function SessionMessagePreview({ session }: { session: SessionDetail }) {
  if (session.contentSupport === 'unsupported') {
    return (
      <div className="rounded-md border border-dashed border-border px-2.5 py-2 text-[11px] leading-relaxed text-muted-foreground">
        当前客户端格式暂不支持内容解析。已保留会话索引信息，不展示伪造的对话内容。
      </div>
    );
  }

  if (session.contentSupport === 'unavailable') {
    return (
      <div className="rounded-md border border-dashed border-border px-2.5 py-2 text-[11px] leading-relaxed text-muted-foreground">
        会话内容不可用：{session.sourceStatusReason || '来源文件当前无法读取。'}
        <br />
        已保留会话索引信息，来源恢复后可重新读取。
      </div>
    );
  }

  if (session.messages.length === 0) {
    return <p className="text-[11px] text-muted-foreground">该会话暂无可读取的消息摘要。</p>;
  }

  return (
    <ul className="flex flex-col gap-1.5">
      {session.messages.map((message) => (
        <li key={message.id} className="rounded-md border border-border px-2 py-1.5">
          <div className="flex items-baseline justify-between gap-2">
            <span className="text-[11px] font-medium text-muted-foreground">
              {ROLE_LABEL[message.role] ?? message.role}
            </span>
            <span className="text-[10px] text-muted-foreground tabular">
              {formatDateTime(message.createdAt)}
            </span>
          </div>
          <p className="mt-0.5 whitespace-pre-wrap text-xs leading-relaxed">{message.excerpt}</p>
          {message.tokenCount !== null ? (
            <p className="mt-0.5 text-[10px] text-muted-foreground tabular">≈ {message.tokenCount} tokens</p>
          ) : null}
        </li>
      ))}
    </ul>
  );
}
