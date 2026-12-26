# ARCHITECTURE — Aster（AI Session Cleaner）

## 1. 技术栈

| 层 | 技术 | 版本 |
| --- | --- | --- |
| 桌面框架 | Tauri | 2.13.1（`tauri-build` 2.8.1） |
| 前端框架 | React | 19.3.1 |
| 语言 | TypeScript（strict） | 5.9.3 |
| 构建 | Vite | 8.4.6（`@vitejs/plugin-react` 6.4.0） |
| 样式 | Tailwind CSS 4（`@tailwindcss/vite`） | 4.3.5 |
| 组件 | shadcn/ui 风格（cva + tailwind-merge + clsx） | class-variance-authority 0.7.1 |
| 状态 | Zustand | 5.1.1 |
| 路由 | React Router（HashRouter） | 7.18.8 |
| 图标 | Lucide React | 1.96.0 |
| 后端 | Rust（stable） | rustc 1.101.0，`x86_64-pc-windows-gnu` |
| 数据库 | SQLite（`rusqlite` bundled） | rusqlite 0.44.0 |
| 序列化 | serde / serde_json | 1.0 |
| 错误 | thiserror | 2.0 |
| 时间 | chrono | 0.4 |
| 测试 | Vitest（前端）/ `cargo test`（Rust） | Vitest 5.1.2 |

## 2. 分层架构

```text
┌─────────────────────────────────────────────────────────────┐
│  React UI  (src/features/*, src/components/*)               │
│   页面组件只依赖 DataServices 接口与 UI 状态                  │
└───────────────┬──────────────────────────────┬──────────────┘
                │                              │
                ▼                              ▼
   DataServices (src/services/contracts.ts)   Tauri IPC 封装
     └─ demo provider (P1)                      (src/services/tauri/ipc.ts)
     └─ live provider (后续阶段)                      │
                                                     ▼ invoke
┌─────────────────────────────────────────────────────────────┐
│  Rust commands  (src-tauri/src/commands)                    │
│   薄入口，只做参数校验与状态调用                              │
└───────────────┬─────────────────────────────────────────────┘
                ▼
┌─────────────────────────────────────────────────────────────┐
│  services (AppState, RuntimePaths)                          │
│  database (Database, migrations, backup)                    │
│  models / errors / events / utils                           │
└─────────────────────────────────────────────────────────────┘
```

### 2.1 前端目录职责

| 目录 | 职责 |
| --- | --- |
| `src/app/` | `App.tsx`（页面与详情面板编排）、`router.tsx`（HashRouter 路由）、`providers/`（主题、数据服务） |
| `src/components/layout/` | `AppShell`（三栏布局）、`Topbar`（标题、搜索入口、主题、设置、后端状态） |
| `src/components/navigation/` | `Sidebar`（10 个主导航）、`GlobalSearch`（Ctrl+K 搜索弹层） |
| `src/components/common/` | `PageContainer`/`PageHeader`/`SectionTitle`、`LoadingState`/`EmptyState`/`ErrorState`、`DetailPanel`、`DemoDataBadge`、`AgentStateBadge` |
| `src/components/ui/` | shadcn/ui 风格基础组件：button / input / card / badge / scroll-area / separator |
| `src/features/<domain>/` | 各页面与对应详情面板（dashboard / agents / sessions / workspaces / artifacts / relations / storage-analysis / quarantine / protection / settings） |
| `src/services/` | `contracts.ts` 数据服务接口；`demo/` 演示实现；`tauri/` IPC 封装 |
| `src/stores/` | `ui-store.ts`（主题、详情面板、搜索、选中项）；`backend-store.ts`（AppInfo / 路径 / 数据库状态 / 迁移） |
| `src/types/` | `domain.ts` 领域模型；`ipc.ts` IPC 契约 |
| `src/hooks/` | `useAsync`（loading / error / data / reload） |
| `src/utils/` | `cn`（类名合并）、`format`（字节、时间、百分比、路径） |
| `src/styles/` | Tailwind CSS 4 入口与设计令牌（浅色 / 深色） |

### 2.2 Rust 模块职责

| 模块 | 职责 |
| --- | --- |
| `main.rs` | 二进制入口，调用 `ai_session_cleaner_lib::run()`；release 关闭控制台子系统 |
| `lib.rs` | 启动编排：解析路径 → 创建目录 → 打开数据库并迁移 → 创建窗口（指定 WebView2 数据目录）→ 注册 `AppState` → 发出 `app://ready` |
| `commands/` | Tauri 命令入口：`get_app_info`、`get_runtime_paths`、`get_database_status`、`list_schema_migrations`、`backup_database` |
| `models/` | 与前端共享的数据结构（camelCase 序列化）：`app_info`、`database`、`domain` |
| `services/` | `AppState`（路径 + 数据库）；`paths.rs`（便携模式路径解析） |
| `database/` | `Database`（连接、迁移应用、状态查询、备份、恢复预留）；`migrations.rs`（嵌入式迁移清单与记录查询） |
| `events/` | `app://ready` 事件契约；预留 `monitoring://tick`（P1 不发送） |
| `errors/` | `AppError`（统一错误类型，序列化为 `{ code, message }`） |
| `utils/` | `checksum.rs`（FNV-1a 64 迁移校验和）、`time.rs`（UTC ISO-8601） |

## 3. 前后端通信

### 3.1 命名规范

- 命令名：`snake_case`，按领域前缀：`get_*`、`list_*`、`backup_*`。
- 请求参数：camelCase 字段（Tauri 自动映射 Rust 的 snake_case 参数）。
- 响应数据：`#[serde(rename_all = "camelCase")]`。
- 枚举值：`#[serde(rename_all = "snake_case")]`（如 `file_active`、`ai_generated`）。

### 3.2 错误规范

Rust `AppError` 序列化为：

```json
{ "code": "database_error", "message": "数据库错误：…" }
```

错误码：`database_error`、`io_error`、`path_error`、`migration_error`、`invalid_input`、`not_implemented`、`serialization_error`、`internal_error`。

前端 `invokeCommand` 把所有失败统一转成 `IpcError { code, message }`；不在 Tauri 运行时内调用时返回 `ipc_unavailable`。前端**不假设**后端一定成功：`useAsync` 暴露 `loading / error / data / reload`，页面统一用 `LoadingState` / `ErrorState` / `EmptyState` 渲染。

### 3.3 类型一致性

- 领域类型定义在 `src/types/domain.ts`，IPC 类型定义在 `src/types/ipc.ts`。
- Rust 侧对应结构在 `src-tauri/src/models/`，字段名、枚举值与之逐一对应。
- 当前阶段（P1）没有代码生成步骤；修改任一侧的契约时必须同步更新另一侧，并在 `docs/TESTING.md` 中记录。

### 3.4 当前命令清单

| 命令 | 返回 | 说明 |
| --- | --- | --- |
| `get_app_info` | `AppInfo` | 名称、版本、Tauri 版本、数据模式、schema 版本、是否有实时监测（P1 恒为 false） |
| `get_runtime_paths` | `RuntimePathsInfo` | 解析后的运行时目录与 `portable.flag` 状态 |
| `get_database_status` | `DatabaseStatus` | 数据库路径、schema 版本、迁移计数、文件大小 |
| `list_schema_migrations` | `SchemaMigrationInfo[]` | 已应用迁移（版本、名称、校验和、时间） |
| `backup_database` | `BackupResult` | 在 `backups/` 生成时间戳副本（不覆盖已有文件） |

### 3.5 事件

| 事件 | 载荷 | 说明 |
| --- | --- | --- |
| `app://ready` | `{ dataMode, schemaVersion }` | 启动完成时发出 |
| `monitoring://tick` | — | 预留，P1 不发送 |

## 4. 启动流程

1. `RuntimePaths::resolve_for_current_process()` 解析数据目录（见第 5 节）。
2. `ensure_directories()` 创建 `data/{database,config,history,cache,logs,quarantine,backups}`。
3. `Database::open()` 打开 `data/database/app.db`，设置 `foreign_keys = ON`、`journal_mode = WAL`、`busy_timeout = 5s`。
4. `apply_pending_migrations()` 校验已应用迁移的校验和，逐个在事务中执行未应用的迁移并写入 `schema_migrations`。
5. 创建 `data/cache/webview2` 作为 WebView2 用户数据目录。
6. 按 `tauri.conf.json` 中的窗口配置创建主窗口（配置里 `create: false`，由代码显式创建以设置数据目录）。
7. 注册 `AppState`，发出 `app://ready`。

任何一步失败都会返回错误并终止启动，**不会**删除或覆盖已有数据库。

## 5. 便携模式路径解析

解析顺序（`src-tauri/src/services/paths.rs`）：

1. 环境变量 `AI_SESSION_CLEANER_DATA_DIR`（最高优先级，用于测试 / 调试）
2. 可执行文件同目录存在 `portable.flag` → 便携模式，数据目录 = `<exe_dir>/data`
3. Debug 构建 → 开发模式，数据目录 = `<工作区根>/data`（`CARGO_MANIFEST_DIR` 的上级）
4. Release 构建且无 flag → 数据目录 = `<exe_dir>/data`（仍然不写 AppData）

设计要点：

- 程序目录与数据目录分离；不依赖固定盘符；不默认写 AppData。
- 不注册系统服务、不创建计划任务、不自动开机启动、不要求管理员权限。
- WebView2 数据目录同样指向运行时数据目录，避免默认写入 `%LOCALAPPDATA%`。

## 6. 数据服务扩展方案

```ts
// src/services/contracts.ts
export interface DataServices {
  kind: 'demo' | 'live';
  agents: AgentService;
  sessions: SessionService;
  workspaces: WorkspaceService;
  artifacts: ArtifactService;
  relations: RelationService;
  storage: StorageService;
  dashboard: DashboardService;
  activity: ActivityService;
  quarantine: QuarantineService;
  protection: ProtectionService;
  adapters: AdapterService;
  search: SearchService;
}
```

P1 在 `DataProvider` 中注入 `demoDataServices`。后续阶段新增 `liveDataServices`（内部调用 Tauri IPC 命令）后，只需在 `src/app/providers/data-provider.tsx` 切换默认值，页面无需改动。

## 7. 后续阶段的扩展点

| 扩展点 | 位置 | 说明 |
| --- | --- | --- |
| 后台监测任务 | `src-tauri/src/services/` | 新增监测服务与线程 / 定时器，通过 `events` 发送 `monitoring://tick` |
| 客户端 Adapter | `src-tauri/src/services/adapters/` | 每个客户端一个 Adapter，负责读取其会话目录；`sessions.source_format` 记录来源 |
| 数据库迁移 | `src-tauri/migrations/000N_*.sql` + `database/migrations.rs` | 只追加、不修改已发布迁移 |
| 数据库恢复 | `Database::restore_from_backup` | P1 返回 `NotImplemented`，后续阶段实现并做好校验与回滚 |
| 新 Tauri 命令 | `src-tauri/src/commands/` | 在 `lib.rs` 的 `generate_handler!` 注册，并在 `src/services/tauri/ipc.ts` 封装 |
| 新页面 | `src/features/<domain>/` + `src/app/router.tsx` + `src/app/App.tsx` + `src/components/navigation/sidebar.tsx` | 四处同步添加路由与导航 |

## 8. 已知技术约束

- 本机工具链使用 `x86_64-pc-windows-gnu`（而非 MSVC）：C 盘不可写入 VS Build Tools / Windows SDK。详见 `docs/DEVELOPMENT.md`。
- 工作区路径包含空格，GNU `windres` 无法处理带空格的 `OUT_DIR`，因此需要把 `CARGO_TARGET_DIR` 指向无空格的目录联接。
- `Cargo.toml` 的 `[lib] crate-type = ["rlib"]`：桌面端不需要 `cdylib` / `staticlib`，且 GNU ld 链接 `cdylib` 时会导出序号溢出。
- 链接时会出现一条无害警告 `ld.exe: .rsrc merge failure: multiple non-default manifests`（GNU 工具链已知现象）。

## 9. 会话管理模块（V2 重构）

### 9.1 信息架构

```text
Agent 产品 (Agent: iconKey / instances[] / 聚合状态与计数)
  └── 工作空间 (Workspace: 会话按 workspaceId 分组；未识别工作空间 = workspaceId null)
        └── 会话 (Session: sourceSessionId / status / isFavorite / tags / 归属字段)
              ├── 消息 (MessagePreview；contentSupport 决定是否可读)
              └── 关联文件 (Artifact，含 origin / confidence / evidence)
```

- **归属**：会话归属 `agentId`（产品级）；`instanceId` 是可选关联；无 `agentId` 的会话进入独立的未归属区域，不猜测、不自动分配。
- **工作空间**：关联来源为 `metadata` / `manual` / `unknown`；无法确认时归入「未识别工作空间」分组，可在详情中手动关联（写入 `session_attribution_history` 与 `relations`）。
- **进程退出**：历史会话绑定 Agent 产品，实例退出不删除会话（演示数据中 `agent-demo-5` 已退出但保留会话）。
- **去重**：仅按 `(sourceFormat, sourceSessionId)`，不按标题/时间（demo store 的 `dedupeSessions` + 数据库唯一部分索引）。
- **不可用来源**：`sourceStatus`（missing/unreadable/unsupported/unknown）与 `contentSupport`（supported/unsupported/unavailable）显式展示，不伪造内容、不删除索引。

### 9.2 数据流与状态

```text
SessionsPage (URL: ?agent=<id|unassigned>&selected=<id>)
  ├─ useAsync(services.agents.listAgents)        → AgentSelector / 默认选择最近使用 Agent
  ├─ AgentSessionsView
  │    ├─ listAgentSessions(agentId, options)    → 仅当前 Agent 的会话（搜索/排序/时间/标签/收藏）
  │    ├─ listWorkspaces({ agentId })            → 工作空间分组
  │    └─ search.search(term)（scope=global 时） → 全局命中，保留 agentName / workspaceName / timestamp
  ├─ UnassignedSessions → listUnassignedSessions(options)
  └─ SessionDetailPanel（右侧，默认隐藏，选择会话即打开）
       ├─ getSession / getAttributionHistory / listArtifacts({sessionId}) / listRelations
       └─ setFavorite / setTags / assignToAgent / linkWorkspace → bump(revision) 触发重载
```

- **Zustand `session-store`**（`src/stores/session-store.ts`）：`selectedAgentId`（localStorage 记忆上次选择）、`selectedSessionId`、`collapsedWorkspaceKeys`（`<agentId>::<workspaceId|__none__>`，缺省为展开）、`searchQuery`、`searchScope`（`agent` | `global`）、`statusFilter`（`all` | `active` | `ended` | `favorite`）、`sortMode`、`tagFilter`、`timeRange`、`notice`。
- **`ui-store`**：`detailPanelOpen` 默认 `false`（详情默认隐藏）；`select(id)` 在选中非空时自动打开；`session-store.selectSession` 同样会打开详情面板。
- **`data-revision`**：演示数据变更（收藏、标签、手动关联）后 `bump()` 使相关 `useAsync` 重新加载。
- **URL 同步**：`/sessions?agent=` 与 `?selected=` 由 `SessionsPage` 的 effect 同步进 store；全局搜索（Ctrl+K）跳转仍带 `agent` 作用域，不改变归属。

### 9.3 组件拆分（`src/features/sessions/`）

| 组件 | 职责 |
| --- | --- |
| `SessionsPage.tsx` | 页面编排：URL 同步、默认 Agent、Ctrl+F、toast、选中态渲染 `AgentSessionsView` / `UnassignedSessions` |
| `AgentSelector.tsx` | 横向 Agent 切换栏：客户端图标、名称、会话数、工作空间数、运行状态点、选中态；末尾「未归属会话」入口 |
| `SessionToolbar.tsx` | 搜索框（标题/消息内容/工作空间路径/会话 ID）、作用域切换（当前 Agent / 全局）、筛选（全部/进行中/已结束/收藏）、排序（最近活动/创建时间/名称/所属工作空间）、时间范围、标签、清除筛选 |
| `WorkspaceGroup.tsx` | 工作空间分组头（折叠/展开、名称、路径、路径不可访问提示、会话数、最近活动）与分组会话列表；`workspace === null` 渲染「未识别工作空间」 |
| `SessionListItem.tsx` | 紧凑双行会话行（标题 + 相对时间；最后消息摘要 / 内容不可用说明）；收藏、更多菜单（查看详情、复制会话 ID、复制来源路径、打开工作空间、关联工作空间…、收藏） |
| `UnassignedSessions.tsx` | 未归属会话独立区域（识别状态徽章、搜索/筛选/排序、选择查看详情） |
| `SessionDetailPanel.tsx` | 详情：基本信息、来源与内容状态、标签、手动关联（Agent / 工作空间）、关联信息、会话内容、关联文件、归属修改历史 |
| `SessionMessagePreview.tsx` | 消息预览；不支持解析或源不可用时显示明确说明 |
| `SessionRelationPanel.tsx` | 运行实例、工作空间路径、归属方式/可信度、关联依据、关联关系列表 |
| `session-badges.tsx` | 状态/归属/识别/来源状态徽章与文案常量 |

### 9.4 交互与性能

- 会话行：点击选中（再次点击不会清空）；悬停显示收藏与「更多」；选中后自动打开详情面板。
- 工作空间：单项折叠/展开；「全部折叠 / 全部展开」（`setWorkspaceGroupsCollapsed`）。
- 键盘：`Ctrl+K` 全局搜索（已有）；`Ctrl+F` 聚焦会话搜索（`Esc` 失焦）；`↑/↓` 在可见会话间移动、`Enter` 打开、`Ctrl+Shift+F` 切换收藏（`useSessionListKeyboard`，输入框内不拦截方向键）。
- 搜索输入 180ms 防抖（`useDebouncedValue`）；会话列表按 20 条分页（「显示更多」）；切换 Agent/筛选重置分页。
- 切换 Agent：清空当前会话选中、更新分组与统计、关闭/清空不属于该上下文的详情内容。
- 反馈：轻量 toast（`notice`，2.6s 自动消失），用于复制、收藏、标签、手动关联结果。

### 9.5 演示数据与真实数据边界

- 所有会话/消息/文件数据来自 `src/services/demo/`（`agents.seed.ts`、`sessions.seed.ts`、`dataset.ts`、`store.ts`），页面均带「演示数据」标识。
- 演示数据包含：多实例 Agent（A 有 2 个实例）、多工作空间 Agent、已退出 Agent 及其历史会话、2 条未归属会话、1 条源文件缺失会话、1 条格式不支持会话、1 条重复索引用例（store 去重）、24 条历史会话（分页）、1 个路径不可访问工作空间。
- 未实现真实客户端解析；`contentSupport === 'unsupported'` 时只展示说明；无真实 Codex / Claude Code 数据被读取或声称读取。
- 手动关联、收藏、标签只修改内存演示 store，不写入 SQLite，也不修改任何客户端原始文件。
