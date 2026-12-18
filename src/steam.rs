use std::fs;
use std::path::{Path, PathBuf};

pub const CIV5_APP_ID: &str = "8930";
pub const DEFAULT_CIV5_DIR_NAME: &str = "Sid Meier's Civilization V";

/// Validate that a directory is a real Civilization V installation.
/// Requires both CivilizationV.exe and Assets\DLC to exist.
pub fn validate_civ5_path(path: &Path) -> Result<(), String> {
    if !path.is_dir() {
        return Err(format!("Folder does not exist: {}", path.display()));
    }
    let exe = path.join("CivilizationV.exe");
    if !exe.is_file() {
        return Err(format!(
            "CivilizationV.exe not found in {}",
            path.display()
        ));
    }
    let dlc = path.join("Assets").join("DLC");
    if !dlc.is_dir() {
        return Err(format!("Assets\\DLC folder not found in {}", path.display()));
    }
    Ok(())
}

/// Extract Steam library root paths from steamapps/libraryfolders.vdf.
/// Supports both modern ("path" "D:\\SteamLibrary") and legacy ("1" "D:\\SteamLibrary") formats.
pub fn parse_library_folders_vdf(content: &str) -> Vec<String> {
    let mut libs = Vec::new();
    for line in content.lines() {
        let tokens = extract_quoted_tokens(line);
        if tokens.len() < 2 {
            continue;
        }
        let key = tokens[0].as_str();
        let val = tokens[1].as_str();

        let candidate = if key.eq_ignore_ascii_case("path") {
            Some(val)
        } else if key.chars().all(|c| c.is_ascii_digit()) && looks_like_path(val) {
            Some(val)
        } else {
            None
        };

        if let Some(raw) = candidate {
            let normalized = unescape_vdf_path(raw);
            if !normalized.is_empty()
                && !libs
                    .iter()
                    .any(|existing: &String| existing.eq_ignore_ascii_case(&normalized))
            {
                libs.push(normalized);
            }
        }
    }
    libs
}

/// Parse "installdir" from steamapps/appmanifest_8930.acf.
pub fn parse_appmanifest_installdir(content: &str) -> Option<String> {
    for line in content.lines() {
        let tokens = extract_quoted_tokens(line);
        if tokens.len() >= 2 && tokens[0].eq_ignore_ascii_case("installdir") {
            let dir = unescape_vdf_path(&tokens[1]);
            if !dir.is_empty() {
                return Some(dir);
            }
        }
    }
    None
}

fn extract_quoted_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut buf = String::new();
            while let Some(ch) = chars.next() {
                if ch == '\\' {
                    if let Some(&next) = chars.peek() {
                        if next == '"' || next == '\\' {
                            buf.push(chars.next().unwrap());
                            continue;
                        }
                    }
                    buf.push(ch);
                } else if ch == '"' {
                    break;
                } else {
                    buf.push(ch);
                }
            }
            tokens.push(buf);
        } else if c == '/' && chars.peek() == Some(&'/') {
            break;
        }
    }
    tokens
}

fn looks_like_path(s: &str) -> bool {
    let bytes = s.as_bytes();
    (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/'))
        || s.starts_with('/')
}

fn unescape_vdf_path(s: &str) -> String {
    let mut out = s.replace("\\\\", "\\");
    if cfg!(windows) {
        out = out.replace('/', "\\");
    }
    out.trim().to_string()
}

/// Resolve Civ V inside a Steam library root using appmanifest_8930.acf if present,
/// falling back to the default "Sid Meier's Civilization V" folder name.
pub fn find_civ5_in_library(library_root: &Path) -> Option<PathBuf> {
    let steamapps = library_root.join("steamapps");
    let acf = steamapps.join(format!("appmanifest_{CIV5_APP_ID}.acf"));
    if let Ok(content) = fs::read_to_string(&acf) {
        if let Some(install_dir) = parse_appmanifest_installdir(&content) {
            let candidate = steamapps.join("common").join(&install_dir);
            if validate_civ5_path(&candidate).is_ok() {
                return Some(candidate);
            }
        }
    }

    let default_candidate = steamapps.join("common").join(DEFAULT_CIV5_DIR_NAME);
    if validate_civ5_path(&default_candidate).is_ok() {
        return Some(default_candidate);
    }
    None
}

/// Detect the Civilization V installation path from Windows registry,
/// libraryfolders.vdf, appmanifest_8930.acf, and default Steam locations.
pub fn detect_civ5_path() -> Option<PathBuf> {
    let mut steam_roots = read_steam_roots_from_registry();
    let mut libraries: Vec<PathBuf> = Vec::new();

    for root in steam_roots.drain(..) {
        push_unique_path(&mut libraries, root.clone());
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(content) = fs::read_to_string(&vdf) {
            for lib in parse_library_folders_vdf(&content) {
                push_unique_path(&mut libraries, PathBuf::from(lib));
            }
        }
    }

    for lib in &libraries {
        if let Some(found) = find_civ5_in_library(lib) {
            return Some(found);
        }
    }

    for fallback in default_civ5_fallback_paths() {
        if validate_civ5_path(&fallback).is_ok() {
            return Some(fallback);
        }
    }

    None
}

fn push_unique_path(list: &mut Vec<PathBuf>, p: PathBuf) {
    let s = p.to_string_lossy().to_ascii_lowercase();
    if !list
        .iter()
        .any(|x| x.to_string_lossy().to_ascii_lowercase() == s)
    {
        list.push(p);
    }
}

fn default_civ5_fallback_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
        paths.push(
            PathBuf::from(pf86)
                .join("Steam")
                .join("steamapps")
                .join("common")
                .join(DEFAULT_CIV5_DIR_NAME),
        );
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        paths.push(
            PathBuf::from(pf)
                .join("Steam")
                .join("steamapps")
                .join("common")
                .join(DEFAULT_CIV5_DIR_NAME),
        );
    }
    paths.push(PathBuf::from(format!(
        "C:\\Program Files (x86)\\Steam\\steamapps\\common\\{DEFAULT_CIV5_DIR_NAME}"
    )));
    paths
}

#[cfg(windows)]
fn read_steam_roots_from_registry() -> Vec<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let mut roots = Vec::new();
    let specs: &[(&winreg::HKEY, &str, &str)] = &[
        (&HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath"),
        (
            &HKEY_LOCAL_MACHINE,
            "SOFTWARE\\WOW6432Node\\Valve\\Steam",
            "InstallPath",
        ),
        (
            &HKEY_LOCAL_MACHINE,
            "SOFTWARE\\Valve\\Steam",
            "InstallPath",
        ),
    ];

    for (hive, subkey, value_name) in specs {
        let root_key = RegKey::predef(**hive);
        if let Ok(key) = root_key.open_subkey(subkey) {
            if let Ok(val) = key.get_value::<String, _>(value_name) {
                let normalized = val.replace('/', "\\");
                if !normalized.trim().is_empty() {
                    push_unique_path(&mut roots, PathBuf::from(normalized));
                }
            }
        }
    }
    roots
}

#[cfg(not(windows))]
fn read_steam_roots_from_registry() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modern_and_legacy_vdf() {
        let modern = r#"
"libraryfolders"
{
    "0"
    {
        "path"      "C:\Program Files (x86)\Steam"
        "label"     ""
        "apps"
        {
            "8930"  "12345"
        }
    }
    "1"
    {
        "path"      "D:\Games\SteamLibrary"
    }
}
"#;
        let libs = parse_library_folders_vdf(modern);
        assert_eq!(
            libs,
            vec![
                r"C:\Program Files (x86)\Steam".to_string(),
                r"D:\Games\SteamLibrary".to_string()
            ]
        );

        let legacy = r#"
"LibraryFolders"
{
    "TimeNextStatsReport" "123456"
    "1" "E:\SteamLib"
    "2" "F:\MoreGames"
}
"#;
        let libs2 = parse_library_folders_vdf(legacy);
        assert_eq!(
            libs2,
            vec![r"E:\SteamLib".to_string(), r"F:\MoreGames".to_string()]
        );
    }

    #[test]
    fn parses_appmanifest_installdir() {
        let acf = r#"
"AppState"
{
    "appid"         "8930"
    "name"          "Sid Meier's Civilization V"
    "installdir"    "Sid Meier's Civilization V"
}
"#;
        assert_eq!(
            parse_appmanifest_installdir(acf).as_deref(),
            Some("Sid Meier's Civilization V")
        );
    }

    #[test]
    fn validates_civ5_path_strictly() {
        let tmp = std::env::temp_dir().join(format!("lekmod_steam_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("Assets").join("DLC")).unwrap();
        assert!(validate_civ5_path(&tmp).is_err());

        fs::write(tmp.join("CivilizationV.exe"), b"MZ").unwrap();
        assert!(validate_civ5_path(&tmp).is_ok());

        fs::remove_dir_all(tmp.join("Assets")).unwrap();
        assert!(validate_civ5_path(&tmp).is_err());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn finds_civ5_via_appmanifest() {
        let tmp = std::env::temp_dir().join(format!("lekmod_acf_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let steamapps = tmp.join("steamapps");
        let custom_dir = steamapps.join("common").join("Civ5Custom");
        fs::create_dir_all(custom_dir.join("Assets").join("DLC")).unwrap();
        fs::write(custom_dir.join("CivilizationV.exe"), b"MZ").unwrap();
        fs::write(
            steamapps.join("appmanifest_8930.acf"),
            r#""AppState"
{
    "installdir"    "Civ5Custom"
}"#,
        )
        .unwrap();

        let found = find_civ5_in_library(&tmp);
        assert_eq!(found, Some(custom_dir));
        let _ = fs::remove_dir_all(&tmp);
    }
}
