# Aster

> 产品名：**Aster**（原名 AI Session Cleaner）。工程目录、npm 包名、Rust crate 名、应用标识符与数据库文件名保留 `ai-session-cleaner` 作为技术标识，不随产品名更改。

面向 Windows 的本地 AI Agent 工作环境管理软件。以本机正在运行的 AI Agent 为入口，发现并管理 AI 会话、工作空间、AI 产物与文件关联，并提供隔离、恢复与安全清理能力。

> **当前阶段：P1（工程骨架）**
>
> P1 交付的是**可运行、类型安全、带数据库基础与完整 UI 骨架**的工程基础。
> 页面中的所有 Agent / 会话 / 工作空间 / AI 产物数据均为**演示数据**，不来自真实进程、真实会话文件或真实磁盘扫描。
> P1 **不执行**任何真实文件清理、隔离或删除操作，**不扫描**整个磁盘，**不修改**其他 AI 客户端的数据文件，**不注入、控制或结束**任何进程。

![概览页（浅色主题）](docs/screenshots/dashboard-light.png)

## 产品定位

| 项目 | 说明 |
| --- | --- |
| 产品名称 | Aster（原名 AI Session Cleaner） |
| 目标平台 | Windows 10/11 x64（优先适配 Windows 11） |
| 最终交付形态 | ZIP 绿色便携版，解压即用 |
| 桌面框架 | Tauri 2 |
| 前端 | React 19 + TypeScript（strict）+ Vite 8 + Tailwind CSS 4 + shadcn/ui 风格组件 + Zustand + Lucide |
| 后端 | Rust（stable，`x86_64-pc-windows-gnu` 工具链） |
| 数据库 | SQLite（`rusqlite` bundled，版本化 SQL 迁移） |

## 当前已实现（P1）

- **工程骨架**：Tauri 2 + React + TypeScript + Rust 分层结构，前后端类型契约清晰。
- **三栏桌面布局**：左侧主导航（10 个入口）、中间内容区、右侧详情面板、顶部栏（页面标题 / 全局搜索 Ctrl+K / 详情面板开关 / 主题切换 / 设置 / 后端连接状态）。
- **10 个 P1 页面**：概览、Agent 管理、会话、工作空间、AI 产物、文件关联、空间分析、隔离区、保护规则、设置。
- **Agent 状态模型**：前台运行 / 后台运行 / 文件活动中 / 疑似工作中 / 空闲候选 / 已退出 / 未知；明确区分「进程存活」与「AI 正在工作」。
- **Agent 管理（会话主入口）**：Agent 产品与运行实例分开统计（一个产品可有多个实例，实例退出不删除历史会话）；列表可展开/折叠，显示客户端图标、名称、运行状态、实例数、会话数、工作空间数、最近活动；展开后仅显示该 Agent 的工作空间与所属会话。
- **会话管理（V2）**：层级为 Agent → 工作空间 → 会话；横向 Agent 切换栏（默认选中最近使用的 Agent）；会话按工作空间分组、可折叠/全部展开折叠；紧凑双行会话行（最后消息摘要 + 相对时间）；搜索（标题 / 消息内容 / 工作空间路径 / 会话 ID / 标签，当前 Agent 或全局作用域）；筛选（全部 / 进行中 / 已结束 / 收藏）、排序（最近活动 / 创建时间 / 名称 / 所属工作空间）、时间范围、标签；悬停操作（收藏、更多：查看详情 / 复制会话 ID / 复制来源路径 / 打开工作空间 / 关联工作空间 / 收藏）；详情面板默认隐藏、选中会话自动打开（基本信息 / 来源状态 / 标签 / 归属与关联信息 / 消息预览 / 关联文件 / 归属修改历史）；未归属会话单独区域，不猜测、不自动分配，可手动关联并保留证据与历史；「未识别工作空间」分组可手动关联工作空间；快捷键 Ctrl+K / Ctrl+F / Esc / ↑↓ / Enter / Ctrl+Shift+F。
- **统一 UI 状态**：加载中、空状态（无 Agent / 无会话 / 无工作空间 / 无搜索结果 / 无收藏 / 未归属等）、错误状态（带重试）、统一页面容器、演示数据标记、轻量操作反馈。
- **演示数据层**：`DataServices` 接口 + 集中式演示数据集（`src/services/demo/`），页面只依赖接口，未来可无缝切换真实后端；会话去重按 `(sourceFormat, sourceSessionId)`，不按标题。
- **主题**：浅色 / 深色 / 跟随系统，Ctrl+K 全局搜索。
- **SQLite 基础设施**：13 张基础表 + `session_attribution_history` + `schema_migrations`，版本化迁移 0001→0003（校验和校验、失败回滚、旧库升级保数据）、去重唯一索引、备份（`VACUUM INTO`），恢复接口预留。
- **便携模式路径管理**：`portable.flag` 检测、数据目录相对程序目录、不默认写入 AppData；WebView2 用户数据目录也指向运行时数据目录。
- **Tauri IPC 封装**：统一 `invokeCommand`，把 Rust `AppError` 规范化为 `{ code, message }`。

## 尚未实现（后续阶段）

真实 Windows Agent 进程监测、进程树与前台窗口识别、真实会话内容解析、客户端 Adapter（Claude Code / Codex 等）、全盘文件扫描、真实文件监控、AI 产物自动识别、文件关联算法、文件隔离 / 恢复 / 永久删除、自动清理、Windows 服务或开机启动、设置页中的监测 / 日志 / 数据目录更改 / 数据库恢复等功能。

详见 [docs/ROADMAP.md](docs/ROADMAP.md)。

## 文档

| 文档 | 内容 |
| --- | --- |
| [docs/PRD.md](docs/PRD.md) | 产品目标、功能模块、用户场景、功能边界 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | 技术架构、模块职责、前后端通信、扩展方案 |
| [docs/DATABASE.md](docs/DATABASE.md) | 数据库结构、迁移策略、数据关系 |
| [docs/SECURITY.md](docs/SECURITY.md) | 安全边界、权限原则、保护规则、隔离与删除原则 |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | 开发环境、依赖安装、运行、构建、测试 |
| [docs/ROADMAP.md](docs/ROADMAP.md) | P1–P9 路线图与阶段目标 |
| [docs/TESTING.md](docs/TESTING.md) | 测试策略、测试命令、当前通过 / 未通过项 |

## 快速开始

本机工具链位于工作区上级目录 `E:\X\Desktop\AI-Out put\.tools`（Node.js / Rust / MinGW），详见 [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)。

```powershell
cd "E:\X\Desktop\AI-Out put\output\AI-Session-Cleaner"

# 1. 加载本机工具链环境（Node / Cargo / MinGW / 无空格 target 目录）
. .\scripts\dev-env.ps1

# 2. 前端依赖（首次）
npm install

# 3. 一键验证：TypeScript + 前端测试 + 前端构建 + cargo check + cargo test
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\verify.ps1

# 4. 开发模式（Vite + Tauri 窗口）
npm run dev          # 仅前端 http://127.0.0.1:1420
npm run tauri:dev    # Tauri 桌面窗口（需要 dev server 已在运行或由 CLI 启动）

# 5. 构建
npm run build        # 前端生产构建 -> dist/
cargo build --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu            # 调试版（需配合 Vite dev server）

# 6. 发布版 + 便携目录 + 快捷方式（生成 ../Aster/ 与桌面 Aster.lnk）
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
```

> 说明：本机工作区路径包含空格，GNU `windres` 无法处理带空格的 `OUT_DIR`，因此 `scripts/dev-env.ps1` 会把 `CARGO_TARGET_DIR` 指向无空格的目录联接 `E:\asc-work\AI-Session-Cleaner\src-tauri\target`。详见 [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)。

## 启动方式

| 方式 | 路径 |
| --- | --- |
| 桌面快捷方式 | `E:\X\Desktop\Aster.lnk` |
| 输出目录快捷方式 | `E:\X\Desktop\AI-Out put\output\Aster.lnk` |
| 便携目录 | `E:\X\Desktop\AI-Out put\output\Aster\`（`Aster.exe` + `WebView2Loader.dll` + `portable.flag` + `README.txt`） |
| 便携数据 | `...\Aster\data\`（首次启动自动创建，模式 `portable`） |

> 快捷方式指向**发布版**（前端已内嵌、无控制台窗口），不需要启动 Vite。调试版 exe 位于 `src-tauri\target\x86_64-pc-windows-gnu\debug\`，需要 Vite 开发服务器配合。

## 目录结构

```text
AI-Session-Cleaner/
├── src/                       前端源码
│   ├── app/                   App、路由、Provider（主题 / 数据服务）
│   ├── components/
│   │   ├── common/            页面容器、统一状态、详情面板、演示数据标记、Agent 状态徽章
│   │   ├── layout/            三栏外壳、顶部栏
│   │   ├── navigation/        左侧导航、全局搜索
│   │   └── ui/                shadcn 风格基础组件（button / input / card / badge / scroll-area / separator）
│   ├── features/              按功能划分的页面与详情面板
│   │   ├── dashboard/  agents/  sessions/  workspaces/  artifacts/
│   │   └── relations/  storage-analysis/  quarantine/  protection/  settings/
│   ├── hooks/                 useAsync
│   ├── services/
│   │   ├── contracts.ts       DataServices 接口契约
│   │   ├── demo/              集中式演示数据集 + 演示实现
│   │   └── tauri/             统一 Tauri IPC 封装
│   ├── stores/                Zustand（UI 状态、后端状态）
│   ├── styles/                Tailwind CSS 4 + 设计令牌（浅色 / 深色）
│   ├── types/                 领域模型与 IPC 类型
│   ├── utils/                 格式化、类名合并
│   └── assets/                应用 Logo（logo.png，侧边栏使用）
├── public/                    静态资源（favicon.png）
├── src-tauri/                 Rust 后端
│   ├── src/
│   │   ├── main.rs  lib.rs    入口与启动流程
│   │   ├── commands/          Tauri 命令入口
│   │   ├── models/            与前端共享的数据契约
│   │   ├── services/          应用状态、路径解析（便携模式）
│   │   ├── database/          SQLite 连接、迁移、备份
│   │   ├── events/            Host → 前端事件
│   │   ├── errors/            统一错误类型 AppError
│   │   └── utils/             校验和、时间
│   ├── migrations/            版本化 SQL 迁移（0001_init.sql）
│   ├── capabilities/          Tauri 权限配置
│   ├── icons/                 应用图标
│   ├── Cargo.toml
│   └── tauri.conf.json
├── docs/                      产品与工程文档 + 截图
├── scripts/                   dev-env / verify / capture-ui / inspect-db / generate-icons / build-release
├── tests/frontend/            Vitest 单元测试
├── components.json            shadcn/ui 配置
├── index.html
├── package.json
├── tsconfig.json
└── vite.config.ts
```

## 数据库

首次启动时自动在运行时数据目录创建 SQLite 数据库并执行尚未执行的迁移：

- 开发模式：`<项目根>/data/database/app.db`
- 便携模式（程序目录存在 `portable.flag`）：`<程序目录>/data/database/app.db`

表：`agents`、`processes`、`agent_events`、`sessions`、`messages`、`workspaces`、`artifacts`、`file_events`、`relations`、`quarantine`、`protection_rules`、`settings`、`schema_migrations`。

详见 [docs/DATABASE.md](docs/DATABASE.md)。

## 应用图标

图标由用户提供的 PNG 源图生成（蓝色文件夹 + 星标 Logo），接入位置：

| 位置 | 文件 |
| --- | --- |
| Tauri 应用图标（窗口 / 资源） | `src-tauri/icons/`：`32x32.png`、`128x128.png`、`128x128@2x.png`、`icon.png`、`icon.ico`（16–256 多尺寸） |
| 侧边栏 Logo | `src/assets/logo.png`（256×256） |
| 网页 favicon | `public/favicon.png`（64×64） |

重新生成（源图变更时）：

```powershell
python .\scripts\generate-icons.py <源图.png> .
```

脚本会裁剪透明边距、清理低 alpha 噪点、按预乘 alpha 缩放（避免边缘发黑），再输出上述全部文件。

## 许可

MIT（见 `src-tauri/Cargo.toml`）。
