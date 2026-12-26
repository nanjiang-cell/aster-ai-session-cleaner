<#
.SYNOPSIS
  Loads the toolchain environment for building Aster (AI Session Cleaner).

.DESCRIPTION
  Reads toolchain locations from environment variables so the repo contains no
  machine-specific paths:

    ASTER_TOOLS_ROOT   parent directory containing node / cargo / rustup / mingw64
    ASTER_MINGW_ROOT   MinGW-w64 root (gcc / windres / dlltool), optional
    ASTER_TARGET_DIR   space-free Cargo target directory, optional
    ASTER_TMP_DIR      temporary directory kept off C:, optional

  Expected layout under ASTER_TOOLS_ROOT:
    node-v<version>-win-x64\   Node.js + npm
    cargo\                     CARGO_HOME
    rustup\                    RUSTUP_HOME
    tmp\                       temporary files

  GNU windres (used by tauri-winres) splits its arguments on spaces, so the
  Rust target directory must not contain spaces. gcc resolves its install
  prefix from its own path, so MinGW must also live in a space-free directory.

  If these variables are unset, the script falls back to standard installed
  toolchains on PATH (node / cargo / rustup) and a local target directory.

  Usage (dot-source it in the current session):
    . .\scripts\dev-env.ps1

  Or run a command with the environment applied:
    .\scripts\dev-env.ps1 -Run "npm run build"
#>
[CmdletBinding()]
param(
  [string]$Run
)

$ErrorActionPreference = 'Continue'

$projectRoot = Split-Path -Parent $PSScriptRoot
$toolsRoot = $env:ASTER_TOOLS_ROOT
$mingwRoot = $env:ASTER_MINGW_ROOT
$targetScratch = $env:ASTER_TARGET_DIR

if ($toolsRoot) {
  $nodeDir = Get-ChildItem -Path $toolsRoot -Directory -Filter 'node-v*-win-x64' | Sort-Object Name -Descending | Select-Object -First 1 -ExpandProperty FullName
  $cargoHome = Join-Path $toolsRoot 'cargo'
  $rustupHome = Join-Path $toolsRoot 'rustup'
  $scratch = if ($env:ASTER_TMP_DIR) { $env:ASTER_TMP_DIR } else { Join-Path $toolsRoot 'tmp' }
} else {
  $nodeCmd = Get-Command node -ErrorAction SilentlyContinue
  $nodeDir = if ($nodeCmd) { Split-Path -Parent $nodeCmd.Source } else { $null }
  $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
  $rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
  $scratch = if ($env:ASTER_TMP_DIR) { $env:ASTER_TMP_DIR } else { Join-Path $env:TEMP 'aster' }
}

if (-not $mingwRoot) {
  $candidate = Join-Path $env:USERPROFILE 'mingw64'
  if (Test-Path (Join-Path $candidate 'bin\gcc.exe')) { $mingwRoot = $candidate }
}

if ($nodeDir -and (Test-Path $nodeDir)) {
  $env:PATH = "$nodeDir;$env:PATH"
}
if (Test-Path (Join-Path $cargoHome 'bin\cargo.exe')) {
  $env:CARGO_HOME = $cargoHome
  $env:RUSTUP_HOME = $rustupHome
  $env:PATH = "$(Join-Path $cargoHome 'bin');$env:PATH"
}
if ($mingwRoot -and (Test-Path (Join-Path $mingwRoot 'bin\gcc.exe'))) {
  $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = Join-Path $mingwRoot 'bin\gcc.exe'
  $env:PATH = "$(Join-Path $mingwRoot 'bin');$env:PATH"
}

New-Item -ItemType Directory -Force -Path $scratch | Out-Null
$env:TMP = $scratch
$env:TEMP = $scratch

# Use a space-free target directory when the project path contains spaces.
if ($projectRoot -match '\s') {
  if ($targetScratch -and (Test-Path $targetScratch)) {
    $env:CARGO_TARGET_DIR = Join-Path (Join-Path $targetScratch (Split-Path -Leaf $projectRoot)) 'src-tauri\target'
  } else {
    Write-Warning 'Project path contains spaces; set ASTER_TARGET_DIR to a space-free directory for Cargo.'
  }
}

if (Get-Command node -ErrorAction SilentlyContinue) { Write-Host "node     : $(node -v)" }
if (Get-Command cargo -ErrorAction SilentlyContinue) { Write-Host "rustc    : $(rustc -V)" }
if ($env:CARGO_TARGET_DIR) { Write-Host "target   : $env:CARGO_TARGET_DIR" }

if ($Run) {
  Push-Location $projectRoot
  try {
    Invoke-Expression $Run
  } finally {
    Pop-Location
  }
}
