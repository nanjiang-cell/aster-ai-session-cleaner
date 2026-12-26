# DATABASE — Aster（AI Session Cleaner）

数据库：SQLite（`rusqlite` bundled，无需系统安装 SQLite）。
位置：`<运行时数据目录>/database/app.db`（开发模式为项目根 `data/`，便携模式为程序目录 `data/`）。

## 1. 迁移机制

- 迁移文件位于 `src-tauri/migrations/`，命名为 `000N_description.sql`。
- 迁移在编译期通过 `include_str!` 嵌入二进制（`src-tauri/src/database/migrations.rs` 中的 `MIGRATIONS` 常量）。
- 迁移记录表：

```sql
CREATE TABLE IF NOT EXISTS schema_migrations (
    version    INTEGER PRIMARY KEY,
    name       TEXT NOT NULL,
    checksum   TEXT NOT NULL,   -- FNV-1a 64 位十六进制
    applied_at TEXT NOT NULL    -- UTC ISO-8601
);
```

### 启动时的迁移流程

1. 创建 `schema_migrations`（如不存在）。
2. 读取已应用迁移。
3. **校验已应用迁移的校验和**：若与当前嵌入的 SQL 不一致，立即返回 `AppError::Migration` 并终止启动（不覆盖、不删除旧数据库）。
4. 对每个未应用的迁移：开启事务 → `execute_batch(sql)` → 写入 `schema_migrations` → 提交。任何一步失败都会回滚并返回 `migration_error`。
5. 记录 `journal_mode = WAL`、`foreign_keys = ON`、`busy_timeout = 5s`。

### 迁移规则

- **只追加，不修改**已发布的迁移文件（校验和会阻止修改）。
- 新迁移步骤：新增 `migrations/000N_xxx.sql` → 在 `MIGRATIONS` 追加条目 → 增加对应单元测试。
- 当前最新版本：`3`（`0001_init.sql`、`0002_session_attribution.sql`、`0003_session_source_identity.sql`）。

## 2. 实体关系

```text
agents ──< processes ──< agent_events
   │           │
   │           └──< sessions >── workspaces
   │                   │
   │                   └──< messages
   │                   │
   └──< artifacts >────┘ (workspace_id, session_id, agent_id)
          │
          └──< file_events
relations (多态：source_type/source_id → target_type/target_id)
quarantine, protection_rules, settings (独立表)
```

## 3. 表说明

### agents

AI Agent 的静态信息。

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `id` | TEXT PK | 内部 ID |
| `name` | TEXT | 展示名称 |
| `vendor` | TEXT | 厂商 |
| `adapter_id` | TEXT | 产生该记录的 Adapter |
| `executable_path` | TEXT | 可执行文件路径 |
| `metadata_json` | TEXT | 扩展字段（JSON） |
| `created_at` / `updated_at` | TEXT | UTC ISO-8601 |

### processes

进程**实例**。PID 会复用，不能作为永久唯一标识。

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `id` | TEXT PK | 内部实例 ID（UUID） |
| `agent_id` | TEXT FK → agents | 所属 Agent |
| `pid` | INTEGER | 进程号（仅用于关联，不是身份） |
| `started_at` | TEXT | 实例启动时间；`(pid, started_at)` 用于关联 |
| `ended_at` | TEXT | 退出时间，NULL 表示运行中 |
| `is_foreground` | INTEGER | 0/1 |
| `last_seen_at` | TEXT | 最近一次观察到的时间 |
| `metadata_json` | TEXT | 扩展字段 |

索引：`(pid, started_at)`、`agent_id`。

### agent_events

Agent 与进程实例的事件流。

| 字段 | 说明 |
| --- | --- |
| `id` | 自增主键 |
| `agent_id` / `process_instance_id` | 关联 Agent / 进程实例 |
| `event_type` | 事件类型 |
| `occurred_at` | 发生时间 |
| `payload_json` | 事件负载 |

### workspaces

工作空间（项目目录）。

| 字段 | 说明 |
| --- | --- |
| `id` | 主键 |
| `name` | 展示名称 |
| `path` | 原始路径 |
| `normalized_path` | 归一化路径（UNIQUE），用于去重 |
| `first_seen_at` / `last_seen_at` | 首次 / 最近发现时间 |
| `metadata_json` | 扩展字段 |

### sessions

AI 会话摘要。不同客户端格式不同，因此不硬编码客户端专属字段。

| 字段 | 说明 |
| --- | --- |
| `id` | 主键 |
| `agent_id` / `process_instance_id` / `workspace_id` | 关联对象（均可为 NULL） |
| `title` | 标题 |
| `source_format` | 来源格式（由 Adapter 决定，如 `claude-jsonl`、`codex-rollout`） |
| `source_path` | 来源文件路径 |
| `started_at` / `last_activity_at` | 时间 |
| `message_count` | 消息数 |
| `metadata_json` | 扩展字段 |

索引：`agent_id`、`workspace_id`、`last_activity_at`。

### messages

会话内的消息（P1 只建表，不写入真实会话内容）。

| 字段 | 说明 |
| --- | --- |
| `id` | 主键 |
| `session_id` | FK → sessions（ON DELETE CASCADE） |
| `sequence` | 会话内顺序，`UNIQUE(session_id, sequence)` |
| `role` | `user` / `assistant` / `system` / `tool` |
| `created_at` | 时间 |
| `content_excerpt` | 内容摘录 |
| `token_count` | Token 数（可空） |
| `metadata_json` | 扩展字段 |

### artifacts

AI 生成或修改的文件。

| 字段 | 说明 |
| --- | --- |
| `id` | 主键 |
| `workspace_id` / `session_id` / `agent_id` | 关联对象 |
| `path` | 原始路径 |
| `normalized_path` | 归一化路径（UNIQUE） |
| `size_bytes` | 大小 |
| `created_at` / `modified_at` | 时间 |
| `origin` | `ai_generated` / `ai_modified` / `ai_deleted` / `unknown` |
| `confidence` | 0.0–1.0，关联推断置信度 |
| `metadata_json` | 扩展字段 |

索引：`workspace_id`、`session_id`、`agent_id`。

### file_events

文件系统事件（P1 只建表，不写入真实监控数据）。

| 字段 | 说明 |
| --- | --- |
| `id` | 自增主键 |
| `artifact_id` / `agent_id` / `session_id` / `process_instance_id` | 关联对象 |
| `path` | 文件路径 |
| `event_type` | 事件类型 |
| `occurred_at` | 发生时间 |
| `evidence_json` | 证据（JSON） |

### relations

实体之间的多态关联，**保留证据与置信度**。

| 字段 | 说明 |
| --- | --- |
| `id` | 主键 |
| `source_type` / `source_id` | 源实体 |
| `target_type` / `target_id` | 目标实体 |
| `relation_type` | 关系类型（如 `session_artifact`） |
| `confidence` | 0.0–1.0 |
| `evidence_json` | 证据列表 |
| `created_at` | 创建时间 |

唯一约束：`(source_type, source_id, target_type, target_id, relation_type)`。

### quarantine

隔离记录（P1 不写入，仅预留结构）。

| 字段 | 说明 |
| --- | --- |
| `id` | 主键 |
| `original_path` / `quarantine_path` | 原始路径 / 隔离后路径（UNIQUE） |
| `size_bytes` / `sha256` | 文件大小 / 校验和 |
| `reason` | 隔离原因 |
| `state` | `quarantined` / `restored` / `purged` |
| `quarantined_at` / `restored_at` | 时间 |
| `metadata_json` | 扩展字段 |

### protection_rules

保护规则（P1 不写入，仅预留结构）。

| 字段 | 说明 |
| --- | --- |
| `id` | 主键 |
| `name` | 规则名称 |
| `rule_type` | `path_prefix` / `extension` / `glob` / `workspace` |
| `pattern` | 匹配模式 |
| `enabled` | 0/1 |
| `priority` | 优先级（数值越小越优先） |
| `description` | 说明 |
| `created_at` / `updated_at` | 时间 |

### settings

键值配置。

| 字段 | 说明 |
| --- | --- |
| `key` | 主键 |
| `value_json` | JSON 值 |
| `updated_at` | 更新时间 |

## 4. 设计约定

- **PID 不是永久唯一标识**：进程实例用 `processes.id`，并用 `(pid, started_at)` 关联。
- **文件关联保留证据与置信度**：`artifacts.confidence` + `artifacts.evidence` 风格字段，以及 `relations` 表。
- **不假设客户端会话格式相同**：`sessions.source_format` + `metadata_json`，由 Adapter 解释。
- **时间统一 UTC ISO-8601**（秒精度，`Z` 结尾）。
- **扩展字段统一 `metadata_json` / `payload_json` / `evidence_json`**，避免频繁改表。

## 5. 备份与恢复

- 备份：`Database::backup_to_dir()` 使用 SQLite `VACUUM INTO` 在 `backups/` 生成 `ai-session-cleaner-YYYYMMDD-HHMMSS.db`；若同名文件已存在则追加序号，**从不覆盖**。
- 恢复：`Database::restore_from_backup()` 在 P1 返回 `AppError::NotImplemented`。后续阶段实现时需先校验备份文件、再原子替换，并保留回滚点。

## 6. 当前迁移清单

| 版本 | 名称 | 文件 | 内容 |
| --- | --- | --- | --- |
| 1 | `init` | `migrations/0001_init.sql` | 13 张基础表 + 索引 |
| 2 | `session_attribution` | `migrations/0002_session_attribution.sql` | Agent 产品/实例字段、会话归属/状态/收藏/标签、`session_attribution_history` |
| 3 | `session_source_identity` | `migrations/0003_session_source_identity.sql` | 会话源标识去重、源状态/内容支持、工作空间来源与路径可访问性 |

## 7. 会话归属与源标识（迁移 0002 / 0003）

### 7.1 规范名称与现有表的对应（不重复建表）

| 规范建议名 | 实际实现 | 说明 |
| --- | --- | --- |
| `agent_products` | 既有 `agents` | 扩展 `icon_key`（客户端图标分类）、`product_key`（唯一，部分索引） |
| `agent_instances` | 既有 `processes` | 扩展 `instance_status`（`running`/`exited`/`unknown`，按 `ended_at` 回填）；PID 仍不是永久标识，实例用 `processes.id` |
| `workspaces` | 既有 `workspaces` | 0003 扩展 `source`（`metadata`/`manual`/`instance_cwd`/`unknown`）、`path_accessible`（0/1） |
| `sessions` | 既有 `sessions` | 0002 扩展归属/状态/收藏/标签/来源；0003 扩展源标识与源状态 |
| `session_messages` | 既有 `messages` | 复用，不重建；0002 补 `(session_id, created_at)` 索引 |
| `session_relations` | 既有 `relations` | 复用多态关系表（含 `evidence_json`、`confidence`、唯一约束），不重复建表；归属/工作空间变更历史单独存 `session_attribution_history` |

### 7.2 `sessions` 新增列（0002）

| 列 | 约束/默认值 | 说明 |
| --- | --- | --- |
| `attribution` | `'attributed'` / `'unassigned'`，默认 `'unassigned'` | 是否已归属到 Agent 产品；迁移时按 `agent_id IS NOT NULL` 回填 |
| `attribution_source` | `'adapter'` / `'manual'` / `'unknown'` | 归属方式 |
| `attribution_confidence` | 0.0–1.0 | 归属可信度 |
| `workspace_source` | `'metadata'` / `'manual'` / `'unknown'` | 工作空间关联来源 |
| `session_status` | `'active'` / `'idle'` / `'ended'` / `'unknown'` | 会话状态（无法确认时保持 `unknown`，不伪造） |
| `is_favorite` | 0/1 | 收藏（Aster 本地索引） |
| `tags_json` | JSON 数组文本，默认 `'[]'` | 标签 |

索引：`idx_sessions_agent_activity(agent_id, last_activity_at DESC)`、`idx_sessions_workspace_activity(workspace_id, last_activity_at DESC)`、`idx_sessions_attribution(attribution)`、`idx_messages_session_created(session_id, created_at)`。

### 7.3 `sessions` 新增列（0003）

| 列 | 约束/默认值 | 说明 |
| --- | --- | --- |
| `source_session_id` | TEXT，可空 | 客户端稳定会话 ID（绝不是 PID）；与 `source_format` 组成源身份 |
| `source_status` | `'available'`/`'missing'`/`'unreadable'`/`'unsupported'`/`'unknown'`，默认 `'unknown'` | 源文件可用性；不可用时保留索引并说明原因，不编造内容 |
| `source_status_reason` | TEXT，默认 `''` | 源不可用的具体原因 |
| `content_support` | `'supported'`/`'unsupported'`/`'unavailable'`，默认 `'unsupported'` | 适配器是否可解析该来源的消息内容（迁移存量行默认按“不支持”处理，不夸大） |

去重唯一索引：`idx_sessions_source_identity ON sessions(source_format, source_session_id) WHERE source_session_id IS NOT NULL`。相同 `(source_format, source_session_id)` 的重复索引记录会被拒绝（迁移/写入时）；没有 `source_session_id` 的记录无法证明是重复，允许并存。**不按标题或时间去重。**

### 7.4 `session_attribution_history`（0002）

| 列 | 说明 |
| --- | --- |
| `id` | 自增主键 |
| `session_id` | FK → `sessions(id)`，`ON DELETE CASCADE` |
| `actor` | `'system'` / `'user'` |
| `action` | `'assigned'` / `'reassigned'` / `'unassigned'` / `'workspace_linked'` / `'workspace_unlinked'` |
| `previous_agent_id` / `new_agent_id` | FK → `agents(id)`，`ON DELETE SET NULL` |
| `previous_workspace_id` / `new_workspace_id` | FK → `workspaces(id)`，`ON DELETE SET NULL` |
| `evidence_json` | 关联依据（JSON） |
| `created_at` | UTC ISO-8601 |

索引：`(session_id, created_at)`、`(new_agent_id)`。该表同时承担“会话关联证据与修改历史”的职责；`relations` 继续保存可验证的实体关系（如 `agent_session`、`session_workspace`），两者在手动关联时同时写入。

### 7.5 兼容与安全

- 0002/0003 只做 `ALTER TABLE ADD COLUMN`、`CREATE INDEX`、`CREATE TABLE` 与回填 `UPDATE`，不删除、不重建旧表；存量行全部保留，新列使用安全默认值。
- 迁移在事务中执行；校验和（FNV-1a 64）保护已应用迁移；失败回滚并中止启动。
- 外键 `ON DELETE SET NULL` / `CASCADE` 保证不会因删除 Agent/工作空间记录而留下错误的归属；`attribution` 字段需应用层同时维护（当前 P1 仅演示数据，无写入）。
- 演示数据只存在于前端内存 store，**不会写入这些表**。
