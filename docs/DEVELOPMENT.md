# DEVELOPMENT — Aster（AI Session Cleaner）

## 1. 工具链要求

Aster 使用 Tauri 2 + React/TypeScript + Rust，Windows 目标为 `x86_64-pc-windows-gnu`（MinGW-w64）。无需 MSVC Build Tools。

工具链路径**不写死在仓库中**，由环境变量提供（见 `scripts/dev-env.ps1`）：

| 环境变量 | 用途 |
| --- | --- |
| `ASTER_TOOLS_ROOT` | 便携工具根目录，包含 `node-v*-win-x64`、`cargo`、`rustup`、`tmp` |
| `ASTER_MINGW_ROOT` | MinGW-w64 根目录（含 `bin\gcc.exe`），须为无空格路径 |
| `ASTER_TARGET_DIR` | 无空格的 Cargo target 根目录（项目路径含空格时使用） |
| `ASTER_TMP_DIR` | 临时文件目录（可选，避免写入 C 盘） |

若不设置以上变量，`scripts/dev-env.ps1` 会回退到系统 PATH 上的 `node` / `cargo` / `rustup` 与默认目录。

**为什么需要无空格路径**：GNU `windres`（`tauri-winres` 调用）无法处理带空格的 `OUT_DIR`，gcc 会从自身路径推导安装前缀，因此 MinGW 与 `CARGO_TARGET_DIR` 都应放在无空格目录。可通过目录联接（junction）把无空格路径映射到实际工作区，例如：

```powershell
cmd /c mklink /J <无空格目标路径> <项目输出目录>
```

### 初始化工具链（示例）

```powershell
# 1) Node.js（便携版）
Invoke-WebRequest https://nodejs.org/dist/v26.15.1/node-v26.15.1-win-x64.zip -OutFile node.zip
Expand-Archive node.zip -DestinationPath "$env:ASTER_TOOLS_ROOT"

# 2) Rust（GNU 工具链）
$env:CARGO_HOME = Join-Path $env:ASTER_TOOLS_ROOT 'cargo'
$env:RUSTUP_HOME = Join-Path $env:ASTER_TOOLS_ROOT 'rustup'
rustup-init.exe -y --default-toolchain stable --profile default --no-modify-path
rustup toolchain install stable-x86_64-pc-windows-gnu --profile default
rustup default stable-x86_64-pc-windows-gnu

# 3) MinGW-w64（winlibs，解压到无空格目录）
#    设置 $env:ASTER_MINGW_ROOT 指向含 bin\gcc.exe 的 mingw64 目录

# 4) 如项目路径含空格，创建无空格联接并设置 $env:ASTER_TARGET_DIR
```

### 加载环境

```powershell
cd <项目目录>
. .\scripts\dev-env.ps1
```

`scripts/dev-env.ps1` 会设置 `CARGO_HOME`、`RUSTUP_HOME`、`CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER`、`PATH`、`TMP`/`TEMP`，以及（路径含空格时）`CARGO_TARGET_DIR`。

> PowerShell 默认禁止运行本地脚本。可在当前会话临时放开：`Set-ExecutionPolicy -Scope Process Bypass`，或直接：
> `powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\verify.ps1`

## 2. 依赖安装

```powershell
cd <项目目录>
. .\scripts\dev-env.ps1
npm install
```

`npm install` 使用 `package-lock.json` 锁定版本。Rust 依赖在首次 `cargo build` / `cargo test` 时下载到 `CARGO_HOME\registry`。

## 3. 运行

### 仅前端（浏览器预览）

```powershell
. .\scripts\dev-env.ps1
npm run dev
# http://127.0.0.1:1420
```

### 桌面窗口（开发模式）

```powershell
npm run tauri:dev
```

## 4. 构建与测试

```powershell
# 一键验证：TypeScript + 前端测试 + 前端构建 + cargo check + cargo test
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\verify.ps1

# 前端生产构建
npm run build

# 发布版 + 便携目录 + 桌面快捷方式
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
```

`build-release.ps1` 会在项目上层的 `Aster\` 目录生成便携版（`Aster.exe`、`WebView2Loader.dll`、`portable.flag`、`README.txt` 与 `data\`），并在桌面创建 `Aster.lnk`。可用 `-SkipShortcut` 跳过快捷方式创建，用 `-OutputRoot <目录>` 指定输出位置。

## 5. 便携分发

将 `Aster\` 目录打包为 `Aster-portable.zip` 即可分发。程序通过同目录的 `portable.flag` 启用便携模式，所有数据保存在 `Aster\data\`，不写入 AppData；扫描路径按当前电脑的环境变量动态解析。运行需要 Windows 10/11 与 WebView2 Runtime（Win11 通常已预装）。
