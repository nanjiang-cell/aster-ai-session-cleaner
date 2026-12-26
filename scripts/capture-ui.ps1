<#
.SYNOPSIS
  Captures screenshots of every P1 route in light and dark theme.

.DESCRIPTION
  Starts Microsoft Edge in headless mode against a running dev server and saves
  one PNG per route/theme into the output directory.

  Usage:
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\capture-ui.ps1 `
      -OutputDir <输出目录>

  Requirements:
    - A server serving the app (default: Vite dev server at http://127.0.0.1:1420)
    - Microsoft Edge installed

  Notes:
    - The app defaults to "follow system" theme, so `--force-dark-mode` makes
      the headless browser report `prefers-color-scheme: dark`.
    - The browser profile is created next to the output directory so it works
      even when the system temp folder is restricted.
#>
[CmdletBinding()]
param(
  [Parameter(Mandatory = $true)][string]$OutputDir,
  [string]$BaseUrl = 'http://127.0.0.1:1420'
)

$ErrorActionPreference = 'Continue'

$edge = @(
  'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe',
  'C:\Program Files\Microsoft\Edge\Application\msedge.exe'
) | Where-Object { Test-Path $_ } | Select-Object -First 1

if (-not $edge) {
  Write-Error 'Microsoft Edge not found; cannot capture screenshots.'
  exit 1
}

$routes = @(
  'dashboard', 'agents', 'sessions', 'workspaces', 'artifacts',
  'relations', 'storage-analysis', 'quarantine', 'protection', 'settings'
)
$themes = @(
  @{ Name = 'light'; Flags = @() },
  @{ Name = 'dark'; Flags = @('--force-dark-mode') }
)

New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

# Headless Edge mishandles spaces in --screenshot / --user-data-dir, so capture
# into a space-free scratch directory first and copy the PNGs afterwards.
$scratch = if ($env:ASTER_TARGET_DIR) { Join-Path $env:ASTER_TARGET_DIR 'shots-scratch' } else { Join-Path $OutputDir 'shots-scratch' }
New-Item -ItemType Directory -Force -Path $scratch | Out-Null
$env:TMP = $scratch
$env:TEMP = $scratch

$failures = 0
foreach ($theme in $themes) {
  foreach ($route in $routes) {
    $profileDir = Join-Path $scratch "asc-edge-$($theme.Name)-$route"
    $outFile = Join-Path $scratch "$route-$($theme.Name).png"
    if (Test-Path $profileDir) { Remove-Item $profileDir -Recurse -Force -ErrorAction SilentlyContinue }
    if (Test-Path $outFile) { Remove-Item $outFile -Force -ErrorAction SilentlyContinue }

    $argList = @(
      '--headless=new', '--disable-gpu', '--hide-scrollbars'
    ) + $theme.Flags + @(
      "--user-data-dir=$profileDir",
      '--window-size=1280,800',
      "--screenshot=$outFile",
      '--virtual-time-budget=4000',
      "$BaseUrl/#/$route"
    )

    $p = Start-Process -FilePath $edge -ArgumentList $argList -PassThru -WindowStyle Hidden -WorkingDirectory $scratch
    $p.WaitForExit(40000) | Out-Null
    if (-not $p.HasExited) { try { $p.Kill() } catch {} }

    Remove-Item $profileDir -Recurse -Force -ErrorAction SilentlyContinue

    if (Test-Path $outFile) {
      $dest = Join-Path $OutputDir "$route-$($theme.Name).png"
      Copy-Item $outFile $dest -Force
      Remove-Item $outFile -Force -ErrorAction SilentlyContinue
      Write-Host "captured $route ($($theme.Name)) $((Get-Item $dest).Length) bytes"
    } else {
      $failures++
      Write-Host "FAILED $route ($($theme.Name))"
    }
  }
}

exit $(if ($failures -eq 0) { 0 } else { 1 })
