<#
  Builds the Windows installer.
  Requires: Inno Setup 6 (choco install innosetup -y) and Python 3.

  Usage:  powershell -ExecutionPolicy Bypass -File installer\build.ps1 [-Version 1.0.0]
  Output: dist\LekmodCivSetup-<Version>.exe
#>
param([string]$Version = '1.0.0')
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot

$python = @('python', 'python3', 'py') | Where-Object { Get-Command $_ -ErrorAction SilentlyContinue } | Select-Object -First 1
if (-not $python) { throw 'Python 3 not found (needed to validate versions.json).' }
& $python (Join-Path $here 'validate_manifest.py') --emit-iss (Join-Path $here 'versions.iss')
if ($LASTEXITCODE -ne 0) { throw 'versions.json is invalid.' }

$iscc = @(
  (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
  (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
  (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) {
  $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
  if ($cmd) { $iscc = $cmd.Source }
}
if (-not $iscc) { throw 'ISCC.exe (Inno Setup 6) not found. Install it with: choco install innosetup -y' }

& $iscc "/DMyAppVersion=$Version" (Join-Path $here 'lekmod-setup.iss')
if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }
Get-ChildItem (Join-Path (Split-Path $here -Parent) 'dist') -Filter *.exe | ForEach-Object { "Built: $($_.FullName) ($([math]::Round($_.Length/1KB)) KB)" }
