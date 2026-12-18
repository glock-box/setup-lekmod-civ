<#
  LekmodCivSetup engine (Windows PowerShell 5.1+).

  Called by the Inno Setup installer (lekmod-setup.iss) and by the uninstaller.
  Can also be run by hand; see README.md.

  What it manages (same layout as the manual guide in README.md):
    <Civ V>\Assets\DLC\LEKMOD_<version>\     one LEKMOD version at a time
    <Civ V>\Assets\Maps\Lekmap <version>\   one or more Lekmap packs

  Backups / state live in -DataDir (default %ProgramData%\LekmodCivSetup):
    state.json          what this installer installed + what it backed up
    backups\dlc\...     LEKMOD folders that existed before we touched them
    backups\maps\...    Lekmap folders that existed before we touched them
    downloads\...       cached zips (verified by SHA-256)
    install.log         log of every run
#>
[CmdletBinding()]
param(
  [ValidateSet('Install', 'Uninstall', 'Detect')]
  [string]$Action = 'Install',
  [string]$Civ5Path = '',
  # LEKMOD version id from versions.json (e.g. v35.4). Empty = do not install LEKMOD.
  [string]$LekmodVersion = '',
  # Comma separated Lekmap ids from versions.json (e.g. "v6.3,v6.2").
  [string]$LekmapVersions = '',
  [switch]$RemoveLekmap,
  [string]$ManifestPath = '',
  # Local zips (skip download). Lekmap format: "v6.3=C:\path\lekmap.zip;v6.2=D:\other.zip" or a single path when one map is selected.
  [string]$LocalLekmodZip = '',
  [string]$LocalLekmapZips = '',
  # Keep LEKMOD folders that were installed by hand or by the official LEKMOD installer (not recommended: Civ V may load the wrong one).
  [switch]$KeepOtherLekmod,
  [switch]$SkipUiCheck,
  [string]$DataDir = '',
  [string]$ResultFile = ''
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 } catch {}

if (-not $DataDir) { $DataDir = Join-Path $env:ProgramData 'LekmodCivSetup' }
if (-not $ManifestPath) { $ManifestPath = Join-Path $PSScriptRoot 'versions.json' }
$StatePath  = Join-Path $DataDir 'state.json'
$BackupRoot = Join-Path $DataDir 'backups'
$CacheDir   = Join-Path $DataDir 'downloads'
$LogPath    = Join-Path $DataDir 'install.log'
New-Item -ItemType Directory -Force -Path $DataDir | Out-Null

function Write-Log([string]$Message) {
  $line = ('{0} {1}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $Message)
  Write-Host $line
  try { Add-Content -LiteralPath $LogPath -Value $line -Encoding UTF8 } catch {}
}

function Write-Result([string]$Status, [string]$Message) {
  if ($ResultFile) {
    try { Set-Content -LiteralPath $ResultFile -Value @($Status, $Message) -Encoding UTF8 } catch {}
  }
}

# ---------------------------------------------------------------- helpers
function Test-Civ5Path([string]$Path) {
  if (-not $Path -or -not (Test-Path -LiteralPath $Path -PathType Container)) { return $false }
  foreach ($marker in 'CivilizationV.exe', 'CivilizationV_DX11.exe', 'CivilizationV_Tablet.exe', 'Assets\DLC') {
    if (Test-Path -LiteralPath (Join-Path $Path $marker)) { return $true }
  }
  return $false
}

function Find-Civ5Path {
  $steamRoots = New-Object System.Collections.Generic.List[string]
  foreach ($key in 'HKCU:\Software\Valve\Steam', 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam', 'HKLM:\SOFTWARE\Valve\Steam') {
    try {
      $p = Get-ItemProperty -Path $key -ErrorAction Stop
      foreach ($name in 'SteamPath', 'InstallPath') {
        if ($p.$name) { $steamRoots.Add(($p.$name -replace '/', '\')) }
      }
    } catch {}
  }
  $libraries = New-Object System.Collections.Generic.List[string]
  foreach ($root in $steamRoots) {
    if (-not $libraries.Contains($root)) { $libraries.Add($root) }
    $vdf = Join-Path $root 'steamapps\libraryfolders.vdf'
    if (Test-Path -LiteralPath $vdf) {
      foreach ($line in Get-Content -LiteralPath $vdf) {
        if ($line -match '"path"\s+"([^"]+)"') {
          $lib = $Matches[1] -replace '\\\\', '\'
          if (-not $libraries.Contains($lib)) { $libraries.Add($lib) }
        } elseif ($line -match '^\s*"\d+"\s+"([A-Za-z]:[^"]+)"') {
          # old vdf format: "1"  "D:\\SteamLibrary"
          $lib = $Matches[1] -replace '\\\\', '\'
          if (-not $libraries.Contains($lib)) { $libraries.Add($lib) }
        }
      }
    }
  }
  $pf86 = ${env:ProgramFiles(x86)}
  foreach ($lib in $libraries) {
    $candidate = Join-Path $lib "steamapps\common\Sid Meier's Civilization V"
    if (Test-Civ5Path $candidate) { return $candidate }
  }
  foreach ($fallback in "$pf86\Steam\steamapps\common\Sid Meier's Civilization V", "$env:ProgramFiles\Steam\steamapps\common\Sid Meier's Civilization V") {
    if ($fallback -and (Test-Civ5Path $fallback)) { return $fallback }
  }
  return ''
}

function Read-Manifest {
  if (-not (Test-Path -LiteralPath $ManifestPath)) { throw "Manifest not found: $ManifestPath" }
  return (Get-Content -LiteralPath $ManifestPath -Raw -Encoding UTF8 | ConvertFrom-Json)
}

function Get-Entry($Manifest, [string]$Kind, [string]$Id) {
  $entry = @($Manifest.$Kind) | Where-Object { $_.id -eq $Id } | Select-Object -First 1
  if (-not $entry) { throw "$Kind version '$Id' is not in $ManifestPath" }
  if (-not $entry.folder -or $entry.folder -match '[\\/:*?"<>|]' -or $entry.folder -in '.', '..') { throw "Invalid folder name for $Kind $Id" }
  return $entry
}

function Read-State {
  if (Test-Path -LiteralPath $StatePath) {
    $s = Get-Content -LiteralPath $StatePath -Raw -Encoding UTF8 | ConvertFrom-Json
  } else {
    $s = [pscustomobject]@{}
  }
  foreach ($pair in @(@('civ5', ''), @('lekmod', $null), @('backedUpLekmod', @()), @('backedUpLekmap', @()))) {
    if (-not ($s.PSObject.Properties.Name -contains $pair[0])) { $s | Add-Member -NotePropertyName $pair[0] -NotePropertyValue $pair[1] }
  }
  if (-not ($s.PSObject.Properties.Name -contains 'lekmaps')) { $s | Add-Member -NotePropertyName 'lekmaps' -NotePropertyValue ([pscustomobject]@{}) }
  if ($null -eq $s.lekmaps) { $s.lekmaps = [pscustomobject]@{} }
  $s.backedUpLekmod = @($s.backedUpLekmod | Where-Object { $_ })
  $s.backedUpLekmap = @($s.backedUpLekmap | Where-Object { $_ })
  return $s
}

function Save-State($State) {
  $State | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $StatePath -Encoding UTF8
}

function Remove-FolderSafe([string]$Path) {
  if (Test-Path -LiteralPath $Path) {
    Get-ChildItem -LiteralPath $Path -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object { try { $_.Attributes = 'Normal' } catch {} }
    Remove-Item -LiteralPath $Path -Recurse -Force
  }
}

function Move-ToBackup([string]$Source, [string]$BackupDir) {
  New-Item -ItemType Directory -Force -Path (Split-Path -Parent $BackupDir) | Out-Null
  if (Test-Path -LiteralPath $BackupDir) {
    # An older backup of the same name exists; keep both.
    $BackupDir = $BackupDir + '.' + (Get-Date -Format 'yyyyMMddHHmmss')
  }
  Move-Item -LiteralPath $Source -Destination $BackupDir
  Write-Log "Backed up '$Source' -> '$BackupDir'"
}

function Get-Sha256([string]$Path) { return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }

function Test-ZipFile([string]$Path) {
  if (-not (Test-Path -LiteralPath $Path)) { return $false }
  $fs = [IO.File]::OpenRead($Path)
  try {
    if ($fs.Length -lt 4) { return $false }
    $b = New-Object byte[] 2
    [void]$fs.Read($b, 0, 2)
    return ($b[0] -eq 0x50 -and $b[1] -eq 0x4B)   # "PK"
  } finally { $fs.Dispose() }
}

function Get-Package($Entry, [string]$Kind, [string]$LocalZip) {
  $expected = ''
  if ($Entry.sha256 -and $Entry.sha256 -notmatch '^(PLACEHOLDER|TODO)') { $expected = $Entry.sha256.ToLowerInvariant() }

  if ($LocalZip) {
    if (-not (Test-Path -LiteralPath $LocalZip -PathType Leaf)) { throw "Local zip not found: $LocalZip" }
    if (-not (Test-ZipFile $LocalZip)) { throw "Local file is not a zip archive: $LocalZip" }
    if ($expected -and (Get-Sha256 $LocalZip) -ne $expected) {
      Write-Log "WARNING: local zip '$LocalZip' does not match the SHA-256 recorded for $($Entry.name); continuing because it was chosen explicitly."
    }
    Write-Log "Using local zip for $($Entry.name): $LocalZip"
    return (Resolve-Path -LiteralPath $LocalZip).Path
  }

  New-Item -ItemType Directory -Force -Path $CacheDir | Out-Null
  $cached = Join-Path $CacheDir ("{0}_{1}.zip" -f $Kind, $Entry.id)
  if ((Test-Path -LiteralPath $cached) -and (Test-ZipFile $cached) -and ((-not $expected) -or (Get-Sha256 $cached) -eq $expected)) {
    Write-Log "Using cached download for $($Entry.name)"
    return $cached
  }

  $urls = @()
  if ($Entry.url) { $urls += $Entry.url }
  if ($Entry.drive_id) { $urls += "https://drive.usercontent.google.com/download?id=$($Entry.drive_id)&export=download&confirm=t" }
  if ($urls.Count -eq 0) { throw "No download URL or Google Drive id for $($Entry.name). Add one to versions.json or pick a local zip." }

  $tmp = "$cached.part"
  $lastError = ''
  foreach ($url in $urls) {
    if ($url -match 'PLACEHOLDER|TODO') { $lastError = "placeholder URL for $($Entry.name)"; continue }
    for ($attempt = 1; $attempt -le 3; $attempt++) {
      try {
        Write-Log "Downloading $($Entry.name) from $url (attempt $attempt)"
        Invoke-WebRequest -Uri $url -OutFile $tmp -UseBasicParsing -MaximumRedirection 10
        if (-not (Test-ZipFile $tmp)) { throw "download was not a zip file (Google Drive may have returned an error page)" }
        if ($expected) {
          $actual = Get-Sha256 $tmp
          if ($actual -ne $expected) { throw "SHA-256 mismatch for $($Entry.name): expected $expected, got $actual" }
        } else {
          Write-Log "NOTE: no SHA-256 recorded for $($Entry.name); skipping checksum verification."
        }
        Move-Item -LiteralPath $tmp -Destination $cached -Force
        return $cached
      } catch {
        $lastError = $_.Exception.Message
        Write-Log "Download failed: $lastError"
        Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 2
      }
    }
  }
  throw "Could not download $($Entry.name): $lastError"
}

function Expand-Package([string]$Zip, [string]$WorkDir) {
  Remove-FolderSafe $WorkDir
  New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  $archive = [IO.Compression.ZipFile]::OpenRead($Zip)
  try {
    $root = [IO.Path]::GetFullPath($WorkDir)
    foreach ($e in $archive.Entries) {
      $rel = $e.FullName -replace '/', '\'
      $target = [IO.Path]::GetFullPath((Join-Path $root $rel))
      if (-not $target.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) { throw "Unsafe path in zip: $($e.FullName)" }
      if ($rel.EndsWith('\')) { New-Item -ItemType Directory -Force -Path $target | Out-Null; continue }
      New-Item -ItemType Directory -Force -Path (Split-Path -Parent $target) | Out-Null
      [IO.Compression.ZipFileExtensions]::ExtractToFile($e, $target, $true)
    }
  } finally { $archive.Dispose() }
  return $WorkDir
}

function Find-ContentFolder([string]$Root, [string]$Kind, [string]$PreferredName) {
  $dirs = @(Get-ChildItem -LiteralPath $Root -Directory -Recurse -Depth 3 | Where-Object { $_.FullName -notmatch '\\LEKMOD_DLL(\\|$)' })
  $all = @((Get-Item -LiteralPath $Root)) + $dirs
  $isContent = {
    param($d)
    if ($Kind -eq 'lekmod') { return (Test-Path -LiteralPath (Join-Path $d.FullName 'Lua')) -or (Test-Path -LiteralPath (Join-Path $d.FullName 'MPModsPack.Civ5Pkg')) }
    return (@(Get-ChildItem -LiteralPath $d.FullName -File -Filter '*.lua' -ErrorAction SilentlyContinue).Count -gt 0)
  }
  $named = $all | Where-Object { $_.Name -ieq $PreferredName -and (& $isContent $_) } | Select-Object -First 1
  if ($named) { return $named.FullName }
  $prefix = if ($Kind -eq 'lekmod') { 'LEKMOD' } else { 'Lekmap' }
  $prefixed = $dirs | Where-Object { $_.Name -like "$prefix*" -and (& $isContent $_) } | Select-Object -First 1
  if ($prefixed) { return $prefixed.FullName }
  if (& $isContent (Get-Item -LiteralPath $Root)) { return $Root }
  throw "Could not find the $Kind files inside the zip."
}

function Invoke-UiCheck([string]$ModFolder) {
  $bat = Join-Path $ModFolder 'ui_check.bat'
  if (-not (Test-Path -LiteralPath $bat)) { Write-Log 'No ui_check.bat in this version; skipping UI setup.'; return }
  Write-Log "Running ui_check.bat (picks Standard UI or EUI files) in $ModFolder"
  $p = Start-Process -FilePath $env:ComSpec -ArgumentList '/d', '/c', '""ui_check.bat" < nul"' -WorkingDirectory $ModFolder -WindowStyle Hidden -Wait -PassThru
  if ($p.ExitCode -ne 0) { Write-Log "WARNING: ui_check.bat exited with code $($p.ExitCode)" }
  $stamp = Join-Path $ModFolder 'Lua\UI\LekmodUiConfigured.lua'
  if (Test-Path -LiteralPath $stamp) { Write-Log 'UI files configured.' } else { Write-Log 'WARNING: ui_check.bat did not write Lua\UI\LekmodUiConfigured.lua; run ui_check.bat by hand if the mod does not load.' }
}

function Parse-LocalMapList([string]$Spec, [string[]]$Ids) {
  $map = @{}
  if (-not $Spec) { return $map }
  if ($Spec -notmatch '=' -and $Ids.Count -eq 1) { $map[$Ids[0]] = $Spec.Trim('"'); return $map }
  foreach ($part in ($Spec -split ';')) {
    if (-not $part.Trim()) { continue }
    $kv = $part -split '=', 2
    if ($kv.Count -ne 2) { throw "Bad -LocalLekmapZips entry '$part' (expected id=path)" }
    $map[$kv[0].Trim()] = $kv[1].Trim().Trim('"')
  }
  return $map
}

function Get-DlcDir([string]$Civ) { return (Join-Path $Civ 'Assets\DLC') }
function Get-MapsDir([string]$Civ) { return (Join-Path $Civ 'Assets\Maps') }

# ---------------------------------------------------------------- actions
function Invoke-Install {
  $civ = $Civ5Path
  if (-not $civ) { $civ = Find-Civ5Path }
  if (-not (Test-Civ5Path $civ)) { throw "Civilization V folder not found or invalid: '$civ'" }
  $civ = (Resolve-Path -LiteralPath $civ).Path.TrimEnd('\')
  Write-Log "Civilization V: $civ"

  $manifest = Read-Manifest
  $state = Read-State
  if ($state.civ5 -and ($state.civ5 -ne $civ)) { Write-Log "NOTE: previous install was in '$($state.civ5)'; now using '$civ'." }
  $state.civ5 = $civ
  $dlc = Get-DlcDir $civ
  $maps = Get-MapsDir $civ
  New-Item -ItemType Directory -Force -Path $dlc, $maps | Out-Null
  $work = Join-Path $DataDir 'work'

  $mapIds = @($LekmapVersions -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
  if (-not $LekmodVersion -and $mapIds.Count -eq 0 -and -not $RemoveLekmap) { throw 'Nothing selected: choose a LEKMOD version and/or a Lekmap pack.' }

  try {
    # ---------------- LEKMOD
    if ($LekmodVersion) {
      $entry = Get-Entry $manifest 'lekmod' $LekmodVersion
      # Download + verify before touching anything installed.
      $zip = Get-Package $entry 'lekmod' $LocalLekmodZip
      $extract = Expand-Package $zip (Join-Path $work 'lekmod')
      $src = Find-ContentFolder $extract 'lekmod' $entry.folder
      $target = Join-Path $dlc $entry.folder

      # Every LEKMOD-looking folder in DLC goes: a previous version from this installer is deleted,
      # anything else (manual install, official LEKMOD installer) is backed up.
      foreach ($d in @(Get-ChildItem -LiteralPath $dlc -Directory | Where-Object { $_.Name -like 'LEKMOD*' })) {
        $ours = ($state.lekmod -and $state.lekmod.folder -ieq $d.Name)
        if ($ours) {
          Write-Log "Removing previously installed $($d.Name)"
          Remove-FolderSafe $d.FullName
        } elseif ($KeepOtherLekmod -and $d.Name -ine $entry.folder) {
          Write-Log "Keeping existing $($d.Name) (-KeepOtherLekmod)"
        } else {
          Move-ToBackup $d.FullName (Join-Path $BackupRoot "dlc\$($d.Name)")
          if ($state.backedUpLekmod -notcontains $d.Name) { $state.backedUpLekmod = @($state.backedUpLekmod) + $d.Name }
        }
      }
      $state.lekmod = $null
      Save-State $state

      Write-Log "Installing $($entry.name) -> $target"
      Copy-Item -LiteralPath $src -Destination $target -Recurse -Force
      $state.lekmod = [pscustomobject]@{ id = $entry.id; folder = $entry.folder }
      Save-State $state
      if (-not $SkipUiCheck) { Invoke-UiCheck $target }
    }

    # ---------------- Lekmap
    if ($RemoveLekmap) { $mapIds = @() }
    if ($mapIds.Count -gt 0 -or $RemoveLekmap) {
      $localMaps = Parse-LocalMapList $LocalLekmapZips $mapIds
      $wanted = [ordered]@{}
      foreach ($id in $mapIds) {
        $entry = Get-Entry $manifest 'lekmap' $id
        $lz = ''
        if ($localMaps.ContainsKey($id)) { $lz = $localMaps[$id] }
        $zip = Get-Package $entry 'lekmap' $lz
        $extract = Expand-Package $zip (Join-Path $work "lekmap_$id")
        $src = Find-ContentFolder $extract 'lekmap' $entry.folder
        $wanted[$entry.folder.ToLowerInvariant()] = @{ entry = $entry; src = $src }
      }

      # Remove packs this installer put there earlier but that are no longer selected.
      $installedBefore = @{}
      foreach ($p in $state.lekmaps.PSObject.Properties) { $installedBefore[$p.Name] = $p.Value }
      foreach ($id in @($installedBefore.Keys)) {
        $folder = $installedBefore[$id]
        if (-not $wanted.Contains($folder.ToLowerInvariant())) {
          Write-Log "Removing Lekmap $id ($folder) - no longer selected"
          Remove-FolderSafe (Join-Path $maps $folder)
          $state.lekmaps.PSObject.Properties.Remove($id)
          $bk = Join-Path $BackupRoot "maps\$folder"
          if (($state.backedUpLekmap -contains $folder) -and (Test-Path -LiteralPath $bk)) {
            Move-Item -LiteralPath $bk -Destination (Join-Path $maps $folder)
            $state.backedUpLekmap = @($state.backedUpLekmap | Where-Object { $_ -ne $folder })
            Write-Log "Restored backed-up $folder"
          }
        }
      }
      Save-State $state

      $installedNow = @{}
      foreach ($p in $state.lekmaps.PSObject.Properties) { $installedNow[$p.Value.ToLowerInvariant()] = $true }
      foreach ($key in @($wanted.Keys)) {
        $entry = $wanted[$key].entry
        $target = Join-Path $maps $entry.folder
        if (Test-Path -LiteralPath $target) {
          if ($installedNow.ContainsKey($key)) {
            Remove-FolderSafe $target   # same pack from an earlier run: just refresh
          } else {
            Move-ToBackup $target (Join-Path $BackupRoot "maps\$($entry.folder)")
            if ($state.backedUpLekmap -notcontains $entry.folder) { $state.backedUpLekmap = @($state.backedUpLekmap) + $entry.folder }
          }
        }
        Write-Log "Installing $($entry.name) -> $target"
        Copy-Item -LiteralPath $wanted[$key].src -Destination $target -Recurse -Force
        if ($state.lekmaps.PSObject.Properties.Name -contains $entry.id) { $state.lekmaps.PSObject.Properties.Remove($entry.id) }
        $state.lekmaps | Add-Member -NotePropertyName $entry.id -NotePropertyValue $entry.folder
        Save-State $state
      }
    }
  } finally {
    Remove-FolderSafe $work
    Save-State $state
  }
  Write-Log 'Done.'
}

function Invoke-Uninstall {
  $state = Read-State
  $civ = $state.civ5
  if (-not $civ -or -not (Test-Path -LiteralPath $civ)) { $civ = $Civ5Path }
  if (-not $civ -or -not (Test-Path -LiteralPath $civ)) { $civ = Find-Civ5Path }
  if (-not $civ) { Write-Log 'Civilization V folder not found; nothing to uninstall.'; return }
  $dlc = Get-DlcDir $civ
  $maps = Get-MapsDir $civ
  Write-Log "Uninstalling from $civ"

  if ($state.lekmod -and $state.lekmod.folder) {
    Write-Log "Removing $($state.lekmod.folder)"
    Remove-FolderSafe (Join-Path $dlc $state.lekmod.folder)
  }
  foreach ($name in @($state.backedUpLekmod)) {
    $bk = Join-Path $BackupRoot "dlc\$name"
    $dest = Join-Path $dlc $name
    if (Test-Path -LiteralPath $bk) {
      if (Test-Path -LiteralPath $dest) { Write-Log "Not restoring ${name}: $dest already exists" }
      else { Move-Item -LiteralPath $bk -Destination $dest; Write-Log "Restored $dest" }
    }
  }
  foreach ($p in @($state.lekmaps.PSObject.Properties)) {
    Write-Log "Removing $($p.Value)"
    Remove-FolderSafe (Join-Path $maps $p.Value)
  }
  foreach ($name in @($state.backedUpLekmap)) {
    $bk = Join-Path $BackupRoot "maps\$name"
    $dest = Join-Path $maps $name
    if (Test-Path -LiteralPath $bk) {
      if (Test-Path -LiteralPath $dest) { Write-Log "Not restoring ${name}: $dest already exists" }
      else { Move-Item -LiteralPath $bk -Destination $dest; Write-Log "Restored $dest" }
    }
  }
  Remove-FolderSafe $BackupRoot
  Remove-FolderSafe $CacheDir
  Remove-Item -LiteralPath $StatePath -Force -ErrorAction SilentlyContinue
  Write-Log 'Uninstall done.'
}

try {
  Write-Log "=== LekmodCivSetup $Action ==="
  switch ($Action) {
    'Detect'    { $found = Find-Civ5Path; Write-Output "CIV5PATH=$found"; if ($ResultFile) { Set-Content -LiteralPath $ResultFile -Value $found -Encoding UTF8 } }
    'Install'   { Invoke-Install }
    'Uninstall' { Invoke-Uninstall }
  }
  Write-Result 'OK' ''
  exit 0
} catch {
  Write-Log "ERROR: $($_.Exception.Message)"
  Write-Result 'ERROR' $_.Exception.Message
  exit 1
}
