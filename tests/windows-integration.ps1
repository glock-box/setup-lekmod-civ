<#
  Real-Windows integration test for lekmod-setup.exe.
  Uses a fake Steam library + fake Civilization V folder and small local test ZIPs.
  Temporarily points HKCU\Software\Valve\Steam SteamPath at the fake library and
  always restores the original registry state in a finally block.
#>
[CmdletBinding()]
param(
  [string]$Exe = "target\release\lekmod-setup.exe"
)

$ErrorActionPreference = 'Stop'
$failures = New-Object System.Collections.Generic.List[string]
function Check([string]$Name, [bool]$Ok) {
  if ($Ok) { Write-Host "PASS  $Name" } else { Write-Host "FAIL  $Name"; $failures.Add($Name) }
}

$Exe = (Resolve-Path -LiteralPath $Exe).Path
$base = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
$root  = Join-Path $base ("lekmod-it-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
$steam = Join-Path $root 'Steam'
$lib   = Join-Path $root 'SteamLibrary'
$civ   = Join-Path $lib "steamapps\common\Sid Meier's Civilization V"
$dlc   = Join-Path $civ 'Assets\DLC'
$maps  = Join-Path $civ 'Assets\Maps'
$data  = Join-Path $root 'data'
$src   = Join-Path $root 'src'
$regKey = 'HKCU:\Software\Valve\Steam'

function Run-Exe([string[]]$Arguments) {
  # Windows PowerShell 5.1 turns native stderr into a terminating NativeCommandError
  # when $ErrorActionPreference is 'Stop'; relax it while invoking the exe.
  $prev = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try {
    $out = & $Exe @Arguments 2>&1 | Out-String
    $code = $LASTEXITCODE
  } finally {
    $ErrorActionPreference = $prev
  }
  Write-Host "> lekmod-setup.exe $($Arguments -join ' ')"
  if ($out.Trim()) { Write-Host $out.TrimEnd() }
  Write-Host "  exit=$code"
  return [pscustomobject]@{ Code = $code; Out = $out }
}

function New-Zip([string]$ZipPath, [System.Collections.Specialized.OrderedDictionary]$Files) {
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  if (Test-Path -LiteralPath $ZipPath) { Remove-Item -LiteralPath $ZipPath -Force }
  $zip = [IO.Compression.ZipFile]::Open($ZipPath, 'Create')
  try {
    foreach ($name in $Files.Keys) {
      $entry = $zip.CreateEntry($name)
      $w = New-Object IO.StreamWriter($entry.Open())
      $w.Write([string]$Files[$name]); $w.Dispose()
    }
  } finally { $zip.Dispose() }
}

$keyExisted = Test-Path $regKey
$prevSteamPath = $null
$prevExisted = $false
if ($keyExisted) {
  $props = Get-ItemProperty -Path $regKey -ErrorAction SilentlyContinue
  if ($props -and ($props.PSObject.Properties.Name -contains 'SteamPath')) { $prevExisted = $true; $prevSteamPath = $props.SteamPath }
}
$guiProc = $null

try {
  New-Item -ItemType Directory -Force -Path $dlc, $maps, $data, $src, (Join-Path $steam 'steamapps'), (Join-Path $lib 'steamapps') | Out-Null
  Set-Content -LiteralPath (Join-Path $civ 'CivilizationV.exe') -Value 'MZ' -Encoding ASCII

  # Pre-existing manual installs that must be backed up and restored
  New-Item -ItemType Directory -Force -Path (Join-Path $dlc 'LEKMODv34_15'), (Join-Path $maps 'Lekmap v6.3'), (Join-Path $dlc 'MyPack') | Out-Null
  Set-Content -LiteralPath (Join-Path $dlc 'LEKMODv34_15\manual.txt') -Value 'manual'
  Set-Content -LiteralPath (Join-Path $maps 'Lekmap v6.3\old_map.txt') -Value 'old-map'
  Set-Content -LiteralPath (Join-Path $dlc 'MyPack\original.txt') -Value 'original'

  # ---- 1. Basic CLI
  $r = Run-Exe @('--version'); Check '--version exit 0' ($r.Code -eq 0)
  $r = Run-Exe @('--help');    Check '--help exit 0' ($r.Code -eq 0)
  if ($r.Out.Trim()) {
    Check '--help mentions --custom-modpack' ($r.Out -match '--custom-modpack')
    Check '--help shows "Make sure you trust this source."' ($r.Out -match 'Make sure you trust this source\.')
  } else {
    Write-Host 'NOTE: stdout not captured (GUI-subsystem exe); checking exit codes only for --help.'
  }
  $r = Run-Exe @('--list');  Check '--list exit 0' ($r.Code -eq 0)
  $r = Run-Exe @('--bogus'); Check 'unknown flag exits non-zero' ($r.Code -ne 0)

  # ---- 2. Steam registry detection
  # Steam root -> libraryfolders.vdf -> second library -> appmanifest_8930.acf -> Civ V.
  $steamVdf = $steam -replace '\\', '\\\\'
  $libVdf   = $lib -replace '\\', '\\\\'
  @"
"libraryfolders"
{
	"0"
	{
		"path"		"$steamVdf"
	}
	"1"
	{
		"path"		"$libVdf"
		"apps"
		{
			"8930"		"12345"
		}
	}
}
"@ | Set-Content -LiteralPath (Join-Path $steam 'steamapps\libraryfolders.vdf') -Encoding UTF8
  @"
"AppState"
{
	"appid"		"8930"
	"name"		"Sid Meier's Civilization V"
	"installdir"		"Sid Meier's Civilization V"
}
"@ | Set-Content -LiteralPath (Join-Path $lib 'steamapps\appmanifest_8930.acf') -Encoding UTF8

  if (-not $keyExisted) { New-Item -Path $regKey -Force | Out-Null }
  Set-ItemProperty -Path $regKey -Name 'SteamPath' -Value ($steam -replace '\\', '/')
  Write-Host "Set $regKey SteamPath = $steam (key existed before: $keyExisted, value existed before: $prevExisted)"

  $r = Run-Exe @('--detect')
  Check '--detect exit 0 with test SteamPath' ($r.Code -eq 0)
  if ($r.Out.Trim()) {
    Check '--detect prints the fake Civ V path' ($r.Out -match [regex]::Escape($civ))
  } else {
    Write-Host 'NOTE: stdout not captured; detection is verified by the install below, which omits --civ5.'
  }

  # ---- 3. Test packages
  $nl = [string][char]13 + [char]10
  $bat = (@('@echo off',
    'echo ran> "%~dp0ui_check_ran.txt"',
    'if not exist "%~dp0Lua\UI" mkdir "%~dp0Lua\UI"',
    'echo LekmodUiConfigured = true> "%~dp0Lua\UI\LekmodUiConfigured.lua"',
    'exit /b 0') -join $nl) + $nl
  $modZip = Join-Path $src 'lekmod.zip'
  New-Zip $modZip ([ordered]@{ 'LEKMOD_v35.4/MPModsPack.Civ5Pkg' = 'pkg'; 'LEKMOD_v35.4/ui_check.bat' = $bat })
  $mapZip = Join-Path $src 'lekmap.zip'
  New-Zip $mapZip ([ordered]@{ 'Lekmap v6.3/Pangaea.lua' = '-- map' })
  $customFolder = Join-Path $src 'MyPack'
  New-Item -ItemType Directory -Force -Path $customFolder | Out-Null
  Set-Content -LiteralPath (Join-Path $customFolder 'custom.txt') -Value 'custom-folder'
  $customZip = Join-Path $src 'ZipPack.zip'
  New-Zip $customZip ([ordered]@{ 'ZipPack/z.txt' = 'custom-zip' })

  # ---- 4. Install without --civ5 (registry detection) + custom modpack from a folder
  $r = Run-Exe @('--install', '--data-dir', $data, '--lekmod', 'v35.4', '--lekmap', 'v6.3',
                 '--local-lekmod', $modZip, '--local-lekmap', $mapZip,
                 '--custom-modpack', $customFolder, '--custom-modpack-target', 'dlc')
  Check 'install exit 0' ($r.Code -eq 0)
  Check 'LEKMOD_v35.4 installed into detected Civ V' (Test-Path -LiteralPath (Join-Path $dlc 'LEKMOD_v35.4\MPModsPack.Civ5Pkg'))
  Check 'ui_check.bat ran via cmd.exe (marker)' (Test-Path -LiteralPath (Join-Path $dlc 'LEKMOD_v35.4\ui_check_ran.txt'))
  Check 'Lekmap v6.3 installed' (Test-Path -LiteralPath (Join-Path $maps 'Lekmap v6.3\Pangaea.lua'))
  Check 'custom modpack (folder) installed in Assets\DLC' (Test-Path -LiteralPath (Join-Path $dlc 'MyPack\custom.txt'))
  Check 'manual LEKMODv34_15 moved out of DLC' (-not (Test-Path -LiteralPath (Join-Path $dlc 'LEKMODv34_15')))
  $backupFiles = @(Get-ChildItem -LiteralPath (Join-Path $data 'backups') -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object { $_.Name })
  Check 'backup contains manual.txt' ($backupFiles -contains 'manual.txt')
  Check 'backup contains old_map.txt' ($backupFiles -contains 'old_map.txt')
  Check 'backup contains original.txt (pre-existing MyPack)' ($backupFiles -contains 'original.txt')
  $statePath = Join-Path $data 'state.json'
  Check 'state.json exists' (Test-Path -LiteralPath $statePath)
  if (Test-Path -LiteralPath $statePath) {
    $state = Get-Content -LiteralPath $statePath -Raw | ConvertFrom-Json
    Check 'state.json records LEKMOD v35.4' ($state.active_lekmod.id -eq 'v35.4')
    Check 'state.json records custom modpack MyPack' (@($state.custom_modpacks | Where-Object { $_.folder -eq 'MyPack' }).Count -eq 1)
    Check 'state.json records backups' (@($state.backups).Count -ge 3)
  }

  # ---- 5. Replace custom modpack with a local ZIP into Assets\Maps (custom only)
  $r = Run-Exe @('--install', '--civ5', $civ, '--data-dir', $data, '--custom-modpack', $customZip, '--custom-modpack-target', 'maps')
  Check 'custom ZIP install exit 0' ($r.Code -eq 0)
  Check 'custom modpack (zip) installed in Assets\Maps' (Test-Path -LiteralPath (Join-Path $maps 'ZipPack\z.txt'))
  Check 'previous custom modpack removed' (-not (Test-Path -LiteralPath (Join-Path $dlc 'MyPack\custom.txt')))
  Check 'pre-existing MyPack restored when custom replaced' (Test-Path -LiteralPath (Join-Path $dlc 'MyPack\original.txt'))
  Check 'LEKMOD untouched by custom-only run' (Test-Path -LiteralPath (Join-Path $dlc 'LEKMOD_v35.4\MPModsPack.Civ5Pkg'))

  $r = Run-Exe @('--install', '--civ5', $civ, '--data-dir', $data, '--custom-modpack', (Join-Path $src 'missing.zip'))
  Check 'missing custom modpack exits non-zero' ($r.Code -ne 0)
  $r = Run-Exe @('--install', '--civ5', $civ, '--data-dir', $data, '--custom-modpack', $customZip, '--custom-modpack-target', 'cache')
  Check 'bad custom target exits non-zero' ($r.Code -ne 0)

  # ---- 6. Uninstall
  $r = Run-Exe @('--uninstall', '--civ5', $civ, '--data-dir', $data)
  Check 'uninstall exit 0' ($r.Code -eq 0)
  Check 'LEKMOD_v35.4 removed' (-not (Test-Path -LiteralPath (Join-Path $dlc 'LEKMOD_v35.4')))
  Check 'installed Lekmap v6.3 removed' (-not (Test-Path -LiteralPath (Join-Path $maps 'Lekmap v6.3\Pangaea.lua')))
  Check 'custom modpack ZipPack removed' (-not (Test-Path -LiteralPath (Join-Path $maps 'ZipPack')))
  Check 'manual LEKMODv34_15 restored' (Test-Path -LiteralPath (Join-Path $dlc 'LEKMODv34_15\manual.txt'))
  Check 'hand-installed Lekmap v6.3 restored' (Test-Path -LiteralPath (Join-Path $maps 'Lekmap v6.3\old_map.txt'))
  Check 'pre-existing MyPack still present' (Test-Path -LiteralPath (Join-Path $dlc 'MyPack\original.txt'))
  Check 'state.json removed' (-not (Test-Path -LiteralPath $statePath))

  # ---- 7. GUI startup
  $guiOut = Join-Path $root 'gui-stdout.txt'
  $guiErr = Join-Path $root 'gui-stderr.txt'
  $guiProc = Start-Process -FilePath $Exe -PassThru -RedirectStandardOutput $guiOut -RedirectStandardError $guiErr
  Start-Sleep -Seconds 3
  $guiProc.Refresh()
  $alive = -not $guiProc.HasExited
  Check 'GUI stayed alive for 3 seconds' $alive
  if (-not $alive) {
    Write-Host "GUI exited early with exit code $($guiProc.ExitCode)"
    foreach ($f in @($guiOut, $guiErr)) {
      Write-Host "----- $(Split-Path -Leaf $f) -----"
      if (Test-Path -LiteralPath $f) {
        $txt = Get-Content -LiteralPath $f -Raw
        if ($txt) { Write-Host $txt } else { Write-Host '(empty)' }
      }
    }
    $log = Join-Path $data 'install.log'
    if (Test-Path -LiteralPath $log) { Write-Host '----- install.log (tail) -----'; Get-Content -LiteralPath $log -Tail 20 | Out-Host }
  }
  if ($alive) {
    Check 'GUI created a main window' ($guiProc.MainWindowHandle -ne 0)
    [void]$guiProc.CloseMainWindow()
    if (-not $guiProc.WaitForExit(5000)) { $guiProc.Kill(); $guiProc.WaitForExit() }
  }
  Check 'GUI stopped' ($guiProc.HasExited)
}
finally {
  if ($guiProc -and -not $guiProc.HasExited) { try { $guiProc.Kill() } catch {} }
  if ($prevExisted) {
    Set-ItemProperty -Path $regKey -Name 'SteamPath' -Value $prevSteamPath
  } elseif (Test-Path $regKey) {
    Remove-ItemProperty -Path $regKey -Name 'SteamPath' -ErrorAction SilentlyContinue
    if (-not $keyExisted) {
      $left = Get-Item -Path $regKey
      if ($left.ValueCount -eq 0 -and $left.SubKeyCount -eq 0) { Remove-Item -Path $regKey }
    }
  }
  Write-Host "Registry restored (key existed before: $keyExisted, SteamPath existed before: $prevExisted)"
  Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
  Write-Error ("Integration test failed: " + ($failures -join '; '))
  exit 1
}
Write-Host 'Integration test passed.'
