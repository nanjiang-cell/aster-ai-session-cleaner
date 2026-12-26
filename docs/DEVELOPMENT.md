# DEVELOPMENT — Aster（AI Session Cleaner）

## 1. 本机工具链现状（重要）

这台开发机的 C 盘不可用于安装工具链（用户明确要求所有工具放在工作区目录，不占用 C 盘）。因此本机**没有** MSVC Build Tools / Windows SDK，而是使用 **Rust GNU 工具链 + 便携 MinGW-w64**：

| 组件 | 路径 | 版本 |
| --- | --- | --- |
| Node.js + npm | `E:\X\Desktop\AI-Out put\.tools\node-v26.15.1-win-x64` | Node v26.15.1 / npm 11.21.3 |
| Cargo home | `E:\X\Desktop\AI-Out put\.tools\cargo` | cargo 1.101.0 |
| Rustup home | `E:\X\Desktop\AI-Out put\.tools\rustup` | rustc 1.101.0 |
| Rust 工具链 | `stable-x86_64-pc-windows-gnu`（默认） | 1.101.0 |
| MinGW-w64 | `E:\asc-mingw\mingw64`（gcc 16.2.0 / windres 2.47 / dlltool） | winlibs UCRT POSIX SEH |
| 无空格目录联接 | `E:\asc-work` → `E:\X\Desktop\AI-Out put\output` | 用于 Cargo target 目录 |

系统环境：

- Windows 11 家庭中文版（Build 26100，x64）
- WebView2 Runtime 154.0.4258.48（已安装）
- Git 2.55.0

### 为什么需要两个目录联接（junction）

1. **`E:\asc-mingw\mingw64`**：gcc 从自身可执行文件路径推导安装前缀，路径包含空格（`AI-Out put`）时会截断路径导致链接失败。因此 MinGW 实际安装在无空格的 `E:\asc-mingw\mingw64`，并在 `.tools\mingw64` 建了目录联接方便引用。
2. **`E:\asc-work`**：GNU `windres`（`tauri-winres` 调用）无法处理带空格的 `OUT_DIR`，因此 `CARGO_TARGET_DIR` 必须指向无空格路径。`E:\asc-work` 是指向工作区 `output` 目录的目录联接。

### 初始化环境（在新机器上重建）

```powershell
# 1) Node.js（便携版）
Invoke-WebRequest https://nodejs.org/dist/v26.15.1/node-v26.15.1-win-x64.zip -OutFile node.zip
Expand-Archive node.zip -DestinationPath "E:\X\Desktop\AI-Out put\.tools"

# 2) Rust（用户级，GNU 工具链，避免 MSVC 占用 C 盘）
$env:CARGO_HOME="E:\X\Desktop\AI-Out put\.tools\cargo"
$env:RUSTUP_HOME="E:\X\Desktop\AI-Out put\.tools\rustup"
rustup-init.exe -y --default-toolchain stable --profile default --no-modify-path
rustup toolchain install stable-x86_64-pc-windows-gnu --profile default
rustup default stable-x86_64-pc-windows-gnu

# 3) MinGW-w64（winlibs，无空格目录）
#    下载 winlibs-x86_64-posix-seh-gcc-16.2.0-mingw-w64ucrt-14.0.0-r3.zip
#    解压到 E:\asc-mingw\  （得到 E:\asc-mingw\mingw64）
cmd /c mklink /J "E:\X\Desktop\AI-Out put\.tools\mingw64" "E:\asc-mingw\mingw64"

# 4) 工作区无空格联接
cmd /c mklink /J "E:\asc-work" "E:\X\Desktop\AI-Out put\output"
```

### 使用本机工具链

```powershell
cd "E:\X\Desktop\AI-Out put\output\AI-Session-Cleaner"
. .\scripts\dev-env.ps1
```

`scripts/dev-env.ps1` 会设置：

- `CARGO_HOME`、`RUSTUP_HOME`
- `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER`（MinGW gcc）
- `PATH`（Node / Cargo / MinGW 优先）
- `TMP` / `TEMP`（指向 `.tools\tmp`，不写 C 盘临时目录）
- `CARGO_TARGET_DIR`（当工作区路径含空格时指向 `E:\asc-work\AI-Session-Cleaner\src-tauri\target`）

> PowerShell 默认禁止运行本地脚本。可在当前会话临时放开：`Set-ExecutionPolicy -Scope Process Bypass`，或直接：
> `powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\verify.ps1`

## 2. 依赖安装

```powershell
cd "E:\X\Desktop\AI-Out put\output\AI-Session-Cleaner"
. .\scripts\dev-env.ps1
npm install
```

`npm install` 使用 `package-lock.json` 锁定版本。Rust 依赖在首次 `cargo build` / `cargo test` 时下载到 `.tools\cargo\registry`。

## 3. 运行

### 仅前端（浏览器预览）

```powershell
. .\scripts\dev-env.ps1
npm run dev
# http://127.0.0.1:1420
```

浏览器预览模式下没有 Tauri 后端：顶部栏显示「仅前端预览」，设置页的路径 / 数据库 / 备份区域显示「当前不在 Tauri 运行环境中」。所有演示数据页面仍可正常使用。

### Tauri 桌面窗口（开发）

```powershell
. .\scripts\dev-env.ps1
# 终端 A：启动 Vite
npm run dev
# 终端 B：构建并启动 Tauri
cargo build --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu
& "E:\asc-work\AI-Session-Cleaner\src-tauri\target\x86_64-pc-windows-gnu\debug\ai-session-cleaner.exe"
```

或使用 Tauri CLI：

```powershell
npm run tauri:dev
```

> 说明：`tauri.conf.json` 中 `beforeDevCommand` 为 `npm run dev`，若已有 dev server 在 1420 端口运行，CLI 会复用或报端口占用，按提示处理即可。`tauri.conf.json` 的 `bundle.active = false`，P1 不生成安装包。

### 开发模式数据位置

Debug 构建（无 `portable.flag`）使用 `<项目根>/data/`：

```text
data/
├── database/app.db     SQLite（首次启动自动迁移）
├── cache/webview2/     WebView2 用户数据
├── backups/            数据库备份
├── config/ history/ logs/ quarantine/
```

## 4. 构建

```powershell
. .\scripts\dev-env.ps1
npm run build                       # tsc --noEmit && vite build -> dist/
cargo build --release --features custom-protocol --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu
```

> **必须带 `--features custom-protocol`**：Tauri 2 通过 `custom-protocol` feature 判断生产模式。直接用 `cargo build` 不带该 feature 时，程序仍按开发模式加载 `devUrl`（`http://127.0.0.1:1420`），没有 dev server 时窗口会显示「拒绝连接」。`tauri build` CLI 会自动启用该 feature，纯 cargo 构建需手动指定。

### 便携版组装与快捷方式

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
```

脚本会依次执行：前端构建 → Rust release 构建（`custom-protocol`）→ 组装便携目录 `..\Aster\`（`Aster.exe`、`WebView2Loader.dll`、`portable.flag`、`README.txt`）→ 在桌面与 `output\` 各创建 `Aster.lnk` 快捷方式。

- 便携数据目录：`Aster\data\`（首次启动自动创建，包含 `database\app.db`、`cache\webview2\`、`backups\` 等）
- 可用 `-SkipFrontend`、`-SkipShortcut`、`-OutputRoot <dir>` 调整行为
- GNU 构建的 release exe 只额外依赖 `WebView2Loader.dll`（随包附带），不依赖 MinGW 运行时 DLL

P1 不生成安装包（`bundle.active=false`）；便携目录即当前交付形态，ZIP 打包留待 P2。

## 5. 测试

```powershell
# 一键运行全部检查（TypeScript + Vitest + Vite build + cargo check + cargo test）
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\verify.ps1

# 单独运行
. .\scripts\dev-env.ps1
npx tsc --noEmit
npx vitest run
npm run build
cargo check --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu
cargo test  --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu
```

## 6. 界面截图（可选）

```powershell
# 先启动 Vite（npm run dev），再运行：
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\capture-ui.ps1 `
  -OutputDir .\docs\screenshots
```

脚本用 headless Microsoft Edge 对 10 个路由 × 浅色 / 深色主题截图。输出目录含空格时，脚本会先写入 `E:\asc-work\shots-scratch` 再复制回来（headless Edge 对含空格的 `--screenshot` 路径处理异常）。

## 7. 数据库检查

```powershell
# 查看已创建的表与迁移记录（使用 DSH 内置 Python 或系统 Python）
python .\scripts\inspect-db.py .\data\database\app.db
```

## 8. 应用图标

图标源图变更后运行：

```powershell
python .\scripts\generate-icons.py <源图.png> .
```

输出：

- `src-tauri/icons/`：`32x32.png`、`128x128.png`、`128x128@2x.png`、`icon.png`、`icon.ico`（16/24/32/48/64/128/256）
- `src/assets/logo.png`（侧边栏使用）
- `public/favicon.png`（网页 favicon）

脚本依赖 Pillow 与 numpy（DSH 内置 Python 已自带），处理流程：清理低 alpha 噪点 → 裁剪到内容边界 → 居中到正方形画布（留 6% 边距）→ 预乘 alpha 缩放。

> 修改图标后需要重新执行 `cargo build`（Tauri 在构建期把图标嵌入 exe 资源），并重新 `npm run build` 以便前端打包新的 logo 与 favicon。

## 9. 常见问题

| 现象 | 原因 | 处理 |
| --- | --- | --- |
| `windres: preprocessing failed` / `cc1.exe: fatal error` | `CARGO_TARGET_DIR` 或源码路径含空格 | 使用 `. .\scripts\dev-env.ps1`，确保 `CARGO_TARGET_DIR` 指向 `E:\asc-work\...` |
| `ld.exe: cannot find E:/X/Desktop/AI-Out` | MinGW 位于含空格路径 | 确保 MinGW 在 `E:\asc-mingw\mingw64`，并通过 `.tools\mingw64` 联接引用 |
| `ld.exe: error: export ordinal too large` | 链接 `cdylib` 时 GNU ld 导出序号溢出 | `Cargo.toml` 的 `[lib] crate-type` 保持 `["rlib"]` |
| `Failed to setup app: os error 5` | WebView2 默认数据目录不可写 | 应用已改为使用 `data/cache/webview2`，不要移除 `lib.rs` 中的 `.data_directory(...)` |
| `error: could not create home directory: 'C:\Users\...\.rustup'` | 未设置 `RUSTUP_HOME` | 使用 `. .\scripts\dev-env.ps1` |
| 终端里 `cargo` / `node` 找不到 | 未加载 `dev-env.ps1` | 先执行 `. .\scripts\dev-env.ps1` |
| 链接警告 `.rsrc merge failure: multiple non-default manifests` | GNU 工具链已知现象 | 无害，可忽略 |
