use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiMode {
    Auto,
    Standard,
    Eui,
}

impl UiMode {
    pub fn from_str_opt(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(UiMode::Auto),
            "standard" | "std" | "ui" => Ok(UiMode::Standard),
            "eui" => Ok(UiMode::Eui),
            other => Err(format!(
                "Invalid UI mode '{other}' (expected: auto, standard, eui)"
            )),
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            UiMode::Auto => "Auto-detect (recommended)",
            UiMode::Standard => "Standard UI",
            UiMode::Eui => "Enhanced User Interface (EUI)",
        }
    }
}

/// Detect whether EUI is installed under Assets\DLC\UI_bc1 or UI_bc1_xits
/// (matching ui_check.bat priority).
pub fn detect_eui_folder(civ5_path: &Path) -> Option<String> {
    let dlc = civ5_path.join("Assets").join("DLC");
    if dlc.join("UI_bc1").is_dir() {
        Some("UI_bc1".to_string())
    } else if dlc.join("UI_bc1_xits").is_dir() {
        Some("UI_bc1_xits".to_string())
    } else {
        None
    }
}

/// Configure Standard UI vs EUI files for an installed LEKMOD folder.
pub fn configure_ui(
    civ5_path: &Path,
    mod_folder: &Path,
    mode: UiMode,
    log: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let detected_eui = detect_eui_folder(civ5_path);
    let effective_eui = match mode {
        UiMode::Auto => detected_eui.is_some(),
        UiMode::Standard => false,
        UiMode::Eui => true,
    };

    log(&format!(
        "UI mode: {:?} (detected EUI: {}, applying: {})",
        mode,
        detected_eui.as_deref().unwrap_or("none"),
        if effective_eui { "EUI" } else { "Standard UI" }
    ));

    let bat_path = mod_folder.join("ui_check.bat");
    let matches_disk = match mode {
        UiMode::Auto => true,
        UiMode::Eui => detected_eui.is_some(),
        UiMode::Standard => detected_eui.is_none(),
    };

    #[cfg(windows)]
    if bat_path.is_file() && matches_disk {
        log(&format!("Running ui_check.bat in {}", mod_folder.display()));
        match run_ui_check_bat(mod_folder) {
            Ok(code) => {
                if code != 0 {
                    log(&format!(
                        "WARNING: ui_check.bat exited with code {code}; verifying marker."
                    ));
                }
                let stamp = mod_folder
                    .join("Lua")
                    .join("UI")
                    .join("LekmodUiConfigured.lua");
                if stamp.is_file() {
                    log("UI files configured via ui_check.bat.");
                    return Ok(());
                }
                log("WARNING: ui_check.bat did not write LekmodUiConfigured.lua; applying native UI setup.");
            }
            Err(e) => {
                log(&format!(
                    "WARNING: could not execute ui_check.bat ({e}); applying native UI setup."
                ));
            }
        }
    }

    #[cfg(not(windows))]
    let _ = (&bat_path, matches_disk);

    apply_ui_files_native(
        civ5_path,
        mod_folder,
        effective_eui,
        detected_eui.as_deref(),
        log,
    )
}

#[cfg(windows)]
fn run_ui_check_bat(mod_folder: &Path) -> Result<i32, String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".to_string());
    let status = Command::new(comspec)
        .args(["/d", "/c", "ui_check.bat < nul"])
        .current_dir(mod_folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("failed to launch cmd.exe: {e}"))?;

    Ok(status.code().unwrap_or(-1))
}

/// Native Rust equivalent of ui_check.bat.
pub fn apply_ui_files_native(
    civ5_path: &Path,
    mod_folder: &Path,
    use_eui: bool,
    eui_folder_name: Option<&str>,
    log: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let lua_ui = mod_folder.join("Lua").join("UI");
    let lua_tmp_ui = mod_folder.join("Lua").join("tmp").join("ui");
    let lua_tmp_eui = mod_folder.join("Lua").join("tmp").join("eui");

    if !lua_tmp_ui.is_dir() && !lua_tmp_eui.is_dir() {
        log("No Lua/tmp UI templates found in this LEKMOD version; skipping UI file copy.");
        return Ok(());
    }

    fs::create_dir_all(&lua_ui).map_err(|e| format!("Failed to create Lua/UI: {e}"))?;

    let preserved_names = [
        "CityStatePersonalityHelper.lua",
        "LegalScreen.lua",
        "LegalScreen.xml",
    ];
    let mut preserved: Vec<(&str, Vec<u8>)> = Vec::new();
    for name in preserved_names {
        let p = lua_ui.join(name);
        if p.is_file() {
            if let Ok(bytes) = fs::read(&p) {
                preserved.push((name, bytes));
            }
        }
    }

    if let Ok(entries) = fs::read_dir(&lua_ui) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                let _ = fs::remove_file(&p);
            }
        }
    }

    if lua_tmp_ui.is_dir() {
        copy_ignore_files(&lua_tmp_ui, &lua_ui)?;
    }

    if use_eui && lua_tmp_eui.is_dir() {
        let eui_root = civ5_path
            .join("Assets")
            .join("DLC")
            .join(eui_folder_name.unwrap_or("UI_bc1"));
        copy_ignore_files_with_eui_variants(&lua_tmp_eui, &lua_ui, &eui_root)?;
    }

    for (name, bytes) in preserved {
        fs::write(lua_ui.join(name), bytes)
            .map_err(|e| format!("Failed to restore {name}: {e}"))?;
    }

    fs::write(
        lua_ui.join("LekmodUiConfigured.lua"),
        "LekmodUiConfigured = true
",
    )
    .map_err(|e| format!("Failed to write Lua/UI/LekmodUiConfigured.lua: {e}"))?;

    let lua_util = mod_folder.join("Lua").join("Utilities");
    if lua_util.is_dir() {
        let _ = fs::write(
            lua_util.join("LekmodUiConfigured.lua"),
            "LekmodUiConfigured = true
",
        );
    }

    let frontend = lua_ui.join("FrontEnd.lua");
    if frontend.is_file() {
        if let Ok(content) = fs::read_to_string(&frontend) {
            let patched = content.replace(
                "local LEKMOD_UI_CHECK_DONE = false",
                "local LEKMOD_UI_CHECK_DONE = true",
            );
            if patched != content {
                let _ = fs::write(&frontend, patched);
            }
        }
    }

    log("UI files configured (native).");
    Ok(())
}

fn copy_ignore_files(src_dir: &Path, dst_ui_dir: &Path) -> Result<(), String> {
    let entries = fs::read_dir(src_dir)
        .map_err(|e| format!("Failed to read {}: {e}", src_dir.display()))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            copy_ignore_files(&p, dst_ui_dir)?;
        } else if p.is_file() {
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if let Some(stripped) = name.strip_suffix(".ignore") {
                    fs::copy(&p, dst_ui_dir.join(stripped))
                        .map_err(|e| format!("Failed to copy {}: {e}", p.display()))?;
                }
            }
        }
    }
    Ok(())
}

fn copy_ignore_files_with_eui_variants(
    src_dir: &Path,
    dst_ui_dir: &Path,
    eui_root: &Path,
) -> Result<(), String> {
    let banner_v1 = eui_root.join("CityBanners").join("CityBannerManager.lua");
    let use_banner_1 = fs::read_to_string(&banner_v1)
        .map(|s| s.contains("CityBannerProductionBox = function( city )"))
        .unwrap_or(false);

    copy_eui_recursive(src_dir, dst_ui_dir, use_banner_1)
}

fn copy_eui_recursive(src_dir: &Path, dst_ui_dir: &Path, use_banner_1: bool) -> Result<(), String> {
    let entries = fs::read_dir(src_dir)
        .map_err(|e| format!("Failed to read {}: {e}", src_dir.display()))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            copy_eui_recursive(&p, dst_ui_dir, use_banner_1)?;
        } else if p.is_file() {
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if let Some(stripped) = name.strip_suffix(".ignore") {
                    let target_name = match stripped {
                        "CityBannerManager_1.lua" if use_banner_1 => "CityBannerManager.lua",
                        "CityBannerManager_1.xml" if use_banner_1 => "CityBannerManager.xml",
                        "CityBannerManager_2.lua" if !use_banner_1 => "CityBannerManager.lua",
                        "CityBannerManager_2.xml" if !use_banner_1 => "CityBannerManager.xml",
                        "CityBannerManager_1.lua"
                        | "CityBannerManager_1.xml"
                        | "CityBannerManager_2.lua"
                        | "CityBannerManager_2.xml" => continue,
                        other => other,
                    };
                    fs::copy(&p, dst_ui_dir.join(target_name))
                        .map_err(|e| format!("Failed to copy {}: {e}", p.display()))?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_ui_config_writes_markers_and_patches_frontend() {
        let tmp = std::env::temp_dir().join(format!("lekmod_ui_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let mod_dir = tmp.join("Assets").join("DLC").join("LEKMOD_v35.4");
        fs::create_dir_all(mod_dir.join("Lua").join("UI")).unwrap();
        fs::create_dir_all(mod_dir.join("Lua").join("Utilities")).unwrap();
        fs::create_dir_all(mod_dir.join("Lua").join("tmp").join("ui").join("AncientRuins"))
            .unwrap();
        fs::write(
            mod_dir.join("Lua").join("UI").join("LegalScreen.lua"),
            "keep me",
        )
        .unwrap();
        fs::write(
            mod_dir
                .join("Lua")
                .join("tmp")
                .join("ui")
                .join("AncientRuins")
                .join("GoodyHutPopup.lua.ignore"),
            "goody",
        )
        .unwrap();
        fs::write(
            mod_dir
                .join("Lua")
                .join("tmp")
                .join("ui")
                .join("FrontEnd.lua.ignore"),
            "local LEKMOD_UI_CHECK_DONE = false
",
        )
        .unwrap();

        let mut logs = Vec::new();
        configure_ui(&tmp, &mod_dir, UiMode::Standard, &mut |m| {
            logs.push(m.to_string())
        })
        .unwrap();

        assert_eq!(
            fs::read_to_string(mod_dir.join("Lua").join("UI").join("LegalScreen.lua")).unwrap(),
            "keep me"
        );
        assert_eq!(
            fs::read_to_string(mod_dir.join("Lua").join("UI").join("GoodyHutPopup.lua")).unwrap(),
            "goody"
        );
        assert!(mod_dir
            .join("Lua")
            .join("UI")
            .join("LekmodUiConfigured.lua")
            .is_file());
        assert!(fs::read_to_string(mod_dir.join("Lua").join("UI").join("FrontEnd.lua"))
            .unwrap()
            .contains("local LEKMOD_UI_CHECK_DONE = true"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
