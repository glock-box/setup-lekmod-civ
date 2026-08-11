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
