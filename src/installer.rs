use crate::manifest::{Manifest, PackageEntry};
use crate::steam::validate_civ5_path;
use crate::ui_check::{configure_ui, UiMode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledMod {
    pub id: String,
    pub folder: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupRecord {
    pub kind: String, // "dlc" or "maps"
    pub folder_name: String,
    pub backup_path: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstallState {
    #[serde(default)]
    pub civ5_path: String,
    #[serde(default)]
    pub active_lekmod: Option<InstalledMod>,
    #[serde(default)]
    pub installed_lekmaps: BTreeMap<String, String>, // id -> folder
    #[serde(default)]
    pub backups: Vec<BackupRecord>,
    #[serde(default)]
    pub custom_modpacks: Vec<CustomInstalled>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomInstalled {
    pub folder: String,
    pub target: String, // "dlc" or "maps"
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct InstallRequest {
    pub civ5_path: PathBuf,
    pub lekmod_id: Option<String>,
    pub lekmap_ids: Vec<String>,
    pub remove_lekmap: bool,
    pub ui_mode: UiMode,
    pub skip_ui_check: bool,
    pub local_lekmod_zip: Option<PathBuf>,
    pub local_lekmap_zips: HashMap<String, PathBuf>,
    pub data_dir: PathBuf,
    /// Optional custom modpack (off by default).
    pub custom_modpack: Option<crate::custom::CustomModpackRequest>,
}

pub fn default_data_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("LEKMOD-Setup");
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        return PathBuf::from(home).join(".lekmod-setup");
    }
    PathBuf::from("LEKMOD-Setup")
}

pub fn state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("state.json")
}

pub fn load_state(data_dir: &Path) -> InstallState {
    let p = state_path(data_dir);
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_state(data_dir: &Path, state: &InstallState) -> Result<(), String> {
    fs::create_dir_all(data_dir)
        .map_err(|e| format!("Failed to create data dir '{}': {e}", data_dir.display()))?;
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| format!("Failed to serialize state: {e}"))?;
    fs::write(state_path(data_dir), json)
        .map_err(|e| format!("Failed to write state.json: {e}"))
}

fn format_utc_now() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    let (y, m, d) = civil_from_days(days);
    let compact = format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}");
    let readable = format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}Z");
    (compact, readable)
}

/// Howard Hinnant's civil-from-days algorithm (UTC).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

fn append_log(data_dir: &Path, line: &str) {
    let _ = fs::create_dir_all(data_dir);
    let (_, ts) = format_utc_now();
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(data_dir.join("install.log"))
    {
        let _ = writeln!(f, "{ts} {line}");
    }
}

pub fn install(
    manifest: &Manifest,
    req: &InstallRequest,
    log_cb: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let mut log = |msg: &str| {
        append_log(&req.data_dir, msg);
        log_cb(msg);
    };

    validate_civ5_path(&req.civ5_path)?;
    if req.lekmod_id.is_none()
        && req.lekmap_ids.is_empty()
        && !req.remove_lekmap
        && req.custom_modpack.is_none()
    {
        return Err("Nothing selected: pick a LEKMOD version and/or Lekmap pack.".into());
    }

    let civ5 = req.civ5_path.clone();
    let dlc_dir = civ5.join("Assets").join("DLC");
    let maps_dir = civ5.join("Assets").join("Maps");
    fs::create_dir_all(&dlc_dir).map_err(|e| format!("Failed to ensure Assets/DLC: {e}"))?;
    fs::create_dir_all(&maps_dir).map_err(|e| format!("Failed to ensure Assets/Maps: {e}"))?;

    let mut state = load_state(&req.data_dir);
    if !state.civ5_path.is_empty() && state.civ5_path != civ5.to_string_lossy() {
        log(&format!(
            "NOTE: previous install was in '{}'; now using '{}'.",
            state.civ5_path,
            civ5.display()
        ));
    }
    state.civ5_path = civ5.to_string_lossy().to_string();

    let (run_ts, _) = format_utc_now();
    let work_dir = req.data_dir.join("work");
    let _ = fs::remove_dir_all(&work_dir);

    let result = (|| -> Result<(), String> {
        // 1. Download/verify LEKMOD before modifying game folders
        let prepared_lekmod = if let Some(ref mod_id) = req.lekmod_id {
            let entry = manifest
                .find_lekmod(mod_id)
                .ok_or_else(|| format!("LEKMOD version '{mod_id}' not found in versions.json"))?;
            let zip_path = get_package(
                entry,
                "lekmod",
                req.local_lekmod_zip.as_deref(),
                &req.data_dir,
                &mut log,
            )?;
            let extract_dir = work_dir.join("lekmod");
            extract_zip_safe(&zip_path, &extract_dir)?;
            let src = find_content_folder(&extract_dir, "lekmod", &entry.folder)?;
            Some((entry.clone(), src))
        } else {
            None
        };

        // 2. Download/verify selected Lekmaps before modifying game folders
        let map_ids: Vec<String> = if req.remove_lekmap {
            Vec::new()
        } else {
            req.lekmap_ids.clone()
        };
        let mut prepared_maps: Vec<(PackageEntry, PathBuf)> = Vec::new();
        for id in &map_ids {
            let entry = manifest
                .find_lekmap(id)
                .ok_or_else(|| format!("Lekmap version '{id}' not found in versions.json"))?;
            let local_zip = req.local_lekmap_zips.get(id).map(|p| p.as_path());
            let zip_path = get_package(entry, "lekmap", local_zip, &req.data_dir, &mut log)?;
            let extract_dir = work_dir.join(format!("lekmap_{}", entry.id));
            extract_zip_safe(&zip_path, &extract_dir)?;
            let src = find_content_folder(&extract_dir, "lekmap", &entry.folder)?;
            prepared_maps.push((entry.clone(), src));
        }

        // 2b. Prepare the optional custom modpack (download/extract/validate) before modifying anything
        let prepared_custom = if let Some(ref c) = req.custom_modpack {
            log(&format!(
                "Custom modpack requested: {} -> {}. {}",
                c.source,
                c.target.label(),
                crate::custom::TRUST_WARNING
            ));
            Some(crate::custom::prepare(c, &work_dir.join("custom_src"), &mut log)?)
        } else {
            None
        };

        // 3. Apply LEKMOD (clean switch: only one active LEKMOD in Assets/DLC)
        if let Some((entry, src)) = prepared_lekmod {
            let existing_entries = fs::read_dir(&dlc_dir)
                .map_err(|e| format!("Failed to scan Assets/DLC: {e}"))?;
            for dir_entry in existing_entries.flatten() {
                let p = dir_entry.path();
                if !p.is_dir() {
                    continue;
                }
                let name = dir_entry.file_name().to_string_lossy().to_string();
                if !name.to_ascii_uppercase().starts_with("LEKMOD") {
                    continue;
                }
                let is_ours = state
                    .active_lekmod
                    .as_ref()
                    .map(|m| m.folder.eq_ignore_ascii_case(&name))
                    .unwrap_or(false);
                if is_ours {
                    log(&format!("Removing previously installed {name}"));
                    remove_dir_force(&p)?;
                } else {
                    let backup_dest = req
                        .data_dir
                        .join("backups")
                        .join(&run_ts)
                        .join("dlc")
                        .join(&name);
                    move_dir_with_fallback(&p, &backup_dest)?;
                    log(&format!(
                        "Backed up existing '{}' -> '{}'",
                        p.display(),
                        backup_dest.display()
                    ));
                    state.backups.push(BackupRecord {
                        kind: "dlc".into(),
                        folder_name: name,
                        backup_path: backup_dest.to_string_lossy().to_string(),
                        timestamp: run_ts.clone(),
                    });
                }
            }
            state.active_lekmod = None;
            save_state(&req.data_dir, &state)?;

            let target = dlc_dir.join(&entry.folder);
            log(&format!("Installing {} -> {}", entry.name, target.display()));
            copy_dir_recursive(&src, &target)?;
            state.active_lekmod = Some(InstalledMod {
                id: entry.id.clone(),
                folder: entry.folder.clone(),
            });
            save_state(&req.data_dir, &state)?;

            if !req.skip_ui_check {
                configure_ui(&civ5, &target, req.ui_mode, &mut log)?;
            }
        }

        // 4. Apply Lekmaps
        if !prepared_maps.is_empty() || req.remove_lekmap {
            let wanted_folders: Vec<String> = prepared_maps
                .iter()
                .map(|(e, _)| e.folder.to_ascii_lowercase())
                .collect();

            // Remove installer-managed packs that are no longer selected
            let prev_maps = state.installed_lekmaps.clone();
            for (id, folder) in prev_maps {
                if !wanted_folders.contains(&folder.to_ascii_lowercase()) {
                    log(&format!(
                        "Removing Lekmap {id} ({folder}) - no longer selected"
                    ));
                    let p = maps_dir.join(&folder);
                    if p.exists() {
                        remove_dir_force(&p)?;
                    }
                    state.installed_lekmaps.remove(&id);
                    // Restore most recent backup of this map folder if one exists
                    if let Some(pos) = state.backups.iter().rposition(|b| {
                        b.kind == "maps" && b.folder_name.eq_ignore_ascii_case(&folder)
                    }) {
                        let rec = state.backups.remove(pos);
                        let bk = PathBuf::from(&rec.backup_path);
                        let dest = maps_dir.join(&rec.folder_name);
                        if bk.is_dir() && !dest.exists() {
                            move_dir_with_fallback(&bk, &dest)?;
                            log(&format!("Restored backed-up map '{}'", rec.folder_name));
                        }
                    }
                }
            }
            save_state(&req.data_dir, &state)?;

            // Install selected map packs
            for (entry, src) in prepared_maps {
                let target = maps_dir.join(&entry.folder);
                let managed_already = state
                    .installed_lekmaps
                    .values()
                    .any(|f| f.eq_ignore_ascii_case(&entry.folder));
                if target.exists() {
                    if managed_already {
                        remove_dir_force(&target)?;
                    } else {
                        let backup_dest = req
                            .data_dir
                            .join("backups")
                            .join(&run_ts)
                            .join("maps")
                            .join(&entry.folder);
                        move_dir_with_fallback(&target, &backup_dest)?;
                        log(&format!(
                            "Backed up existing '{}' -> '{}'",
                            target.display(),
                            backup_dest.display()
                        ));
                        state.backups.push(BackupRecord {
                            kind: "maps".into(),
                            folder_name: entry.folder.clone(),
                            backup_path: backup_dest.to_string_lossy().to_string(),
                            timestamp: run_ts.clone(),
                        });
                    }
                }
                log(&format!("Installing {} -> {}", entry.name, target.display()));
                copy_dir_recursive(&src, &target)?;
                state
                    .installed_lekmaps
                    .insert(entry.id.clone(), entry.folder.clone());
                save_state(&req.data_dir, &state)?;
            }
        }

        // 5. Custom modpack
        if let Some(pc) = prepared_custom {
            apply_custom_modpack(&civ5, &req.data_dir, &run_ts, &mut state, pc, &mut log)?;
        }

        log("Installation completed successfully.");
        Ok(())
    })();

    let _ = fs::remove_dir_all(&work_dir);
    let _ = save_state(&req.data_dir, &state);
    result
}

pub fn uninstall(
    civ5_override: Option<&Path>,
    data_dir: &Path,
    log_cb: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let mut log = |msg: &str| {
        append_log(data_dir, msg);
        log_cb(msg);
    };

    let state = load_state(data_dir);
    let civ5 = if !state.civ5_path.is_empty() && Path::new(&state.civ5_path).is_dir() {
        PathBuf::from(&state.civ5_path)
    } else if let Some(p) = civ5_override {
        p.to_path_buf()
    } else if let Some(p) = crate::steam::detect_civ5_path() {
        p
    } else {
        return Err("Civilization V folder not found; specify --civ5 or browse to it.".into());
    };

    let dlc_dir = civ5.join("Assets").join("DLC");
    let maps_dir = civ5.join("Assets").join("Maps");
    log(&format!("Uninstalling LEKMOD Setup from {}", civ5.display()));

    if let Some(ref active) = state.active_lekmod {
        let p = dlc_dir.join(&active.folder);
        if p.exists() {
            log(&format!("Removing {}", active.folder));
            remove_dir_force(&p)?;
        }
    }

    for folder in state.installed_lekmaps.values() {
        let p = maps_dir.join(folder);
        if p.exists() {
            log(&format!("Removing {folder}"));
            remove_dir_force(&p)?;
        }
    }

    for c in &state.custom_modpacks {
        let base = if c.target == "maps" { &maps_dir } else { &dlc_dir };
        let p = base.join(&c.folder);
        if p.exists() {
            log(&format!("Removing custom modpack {} ({})", c.folder, base.display()));
            remove_dir_force(&p)?;
        }
    }

    // Restore backups in reverse order (most recent first)
    for rec in state.backups.iter().rev() {
        let bk = PathBuf::from(&rec.backup_path);
        if !bk.exists() {
            continue;
        }
        let dest = if rec.kind == "dlc" {
            dlc_dir.join(&rec.folder_name)
        } else {
            maps_dir.join(&rec.folder_name)
        };
        if dest.exists() {
            log(&format!(
                "Skipping restore of '{}': '{}' already exists",
                rec.folder_name,
                dest.display()
            ));
        } else {
            move_dir_with_fallback(&bk, &dest)?;
            log(&format!("Restored '{}'", dest.display()));
        }
    }

    let _ = fs::remove_file(state_path(data_dir));
    log("Uninstall and restore complete.");
    Ok(())
}

fn target_kind(t: crate::custom::CustomTarget) -> &'static str {
    t.as_str()
}

/// Install a prepared custom modpack. Previously installed custom modpacks are replaced
/// (removed, and any folder they had backed up is restored). A pre-existing folder with the
/// same name that this installer did not create is moved to the timestamped backup dir.
fn apply_custom_modpack(
    civ5: &Path,
    data_dir: &Path,
    run_ts: &str,
    state: &mut InstallState,
    pc: crate::custom::PreparedCustom,
    log: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let kind = target_kind(pc.target);
    let base = pc.target.dir(civ5);
    fs::create_dir_all(&base).map_err(|e| format!("Failed to ensure {}: {e}", base.display()))?;
    let name = pc.folder_name.clone();
    // A LEKMOD* folder in Assets\DLC would be treated as a foreign LEKMOD on the next
    // version switch and moved away, so refuse it.
    if pc.target == crate::custom::CustomTarget::Dlc && name.to_ascii_uppercase().starts_with("LEKMOD") {
        return Err(format!(
            "Custom modpack folder '{name}' starts with 'LEKMOD', which is reserved for LEKMOD versions in Assets\\DLC. Rename it or install it into Assets\\Maps."
        ));
    }

    // Don't let a custom modpack overwrite LEKMOD/Lekmap folders managed by this installer.
    if pc.target == crate::custom::CustomTarget::Dlc {
        if let Some(ref m) = state.active_lekmod {
            if m.folder.eq_ignore_ascii_case(&name) {
                return Err(format!(
                    "Custom modpack folder '{name}' collides with the installed {}",
                    m.folder
                ));
            }
        }
    } else if state
        .installed_lekmaps
        .values()
        .any(|f| f.eq_ignore_ascii_case(&name))
    {
        return Err(format!(
            "Custom modpack folder '{name}' collides with a Lekmap pack installed by this installer"
        ));
    }

    // Replace custom modpacks installed earlier.
    let previous = std::mem::take(&mut state.custom_modpacks);
    for prev in previous {
        let pbase = if prev.target == "maps" {
            civ5.join("Assets").join("Maps")
        } else {
            civ5.join("Assets").join("DLC")
        };
        let p = pbase.join(&prev.folder);
        if p.exists() {
            log(&format!("Removing previous custom modpack {}", prev.folder));
            remove_dir_force(&p)?;
        }
        if let Some(pos) = state
            .backups
            .iter()
            .rposition(|b| b.kind == prev.target && b.folder_name.eq_ignore_ascii_case(&prev.folder))
        {
            let rec = state.backups.remove(pos);
            let bk = PathBuf::from(&rec.backup_path);
            let dest = pbase.join(&rec.folder_name);
            if bk.is_dir() && !dest.exists() {
                move_dir_with_fallback(&bk, &dest)?;
                log(&format!("Restored backed-up '{}'", rec.folder_name));
            }
        }
    }
    save_state(data_dir, state)?;

    let target = base.join(&name);
    if target.exists() {
        let backup_dest = unique_backup_path(
            &data_dir
                .join("backups")
                .join(run_ts)
                .join(kind)
                .join(&name),
        );
        move_dir_with_fallback(&target, &backup_dest)?;
        log(&format!(
            "Backed up existing '{}' -> '{}'",
            target.display(),
            backup_dest.display()
        ));
        state.backups.push(BackupRecord {
            kind: kind.into(),
            folder_name: name.clone(),
            backup_path: backup_dest.to_string_lossy().to_string(),
            timestamp: run_ts.to_string(),
        });
        save_state(data_dir, state)?;
    }

    log(&format!(
        "Installing custom modpack '{}' ({}) -> {}",
        pc.source_label,
        pc.target.label(),
        target.display()
    ));
    crate::custom::install_content(&pc.content, &target)?;
    state.custom_modpacks.push(CustomInstalled {
        folder: name,
        target: kind.into(),
        source: pc.source_label,
    });
    save_state(data_dir, state)?;
    Ok(())
}

fn unique_backup_path(p: &Path) -> PathBuf {
    if !p.exists() {
        return p.to_path_buf();
    }
    for i in 1..1000 {
        let c = PathBuf::from(format!("{}-{i}", p.display()));
        if !c.exists() {
            return c;
        }
    }
    p.to_path_buf()
}

fn get_package(
    entry: &PackageEntry,
    kind: &str,
    local_zip: Option<&Path>,
    data_dir: &Path,
    log: &mut dyn FnMut(&str),
) -> Result<PathBuf, String> {
    let expected = entry.expected_sha256();

    if let Some(local) = local_zip {
        if !local.is_file() {
            return Err(format!("Local zip not found: {}", local.display()));
        }
        if !is_zip_file(local)? {
            return Err(format!("Local file is not a ZIP archive: {}", local.display()));
        }
        if let Some(ref exp) = expected {
            let actual = sha256_file(local)?;
            if &actual != exp {
                log(&format!(
                    "WARNING: local zip '{}' SHA-256 ({actual}) differs from manifest ({exp}); continuing because it was chosen explicitly.",
                    local.display()
                ));
            }
        }
        log(&format!("Using local zip for {}: {}", entry.name, local.display()));
        return Ok(local.to_path_buf());
    }

    let cache_dir = data_dir.join("downloads");
    fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("Failed to create cache dir: {e}"))?;
    let cached = cache_dir.join(format!("{kind}_{}.zip", entry.id));

    if cached.is_file() && is_zip_file(&cached).unwrap_or(false) {
        let hash_ok = match &expected {
            Some(exp) => sha256_file(&cached).map(|h| &h == exp).unwrap_or(false),
            None => true,
        };
        if hash_ok {
            log(&format!("Using cached download for {}", entry.name));
            return Ok(cached);
        }
    }

    let urls = entry.download_urls();
    if urls.is_empty() {
        return Err(format!(
            "No download URL or drive_id configured for {}",
            entry.name
        ));
    }

    let tmp_part = cache_dir.join(format!("{kind}_{}.zip.part", entry.id));
    let mut last_err = String::new();

    for url in &urls {
        for attempt in 1..=3 {
            log(&format!(
                "Downloading {} (attempt {attempt}/3)...",
                entry.name
            ));
            match download_file(url, &tmp_part) {
                Ok(bytes) => {
                    log(&format!(
                        "Downloaded {} ({:.2} MB), verifying...",
                        entry.name,
                        bytes as f64 / (1024.0 * 1024.0)
                    ));
                    if !is_zip_file(&tmp_part)? {
                        last_err =
                            "Downloaded file is not a ZIP archive (Google Drive may have returned an error page)"
                                .into();
                        let _ = fs::remove_file(&tmp_part);
                    } else if let Some(ref exp) = expected {
                        let actual = sha256_file(&tmp_part)?;
                        if &actual != exp {
                            last_err = format!(
                                "SHA-256 mismatch for {}: expected {exp}, got {actual}",
                                entry.name
                            );
                            let _ = fs::remove_file(&tmp_part);
                        } else {
                            let _ = fs::remove_file(&cached);
                            fs::rename(&tmp_part, &cached)
                                .map_err(|e| format!("Failed to save download: {e}"))?;
                            log(&format!("SHA-256 verified for {}", entry.name));
                            return Ok(cached);
                        }
                    } else {
                        let _ = fs::remove_file(&cached);
                        fs::rename(&tmp_part, &cached)
                            .map_err(|e| format!("Failed to save download: {e}"))?;
                        log(&format!(
                            "NOTE: no SHA-256 recorded for {}; skipping hash check.",
                            entry.name
                        ));
                        return Ok(cached);
                    }
                }
                Err(e) => {
                    last_err = e;
                    let _ = fs::remove_file(&tmp_part);
                }
            }
            log(&format!("Download failed: {last_err}"));
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    Err(format!("Could not download {}: {last_err}", entry.name))
}

#[cfg(windows)]
fn build_http_agent() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new()
        .map_err(|e| format!("Failed to initialize Windows TLS: {e}"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(120))
        .redirects(10)
        .build())
}

#[cfg(not(windows))]
fn build_http_agent() -> Result<ureq::Agent, String> {
    Ok(ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(120))
        .redirects(10)
        .build())
}

pub(crate) fn download_file(url: &str, dest: &Path) -> Result<u64, String> {
    let agent = build_http_agent()?;
    let resp = agent
        .get(url)
        .set("User-Agent", "lekmod-setup/1.0")
        .call()
        .map_err(|e| format!("HTTP request failed: {e}"))?;

    let mut reader = resp.into_reader();
    let mut out = File::create(dest).map_err(|e| format!("Failed to create file: {e}"))?;
    let bytes = io::copy(&mut reader, &mut out)
        .map_err(|e| format!("Failed while writing download: {e}"))?;
    out.flush().map_err(|e| format!("Flush failed: {e}"))?;
    Ok(bytes)
}

pub fn is_zip_file(path: &Path) -> Result<bool, String> {
    let mut f = File::open(path).map_err(|e| format!("Cannot open '{}': {e}", path.display()))?;
    let mut magic = [0u8; 2];
    match f.read_exact(&mut magic) {
        Ok(()) => Ok(magic == [0x50, 0x4B]), // "PK"
        Err(_) => Ok(false),
    }
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("Cannot open '{}': {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("Read error: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn extract_zip_safe(zip_path: &Path, work_dir: &Path) -> Result<(), String> {
    if work_dir.exists() {
        remove_dir_force(work_dir)?;
    }
    fs::create_dir_all(work_dir)
        .map_err(|e| format!("Failed to create work dir '{}': {e}", work_dir.display()))?;

    let file = File::open(zip_path)
        .map_err(|e| format!("Failed to open zip '{}': {e}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("Invalid zip archive '{}': {e}", zip_path.display()))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Zip entry error: {e}"))?;
        let enclosed = entry
            .enclosed_name()
            .ok_or_else(|| format!("Unsafe path in zip: {}", entry.name()))?;
        let out_path = work_dir.join(enclosed);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("Failed to create dir '{}': {e}", out_path.display()))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create parent dir: {e}"))?;
            }
            let mut out_file = File::create(&out_path)
                .map_err(|e| format!("Failed to extract '{}': {e}", out_path.display()))?;
            io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("Failed to write '{}': {e}", out_path.display()))?;
        }
    }
    Ok(())
}

pub fn find_content_folder(
    root: &Path,
    kind: &str,
    preferred_name: &str,
) -> Result<PathBuf, String> {
    let mut dirs = Vec::new();
    collect_dirs_depth(root, 3, &mut dirs);

    let is_content = |d: &Path| -> bool {
        if kind == "lekmod" {
            d.join("Lua").is_dir() || d.join("MPModsPack.Civ5Pkg").is_file()
        } else {
            fs::read_dir(d)
                .map(|rd| {
                    rd.flatten().any(|e| {
                        e.path()
                            .extension()
                            .and_then(|x| x.to_str())
                            .map(|x| x.eq_ignore_ascii_case("lua"))
                            .unwrap_or(false)
                    })
                })
                .unwrap_or(false)
        }
    };

    // 1. Exact preferred folder name
    if let Some(found) = dirs.iter().find(|d| {
        d.file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case(preferred_name))
            .unwrap_or(false)
            && is_content(d)
    }) {
        return Ok(found.clone());
    }

    // 2. Prefix match (LEKMOD* or Lekmap*)
    let prefix = if kind == "lekmod" { "lekmod" } else { "lekmap" };
    if let Some(found) = dirs.iter().find(|d| {
        d != &root
            && d.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_ascii_lowercase().starts_with(prefix))
                .unwrap_or(false)
            && is_content(d)
    }) {
        return Ok(found.clone());
    }

    // 3. Root itself
    if is_content(root) {
        return Ok(root.to_path_buf());
    }

    Err(format!("Could not locate {kind} content folder inside the zip archive."))
}

fn collect_dirs_depth(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    out.push(dir.to_path_buf());
    if depth == 0 {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.eq_ignore_ascii_case("LEKMOD_DLL") {
                    continue;
                }
                collect_dirs_depth(&p, depth - 1, out);
            }
        }
    }
}

pub(crate) fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst)
        .map_err(|e| format!("Failed to create '{}': {e}", dst.display()))?;
    for entry in fs::read_dir(src)
        .map_err(|e| format!("Failed to read '{}': {e}", src.display()))?
    {
        let entry = entry.map_err(|e| format!("Dir entry error: {e}"))?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path).map_err(|e| {
                format!(
                    "Failed to copy '{}' -> '{}': {e}",
                    src_path.display(),
                    dst_path.display()
                )
            })?;
        }
    }
    Ok(())
}

pub(crate) fn move_dir_with_fallback(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create '{}': {e}", parent.display()))?;
    }
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    copy_dir_recursive(src, dst)?;
    remove_dir_force(src)?;
    Ok(())
}

pub(crate) fn remove_dir_force(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    clear_readonly_recursive(path);
    fs::remove_dir_all(path)
        .map_err(|e| format!("Failed to remove '{}': {e}", path.display()))
}

fn clear_readonly_recursive(path: &Path) {
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
    }
    if path.is_dir() {
        if let Ok(entries) = fs::read_dir(path) {
            for e in entries.flatten() {
                clear_readonly_recursive(&e.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::EMBEDDED_MANIFEST_JSON;
    use zip::write::SimpleFileOptions;

    fn make_zip(path: &Path, files: &[(&str, &str)]) {
        let f = File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = SimpleFileOptions::default();
        for (name, content) in files {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(content.as_bytes()).unwrap();
        }
        zw.finish().unwrap();
    }

    #[test]
    fn full_install_switch_and_uninstall_restore_cycle() {
        let root = std::env::temp_dir().join(format!("lekmod_cycle_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let civ5 = root.join("Civ5");
        let data = root.join("Data");
        let zips = root.join("Zips");
        fs::create_dir_all(civ5.join("Assets").join("DLC").join("LEKMODv34_15")).unwrap();
        fs::create_dir_all(civ5.join("Assets").join("Maps").join("Lekmap v6.3")).unwrap();
        fs::create_dir_all(&zips).unwrap();
        fs::write(civ5.join("CivilizationV.exe"), b"MZ").unwrap();
        // Existing hand-installed mod and map that must be backed up and restored
        fs::write(
            civ5.join("Assets").join("DLC").join("LEKMODv34_15").join("manual.txt"),
            "hand-installed",
        )
        .unwrap();
        fs::write(
            civ5.join("Assets").join("Maps").join("Lekmap v6.3").join("old_map.txt"),
            "old-map",
        )
        .unwrap();

        let mod354_zip = zips.join("mod354.zip");
        make_zip(
            &mod354_zip,
            &[
                ("LEKMOD_v35.4/MPModsPack.Civ5Pkg", "pkg"),
                ("LEKMOD_v35.4/Lua/tmp/ui/FrontEnd.lua.ignore", "local LEKMOD_UI_CHECK_DONE = false"),
            ],
        );
        let mod3415_zip = zips.join("mod3415.zip");
        make_zip(
            &mod3415_zip,
            &[("LEKMOD_v34.15/MPModsPack.Civ5Pkg", "pkg3415")],
        );
        let map63_zip = zips.join("map63.zip");
        make_zip(
            &map63_zip,
            &[("Lekmap v6.3/Pangaea.lua", "-- map 6.3")],
        );
        let map62_zip = zips.join("map62.zip");
        make_zip(
            &map62_zip,
            &[("Lekmap v6.2/Pangaea.lua", "-- map 6.2")],
        );

        let manifest = Manifest::from_json_str(EMBEDDED_MANIFEST_JSON).unwrap();
        let mut logs = Vec::new();

        // 1. Install v35.4 + Lekmap v6.3
        let mut local_maps = HashMap::new();
        local_maps.insert("v6.3".to_string(), map63_zip.clone());
        install(
            &manifest,
            &InstallRequest {
                civ5_path: civ5.clone(),
                lekmod_id: Some("v35.4".into()),
                lekmap_ids: vec!["v6.3".into()],
                remove_lekmap: false,
                ui_mode: UiMode::Standard,
                skip_ui_check: false,
                local_lekmod_zip: Some(mod354_zip),
                local_lekmap_zips: local_maps,
                data_dir: data.clone(),
                custom_modpack: None,
            },
            &mut |m| logs.push(m.to_string()),
        )
        .unwrap();

        assert!(civ5.join("Assets/DLC/LEKMOD_v35.4/MPModsPack.Civ5Pkg").is_file());
        assert!(!civ5.join("Assets/DLC/LEKMODv34_15").exists());
        assert!(civ5.join("Assets/Maps/Lekmap v6.3/Pangaea.lua").is_file());

        // 2. Switch to v34.15 + Lekmap v6.2
        let mut local_maps2 = HashMap::new();
        local_maps2.insert("v6.2".to_string(), map62_zip);
        install(
            &manifest,
            &InstallRequest {
                civ5_path: civ5.clone(),
                lekmod_id: Some("v34.15".into()),
                lekmap_ids: vec!["v6.2".into()],
                remove_lekmap: false,
                ui_mode: UiMode::Auto,
                skip_ui_check: true,
                local_lekmod_zip: Some(mod3415_zip),
                local_lekmap_zips: local_maps2,
                data_dir: data.clone(),
                custom_modpack: None,
            },
            &mut |m| logs.push(m.to_string()),
        )
        .unwrap();

        assert!(!civ5.join("Assets/DLC/LEKMOD_v35.4").exists());
        assert!(civ5.join("Assets/DLC/LEKMOD_v34.15/MPModsPack.Civ5Pkg").is_file());
        assert!(civ5.join("Assets/Maps/Lekmap v6.2/Pangaea.lua").is_file());
        // Deselecting v6.3 should have restored the backed-up old_map.txt
        assert!(civ5.join("Assets/Maps/Lekmap v6.3/old_map.txt").is_file());

        // 3. Uninstall & restore
        uninstall(Some(&civ5), &data, &mut |m| logs.push(m.to_string())).unwrap();
        assert!(!civ5.join("Assets/DLC/LEKMOD_v34.15").exists());
        assert!(!civ5.join("Assets/Maps/Lekmap v6.2").exists());
        assert!(civ5.join("Assets/DLC/LEKMODv34_15/manual.txt").is_file());
        assert!(civ5.join("Assets/Maps/Lekmap v6.3/old_map.txt").is_file());
        assert!(!state_path(&data).exists());

        let _ = fs::remove_dir_all(&root);
    }

    fn custom_req(
        civ5: &Path,
        data: &Path,
        lekmod: Option<&str>,
        local_mod: Option<PathBuf>,
        custom: Option<(&str, crate::custom::CustomTarget)>,
    ) -> InstallRequest {
        InstallRequest {
            civ5_path: civ5.to_path_buf(),
            lekmod_id: lekmod.map(|s| s.to_string()),
            lekmap_ids: vec![],
            remove_lekmap: false,
            ui_mode: UiMode::Auto,
            skip_ui_check: true,
            local_lekmod_zip: local_mod,
            local_lekmap_zips: HashMap::new(),
            data_dir: data.to_path_buf(),
            custom_modpack: custom.map(|(src, target)| crate::custom::CustomModpackRequest {
                source: src.to_string(),
                target,
            }),
        }
    }

    #[test]
    fn custom_modpack_folder_zip_backup_switch_and_uninstall() {
        use crate::custom::CustomTarget;
        let root = std::env::temp_dir().join(format!("lekmod_custom_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let civ5 = root.join("Civ5");
        let data = root.join("Data");
        let dlc = civ5.join("Assets/DLC");
        let maps = civ5.join("Assets/Maps");
        fs::create_dir_all(dlc.join("MyPack")).unwrap();
        fs::create_dir_all(&maps).unwrap();
        fs::write(civ5.join("CivilizationV.exe"), b"MZ").unwrap();
        fs::write(dlc.join("MyPack/original.txt"), "original").unwrap();

        // Local folder source
        let folder_src = root.join("src/MyPack");
        fs::create_dir_all(&folder_src).unwrap();
        fs::write(folder_src.join("custom.txt"), "custom-folder").unwrap();

        // Local zip with a single top-level folder "ZipPack"
        let zip_src = root.join("zippack.zip");
        make_zip(&zip_src, &[("ZipPack/z.txt", "zip-content"), ("__MACOSX/._z", "junk")]);
        // Local zip with loose files -> folder named after the zip
        let loose_zip = root.join("Loose Map.zip");
        make_zip(&loose_zip, &[("a.lua", "-- a"), ("sub/b.lua", "-- b")]);

        let manifest = Manifest::from_json_str(EMBEDDED_MANIFEST_JSON).unwrap();
        let mut logs = Vec::new();
        let mut log = |m: &str| logs.push(m.to_string());

        // 1. Custom folder only (no LEKMOD) into DLC, overwriting pre-existing MyPack
        install(
            &manifest,
            &custom_req(&civ5, &data, None, None, Some((folder_src.to_str().unwrap(), CustomTarget::Dlc))),
            &mut log,
        )
        .unwrap();
        assert_eq!(fs::read_to_string(dlc.join("MyPack/custom.txt")).unwrap(), "custom-folder");
        assert!(!dlc.join("MyPack/original.txt").exists());
        let st = load_state(&data);
        assert_eq!(st.custom_modpacks.len(), 1);
        assert_eq!(st.custom_modpacks[0].folder, "MyPack");
        assert_eq!(st.custom_modpacks[0].target, "dlc");
        assert!(st.active_lekmod.is_none());
        let bk = PathBuf::from(&st.backups[0].backup_path);
        assert!(bk.join("original.txt").is_file());
        assert!(bk.to_string_lossy().contains("backups"));

        // 2. Switch custom modpack to a ZIP -> previous custom removed, its backup restored
        install(
            &manifest,
            &custom_req(&civ5, &data, None, None, Some((zip_src.to_str().unwrap(), CustomTarget::Dlc))),
            &mut log,
        )
        .unwrap();
        assert!(dlc.join("ZipPack/z.txt").is_file());
        assert!(!dlc.join("ZipPack/__MACOSX").exists());
        assert_eq!(fs::read_to_string(dlc.join("MyPack/original.txt")).unwrap(), "original");
        let st = load_state(&data);
        assert_eq!(st.custom_modpacks.len(), 1);
        assert_eq!(st.custom_modpacks[0].folder, "ZipPack");

        // 3. Loose-file ZIP into Maps, named after the zip
        install(
            &manifest,
            &custom_req(&civ5, &data, None, None, Some((loose_zip.to_str().unwrap(), CustomTarget::Maps))),
            &mut log,
        )
        .unwrap();
        assert!(maps.join("Loose Map/a.lua").is_file());
        assert!(maps.join("Loose Map/sub/b.lua").is_file());
        assert!(!dlc.join("ZipPack").exists());

        // 4. LEKMOD install without custom leaves the custom modpack alone
        let mod_zip = root.join("mod.zip");
        make_zip(&mod_zip, &[("LEKMOD_v35.4/MPModsPack.Civ5Pkg", "pkg")]);
        install(
            &manifest,
            &custom_req(&civ5, &data, Some("v35.4"), Some(mod_zip), None),
            &mut log,
        )
        .unwrap();
        assert!(dlc.join("LEKMOD_v35.4").is_dir());
        assert!(maps.join("Loose Map/a.lua").is_file());

        // 5. Reserved name refused
        let bad = root.join("src/LEKMOD_fake");
        fs::create_dir_all(&bad).unwrap();
        fs::write(bad.join("x.txt"), "x").unwrap();
        assert!(install(
            &manifest,
            &custom_req(&civ5, &data, None, None, Some((bad.to_str().unwrap(), CustomTarget::Dlc))),
            &mut log,
        )
        .is_err());

        // 6. Zip-slip rejected, nothing written outside
        let evil = root.join("evil.zip");
        make_zip(&evil, &[("../escaped.txt", "evil"), ("ok.txt", "ok")]);
        assert!(install(
            &manifest,
            &custom_req(&civ5, &data, None, None, Some((evil.to_str().unwrap(), CustomTarget::Dlc))),
            &mut log,
        )
        .is_err());
        assert!(!data.join("work/escaped.txt").exists());
        assert!(!data.join("escaped.txt").exists());

        // 7. Uninstall removes custom modpack and LEKMOD
        uninstall(Some(&civ5), &data, &mut log).unwrap();
        assert!(!maps.join("Loose Map").exists());
        assert!(!dlc.join("LEKMOD_v35.4").exists());
        assert_eq!(fs::read_to_string(dlc.join("MyPack/original.txt")).unwrap(), "original");
        assert!(!state_path(&data).exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn custom_modpack_from_http_url() {
        use crate::custom::CustomTarget;
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;

        let root = std::env::temp_dir().join(format!("lekmod_custom_url_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let civ5 = root.join("Civ5");
        let data = root.join("Data");
        fs::create_dir_all(civ5.join("Assets/DLC")).unwrap();
        fs::write(civ5.join("CivilizationV.exe"), b"MZ").unwrap();
        let zip_path = root.join("UrlPack.zip");
        make_zip(&zip_path, &[("UrlPack/u.txt", "from-url"), ("Other/o.txt", "other")]);
        let bytes = fs::read(&zip_path).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&bytes);
            }
        });

        let url = format!("http://127.0.0.1:{port}/downloads/Url%20Pack.zip");
        let manifest = Manifest::from_json_str(EMBEDDED_MANIFEST_JSON).unwrap();
        let mut logs = Vec::new();
        install(
            &manifest,
            &custom_req(&civ5, &data, None, None, Some((&url, CustomTarget::Dlc))),
            &mut |m| logs.push(m.to_string()),
        )
        .unwrap();
        server.join().unwrap();
        // Two top-level folders -> installed under the (decoded) zip name from the URL
        assert!(civ5.join("Assets/DLC/Url Pack/UrlPack/u.txt").is_file());
        assert!(civ5.join("Assets/DLC/Url Pack/Other/o.txt").is_file());
        let st = load_state(&data);
        assert_eq!(st.custom_modpacks[0].source, url);
        assert!(logs.iter().any(|l| l.contains("Make sure you trust this source.")));

        uninstall(Some(&civ5), &data, &mut |_| {}).unwrap();
        assert!(!civ5.join("Assets/DLC/Url Pack").exists());
        let _ = fs::remove_dir_all(&root);
    }
}
