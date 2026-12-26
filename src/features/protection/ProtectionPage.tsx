import { useState } from 'react';
import { Plus, ShieldCheck, Trash2 } from 'lucide-react';

import { useDataServices } from '@/app/providers/data-provider';
import { useAsync } from '@/hooks/use-async';
import { PageContainer, PageHeader } from '@/components/common/page';
import { ConfirmDialog } from '@/components/common/confirm-dialog';
import { EmptyState, ErrorState, LoadingState } from '@/components/common/states';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useDataRevision } from '@/stores/data-revision';
import { useUiStore } from '@/stores/ui-store';
import { cn } from '@/utils/cn';
import { formatDateTime } from '@/utils/format';
import type { ProtectionRule } from '@/types';
import type { ProtectionRuleInput } from '@/services/contracts';

const RULE_TYPE_LABEL: Record<ProtectionRule['ruleType'], string> = {
  path_prefix: '路径前缀',
  extension: '扩展名',
  glob: '通配模式',
  workspace: '工作空间',
};

const RULE_TYPES: Array<ProtectionRule['ruleType']> = ['path_prefix', 'extension', 'glob', 'workspace'];

const PATTERN_HINT: Record<ProtectionRule['ruleType'], string> = {
  path_prefix: '例如 D:\\项目资料（该目录下的任何文件都不允许隔离或删除）',
  extension: '例如 .psd 或 .docx（匹配该扩展名的文件受保护）',
  glob: '例如 D:\\工作\\**\\*合同*（支持 * 与 ** 通配）',
  workspace: '例如 D:\\项目资料（工作空间根目录，等价于路径前缀）',
};

const selectClass =
  'h-8 w-full rounded-md border border-input bg-background px-2 text-[12px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';

function errorMessage(reason: unknown): string {
  return reason instanceof Error ? reason.message : String(reason);
}

/** Protection rules page: list, create, enable/disable and delete rules. */
export function ProtectionPage() {
  const services = useDataServices();
  const revision = useDataRevision((state) => state.revision);
  const bump = useDataRevision((state) => state.bump);
  const { data, loading, error, reload } = useAsync(() => services.protection.listRules(), [services, revision]);
  const selectedId = useUiStore((state) => state.selectedId);
  const select = useUiStore((state) => state.select);

  const [name, setName] = useState('');
  const [ruleType, setRuleType] = useState<ProtectionRule['ruleType']>('path_prefix');
  const [pattern, setPattern] = useState('');
  const [priority, setPriority] = useState('50');
  const [description, setDescription] = useState('');
  const [formError, setFormError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<ProtectionRule | null>(null);

  const submit = async () => {
    const input: ProtectionRuleInput = {
      name: name.trim(),
      ruleType,
      pattern: pattern.trim(),
      priority: Number.parseInt(priority, 10) || 50,
      description: description.trim(),
    };
    if (!input.name) {
      setFormError('请填写规则名称');
      return;
    }
    if (!input.pattern) {
      setFormError('请填写匹配模式');
      return;
    }
    setBusy(true);
    setFormError(null);
    try {
      await services.protection.addRule(input);
      setName('');
      setPattern('');
      setDescription('');
      setPriority('50');
      bump();
    } catch (reason) {
      setFormError(errorMessage(reason));
    } finally {
      setBusy(false);
    }
  };

  const toggleRule = async (rule: ProtectionRule) => {
    setFormError(null);
    try {
      await services.protection.setRuleEnabled(rule.id, !rule.enabled);
      bump();
    } catch (reason) {
      setFormError(errorMessage(reason));
    }
  };

  const confirmDelete = async () => {
    if (!pendingDelete) return;
    setBusy(true);
    setFormError(null);
    try {
      await services.protection.deleteRule(pendingDelete.id);
      if (selectedId === pendingDelete.id) select(null);
      setPendingDelete(null);
      bump();
    } catch (reason) {
      setFormError(errorMessage(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <PageContainer>
      <PageHeader
        title="保护规则"
        description="规则在每次隔离或删除文件前实时生效：命中任一启用规则的文件会被拒绝操作。支持自定义增删与启停。"
      />

      <Card>
        <div className="flex flex-col gap-2.5 p-3.5">
          <div className="flex items-center gap-1.5 text-[13px] font-medium">
            <Plus className="size-3.5" aria-hidden />
            新增保护规则
          </div>
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            <label className="flex flex-col gap-1 text-[11px] text-muted-foreground">
              规则名称
              <Input
                value={name}
                onChange={(event) => setName(event.target.value)}
                placeholder="例如：重要项目资料"
                className="h-8 text-[12px]"
              />
            </label>
            <label className="flex flex-col gap-1 text-[11px] text-muted-foreground">
              规则类型
              <select
                value={ruleType}
                onChange={(event) => setRuleType(event.target.value as ProtectionRule['ruleType'])}
                className={selectClass}
              >
                {RULE_TYPES.map((type) => (
                  <option key={type} value={type}>
                    {RULE_TYPE_LABEL[type]}
                  </option>
                ))}
              </select>
            </label>
            <label className="flex flex-col gap-1 text-[11px] text-muted-foreground sm:col-span-2">
              匹配模式
              <Input
                value={pattern}
                onChange={(event) => setPattern(event.target.value)}
                placeholder={PATTERN_HINT[ruleType]}
                className="h-8 text-[12px]"
              />
            </label>
            <label className="flex flex-col gap-1 text-[11px] text-muted-foreground">
              优先级（数字越大越优先展示）
              <Input
                type="number"
                value={priority}
                onChange={(event) => setPriority(event.target.value)}
                className="h-8 text-[12px]"
              />
            </label>
            <label className="flex flex-col gap-1 text-[11px] text-muted-foreground">
              说明（可选）
              <Input
                value={description}
                onChange={(event) => setDescription(event.target.value)}
                placeholder="这条规则保护什么"
                className="h-8 text-[12px]"
              />
            </label>
          </div>
          {formError ? <p className="text-[11px] text-destructive">{formError}</p> : null}
          <div className="flex items-center justify-end">
            <Button size="sm" onClick={() => void submit()} disabled={busy}>
              {busy ? '正在保存…' : '添加规则'}
            </Button>
          </div>
        </div>
      </Card>

      {loading ? (
        <LoadingState />
      ) : error ? (
        <ErrorState message={error} onRetry={reload} />
      ) : !data || data.length === 0 ? (
        <EmptyState
          title="暂无保护规则"
          icon={<ShieldCheck className="size-4" aria-hidden />}
          description="使用上方表单添加第一条保护规则；未命中任何规则的文件才会被隔离或删除。"
        />
      ) : (
        <Card className="overflow-hidden">
          <ul className="divide-y divide-border">
            {data.map((rule) => (
              <li key={rule.id} className="flex items-center gap-2 px-4 py-2">
                <button
                  type="button"
                  onClick={() => select(selectedId === rule.id ? null : rule.id)}
                  aria-pressed={selectedId === rule.id}
                  className={cn(
                    'flex min-w-0 flex-1 items-center gap-3 rounded-md px-2 py-1.5 text-left transition-colors hover:bg-accent/60',
                    selectedId === rule.id && 'bg-accent',
                  )}
                >
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-[13px] font-medium">{rule.name}</p>
                    <p className="truncate font-mono text-[11px] text-muted-foreground">{rule.pattern}</p>
                  </div>
                  <Badge variant="muted">{RULE_TYPE_LABEL[rule.ruleType]}</Badge>
                  <Badge variant="muted">优先级 {rule.priority}</Badge>
                  <Badge variant={rule.enabled ? 'success' : 'outline'}>
                    {rule.enabled ? '已启用' : '已停用'}
                  </Badge>
                </button>
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => void toggleRule(rule)}
                  title={rule.enabled ? '停用该规则' : '启用该规则'}
                >
                  {rule.enabled ? '停用' : '启用'}
                </Button>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onClick={() => setPendingDelete(rule)}
                  title="删除规则"
                  aria-label={`删除规则 ${rule.name}`}
                >
                  <Trash2 className="size-3.5 text-destructive" aria-hidden />
                </Button>
              </li>
            ))}
          </ul>
        </Card>
      )}

      <ConfirmDialog
        open={pendingDelete !== null}
        title="删除保护规则"
        description={
          pendingDelete
            ? `确定删除规则「${pendingDelete.name}」（${pendingDelete.pattern}）吗？删除后该规则立即失效。`
            : ''
        }
        confirmLabel="删除规则"
        busy={busy}
        onCancel={() => setPendingDelete(null)}
        onConfirm={() => void confirmDelete()}
      />
    </PageContainer>
  );
}

/** Detail panel content for the selected protection rule. */
export function ProtectionDetailPanel() {
  const services = useDataServices();
  const revision = useDataRevision((state) => state.revision);
  const selectedId = useUiStore((state) => state.selectedId);
  const { data, loading, error } = useAsync(() => services.protection.listRules(), [services, revision]);

  if (!selectedId) {
    return <p className="text-xs text-muted-foreground">从列表中选择一条保护规则查看详情。</p>;
  }
  if (loading) return <LoadingState />;
  if (error) return <ErrorState message={error} />;

  const rule: ProtectionRule | undefined = (data ?? []).find((item) => item.id === selectedId);
  if (!rule) {
    return <p className="text-xs text-muted-foreground">未找到该保护规则。</p>;
  }

  return (
    <div className="flex flex-col gap-3">
      <div>
        <p className="text-[13px] font-semibold">{rule.name}</p>
        <p className="break-all font-mono text-[11px] text-muted-foreground">{rule.pattern}</p>
      </div>

      <div className="flex items-center gap-1.5">
        <Badge variant="muted">{RULE_TYPE_LABEL[rule.ruleType]}</Badge>
        <Badge variant={rule.enabled ? 'success' : 'outline'}>
          {rule.enabled ? '已启用' : '已停用'}
        </Badge>
      </div>

      <p className="text-xs leading-relaxed">{rule.description || '（无补充说明）'}</p>

      <dl className="divide-y divide-border text-xs">
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="text-muted-foreground">优先级</dt>
          <dd className="tabular">{rule.priority}</dd>
        </div>
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="text-muted-foreground">创建时间</dt>
          <dd>{formatDateTime(rule.createdAt)}</dd>
        </div>
        <div className="flex justify-between gap-2 py-1.5">
          <dt className="text-muted-foreground">更新时间</dt>
          <dd>{formatDateTime(rule.updatedAt)}</dd>
        </div>
      </dl>

      <p className="text-[11px] leading-relaxed text-muted-foreground">
        {rule.enabled
          ? '该规则已生效：命中此模式的文件在隔离、删除或从备份以外的任何清理动作中都会被拒绝，并在结果中报告为受保护。'
          : '该规则当前已停用，不会阻止文件操作。可在列表中重新启用。'}
      </p>
    </div>
  );
}