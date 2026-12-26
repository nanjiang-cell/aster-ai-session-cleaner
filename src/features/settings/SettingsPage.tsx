import { useCallback, useEffect, useState } from 'react';
import {
  Database,
  FolderOpen,
  HardDrive,
  Info,
  Palette,
  Plug,
  Radar,
  RotateCcw,
  ShieldAlert,
} from 'lucide-react';

import { useDataServices } from '@/app/providers/data-provider';
import { useAsync } from '@/hooks/use-async';
import { useBackendStore } from '@/stores/backend-store';
import { useDataRevision } from '@/stores/data-revision';
import { useUiStore, type ThemePreference } from '@/stores/ui-store';
import { PageContainer, PageHeader, SectionTitle } from '@/components/common/page';
import { ConfirmDialog } from '@/components/common/confirm-dialog';
import { Modal } from '@/components/common/modal';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import {
  backupDatabase,
  getSettings,
  isTauriRuntime,
  listDatabaseBackups,
  restartApp,
  restoreDatabase,
  setDataDirectory,
  updateMonitoringSettings,
} from '@/services/tauri';
import { IpcError } from '@/services/tauri/ipc';
import { cn } from '@/utils/cn';
import { formatBytes, formatDateTime } from '@/utils/format';
import type {
  BackupFileInfo,
  BackupResult,
  DataDirectoryChange,
  MonitoringSettings,
  RestoreResult,
} from '@/types';

const THEME_OPTIONS: Array<{ value: ThemePreference; label: string; hint: string }> = [
  { value: 'light', label: '浅色', hint: '始终使用浅色主题' },
  { value: 'dark', label: '深色', hint: '始终使用深色主题' },
  { value: 'system', label: '跟随系统', hint: '跟随 Windows 外观设置' },
];

const INTERVAL_OPTIONS: Array<{ value: number; label: string }> = [
  { value: 15, label: '15 秒' },
  { value: 30, label: '30 秒' },
  { value: 60, label: '1 分钟' },
  { value: 300, label: '5 分钟' },
];

function errorText(reason: unknown): string {
  return reason instanceof IpcError ? `${reason.code}: ${reason.message}` : String(reason);
}

function SettingsSection({
  icon,
  title,
  description,
  children,
  status,
}: {
  icon: React.ReactNode;
  title: string;
  description?: string;
  children: React.ReactNode;
  status?: React.ReactNode;
}) {
  return (
    <section>
      <SectionTitle className="mb-2" action={status}>
        <span className="flex items-center gap-1.5">
          {icon}
          {title}
        </span>
      </SectionTitle>
      <Card>
        <CardContent className="flex flex-col gap-3 pt-3.5">
          {description ? <p className="text-xs leading-relaxed text-muted-foreground">{description}</p> : null}
          {children}
        </CardContent>
      </Card>
    </section>
  );
}

function ToggleRow({
  label,
  hint,
  checked,
  disabled,
  onChange,
}: {
  label: string;
  hint: string;
  checked: boolean;
  disabled?: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <label
      className={cn(
        'flex cursor-pointer items-center justify-between gap-3 rounded-md border border-border px-3 py-2',
        disabled && 'cursor-not-allowed opacity-60',
      )}
    >
      <span className="min-w-0">
        <span className="block text-[13px]">{label}</span>
        <span className="block text-[11px] text-muted-foreground">{hint}</span>
      </span>
      <input
        type="checkbox"
        checked={checked}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
        className="size-4 shrink-0 accent-[hsl(var(--primary))]"
      />
    </label>
  );
}

function PathRow({ label, value, mono = true }: { label: string; value: string; mono?: boolean }) {
  return (
    <div className="flex flex-col gap-0.5 py-1.5">
      <dt className="text-[11px] uppercase tracking-wide text-muted-foreground">{label}</dt>
      <dd className={cn('break-all text-xs', mono && 'font-mono text-[11px]')}>{value}</dd>
    </div>
  );
}

/** Settings page: appearance, monitoring, storage, adapters, backup, about. */
export function SettingsPage() {
  const services = useDataServices();
  const bumpRevision = useDataRevision((state) => state.bump);
  const { data: adapters, loading: adaptersLoading, error: adaptersError } = useAsync(
    () => services.adapters.listAdapters(),
    [services],
  );

  const theme = useUiStore((state) => state.theme);
  const setTheme = useUiStore((state) => state.setTheme);

  const backend = useBackendStore();
  const refreshBackend = backend.refresh;

  useEffect(() => {
    void refreshBackend();
  }, [refreshBackend]);

  /* ------------------------------ Monitoring ------------------------------ */
  const [monitoring, setMonitoring] = useState<MonitoringSettings | null>(null);
  const [monitoringError, setMonitoringError] = useState<string | null>(null);
  const [monitoringSaving, setMonitoringSaving] = useState(false);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let cancelled = false;
    void getSettings()
      .then((settings) => {
        if (!cancelled) setMonitoring(settings.monitoring);
      })
      .catch((reason) => {
        if (!cancelled) setMonitoringError(errorText(reason));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const applyMonitoring = async (next: MonitoringSettings) => {
    setMonitoring(next);
    setMonitoringSaving(true);
    setMonitoringError(null);
    try {
      const saved = await updateMonitoringSettings(next);
      setMonitoring(saved.monitoring);
    } catch (reason) {
      setMonitoringError(errorText(reason));
      try {
        setMonitoring((await getSettings()).monitoring);
      } catch {
        // keep the optimistic value; the error above explains the failure
      }
    } finally {
      setMonitoringSaving(false);
    }
  };

  /* ---------------------------- Data directory ---------------------------- */
  const [dirOpen, setDirOpen] = useState(false);
  const [dirInput, setDirInput] = useState('');
  const [dirMigrate, setDirMigrate] = useState(true);
  const [dirBusy, setDirBusy] = useState(false);
  const [dirError, setDirError] = useState<string | null>(null);
  const [dirResult, setDirResult] = useState<DataDirectoryChange | null>(null);
  const [restarting, setRestarting] = useState(false);

  const openDataDirDialog = () => {
    setDirInput('');
    setDirMigrate(true);
    setDirError(null);
    setDirResult(null);
    setDirOpen(true);
  };

  const submitDataDir = async () => {
    const target = dirInput.trim();
    if (!target) {
      setDirError('请输入新的数据目录绝对路径，例如 D:\\AsterData');
      return;
    }
    setDirBusy(true);
    setDirError(null);
    try {
      const result = await setDataDirectory(target, dirMigrate);
      setDirResult(result);
      void refreshBackend();
    } catch (reason) {
      setDirError(errorText(reason));
    } finally {
      setDirBusy(false);
    }
  };

  const restartNow = async () => {
    setRestarting(true);
    try {
      await restartApp();
    } catch (reason) {
      setRestarting(false);
      setDirError(errorText(reason));
    }
  };

  /* ------------------------------- Backup --------------------------------- */
  const [backup, setBackup] = useState<BackupResult | null>(null);
  const [backupError, setBackupError] = useState<string | null>(null);
  const [backupBusy, setBackupBusy] = useState(false);
  const [backups, setBackups] = useState<BackupFileInfo[] | null>(null);
  const [backupsError, setBackupsError] = useState<string | null>(null);
  const [backupsLoading, setBackupsLoading] = useState(false);
  const [restoreTarget, setRestoreTarget] = useState<BackupFileInfo | null>(null);
  const [restoreBusy, setRestoreBusy] = useState(false);
  const [restoreError, setRestoreError] = useState<string | null>(null);
  const [restoreResult, setRestoreResult] = useState<RestoreResult | null>(null);

  const loadBackups = useCallback(async () => {
    if (!isTauriRuntime()) return;
    setBackupsLoading(true);
    setBackupsError(null);
    try {
      setBackups(await listDatabaseBackups());
    } catch (reason) {
      setBackupsError(errorText(reason));
    } finally {
      setBackupsLoading(false);
    }
  }, []);

  useEffect(() => {
    if (backend.available) void loadBackups();
  }, [backend.available, loadBackups]);

  const runBackup = async () => {
    setBackupBusy(true);
    setBackupError(null);
    try {
      const result = await backupDatabase();
      setBackup(result);
      void loadBackups();
      void refreshBackend();
    } catch (error) {
      setBackupError(errorText(error));
    } finally {
      setBackupBusy(false);
    }
  };

  const confirmRestore = async () => {
    if (!restoreTarget) return;
    setRestoreBusy(true);
    setRestoreError(null);
    try {
      const result = await restoreDatabase(restoreTarget.path);
      setRestoreResult(result);
      setRestoreTarget(null);
      await Promise.allSettled([services.refresh(), refreshBackend(), loadBackups()]);
      bumpRevision();
    } catch (reason) {
      setRestoreError(errorText(reason));
      setRestoreTarget(null);
    } finally {
      setRestoreBusy(false);
    }
  };

  const monitoringActive =
    !!monitoring && (monitoring.processDiscovery || monitoring.sessionIndex || monitoring.fileActivity);

  return (
    <PageContainer>
      <PageHeader
        title="设置"
        description="以下设置项均真实生效并持久化在本机数据库中。"
      />

      <SettingsSection
        icon={<Palette className="size-3.5" aria-hidden />}
        title="外观"
        description="主题偏好保存在本机浏览器存储中。"
      >
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-3" role="group" aria-label="主题">
          {THEME_OPTIONS.map((option) => (
            <button
              key={option.value}
              type="button"
              onClick={() => setTheme(option.value)}
              aria-pressed={theme === option.value}
              className={cn(
                'flex flex-col items-start gap-0.5 rounded-md border px-3 py-2 text-left transition-colors',
                theme === option.value
                  ? 'border-primary/50 bg-primary/8'
                  : 'border-border hover:bg-accent/60',
              )}
            >
              <span className="text-[13px] font-medium">{option.label}</span>
              <span className="text-[11px] text-muted-foreground">{option.hint}</span>
            </button>
          ))}
        </div>
      </SettingsSection>

      <SettingsSection
        icon={<Radar className="size-3.5" aria-hidden />}
        title="监测设置"
        description="后台监测循环按设定间隔只读刷新进程列表、会话索引与工作空间文件变化，并把新记录写入文件活动。"
        status={
          monitoringSaving ? (
            <Badge variant="info">保存中…</Badge>
          ) : monitoringActive ? (
            <Badge variant="success">运行中</Badge>
          ) : monitoring ? (
            <Badge variant="outline">已暂停</Badge>
          ) : undefined
        }
      >
        {!isTauriRuntime() ? (
          <p className="text-xs text-muted-foreground">当前不在 Tauri 运行环境中，无法读取监测设置。</p>
        ) : !monitoring ? (
          <p className="text-xs text-muted-foreground">{monitoringError ? monitoringError : '正在读取监测设置…'}</p>
        ) : (
          <>
            <ToggleRow
              label="Agent 进程发现"
              hint="后台刷新正在运行的 Agent 进程列表（只读枚举进程，不注入、不控制、不结束进程）。"
              checked={monitoring.processDiscovery}
              disabled={monitoringSaving}
              onChange={(next) => void applyMonitoring({ ...monitoring, processDiscovery: next })}
            />
            <ToggleRow
              label="会话文件索引"
              hint="后台定期重新扫描本机客户端的会话文件，新会话与变更会自动出现在列表中。"
              checked={monitoring.sessionIndex}
              disabled={monitoringSaving}
              onChange={(next) => void applyMonitoring({ ...monitoring, sessionIndex: next })}
            />
            <ToggleRow
              label="文件活动监测"
              hint="记录会话相关工作空间文件的修改、隔离与删除，显示在会话详情的「文件活动记录」中。"
              checked={monitoring.fileActivity}
              disabled={monitoringSaving}
              onChange={(next) => void applyMonitoring({ ...monitoring, fileActivity: next })}
            />
            <div className="flex items-center justify-between gap-3 rounded-md border border-border px-3 py-2">
              <div className="min-w-0">
                <p className="text-[13px]">监测刷新间隔</p>
                <p className="text-[11px] text-muted-foreground">两次后台刷新之间的等待时间，修改后立即生效。</p>
              </div>
              <select
                value={monitoring.refreshIntervalSecs}
                disabled={monitoringSaving}
                onChange={(event) =>
                  void applyMonitoring({ ...monitoring, refreshIntervalSecs: Number(event.target.value) })
                }
                className="h-8 rounded-md border border-input bg-background px-2 text-[12px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                aria-label="监测刷新间隔"
              >
                {INTERVAL_OPTIONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </div>
            {monitoringError ? <p className="text-[11px] text-destructive">{monitoringError}</p> : null}
          </>
        )}
      </SettingsSection>

      <SettingsSection
        icon={<HardDrive className="size-3.5" aria-hidden />}
        title="数据存储位置"
        description="运行数据目录由后端解析。便携模式下数据位于程序目录旁的 data/，不默认写入 AppData。更改后写入数据目录指针文件，下次启动生效。"
        status={
          backend.available ? (
            <Badge variant="success">后端已连接</Badge>
          ) : (
            <Badge variant="outline">后端不可用</Badge>
          )
        }
      >
        {backend.loading ? (
          <p className="text-xs text-muted-foreground">正在读取运行路径…</p>
        ) : backend.error ? (
          <p className="text-xs text-destructive">{backend.error}</p>
        ) : backend.paths ? (
          <dl className="divide-y divide-border">
            <PathRow label="数据模式" value={backend.paths.mode} />
            <PathRow label="数据目录" value={backend.paths.dataDir} />
            <PathRow label="数据库文件" value={backend.paths.databaseFile} />
            <PathRow label="配置目录" value={backend.paths.configDir} />
            <PathRow label="日志目录" value={backend.paths.logsDir} />
            <PathRow label="隔离区目录" value={backend.paths.quarantineDir} />
            <PathRow label="备份目录" value={backend.paths.backupsDir} />
            <PathRow
              label="portable.flag"
              value={backend.paths.portableFlagPresent ? '已检测到' : '未检测到'}
              mono={false}
            />
          </dl>
        ) : (
          <p className="text-xs text-muted-foreground">未获取到路径信息。</p>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <Button variant="outline" size="sm" disabled={!backend.available} onClick={openDataDirDialog}>
            <FolderOpen className="size-3.5" aria-hidden />
            更改数据目录
          </Button>
          <span className="text-[11px] text-muted-foreground">可选择新目录并同时迁移现有数据，重启后生效。</span>
        </div>
      </SettingsSection>

      <SettingsSection
        icon={<Plug className="size-3.5" aria-hidden />}
        title="适配器"
        description="适配器以只读方式解析本机 AI 客户端的会话文件；状态来自实际检测结果。"
        status={<Badge variant="outline">只读解析</Badge>}
      >
        {adaptersLoading ? (
          <p className="text-xs text-muted-foreground">正在加载适配器列表…</p>
        ) : adaptersError ? (
          <p className="text-xs text-destructive">{adaptersError}</p>
        ) : (
          <ul className="flex flex-col gap-1.5">
            {(adapters ?? []).map((adapter) => (
              <li
                key={adapter.id}
                className="flex items-start justify-between gap-3 rounded-md border border-border px-3 py-2"
              >
                <div className="min-w-0">
                  <p className="text-[13px] font-medium">{adapter.name}</p>
                  <p className="text-[11px] leading-relaxed text-muted-foreground">{adapter.description}</p>
                </div>
                <Badge
                  variant={
                    adapter.status === 'available' ? 'success' : adapter.status === 'planned' ? 'info' : 'outline'
                  }
                >
                  {adapter.status === 'available' ? '可用' : adapter.status === 'planned' ? '规划中' : '已停用'}
                </Badge>
              </li>
            ))}
          </ul>
        )}
      </SettingsSection>

      <SettingsSection
        icon={<Database className="size-3.5" aria-hidden />}
        title="备份与恢复"
        description="备份使用 SQLite 在线备份生成时间戳副本，不会覆盖已有文件；可从任意备份恢复数据库，恢复前会自动为当前数据库保存一份安全备份。"
        status={
          backend.database ? (
            <Badge variant={backend.database.pendingCount === 0 ? 'success' : 'warning'}>
              Schema v{backend.database.schemaVersion}
            </Badge>
          ) : undefined
        }
      >
        {backend.database ? (
          <dl className="divide-y divide-border">
            <PathRow label="数据库路径" value={backend.database.path} />
            <PathRow label="Schema 版本" value={`v${backend.database.schemaVersion} / 最新 v${backend.database.latestVersion}`} mono={false} />
            <PathRow
              label="已应用迁移"
              value={`${backend.database.appliedCount} 项，待执行 ${backend.database.pendingCount} 项`}
              mono={false}
            />
            <PathRow label="文件大小" value={formatBytes(backend.database.fileSizeBytes)} mono={false} />
          </dl>
        ) : null}

        <div className="flex flex-wrap items-center gap-2">
          <Button variant="outline" size="sm" onClick={() => void runBackup()} disabled={!backend.available || backupBusy}>
            {backupBusy ? '正在备份…' : '立即备份数据库'}
          </Button>
          <Button variant="ghost" size="sm" onClick={() => void loadBackups()} disabled={!backend.available || backupsLoading}>
            {backupsLoading ? '正在刷新…' : '刷新备份列表'}
          </Button>
        </div>

        {backup ? (
          <p className="break-all text-[11px] text-muted-foreground">
            最近备份：{backup.path}（{formatBytes(backup.sizeBytes)}，{formatDateTime(backup.createdAt)}）
          </p>
        ) : null}
        {backupError ? <p className="text-[11px] text-destructive">{backupError}</p> : null}

        <div className="flex flex-col gap-1.5">
          <p className="text-[12px] font-medium">从备份恢复</p>
          {backupsError ? (
            <p className="text-[11px] text-destructive">{backupsError}</p>
          ) : !backups || backups.length === 0 ? (
            <p className="text-[11px] text-muted-foreground">
              {backupsLoading ? '正在读取备份列表…' : '备份目录中暂无可恢复的 .db 备份。先点击「立即备份数据库」创建一份。'}
            </p>
          ) : (
            <ul className="flex flex-col gap-1.5">
              {backups.map((item) => (
                <li
                  key={item.path}
                  className="flex items-center justify-between gap-3 rounded-md border border-border px-3 py-2"
                >
                  <div className="min-w-0">
                    <p className="truncate text-[12px] font-medium">{item.fileName}</p>
                    <p className="text-[11px] text-muted-foreground">
                      {formatDateTime(item.createdAt)} · {formatBytes(item.sizeBytes)} ·{' '}
                      {item.schemaVersion > 0 ? `Schema v${item.schemaVersion}` : '无 Schema 版本'}
                    </p>
                    <p
                      className={cn(
                        'text-[11px]',
                        item.compatible ? 'text-muted-foreground' : 'text-destructive',
                      )}
                    >
                      {item.note}
                    </p>
                  </div>
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={!item.compatible || restoreBusy}
                    onClick={() => {
                      setRestoreError(null);
                      setRestoreTarget(item);
                    }}
                  >
                    恢复
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </div>

        {restoreError ? <p className="text-[11px] text-destructive">恢复失败：{restoreError}</p> : null}
        {restoreResult ? (
          <div className="rounded-md border border-border bg-accent/40 px-3 py-2 text-[11px] leading-relaxed">
            <p className="font-medium">已从备份恢复：{restoreResult.restoredFrom}</p>
            <p className="text-muted-foreground">
              Schema v{restoreResult.schemaVersion}
              {restoreResult.migrationsApplied > 0
                ? ` · 自动补跑 ${restoreResult.migrationsApplied} 项迁移`
                : ' · 无需补跑迁移'}
            </p>
            {restoreResult.safetyBackup ? (
              <p className="break-all text-muted-foreground">恢复前的安全备份：{restoreResult.safetyBackup}</p>
            ) : null}
          </div>
        ) : null}

        {!backend.available ? (
          <p className="text-[11px] text-muted-foreground">
            当前不在 Tauri 运行环境中，无法执行数据库备份与恢复。
          </p>
        ) : null}
      </SettingsSection>

      <SettingsSection
        icon={<ShieldAlert className="size-3.5" aria-hidden />}
        title="安全边界"
        description="清理动作仅作用于你明确确认的会话与产物；删除默认移入隔离区可随时恢复；不扫描整个磁盘；读取其他 AI 客户端数据始终只读；不注入、不控制、不结束其他进程。"
      >
        <p className="text-xs leading-relaxed text-muted-foreground">
          详细安全边界见 docs/SECURITY.md。
        </p>
      </SettingsSection>

      <SettingsSection
        icon={<Info className="size-3.5" aria-hidden />}
        title="关于"
      >
        <dl className="divide-y divide-border">
          <PathRow label="产品名称" value={backend.appInfo?.name ?? 'Aster'} mono={false} />
          <PathRow label="应用版本" value={backend.appInfo?.version ?? '0.1.0'} mono={false} />
          <PathRow label="Tauri 版本" value={backend.appInfo?.tauriVersion ?? '2.x'} mono={false} />
          <PathRow
            label="后台监测"
            value={backend.appInfo?.liveMonitoringAvailable ? '运行中' : '未启用'}
            mono={false}
          />
        </dl>
        <p className="text-[11px] leading-relaxed text-muted-foreground">
          最终交付形态为 Windows 10/11 x64 绿色便携 ZIP 版；便携模式仍依赖系统已安装的 WebView2 Runtime。
        </p>
      </SettingsSection>

      {dirOpen ? (
        <Modal title="更改数据目录" onClose={() => (dirBusy ? undefined : setDirOpen(false))} width={520}>
          <div className="flex flex-col gap-3 text-[12px]">
            <p className="leading-relaxed text-muted-foreground">
              新目录用于存放数据库、隔离区、配置、历史与备份。保存后写入指针文件，<strong>下次启动生效</strong>；可在此直接重启应用。填入程序默认的 data 目录可恢复默认位置。
            </p>
            <label className="flex flex-col gap-1 text-[11px] text-muted-foreground">
              新的数据目录（绝对路径）
              <Input
                value={dirInput}
                onChange={(event) => setDirInput(event.target.value)}
                placeholder="例如 D:\AsterData"
                disabled={dirBusy || dirResult !== null}
              />
            </label>
            <label className="flex items-center gap-2 text-[12px]">
              <input
                type="checkbox"
                checked={dirMigrate}
                disabled={dirBusy || dirResult !== null}
                onChange={(event) => setDirMigrate(event.target.checked)}
                className="size-3.5 accent-[hsl(var(--primary))]"
              />
              同时把现有数据库、隔离区、配置、历史和备份迁移到新目录
            </label>
            {dirError ? <p className="text-[11px] text-destructive">{dirError}</p> : null}
            {dirResult ? (
              <div className="rounded-md border border-border bg-accent/40 px-3 py-2 text-[11px] leading-relaxed">
                <p className="font-medium">已保存，新数据目录：{dirResult.dataDir}</p>
                <p className="text-muted-foreground">
                  {dirResult.migrated ? '现有数据已迁移到新目录。' : '未迁移现有数据，将在新目录创建全新的数据文件。'}
                </p>
                <p className="break-all text-muted-foreground">指针文件：{dirResult.locationFile}</p>
              </div>
            ) : null}
            <div className="flex justify-end gap-2 pt-1">
              {dirResult ? (
                <>
                  <Button variant="outline" size="sm" onClick={() => setDirOpen(false)} disabled={restarting}>
                    稍后重启
                  </Button>
                  <Button size="sm" onClick={() => void restartNow()} disabled={restarting}>
                    <RotateCcw className="size-3.5" aria-hidden />
                    {restarting ? '正在重启…' : '立即重启应用'}
                  </Button>
                </>
              ) : (
                <>
                  <Button variant="outline" size="sm" onClick={() => setDirOpen(false)} disabled={dirBusy}>
                    取消
                  </Button>
                  <Button size="sm" onClick={() => void submitDataDir()} disabled={dirBusy}>
                    {dirBusy ? '正在保存…' : '保存'}
                  </Button>
                </>
              )}
            </div>
          </div>
        </Modal>
      ) : null}

      <ConfirmDialog
        open={restoreTarget !== null}
        title="从备份恢复数据库"
        description={
          restoreTarget
            ? `将使用备份「${restoreTarget.fileName}」（${formatDateTime(restoreTarget.createdAt)}，${formatBytes(restoreTarget.sizeBytes)}）覆盖当前数据库。恢复前会自动把当前数据库备份到备份目录，之后界面数据会立即刷新。确认恢复？`
            : ''
        }
        confirmLabel="确认恢复"
        busy={restoreBusy}
        onCancel={() => setRestoreTarget(null)}
        onConfirm={() => void confirmRestore()}
      />
    </PageContainer>
  );
}