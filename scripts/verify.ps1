<#
.SYNOPSIS
  Runs every P1 verification step: TypeScript, frontend tests, frontend build,
  Rust check and Rust unit tests.

.DESCRIPTION
  Loads the toolchain environment via scripts/dev-env.ps1 and runs each step,
  printing a PASS/FAIL summary. Exit code is 0 only when every step passed.

  Usage:
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify.ps1
#>
[CmdletBinding()]
param(
  [switch]$SkipRust
)

$ErrorActionPreference = 'Continue'

$projectRoot = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot 'dev-env.ps1')

Push-Location $projectRoot
try {
  $results = [System.Collections.Generic.List[object]]::new()

  function Invoke-Step {
    param([string]$Name, [scriptblock]$Action)
    Write-Host ""
    Write-Host "=== $Name ===" -ForegroundColor Cyan
    & $Action
    $code = $LASTEXITCODE
    $ok = ($code -eq 0)
    $results.Add([pscustomobject]@{ Step = $Name; Status = $(if ($ok) { 'PASS' } else { 'FAIL' }); ExitCode = $code })
    if (-not $ok) { Write-Host "$Name FAILED (exit $code)" -ForegroundColor Red }
    return $ok
  }

  Invoke-Step 'TypeScript type check' { & node node_modules/typescript/bin/tsc --noEmit } | Out-Null
  Invoke-Step 'Frontend unit tests' { & node node_modules/vitest/vitest.mjs run } | Out-Null
  Invoke-Step 'Frontend production build' { & node node_modules/vite/bin/vite.js build } | Out-Null

  if (-not $SkipRust) {
    $manifest = Join-Path $projectRoot 'src-tauri\Cargo.toml'
    Invoke-Step 'Rust cargo check (GNU target)' {
      & cargo check --target x86_64-pc-windows-gnu --manifest-path $manifest
    } | Out-Null
    Invoke-Step 'Rust unit tests (GNU target)' {
      & cargo test --target x86_64-pc-windows-gnu --manifest-path $manifest
    } | Out-Null
  }

  Write-Host ""
  Write-Host "================ SUMMARY ================" -ForegroundColor Cyan
  $results | Format-Table -AutoSize | Out-String | Write-Host

  $failed = $results | Where-Object { $_.Status -ne 'PASS' }
  exit $(if ($failed) { 1 } else { 0 })
} finally {
  Pop-Location
}
