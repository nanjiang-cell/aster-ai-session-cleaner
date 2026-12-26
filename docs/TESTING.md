# TESTING — Aster（AI Session Cleaner）

> 本文件记录实际执行的测试与验证结果。**只有实际执行并通过的项目才标记为 PASS。**
> 最近更新：会话管理模块 V2 重构 + 数据库迁移 0002 / 0003。

## 1. 测试策略

| 层级 | 工具 | 覆盖范围 |
| --- | --- | --- |
| 类型检查 | TypeScript `tsc --noEmit`（strict） | 全部前端源码与测试 |
| 前端单元测试 | Vitest 5（node 环境） | 格式化工具、演示数据服务契约、会话归属/搜索/去重/手动关联、IPC 错误类型 |
| 前端构建 | Vite 8 | 生产构建成功、产物生成 |
| Rust 静态检查 | `cargo check`（`x86_64-pc-windows-gnu`） | 全部 Rust 代码 |
| Rust 单元测试 | `cargo test`（`x86_64-pc-windows-gnu`） | 错误序列化、领域枚举、校验和、时间、路径解析（便携模式）、数据库迁移 / 升级保数据 / 幂等 / 校验和 / 去重唯一索引 / 备份 / 恢复预留 |
| 端到端验证 | 真实 Tauri 窗口 + UI Automation | 启动、导航、Agent 选择、工作空间折叠、会话选择、详情开关、主题、搜索、快捷键、未归属区 |
| 视觉验证 | headless Edge 截图（浅色 / 深色 × 10 页面）+ 真实窗口截图 | 全部页面渲染 + 最大化 / 正常窗口 |

## 2. 测试命令

```powershell
cd "E:\X\Desktop\AI-Out put\output\AI-Session-Cleaner"

# 一键运行全部检查（TypeScript + Vitest + Vite build + cargo check + cargo test）
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\verify.ps1

# 或逐个运行
. .\scripts\dev-env.ps1
npx tsc --noEmit
npx vitest run
npm run build
cargo check --manifest-path src-tauri\Cargo.toml --target x86_64-pc-windows-gnu
cargo test  --manifest-path src-tauri\Cargo.toml --target x86_64-pc-windows-gnu
```

> 运行 `cargo test` 前请先关闭正在运行的 `Aster.exe`，否则 target 目录中的 exe 被占用会导致 `os error 32`。

## 3. 当前测试结果（V2 会话模块完成时）

| 检查项 | 结果 | 详情 |
| --- | --- | --- |
| 环境预检 | PASS | Windows 11 26100 x64、WebView2 154.0.4258.48、NTFS、写权限正常；Rust / MinGW 位于 E 盘工具目录 |
| `npx tsc --noEmit` | PASS | exit 0，无类型错误 |
| `npx vitest run` | PASS | 3 个测试文件，37 项测试全部通过 |
| `npm run build` | PASS | Vite 8 生产构建成功 |
| `cargo check --target x86_64-pc-windows-gnu` | PASS | exit 0 |
| `cargo test --target x86_64-pc-windows-gnu` | PASS | 22 项单元测试全部通过（0 failed） |
| `cargo build --release --features custom-protocol` | PASS | 生成发布版 exe（约 4.5 MB）+ `WebView2Loader.dll` |
| SQLite 迁移 | PASS | 新库应用 0001→0002→0003（version 3，3 项迁移记录）；旧 v1 库升级保留数据并回填归属；重复打开幂等；校验和篡改中止启动 |
| 去重唯一索引 | PASS | 相同 `(source_format, source_session_id)` 第二次插入被唯一索引拒绝；`source_session_id IS NULL` 可重复并存；不同格式同 ID 视为不同来源 |
| 真实窗口启动（发布版） | PASS | 通过桌面快捷方式启动，标题 `Aster`，无控制台窗口，`responding=True` |
| 会话页：默认 Agent 选择 | PASS | 打开 `/sessions` 自动选中最近活跃的 Agent（示例编码助手 A），不需要手动选择 |
| Agent 切换只显示自身会话 | PASS | 切换到「示例编码助手 B」后列表仅显示「补充集成测试」「生成 API 参考文档」；「重构订单创建流程」（A 的会话）不再出现 |
| 工作空间折叠 / 展开 | PASS | 点击「折叠工作空间 订单服务」后该分组会话隐藏，按钮变为「展开工作空间 订单服务」；再次点击恢复；页面有「全部折叠 / 全部展开」 |
| 会话选择与详情面板 | PASS | 详情面板默认隐藏（顶栏显示「显示详情」）；点击会话行后自动打开，显示基本信息 / 标签 / 关联信息 / 关联依据 / 会话内容 / 关联文件（4）/ 归属修改历史 |
| 详情面板隐藏 | PASS | 点击顶栏「隐藏详情」后显示「显示详情」；再次可恢复 |
| 未归属会话区 | PASS | 点击「未归属会话」显示 2 条未归属会话与「不会自动分配」说明，不并入任何 Agent |
| 全局搜索（会话页作用域） | PASS | 当前 Agent 范围搜索「订单」不含其他 Agent 的会话；切换「全局」后结果含「补充集成测试 · 示例编码助手 B · 订单服务」，归属不变 |
| 快捷键 | PASS | Ctrl+F 聚焦会话搜索输入框（UIA 焦点为「搜索会话」）；Esc 失焦；↑/↓ + Enter 选择并打开会话详情；Ctrl+Shift+F 切换聚焦会话的收藏（出现「已收藏 / 已取消收藏」提示） |
| 浅色 / 深色主题 | PASS | 真实窗口切换：跟随系统 → 浅色 → 深色；headless Edge 截图验证 10 页面 × 双主题共 20 张 |
| 正常窗口 / 最大化 | PASS | 1024 级正常窗口与 2582×1550 最大化截图均渲染正确（150% 缩放） |
| 多 Agent / 多工作空间 / 大量会话 | PASS | 5 个 Agent 产品 + 未归属；A 有 2 个工作空间、2 个实例、28 个会话（>20 显示分页「显示更多」）；已退出 Agent 保留 1 个历史会话 |
| 源不可用状态 | PASS | 「旧的构建排查会话」显示「源文件不存在 / 来源不可用，无法读取消息内容」；不展示伪造内容 |
| 格式不支持状态 | PASS | 未归属会话「未识别的会话片段」contentSupport = unsupported，详情显示「当前客户端格式暂不支持内容解析」 |
| 设置页后端数据 | PASS | 显示 portable 模式、`Aster\data\database\app.db`、Schema v3、迁移 3 项 / 待执行 0 项（来自数据库状态） |
| 数据库备份（IPC 端到端） | PASS | 点击「立即备份数据库」生成时间戳备份文件，可独立打开 |
| 数据库恢复 | NOT TESTED（设计上未实现） | `restore_from_backup` 返回 `NotImplemented`，有单元测试覆盖该行为 |
| 便携 ZIP 打包 | NOT TESTED | 属于 P2；当前便携目录 `output\Aster\` 已可运行 |
| 文件活动记录（file_events） | NOT TESTED | 表已预留，演示数据以关联文件证据展示，无真实文件监控 |
| 真实客户端会话读取 | NOT TESTED（P1 明确不实现） | 全部为演示数据；无 Codex / Claude Code / DeepSeek 真实解析 |

## 4. 单元测试清单

### Rust（22 项）

| 模块 | 测试 | 验证内容 |
| --- | --- | --- |
| `errors` | `serializes_code_and_message` | `AppError` 序列化为 `{code, message}` |
| `errors` | `not_implemented_has_stable_code` | 错误码稳定 |
| `models::domain` | `activity_state_serializes_as_snake_case` | 状态枚举 snake_case |
| `models::domain` | `process_identity_uses_camel_case` | 进程实例 camelCase 字段 |
| `models::domain` | `session_enums_serialize_as_snake_case` | SessionStatus / SessionAttribution / AttributionSource / WorkspaceLinkSource / SessionRecognitionStatus / SessionSourceStatus / SessionContentSupport |
| `utils::checksum` | `known_vectors` | FNV-1a 64 已知向量 |
| `utils::checksum` | `is_stable_and_hex` | 校验和稳定且为 16 位十六进制 |
| `utils::time` | `now_is_utc_iso8601` | UTC ISO-8601 格式 |
| `services::paths` | `portable_flag_places_data_next_to_executable` | `portable.flag` → `<exe_dir>/data` |
| `services::paths` | `release_without_flag_still_avoids_appdata` | 无 flag 的 release 也不写 AppData |
| `services::paths` | `override_wins_over_portable_flag` | 环境变量覆盖优先级最高 |
| `services::paths` | `debug_without_flag_uses_workspace_data_dir` | Debug 使用工作区 `data/` |
| `services::paths` | `ensure_directories_creates_expected_layout` | 创建全部运行时子目录 |
| `database::migrations` | `migrations_are_strictly_increasing` | 迁移版本严格递增（3 个） |
| `database::migrations` | `migration_sql_is_not_empty` | 迁移 SQL 非空 |
| `database` | `fresh_database_applies_initial_migration` | 新库自动应用全部迁移（version 3），14 张表存在，迁移 0002/0003 新列存在 |
| `database` | `reopening_database_is_idempotent` | 重复打开幂等，不重复执行迁移 |
| `database` | `upgrades_v1_database_without_losing_data` | 仅含 0001 的旧库升级到 3：旧 Agent / 进程 / 工作空间 / 会话保留；有 agent 的会话回填 attributed，无 agent 的保持 unassigned（不猜测）；旧进程标记 exited；新历史表存在 |
| `database` | `duplicate_source_identity_is_rejected_but_missing_source_id_is_allowed` | `(source_format, source_session_id)` 唯一索引拒绝重复；NULL 可重复；不同格式同 ID 可共存 |
| `database` | `checksum_mismatch_aborts_startup` | 已应用迁移被篡改时中止启动 |
| `database` | `backup_creates_independent_readable_copy` | `VACUUM INTO` 生成可独立打开的副本 |
| `database` | `restore_is_reserved_but_not_implemented` | 恢复接口返回 `NotImplemented` |

### 前端（37 项，3 个文件）

| 文件 | 分组 | 覆盖内容 |
| --- | --- | --- |
| `format-and-demo.test.ts`（12） | 格式化 + 演示服务 + IPC | `formatBytes`/`formatPercent`/`formatDuration`/路径/截断；demo kind；Agent 状态覆盖；隔离区为空；Dashboard 统计（含未归属数）；关系置信度；全局搜索跨类别与空关键词；`IpcError` |
| `session-architecture.test.ts`（11） | 归属架构验收 | Agent 产品与实例分离、多实例；已退出 Agent 保留历史会话；每个 Agent 只列出自身会话且无交叉；无跨 Agent 列表 API；一个 Agent 多工作空间、一个工作空间多会话；未知 Agent 返回空而非混合列表；未归属会话不进入任何 Agent、不猜测；手动归属（证据 + 历史 + 关系 + 移出未归属）；拒绝空证据/未知 Agent；单 Agent 下搜索/筛选/排序/收藏/标签；全局搜索保留归属且不改变归属；未归属命中保持未归属 |
| `session-module-v2.test.ts`（14） | V2 行为 | 按 `(sourceFormat, sourceSessionId)` 去重且保留首条；不按标题去重；Agent 范围搜索不含其他 Agent 会话；仅在 `contentSupport=supported` 时搜索消息内容；按会话 ID / 工作空间路径 / 标签搜索；按工作空间排序；全局命中带 agent/workspace/timestamp 且归属不变；源缺失会话保留索引且不伪造内容；格式不支持的 contentSupport；工作空间路径不可访问标记；A 有 >20 个会话（分页）；手动关联工作空间（证据 + 历史 + 关系 + 计数更新）及拒绝空证据/未知工作空间；相对时间「昨天」 |

## 5. 端到端验证记录（V2 会话模块）

验证环境：Windows 11 26100，150% 缩放，WebView2 154.0.4258.48，**发布版** `output\Aster\Aster.exe`（无控制台窗口，前端已内嵌）。

1. 启动发布版，UI Automation 找到 `Tauri Window`，标题 `Aster`。
2. 进入「会话」页：顶栏显示「显示详情」（详情默认隐藏）；Agent 切换栏显示 5 个 Agent（含图标、运行状态点、会话数、工作空间数）+「未归属会话 2 条」；默认选中示例编码助手 A（28 会话 · 2 工作空间 · 2 实例）。
3. 折叠「订单服务」分组 → 会话隐藏、按钮变为「展开工作空间 订单服务」；展开后恢复。
4. 点击「重构订单创建流程」→ 详情面板自动打开（顶栏变「隐藏详情」），显示「基本信息 / 标签 / 关联信息 / 关联依据 / 会话内容 / 关联文件（4） / 归属修改历史」。
5. 切换到「示例编码助手 B」→ 列表只保留 B 的 2 个会话，详情回到「从列表中选择一个会话查看详情。」。
6. 切换到「未归属会话」→ 显示 2 条未归属会话与「不会自动猜测归属」说明。
7. 切回 A；搜索「订单」：当前 Agent 范围内仅 A 的结果；切换「全局」后出现「补充集成测试 · 9 分钟前 · 示例编码助手 B · 订单服务」，说明结果保留原始归属。
8. 顶栏点击「隐藏详情」/ 再显示：详情面板可隐藏与恢复。
9. 键盘：Ctrl+F → 焦点为「搜索会话」输入框；Esc → 焦点回到文档；↓ + Enter → 选中并打开下一条会话（详情为「为看板新增留存率图表」）；Ctrl+Shift+F → 切换该会话收藏并出现「已收藏」提示。
10. 窗口最大化（2582×1550）截图正常；浅色 → 深色主题切换截图正常（深色下 Agent 栏、分组、列表、详情均正确）；主题恢复「跟随系统」。
11. 截图证据：`docs/screenshots/` 20 张（10 路由 × 双主题）已用 V2 界面重新生成。

## 6. 视觉验证

`docs/screenshots/` 下 20 张截图（10 个路由 × 浅色 / 深色）由 `scripts/capture-ui.ps1` 通过 headless Microsoft Edge 生成。已人工检查会话页（浅色 / 深色）与真实窗口（正常 / 最大化 / 深色）：Agent 切换栏、工作空间分组、紧凑会话列表、最后消息摘要、相对时间（刚刚 / N 分钟前 / N 小时前 / 昨天 / N 天前）、收藏星标、源缺失徽章、详情面板布局均正常。

## 7. 已知问题与限制

| 项目 | 说明 |
| --- | --- |
| GNU 链接器警告 | `.rsrc merge failure: multiple non-default manifests`，无害 |
| Debug 构建带控制台窗口 | `windows_subsystem = "windows"` 仅在 release 生效 |
| `tauri info` 报告缺少 MSVC | 本机使用 GNU 工具链，属预期；不影响构建 |
| 无自动化 UI 测试框架 | 界面交互通过 UI Automation 脚本验证，未引入 Playwright / WebDriver；交互逻辑（store、键盘 hook）无组件级单测 |
| 分页代替虚拟列表 | 每页 20 条 + 「显示更多」，未实现虚拟滚动（演示数据规模下足够） |
| 文件活动记录 | `file_events` 表已预留，演示数据以关联文件证据展示；未接真实文件监控 |
| 源状态/路径可访问性 | 为演示标记，P1 不访问真实磁盘 |
| 全局搜索范围 | 以标题、标签、消息摘要（受解析支持限制）匹配；不搜索未解析的原始文件内容 |
| 无覆盖率统计 | 未配置覆盖率工具 |
| 主题/最后选择 | 存于 WebView localStorage（应用数据目录），不在 SQLite |
