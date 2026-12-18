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

## Windows Installer (`lekmod-setup.exe`)

This repository builds **`lekmod-setup.exe`**, a single, standalone, double-clickable Rust Windows executable (~3.6 MB, no runtime dependencies) that automates installing, switching, and uninstalling LEKMOD and Lekmap.

### What it does

- **Auto-detects Civilization V** via the Windows registry (`HKCU\Software\Valve\Steam`, `HKLM\SOFTWARE\WOW6432Node\Valve\Steam`), `steamapps\libraryfolders.vdf`, `appmanifest_8930.acf`, and default Steam paths, with a native folder picker fallback. Validates that both `CivilizationV.exe` and `Assets\DLC` exist.
- **Version switching** — keeps exactly one active LEKMOD version in `Assets\DLC\LEKMOD_<version>\`, offering v34.9 – v35.4 via `versions.json`.
- **Optional map packs** — lets you select any combination of Lekmap packs (v6.0 – v6.3), with the latest Lekmap (**v6.3**) enabled by default.
- **Verified downloads** — downloads the official LEKMOD/Lekmap ZIPs on demand, verifies their SHA-256 checksums, and caches them under `%LOCALAPPDATA%\LEKMOD-Setup\downloads`.
- **Standard UI / EUI handling** — detects `Assets\DLC\UI_bc1` (or `UI_bc1_xits`) and runs the mod's `ui_check.bat` (or applies the equivalent native configuration if overridden).
- **Timestamped backups & clean uninstall** — before overwriting or removing any hand-installed `LEKMOD*` or `Lekmap *` folder, moves it to `%LOCALAPPDATA%\LEKMOD-Setup\backups\<YYYYMMDD-HHMMSS>\` and records it in `state.json`. Clicking **Uninstall & Restore Backups** removes installer-managed folders and restores backups.

---

### Using it

1. Download `lekmod-setup.exe` from [Releases](../../releases) (published on `v*` tags) or from the `lekmod-setup-windows-x64` artifact on GitHub Actions.
2. Close Civilization V and double-click `lekmod-setup.exe`.
3. Confirm the detected Civilization V folder (or click **Browse...**).
4. Pick a **LEKMOD version** (default: `v35.4`) and tick any **Lekmap** packs (default: `v6.3`).
5. Leave UI setup on **Auto-detect** (or pick Standard UI / EUI explicitly) and click **Install / Switch**.

To switch versions later, run `lekmod-setup.exe` again and select another version. To remove LEKMOD/Lekmap and restore any previous manual installs, click **Uninstall & Restore Backups**.

#### CLI / silent usage

Passing flags runs `lekmod-setup.exe` without opening the GUI:

```bat
lekmod-setup.exe --install --lekmod v35.4 --lekmap v6.3
lekmod-setup.exe --install --civ5 "D:\SteamLibrary\steamapps\common\Sid Meier's Civilization V" --lekmod v34.15 --lekmap v6.2,v6.3 --ui auto
lekmod-setup.exe --uninstall
lekmod-setup.exe --list
lekmod-setup.exe --detect
```

Run `lekmod-setup.exe --help` for all flags (including `--local-lekmod`, `--local-lekmap`, `--manifest`, and `--data-dir`).

---

### Custom modpack (optional)

You can also install your own modpack from a **local folder**, a **local ZIP**, or an **online URL** to a ZIP. This is **off by default**.

> **Make sure you trust this source.** Custom modpacks are not checked or verified by this installer.

**In the GUI:** tick **Custom modpack (optional)**. The warning **Make sure you trust this source.** is shown in a banner. Then choose:
- **Local folder or ZIP** – type a path, or use **Browse Folder...** / **Browse ZIP...**.
- **Online URL** – type a direct link to a `.zip`.

Pick where it goes: `Assets\DLC` (default) or `Assets\Maps`.

**From the command line:**

```bat
lekmod-setup.exe --install --custom-modpack "C:\Downloads\MyPack"
lekmod-setup.exe --install --custom-modpack "C:\Downloads\MyPack.zip" --custom-modpack-target maps
lekmod-setup.exe --install --custom-modpack "https://example.com/MyPack.zip"
lekmod-setup.exe --install --lekmod v35.4 --lekmap v6.3 --custom-modpack "C:\Downloads\MyPack"
```

| Flag | Meaning |
|---|---|
| `--custom-modpack <path-or-url>` | Local folder, local ZIP, or `http(s)` URL to a ZIP |
| `--custom-modpack-target <dlc\|maps>` | `dlc` = `Assets\DLC` (default), `maps` = `Assets\Maps` |

- With `--custom-modpack` and no `--lekmod`/`--lekmap`, only the custom modpack is installed. Add `--lekmod` / `--lekmap` to install those too.
- The installed folder name is the source folder name; for a ZIP, the single top-level folder inside it, or else the ZIP file name. Invalid characters are replaced with `_`. A custom folder in `Assets\DLC` may not start with `LEKMOD`.
- If a folder with the same name already exists, it is backed up to `%LOCALAPPDATA%\LEKMOD-Setup\backups\<timestamp>\` first.
- One custom modpack is managed at a time: installing another custom modpack removes the previous one and restores anything it had backed up. **Uninstall & Restore Backups** removes the custom modpack and restores backups. Runs without a custom modpack leave an installed custom modpack alone.


### Adding a LEKMOD version or map pack

Versions live in `versions.json` at the repository root. It is embedded into `lekmod-setup.exe` at build time, and can also be overridden at runtime by placing a `versions.json` file next to `lekmod-setup.exe` (or passing `--manifest <path>`).

Add one entry to the `"lekmod"` or `"lekmap"` array:

```json
{
  "id": "v35.5",
  "name": "LEKMOD v35.5",
  "folder": "LEKMOD_v35.5",
  "release_date": "2026-11-01",
  "drive_id": "<google-drive-file-id>",
  "url": "",
  "sha256": "<64-char-lowercase-sha256>",
  "default": true
}
```

- Set `"url"` for a direct HTTPS ZIP link, or `"drive_id"` for a Google Drive file ID (the official LEKMOD lists are at `EnormousApplePie/Lekmod/LekmodInstaller/github_setup/`).
- Set `"default": true` on the version you want pre-selected (and `false` on the previous default).
- Run `cargo test` to verify `versions.json` parses and passes validation.

---

### Building from source

#### Windows (native)

Requires [Rust](https://rustup.rs/) (stable).

```powershell
.\build.ps1
```

Output: `dist\lekmod-setup.exe`.

#### Linux / macOS (cross-compile to Windows)

Requires Rust stable, the `x86_64-pc-windows-gnu` target, and `mingw-w64`:

```bash
rustup target add x86_64-pc-windows-gnu
# Debian/Ubuntu: sudo apt-get install mingw-w64
# macOS:         brew install mingw-w64
./build.sh
```

Output: `dist/lekmod-setup.exe`.

#### GitHub Actions

`.github/workflows/release.yml` runs on `windows-latest`: it runs `cargo test`, builds `lekmod-setup.exe` with `cargo build --release`, uploads it as an artifact on every push/PR, runs the real-Windows integration test (`tests/windows-integration.ps1`), and attaches it to a GitHub Release on `v*` tags.
