# Lekmod Installation Guide

A step-by-step guide for installing **Lekmod** and **Lekmap** into **Sid Meier's Civilization V** via Steam.

**Latest version: [v34.15](https://github.com/EnormousApplePie/Lekmod/releases) — April 19, 2024**
Download from the [GitHub releases page](https://github.com/EnormousApplePie/Lekmod/releases) or the [NQ Civilization Steam group announcements](https://steamcommunity.com/groups/NQCivilization/announcements).

---

## Prerequisites

- Steam installed and logged in
- Sid Meier's Civilization V with **all DLC except map packs** installed
- Lekmod zip downloaded (see links above)
- Standard UI or EUI (v1.28 or lower for Lekmod v33+)

---

## Step 1 — Browse to the Civ V local files

1. Open **Steam** and go to your **Library**
2. Right-click **Sid Meier's Civilization V** in the list
3. Select **Manage → Browse local files**

This opens the root Civ V installation folder:

```
C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization V\
```

---

## Step 2 — Install Lekmod into the DLC folder

1. Navigate to:
   ```
   Assets\DLC\
   ```
2. Extract the Lekmod zip here. The result should look like:
   ```
   Assets\DLC\LEKMODv34_15\
       LEKMODv34_15.modinfo
       ui_check.bat
       ... (other mod files)
   ```
3. **For Lekmod v33 and above:** open the `LEKMODv34_15` folder and run **`ui_check.bat`**. This copies the correct UI files based on whether you use Standard UI or EUI.

---

## Step 3 — Install Lekmap into the Maps folder

Lekmap is the companion map pack and must be installed separately.

1. Navigate to:
   ```
   Assets\Maps\
   ```
2. Extract the Lekmap zip here. The result should look like:
   ```
   Assets\Maps\Lekmap v34_15\
       ... (map files)
   ```

---

## Step 4 — Verify in-game

1. Launch Civilization V through Steam
2. Go to **Multiplayer** — the lobby should display **LEKMOD** in the version field
3. The Lekmap maps will appear under the additional maps selection when setting up a game

---

## Step 5 — Boot DirectX 10/11

---

## Troubleshooting

| Problem | Fix |
|---|---|
| LEKMOD does not show in the multiplayer lobby | Check the folder is inside `Assets\DLC\`, not nested an extra level deep |
| `.modinfo` not found / game doesn't load mod | Make sure `ui_check.bat` was run (v33+) |
| Maps don't appear in game | Confirm the Lekmap folder is inside `Assets\Maps\`, not `Assets\DLC\` |
| Linux install | Extract to `~/.steam/steam/steamapps/common/Sid Meier's Civilization V/Assets/DLC/` and run `linux_ui_check.sh` instead |

---

## Uninstalling

Delete the mod and map folders:

```
Assets\DLC\LEKMODv34_15\
Assets\Maps\Lekmap v34_15\
```

---

## Sources

- [GitHub — EnormousApplePie/Lekmod](https://github.com/EnormousApplePie/Lekmod)
- [Official installation docs (Lekmod GitHub)](https://github.com/EnormousApplePie/Lekmod/blob/main/docs/installation.md)
- [NQ Civilization Steam group — release announcements](https://steamcommunity.com/groups/NQCivilization/announcements)
- [Lekmod v31.11 release announcement](https://steamcommunity.com/groups/NQCivilization/announcements/detail/3863590113176070131)

---

## Windows installer

`installer/` builds **LekmodCivSetup**, a Windows installer (`.exe`) that does steps 1–3 above for you:

- Finds Civilization V through Steam (registry + `steamapps\libraryfolders.vdf`), with a folder picker if it can't.
- Lets you pick **which LEKMOD version** to install (v34.9 – v35.4) and **which Lekmap pack(s)** (v6.0 – v6.3, any combination).
- Downloads the chosen zips from the same Google Drive files the official LEKMOD installer uses, checks their SHA-256, and caches them in `%ProgramData%\LekmodCivSetup\downloads`.
- Installs LEKMOD into `Assets\DLC\LEKMOD_<version>\` and runs its `ui_check.bat` (which picks the Standard UI or EUI files, same as the manual guide).
- Installs each chosen Lekmap into `Assets\Maps\Lekmap <version>\`.

### Why an .exe and not an .msi

The installer is built with [Inno Setup](https://jrsoftware.org/isinfo.php). Choosing one mod version from a list, ticking any number of map packs, downloading at install time, and backing up/restoring folders with a script are all straightforward in Inno Setup. An MSI would need custom actions and authored components for each version and map, and switching versions cleanly is harder to express. The result is still a single double-click `.exe`.

### Using it

1. Download `LekmodCivSetup-<version>.exe` from the repository's [Releases](../../releases) (published for `v*` tags) or from the **LekmodCivSetup** artifact of the *Build Windows installer* workflow run.
2. Close Civilization V, then run the installer (it asks for administrator rights because the game lives under Program Files).
3. Confirm the Civilization V folder.
4. **Choose the LEKMOD version** – or *Don't install / change LEKMOD* to only change maps.
5. **Choose Lekmap packs** – tick any, or tick *Remove Lekmap packs installed by this installer*. Leave everything unticked to leave maps unchanged.
6. **Download source** – leave blank to download, or point at zips you already downloaded.
7. Finish. Check the multiplayer lobby shows LEKMOD.

**Switching versions:** run the installer again and pick the other version. The previous LEKMOD folder is removed first, so only one LEKMOD is ever left in `Assets\DLC`. A LEKMOD folder that was installed by hand (e.g. `LEKMODv34_15`) or by the official LEKMOD installer is moved to a backup in `%ProgramData%\LekmodCivSetup\backups` instead of being deleted.

**Uninstalling:** use *Settings → Apps → LEKMOD Installer* (or `unins000.exe` in the Civilization V folder). It removes the LEKMOD and Lekmap folders this installer added and puts back anything it backed up.

Log file: `%ProgramData%\LekmodCivSetup\install.log`.

**Silent install** (for example for a whole group of PCs):

```bat
LekmodCivSetup-1.0.0.exe /VERYSILENT /SUPPRESSMSGBOXES /DIR="D:\SteamLibrary\steamapps\common\Sid Meier's Civilization V" /lekmod=v35.4 /lekmap=v6.3
```

| Switch | Meaning |
|---|---|
| `/lekmod=<id>` | LEKMOD version id from `versions.json` (e.g. `v34.15`), or `none` to leave LEKMOD unchanged |
| `/lekmap=<id>[,<id>...]` | Lekmap ids to install (e.g. `v6.3,v6.2`), or `none` to remove packs this installer added |
| `/locallekmod=<path>` | Use a LEKMOD zip you already have instead of downloading |
| `/locallekmap=<path>` | Use a Lekmap zip you already have (only when exactly one Lekmap is selected) |

The exit code is `10` if downloading or installing failed.

The PowerShell engine can also be run directly:

```powershell
powershell -ExecutionPolicy Bypass -File installer\lekmod-setup.ps1 -Action Install -LekmodVersion v35.4 -LekmapVersions v6.3 `
  -LocalLekmodZip C:\Downloads\lekmod.zip -LocalLekmapZips "v6.3=C:\Downloads\lekmap.zip"
```

For several local Lekmap zips use `"v6.3=C:\a.zip;v6.2=C:\b.zip"`. `-Action Uninstall` reverts everything; `-Action Detect` prints the detected Civilization V folder.

### Adding a new LEKMOD version or Lekmap

Edit `installer/versions.json` and add an entry at the top of `lekmod` or `lekmap`:

```json
{
  "id": "v35.5",
  "name": "LEKMOD v35.5",
  "folder": "LEKMOD_v35.5",
  "release_date": "2026-11-01",
  "drive_id": "<Google Drive file id>",
  "url": "",
  "sha256": "<sha256 of the zip>",
  "default": true
}
```

- `id`: short id used on the command line and in the state file. Letters, digits, `.`, `_`, `-`.
- `folder`: the folder name created in `Assets\DLC` (LEKMOD) or `Assets\Maps` (Lekmap).
- `drive_id`: the id from a Google Drive link (`https://drive.google.com/file/d/<id>/view`). The official lists are at the `upstream_*_versions_url` links in the manifest.
- `url`: optional direct `https://` download link, tried before `drive_id`.
- `sha256`: optional. Get it with `Get-FileHash file.zip` (Windows) or `sha256sum file.zip`. If unknown, leave it empty or put `"PLACEHOLDER"`; the build warns and the download isn't checksum-verified.
- `default`: `true` on the entry that should be pre-selected (at most one per list).

Then run `python installer/validate_manifest.py` to check the file and rebuild. No script changes are needed; the wizard pages are generated from the manifest.

If a version is only available as a manual download that can't be fetched automatically, leave `url` and `drive_id` empty; users can still install it by choosing the zip on the *Download source* page or with `/locallekmod=`.

### Building it

On Windows with [Inno Setup 6](https://jrsoftware.org/isdl.php) (`choco install innosetup -y`) and Python 3:

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1 -Version 1.0.0
```

The installer is written to `dist\LekmodCivSetup-<Version>.exe`. `installer\smoke-test.ps1` then installs it silently into a fake Civilization V folder, switches versions and uninstalls, checking backups and cleanup.

GitHub Actions (`.github/workflows/build-installer.yml`) does the same on `windows-latest` for pushes to `main`, pull requests and `v*` tags, uploads the `.exe` as an artifact, and attaches it to the GitHub release for `v*` tags.

| File | Purpose |
|---|---|
| `installer/lekmod-setup.iss` | Inno Setup script: wizard pages, Steam detection, calls the engine |
| `installer/lekmod-setup.ps1` | Download, checksum, extract, back up, install, `ui_check.bat`, version switch, uninstall/restore |
| `installer/versions.json` | Manifest of LEKMOD versions and Lekmap packs |
| `installer/validate_manifest.py` | Validates the manifest and generates `versions.iss` for the wizard |
| `installer/build.ps1` | Build script |
| `installer/smoke-test.ps1` | End-to-end test used by CI |
