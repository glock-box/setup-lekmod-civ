<#
  CI smoke test for the built installer (dist\LekmodCivSetup-*.exe).
  Installs into a fake Civilization V folder, switches versions, and uninstalls,
  checking the folders and backups each time. Uses real downloads from the
  official Google Drive links unless -LocalDir points at a folder holding
  mod_<id>.zip / map_<id>.zip files.
#>
param([string]$LocalDir = '', [string]$SetupExe = '')
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
if (-not $SetupExe) { $SetupExe = (Get-ChildItem (Join-Path $repo 'dist') -Filter 'LekmodCivSetup-*.exe' | Select-Object -First 1).FullName }
if (-not $SetupExe) { throw 'No installer found in dist/. Build it first.' }

$root = Join-Path $env:RUNNER_TEMP 'lekmod-smoke'
if (-not $env:RUNNER_TEMP) { $root = Join-Path ([IO.Path]::GetTempPath()) 'lekmod-smoke' }
if (Test-Path $root) { Remove-Item $root -Recurse -Force }
$civ = Join-Path $root "Sid Meier's Civilization V"
$dlc = Join-Path $civ 'Assets\DLC'
$maps = Join-Path $civ 'Assets\Maps'
New-Item -ItemType Directory -Force -Path $dlc, $maps, (Join-Path $dlc 'UI_bc1') | Out-Null
# A hand-installed older LEKMOD and a hand-installed Lekmap, which must be backed up and restored.
New-Item -ItemType Directory -Force -Path (Join-Path $dlc 'LEKMODv34_15'), (Join-Path $maps 'Lekmap v6.0') | Out-Null
Set-Content (Join-Path $dlc 'LEKMODv34_15\manual.txt') 'manual'
Set-Content (Join-Path $maps 'Lekmap v6.0\old.txt') 'oldmap'

$data = Join-Path $env:ProgramData 'LekmodCivSetup'
$failures = @()
function Check([string]$What, [bool]$Cond) {
  if ($Cond) { Write-Host "PASS $What" } else { Write-Host "FAIL $What"; $script:failures += $What }
}
function LocalArg([string]$Kind, [string]$Id) {
  if (-not $LocalDir) { return '' }
  $name = if ($Kind -eq 'mod') { "mod_$Id.zip" } else { "map_$($Id.TrimStart('v')).zip" }
  return (Join-Path $LocalDir $name)
}
function Run-Setup([string[]]$Extra) {
  $a = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/DIR=`"$civ`"", "/LOG=`"$root\setup.log`"") + $Extra
  $m = LocalArg 'mod' (($Extra | Where-Object { $_ -like '/lekmod=*' }) -replace '/lekmod=', '')
  if ($m) { $a += "/locallekmod=`"$m`"" }
  $mapsArg = (($Extra | Where-Object { $_ -like '/lekmap=*' }) -replace '/lekmap=', '')
  if ($mapsArg -and $mapsArg -notmatch ',') { $l = LocalArg 'map' $mapsArg; if ($l) { $a += "/locallekmap=`"$l`"" } }
  Write-Host "> $SetupExe $($a -join ' ')"
  $p = Start-Process -FilePath $SetupExe -ArgumentList $a -Wait -PassThru
  if (Test-Path "$root\setup.log") { Get-Content "$root\setup.log" | Select-String -Pattern 'PowerShell|Engine|error' | ForEach-Object { Write-Host "  log: $_" } }
  return $p.ExitCode
}
function DlcNames { @(Get-ChildItem $dlc | ForEach-Object Name | Sort-Object) }
function MapNames { @(Get-ChildItem $maps | ForEach-Object Name | Sort-Object) }

# 1. Fresh install: v35.4 + Lekmap v6.3 and v6.0
$rc = Run-Setup @('/lekmod=v35.4', '/lekmap=v6.3,v6.0')
Check 'install exit code 0' ($rc -eq 0)
Check 'LEKMOD_v35.4 installed' (Test-Path (Join-Path $dlc 'LEKMOD_v35.4\Lua'))
Check 'ui_check.bat ran' (Test-Path (Join-Path $dlc 'LEKMOD_v35.4\Lua\UI\LekmodUiConfigured.lua'))
Check 'manual LEKMODv34_15 moved out of DLC' (-not (Test-Path (Join-Path $dlc 'LEKMODv34_15')))
Check 'manual LEKMODv34_15 backed up' (Test-Path (Join-Path $data 'backups\dlc\LEKMODv34_15\manual.txt'))
Check 'Lekmap v6.3 installed' (Test-Path (Join-Path $maps 'Lekmap v6.3'))
Check 'Lekmap v6.0 installed' (Test-Path (Join-Path $maps 'Lekmap v6.0'))
Check 'hand-installed Lekmap v6.0 backed up' (Test-Path (Join-Path $data 'backups\maps\Lekmap v6.0\old.txt'))
Check 'EUI folder untouched' (Test-Path (Join-Path $dlc 'UI_bc1'))

# 2. Switch version: v34.15, Lekmap v6.2 only
$rc = Run-Setup @('/lekmod=v34.15', '/lekmap=v6.2')
Check 'switch exit code 0' ($rc -eq 0)
Check 'LEKMOD_v34.15 installed' (Test-Path (Join-Path $dlc 'LEKMOD_v34.15'))
Check 'LEKMOD_v35.4 removed after switch' (-not (Test-Path (Join-Path $dlc 'LEKMOD_v35.4')))
Check 'Lekmap v6.2 installed' (Test-Path (Join-Path $maps 'Lekmap v6.2'))
Check 'Lekmap v6.3 removed (unselected)' (-not (Test-Path (Join-Path $maps 'Lekmap v6.3')))
Check 'hand-installed Lekmap v6.0 restored when unselected' (Test-Path (Join-Path $maps 'Lekmap v6.0\old.txt'))

# 3. Uninstall
$unins = Join-Path $civ 'unins000.exe'
Check 'uninstaller exists' (Test-Path $unins)
if (Test-Path $unins) {
  $p = Start-Process -FilePath $unins -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
  Start-Sleep -Seconds 3
  Check 'uninstall exit code 0' ($p.ExitCode -eq 0)
}
Check 'LEKMOD_v34.15 removed on uninstall' (-not (Test-Path (Join-Path $dlc 'LEKMOD_v34.15')))
Check 'manual LEKMODv34_15 restored on uninstall' (Test-Path (Join-Path $dlc 'LEKMODv34_15\manual.txt'))
Check 'Lekmap v6.2 removed on uninstall' (-not (Test-Path (Join-Path $maps 'Lekmap v6.2')))
Check 'hand-installed Lekmap v6.0 still present' (Test-Path (Join-Path $maps 'Lekmap v6.0\old.txt'))
Check '.lekmod-installer folder removed' (-not (Test-Path (Join-Path $civ '.lekmod-installer')))
Check 'installer data removed' (-not (Test-Path (Join-Path $data 'state.json')))

Write-Host "DLC:  $((DlcNames) -join ', ')"
Write-Host "Maps: $((MapNames) -join ', ')"
if (Test-Path (Join-Path $data 'install.log')) { Get-Content (Join-Path $data 'install.log') }
if ($failures.Count) { Write-Error "Smoke test failed: $($failures -join '; ')"; exit 1 }
Write-Host 'Smoke test passed.'
