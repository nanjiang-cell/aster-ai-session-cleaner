<#
.SYNOPSIS
  Loads the toolchain environment for building Aster (AI Session Cleaner) on this machine.

.DESCRIPTION
  This machine keeps its toolchains outside C: (see docs/DEVELOPMENT.md):

    E:\X\Desktop\AI-Out put\.tools\node-v26.15.1-win-x64   Node.js + npm
    E:\X\Desktop\AI-Out put\.tools\cargo                  CARGO_HOME
    E:\X\Desktop\AI-Out put\.tools\rustup                 RUSTUP_HOME
    E:\asc-mingw\mingw64                                   MinGW-w64 (gcc / windres / dlltool)
    E:\asc-work                                            space-free junction to the workspace output dir

  Two path constraints make the junctions necessary:
    1. GNU windres (used by tauri-winres) splits its arguments on spaces, so the
       Rust target directory must not contain spaces.
    2. gcc resolves its install prefix from its own path, so MinGW itself must
       live in a space-free directory.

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

$toolsRoot = 'E:\X\Desktop\AI-Out put\.tools'
$mingwRoot = 'E:\asc-mingw\mingw64'
$nodeDir = Join-Path $toolsRoot 'node-v26.15.1-win-x64'
$cargoHome = Join-Path $toolsRoot 'cargo'
$rustupHome = Join-Path $toolsRoot 'rustup'
$targetScratch = 'E:\asc-work'

$projectRoot = Split-Path -Parent $PSScriptRoot
$workspaceRoot = Split-Path -Parent $projectRoot

if (-not (Test-Path $nodeDir)) { throw "Node.js not found at $nodeDir" }
if (-not (Test-Path (Join-Path $cargoHome 'bin\cargo.exe'))) { throw "Cargo not found in $cargoHome" }
if (-not (Test-Path (Join-Path $mingwRoot 'bin\gcc.exe'))) { throw "MinGW not found at $mingwRoot" }

$env:CARGO_HOME = $cargoHome
$env:RUSTUP_HOME = $rustupHome
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = Join-Path $mingwRoot 'bin\gcc.exe'

# Put our toolchains first on PATH for this process only.
$toolPath = @(
  $nodeDir,
  (Join-Path $cargoHome 'bin'),
  (Join-Path $mingwRoot 'bin')
) -join ';'
$env:PATH = "$toolPath;$env:PATH"

# Keep temporary files off C: (sandbox / cleanup).
$scratch = Join-Path $toolsRoot 'tmp'
New-Item -ItemType Directory -Force -Path $scratch | Out-Null
$env:TMP = $scratch
$env:TEMP = $scratch

# GNU windres cannot handle spaces in the target directory. When the workspace
# path contains a space, use the space-free junction (E:\asc-work) as the cargo
# target directory.
if ($workspaceRoot -match '\s') {
  if (-not (Test-Path $targetScratch)) {
    Write-Warning "Space-free junction $targetScratch not found. Create it with: cmd /c mklink /J `"$targetScratch`" `"$workspaceRoot`""
  } else {
    $relativeTarget = Join-Path $targetScratch (Split-Path -Leaf $projectRoot)
    $env:CARGO_TARGET_DIR = Join-Path $relativeTarget 'src-tauri\target'
  }
}

Write-Host "node     : $(& (Join-Path $nodeDir 'node.exe') -v)"
Write-Host "npm      : $(& (Join-Path $nodeDir 'npm.cmd') -v)"
Write-Host "rustc    : $(& (Join-Path $cargoHome 'bin\rustc.exe') -V)"
Write-Host "toolchain: $(& (Join-Path $cargoHome 'bin\rustup.exe') show active-toolchain)"
if ($env:CARGO_TARGET_DIR) { Write-Host "target   : $env:CARGO_TARGET_DIR" }

if ($Run) {
  Push-Location $projectRoot
  try {
    Invoke-Expression $Run
  } finally {
    Pop-Location
  }
}
