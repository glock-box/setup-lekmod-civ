<#
  Quick Windows build script for LEKMOD Installer (Rust).
  Produces dist\lekmod-setup.exe using the native MSVC/GNU Rust toolchain.
#>
[CmdletBinding()]
param(
  [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot

Push-Location $root
try {
  if (-not $SkipTests) {
    Write-Host 'Running cargo test...'
    cargo test
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
  }

  Write-Host 'Building release binary...'
  cargo build --release
  if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

  $dist = Join-Path $root 'dist'
  New-Item -ItemType Directory -Force -Path $dist | Out-Null
  $src = Join-Path $root 'targeteleaselekmod-setup.exe'
  $dst = Join-Path $dist 'lekmod-setup.exe'
  Copy-Item -LiteralPath $src -Destination $dst -Force
  $sizeMb = [Math]::Round((Get-Item -LiteralPath $dst).Length / 1MB, 2)
  Write-Host "Built $dst ($sizeMb MB)"
} finally {
  Pop-Location
}
