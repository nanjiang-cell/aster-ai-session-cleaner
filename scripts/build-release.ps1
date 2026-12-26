<#
.SYNOPSIS
  Builds the Aster release binary, assembles the portable folder and creates shortcuts.

.DESCRIPTION
  Steps:
    1. Load the toolchain environment (scripts/dev-env.ps1).
    2. Build the frontend (vite build -> dist/) so it can be embedded.
    3. Build the Rust release binary with the `custom-protocol` feature
       (required for cargo builds: without it Tauri loads `devUrl` instead of
       the embedded frontend).
    4. Assemble the portable folder `<outputRoot>/Aster/`:
         Aster.exe, WebView2Loader.dll, portable.flag, README.txt
    5. Create shortcuts `Aster.lnk` on the Desktop and in the output folder.

  The data folder `Aster/data/` is created on first launch (portable mode).

  Usage:
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-release.ps1
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-release.ps1 -SkipShortcut
#>
[CmdletBinding()]
param(
  [switch]$SkipFrontend,
  [switch]$SkipShortcut,
  [string]$OutputRoot
)

$ErrorActionPreference = 'Continue'

$projectRoot = Split-Path -Parent $PSScriptRoot
if (-not $OutputRoot) { $OutputRoot = Split-Path -Parent $projectRoot }  # ...\output
$appDir = Join-Path $OutputRoot 'Aster'
$exeDest = Join-Path $appDir 'Aster.exe'

. (Join-Path $PSScriptRoot 'dev-env.ps1')

Push-Location $projectRoot
try {
  if (-not $SkipFrontend) {
    Write-Host ''
    Write-Host '=== Frontend build (vite build) ===' -ForegroundColor Cyan
    & node node_modules/vite/bin/vite.js build
    if ($LASTEXITCODE -ne 0) { throw "frontend build failed (exit $LASTEXITCODE)" }
  }

  Write-Host ''
  Write-Host '=== Rust release build (custom-protocol) ===' -ForegroundColor Cyan
  $manifest = Join-Path $projectRoot 'src-tauri\Cargo.toml'
  & cargo build --release --features custom-protocol --target x86_64-pc-windows-gnu --manifest-path $manifest
  if ($LASTEXITCODE -ne 0) { throw "cargo build failed (exit $LASTEXITCODE)" }

  $releaseDir = Join-Path $env:CARGO_TARGET_DIR 'x86_64-pc-windows-gnu\release'
  $builtExe = Join-Path $releaseDir 'ai-session-cleaner.exe'
  $loaderDll = Join-Path $releaseDir 'WebView2Loader.dll'
  if (-not (Test-Path $builtExe)) { throw "release exe not found: $builtExe" }

  # Stop a running instance so the exe is not locked while copying.
  Get-Process -Name 'Aster' -ErrorAction SilentlyContinue | ForEach-Object {
    Write-Host "stopping running Aster (pid $($_.Id))"
    Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
  }
  Start-Sleep -Milliseconds 500

  Write-Host ''
  Write-Host "=== Assembling portable folder: $appDir ===" -ForegroundColor Cyan
  New-Item -ItemType Directory -Force -Path $appDir | Out-Null
  Copy-Item $builtExe $exeDest -Force
  Copy-Item $loaderDll (Join-Path $appDir 'WebView2Loader.dll') -Force
  # The output\Aster folder may carry a Low integrity label; a freshly copied
  # exe inherits it and then Windows runs Aster at Low IL, which cannot delete
  # normal files in the user profile. Reset the exe label to Medium.
  & icacls $exeDest /setintegritylevel M | Out-Null
  Set-Content -Path (Join-Path $appDir 'portable.flag') -Value '' -Encoding ASCII

  $readmeText = (@(
      'Aster — 本地 AI Agent 工作环境管理软件'
      '======================================'
      ''
      '启动: 双击 Aster.exe 或桌面上的 Aster 快捷方式。'
      ''
      '数据位置（便携模式）: 本目录下的 data\'
      '  data\database\app.db   SQLite 数据库'
      '  data\cache\webview2\   WebView2 用户数据'
      '  data\backups\          数据库备份'
      '  data\config\ history\ logs\ quarantine\'
      ''
      '功能:'
      '- 只读扫描本机 AI 客户端（Codex / Claude Code / WorkBuddy / 豆包，以及自定义登记的客户端）的会话、工作空间、运行实例与 AI 产物。'
      '- 会话与产物支持隔离（可恢复）、永久删除、仅移出索引；内置保护规则实时生效，并可在「保护规则」页自定义增删启停。'
      '- 后台监测按设定间隔刷新进程、会话索引与文件活动，可在「设置」中开关并调整间隔。'
      '- 「设置」支持数据库备份、从备份恢复（恢复前自动保存安全备份）与更改数据目录（可迁移现有数据）。'
      '- 依赖系统已安装的 WebView2 Runtime（Windows 11 通常已预装）。'
      '- 移除 portable.flag 后，程序仍会把数据放在本目录 data\ 下，不会写入 AppData；在设置中更改数据目录后以新目录为准。'
    ) -join "`r`n") + "`r`n"
  [IO.File]::WriteAllText((Join-Path $appDir 'README.txt'), $readmeText, (New-Object Text.UTF8Encoding($false)))

  if (-not $SkipShortcut) {
    Write-Host ''
    Write-Host '=== Creating shortcuts ===' -ForegroundColor Cyan
    $shell = New-Object -ComObject WScript.Shell
    $desktop = [Environment]::GetFolderPath('Desktop')
    $shortcutPaths = @((Join-Path $desktop 'Aster.lnk'), (Join-Path $OutputRoot 'Aster.lnk'))
    foreach ($lnkPath in $shortcutPaths) {
      $lnk = $shell.CreateShortcut($lnkPath)
      $lnk.TargetPath = $exeDest
      $lnk.WorkingDirectory = $appDir
      $lnk.IconLocation = "$exeDest,0"
      $lnk.Description = 'Aster — AI Agent 工作环境管理'
      $lnk.WindowStyle = 1
      $lnk.Save()
      Write-Host "shortcut: $lnkPath"
    }
  }

  Write-Host ''
  Write-Host 'Release ready:' -ForegroundColor Green
  Get-ChildItem $appDir -Force | Select-Object Mode, Length, Name | Format-Table -AutoSize | Out-String | Write-Host
} finally {
  Pop-Location
}
