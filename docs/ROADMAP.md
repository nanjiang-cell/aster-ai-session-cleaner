# ROADMAP — Aster（AI Session Cleaner）

> P1 已完成。P2–P9 为后续规划，**尚未实现**。

## P1 — 工程初始化与项目骨架（已完成）

- [x] 环境预检（Windows / Node / Rust / WebView2 / 文件系统 / 写权限）
- [x] Tauri 2 + React 19 + TypeScript strict + Vite 8 + Tailwind CSS 4 + shadcn 风格组件
- [x] Rust 分层后端：commands / models / services / database / events / errors / utils
- [x] SQLite + 版本化迁移（13 张基础表、校验和、回滚、备份、恢复预留）
- [x] 三栏桌面布局：主导航 / 内容区 / 详情面板 / 顶部栏 / Ctrl+K 全局搜索
- [x] 10 个 P1 页面 + 演示数据层 + 演示数据标记
- [x] 浅色 / 深色 / 跟随系统主题
- [x] 便携模式路径管理基础（`portable.flag`、数据目录、WebView2 数据目录）
- [x] 单元测试（Rust 19 项 + 前端 13 项）、构建验证、窗口启动验证
- [x] 文档：PRD / ARCHITECTURE / DATABASE / SECURITY / DEVELOPMENT / ROADMAP / TESTING

## P2 — 便携打包与发布管线

- 便携版 ZIP 打包脚本（exe + WebView2Loader.dll + MinGW 运行时 DLL + `portable.flag` + `README.txt`）
- 应用图标与版本信息完善
- 启动自检（WebView2 Runtime 检测与提示）
- 结构化日志（`data/logs/`）
- 设置持久化（`settings` 表）
- 发布前收紧 CSP

## P3 — Agent 进程发现与状态监测

- Windows 进程枚举（只读，不注入、不结束进程）
- 进程实例标识：`(pid, started_at)` + 内部实例 ID
- Agent 识别规则（可执行文件名 / 路径 / 窗口标题）
- 状态机：前台 / 后台 / 文件活动中 / 疑似工作中 / 空闲候选 / 已退出 / 未知
- 后台监测任务与 `monitoring://tick` 事件
- 设置页启用监测开关与刷新间隔

## P4 — 会话发现与客户端 Adapter

- Adapter 接口与注册表（`sessions.source_format`）
- 首个真实客户端 Adapter（按用户实际使用的客户端确定）
- 会话列表 / 详情 / 消息预览接入真实数据
- 只读访问，不修改客户端数据文件

## P5 — 工作空间与 AI 产物

- 工作空间识别与归一化
- 文件活动监测（仅限定在工作空间范围内，不扫描整个磁盘）
- AI 产物识别与来源分类（生成 / 修改 / 删除 / 未知）
- 证据与置信度记录
- 列表 / 网格视图接入真实数据

## P6 — 文件关联

- Agent / 会话 / 工作空间 / 产物之间的关联计算
- 关联证据与置信度展示
- 文件关联页面接入真实数据

## P7 — 空间分析

- 工作空间级磁盘占用统计
- 按类型 / 来源的分布
- 大文件排行
- 不执行任何清理

## P8 — 隔离区、恢复与安全清理

- 隔离（移动文件、记录校验和与原始路径）
- 恢复
- 永久删除（二次确认）
- 保护规则引擎（`protection_rules` 接入真实流程）
- 操作历史（`data/history/`）
- 异常退出后的一致性恢复
- 文件占用 / 权限 / 跨卷移动处理

## P9 — 打磨与长期迭代

- 设置页完整化（数据目录更改、日志级别、数据库恢复）
- 性能优化（大工作空间、大量会话）
- 可访问性与键盘导航
- 自动更新（可选，需用户明确启用）
- 多语言（如需要）
