//! Optional custom modpack support: a local folder, a local ZIP, or an online ZIP URL.
use crate::installer::{
    copy_dir_recursive, download_file, extract_zip_safe, is_zip_file,
};
use crate::manifest::is_safe_folder_name;
use std::fs;
use std::path::{Path, PathBuf};

pub const TRUST_WARNING: &str = "Make sure you trust this source.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomTarget {
    Dlc,
    Maps,
}

impl CustomTarget {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "dlc" => Ok(CustomTarget::Dlc),
            "maps" | "map" => Ok(CustomTarget::Maps),
            other => Err(format!(
                "Invalid --custom-modpack-target '{other}' (expected: dlc or maps)"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            CustomTarget::Dlc => "dlc",
            CustomTarget::Maps => "maps",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CustomTarget::Dlc => "Assets\\DLC",
            CustomTarget::Maps => "Assets\\Maps",
        }
    }

    pub fn dir(self, civ5: &Path) -> PathBuf {
        civ5.join("Assets").join(match self {
            CustomTarget::Dlc => "DLC",
            CustomTarget::Maps => "Maps",
        })
    }
}

#[derive(Debug, Clone)]
pub struct CustomModpackRequest {
    /// Local folder, local ZIP path, or http(s) URL to a ZIP.
    pub source: String,
    pub target: CustomTarget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomSource {
    Folder(PathBuf),
    Zip(PathBuf),
    Url(String),
}

pub fn is_url(s: &str) -> bool {
    let l = s.trim().to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://")
}

/// Validate an online modpack URL: http/https, a host, no spaces or control chars.
pub fn validate_url(url: &str) -> Result<(), String> {
    let u = url.trim();
    if !is_url(u) {
        return Err(format!(
            "Custom modpack URL must start with http:// or https://: '{u}'"
        ));
    }
    if u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("Custom modpack URL contains whitespace: '{u}'"));
    }
    let rest = u.split_once("://").map(|(_, r)| r).unwrap_or("");
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.starts_with(':') {
        return Err(format!("Custom modpack URL has no host: '{u}'"));
    }
    Ok(())
}

/// Classify a --custom-modpack value / GUI input as folder, ZIP, or URL.
pub fn classify_source(spec: &str) -> Result<CustomSource, String> {
    let s = spec.trim().trim_matches('"');
    if s.is_empty() {
        return Err("Custom modpack is enabled but no folder, ZIP, or URL was given.".into());
    }
    if s.contains("://") || s.to_ascii_lowercase().starts_with("http") {
        validate_url(s)?;
        return Ok(CustomSource::Url(s.to_string()));
    }
    let p = PathBuf::from(s);
    if p.is_dir() {
        return Ok(CustomSource::Folder(p));
    }
    if p.is_file() {
        if !is_zip_file(&p)? {
            return Err(format!(
                "Custom modpack file is not a ZIP archive: {}",
                p.display()
            ));
        }
        return Ok(CustomSource::Zip(p));
    }
    Err(format!("Custom modpack not found: {s}"))
}

/// Make a folder name safe to create directly under Assets\DLC or Assets\Maps.
pub fn sanitize_folder_name(raw: &str) -> Result<String, String> {
    let mut s: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    s = s.trim().trim_end_matches(['.', ' ']).to_string();
    if s.is_empty() || s == "." || s == ".." || !is_safe_folder_name(&s) {
        return Err(format!("Could not derive a safe folder name from '{raw}'"));
    }
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        s.insert(0, '_');
    }
    Ok(s)
}

fn file_stem(name: &str) -> String {
    let n = name.trim();
    if n.len() > 4 && n[n.len() - 4..].eq_ignore_ascii_case(".zip") {
        n[..n.len() - 4].to_string()
    } else {
        n.to_string()
    }
}

fn url_file_stem(url: &str) -> String {
    let no_q = url.split(['?', '#']).next().unwrap_or(url);
    let last = no_q.rsplit('/').next().unwrap_or("");
    let stem = file_stem(last);
    if stem.is_empty() {
        "CustomModpack".to_string()
    } else {
        stem
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub struct PreparedCustom {
    pub folder_name: String,
    pub content: PathBuf,
    pub target: CustomTarget,
    pub source_label: String,
}

/// Fetch/copy/extract the custom modpack into the work dir and decide its folder name.
/// Nothing under the Civ V folder is touched here.
pub fn prepare(
    req: &CustomModpackRequest,
    work_dir: &Path,
    log: &mut dyn FnMut(&str),
) -> Result<PreparedCustom, String> {
    let source = classify_source(&req.source)?;
    fs::create_dir_all(work_dir).map_err(|e| format!("Failed to create work dir: {e}"))?;

    let (folder_name, content, label) = match source {
        CustomSource::Folder(dir) => {
            let raw = dir
                .canonicalize()
                .unwrap_or_else(|_| dir.clone())
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .ok_or_else(|| format!("Custom modpack folder has no name: {}", dir.display()))?;
            let name = sanitize_folder_name(&raw)?;
            let has_entry = fs::read_dir(&dir)
                .map(|mut rd| rd.next().is_some())
                .unwrap_or(false);
            if !has_entry {
                return Err(format!("Custom modpack folder is empty: {}", dir.display()));
            }
            log(&format!(
                "Using local folder for custom modpack: {}",
                dir.display()
            ));
            (name, dir.clone(), dir.display().to_string())
        }
        CustomSource::Zip(zip) => {
            let extract = work_dir.join("custom");
            extract_zip_safe(&zip, &extract)?;
            let stem = file_stem(
                &zip.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
            );
            let (name, content) = zip_root(&extract, &stem)?;
            log(&format!("Using local ZIP for custom modpack: {}", zip.display()));
            (name, content, zip.display().to_string())
        }
        CustomSource::Url(url) => {
            let zip = work_dir.join("custom_download.zip");
            log(&format!("Downloading custom modpack from {url}"));
            let mut last = String::new();
            let mut ok = false;
            for attempt in 1..=3 {
                match download_file(&url, &zip) {
                    Ok(_) if is_zip_file(&zip)? => {
                        ok = true;
                        break;
                    }
                    Ok(_) => last = "downloaded file is not a ZIP archive".into(),
                    Err(e) => last = e,
                }
                log(&format!(
                    "Custom modpack download attempt {attempt}/3 failed: {last}"
                ));
                let _ = fs::remove_file(&zip);
            }
            if !ok {
                return Err(format!(
                    "Could not download custom modpack from {url}: {last}"
                ));
            }
            let extract = work_dir.join("custom");
            extract_zip_safe(&zip, &extract)?;
            let (name, content) = zip_root(&extract, &percent_decode(&url_file_stem(&url)))?;
            (name, content, url)
        }
    };

    Ok(PreparedCustom {
        folder_name,
        content,
        target: req.target,
        source_label: label,
    })
}

/// If the extracted ZIP has exactly one top-level folder (ignoring __MACOSX), install
/// that folder under its own name; otherwise install the contents under the fallback name.
fn zip_root(extract: &Path, fallback_stem: &str) -> Result<(String, PathBuf), String> {
    let mut dirs = Vec::new();
    let mut files = 0usize;
    for e in fs::read_dir(extract)
        .map_err(|e| format!("Failed to read extracted custom modpack: {e}"))?
        .flatten()
    {
        let name = e.file_name().to_string_lossy().to_string();
        if name.eq_ignore_ascii_case("__MACOSX") {
            continue;
        }
        if e.path().is_dir() {
            dirs.push((name, e.path()));
        } else {
            files += 1;
        }
    }
    if dirs.is_empty() && files == 0 {
        return Err("Custom modpack ZIP is empty.".into());
    }
    if files == 0 && dirs.len() == 1 {
        let (name, path) = dirs.remove(0);
        return Ok((sanitize_folder_name(&name)?, path));
    }
    Ok((sanitize_folder_name(fallback_stem)?, extract.to_path_buf()))
}

fn canon_lower(p: &Path) -> String {
    p.canonicalize()
        .unwrap_or_else(|_| p.to_path_buf())
        .to_string_lossy()
        .to_ascii_lowercase()
}

/// Copy the prepared content to the destination folder.
pub fn install_content(content: &Path, dest: &Path) -> Result<(), String> {
    let c = canon_lower(content);
    let d = canon_lower(dest);
    if c == d {
        return Err("Custom modpack folder is already the install destination.".into());
    }
    let sep = std::path::MAIN_SEPARATOR;
    if content.is_dir() && d.starts_with(&format!("{c}{sep}")) {
        return Err(
            "Custom modpack folder contains the install destination; choose another folder.".into(),
        );
    }
    copy_dir_recursive(content, dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_and_validates_sources() {
        assert!(validate_url("https://example.com/mods/pack.zip").is_ok());
        assert!(validate_url("http://example.com/pack.zip?x=1").is_ok());
        assert!(validate_url("ftp://example.com/pack.zip").is_err());
        assert!(validate_url("https://").is_err());
        assert!(validate_url("https:///pack.zip").is_err());
        assert!(validate_url("https://exa mple.com/pack.zip").is_err());
        assert!(validate_url("file:///C:/pack.zip").is_err());
        assert!(classify_source("ftp://x/y.zip").is_err());
        assert!(classify_source("   ").is_err());
        assert!(matches!(
            classify_source("https://example.com/a.zip"),
            Ok(CustomSource::Url(_))
        ));
        assert!(classify_source("/definitely/not/here-lekmod").is_err());

        let tmp = std::env::temp_dir().join(format!("lekmod_custom_cls_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("Folder Pack")).unwrap();
        fs::write(tmp.join("notzip.zip"), b"<html>").unwrap();
        assert!(matches!(
            classify_source(tmp.join("Folder Pack").to_str().unwrap()),
            Ok(CustomSource::Folder(_))
        ));
        assert!(classify_source(tmp.join("notzip.zip").to_str().unwrap()).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sanitizes_folder_names() {
        assert_eq!(sanitize_folder_name("My Pack").unwrap(), "My Pack");
        assert_eq!(sanitize_folder_name("a:b*c?").unwrap(), "a_b_c_");
        assert!(sanitize_folder_name("..").is_err());
        assert_eq!(sanitize_folder_name("trailing. ").unwrap(), "trailing");
        assert_eq!(sanitize_folder_name("con").unwrap(), "_con");
        assert!(sanitize_folder_name(" . ").is_err());
        assert_eq!(
            url_file_stem("https://x.io/dl/Cool%20Pack.zip?dl=1"),
            "Cool%20Pack"
        );
        assert_eq!(percent_decode("Cool%20Pack"), "Cool Pack");
    }

    #[test]
    fn parses_targets() {
        assert_eq!(CustomTarget::parse("dlc").unwrap(), CustomTarget::Dlc);
        assert_eq!(CustomTarget::parse("Maps").unwrap(), CustomTarget::Maps);
        assert!(CustomTarget::parse("cache").is_err());
    }
}
