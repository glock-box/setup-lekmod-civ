use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

pub const EMBEDDED_MANIFEST_JSON: &str = include_str!("../versions.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub upstream_lekmod_versions_url: String,
    #[serde(default)]
    pub upstream_lekmap_versions_url: String,
    #[serde(default)]
    pub lekmod: Vec<PackageEntry>,
    #[serde(default)]
    pub lekmap: Vec<PackageEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageEntry {
    pub id: String,
    pub name: String,
    pub folder: String,
    #[serde(default)]
    pub release_date: String,
    #[serde(default)]
    pub drive_id: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub default: bool,
}

impl PackageEntry {
    pub fn download_urls(&self) -> Vec<String> {
        let mut urls = Vec::new();
        let direct = self.url.trim();
        if !direct.is_empty() && !is_placeholder(direct) {
            urls.push(direct.to_string());
        }
        let drive = self.drive_id.trim();
        if !drive.is_empty() && !is_placeholder(drive) {
            urls.push(format!(
                "https://drive.usercontent.google.com/download?id={}&export=download&confirm=t",
                drive
            ));
        }
        urls
    }

    pub fn expected_sha256(&self) -> Option<String> {
        let s = self.sha256.trim();
        if s.is_empty() || is_placeholder(s) {
            None
        } else {
            Some(s.to_ascii_lowercase())
        }
    }
}

fn is_placeholder(s: &str) -> bool {
    let up = s.to_ascii_uppercase();
    up.starts_with("PLACEHOLDER") || up.starts_with("TODO")
}

pub fn is_safe_folder_name(name: &str) -> bool {
    if name.is_empty() || name == "." || name == ".." {
        return false;
    }
    !name
        .chars()
        .any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

impl Manifest {
    pub fn from_json_str(json: &str) -> Result<Self, String> {
        let manifest: Manifest =
            serde_json::from_str(json).map_err(|e| format!("Failed to parse versions.json: {e}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn load(override_path: Option<&Path>) -> Result<(Self, String), String> {
        if let Some(p) = override_path {
            let content = fs::read_to_string(p)
                .map_err(|e| format!("Failed to read manifest '{}': {e}", p.display()))?;
            let m = Self::from_json_str(&content)?;
            return Ok((m, p.display().to_string()));
        }

        // Check for a sidecar versions.json next to the executable
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let sidecar = dir.join("versions.json");
                if sidecar.is_file() {
                    let content = fs::read_to_string(&sidecar).map_err(|e| {
                        format!("Failed to read sidecar manifest '{}': {e}", sidecar.display())
                    })?;
                    let m = Self::from_json_str(&content)?;
                    return Ok((m, sidecar.display().to_string()));
                }
            }
        }

        let m = Self::from_json_str(EMBEDDED_MANIFEST_JSON)?;
        Ok((m, "embedded versions.json".to_string()))
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.lekmod.is_empty() {
            return Err("Manifest must contain at least one lekmod entry".into());
        }
        validate_entries("lekmod", &self.lekmod)?;
        validate_entries("lekmap", &self.lekmap)?;
        Ok(())
    }

    pub fn find_lekmod(&self, id: &str) -> Option<&PackageEntry> {
        self.lekmod.iter().find(|e| e.id.eq_ignore_ascii_case(id))
    }

    pub fn find_lekmap(&self, id: &str) -> Option<&PackageEntry> {
        self.lekmap.iter().find(|e| e.id.eq_ignore_ascii_case(id))
    }

    pub fn default_lekmod_id(&self) -> Option<&str> {
        self.lekmod
            .iter()
            .find(|e| e.default)
            .or_else(|| self.lekmod.first())
            .map(|e| e.id.as_str())
    }

    pub fn default_lekmap_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .lekmap
            .iter()
            .filter(|e| e.default)
            .map(|e| e.id.clone())
            .collect();
        if ids.is_empty() {
            if let Some(first) = self.lekmap.first() {
                ids.push(first.id.clone());
            }
        }
        ids
    }
}

fn validate_entries(kind: &str, entries: &[PackageEntry]) -> Result<(), String> {
    let mut seen = HashSet::new();
    for entry in entries {
        if entry.id.trim().is_empty() {
            return Err(format!("{kind} entry has empty id"));
        }
        let id_low = entry.id.to_ascii_lowercase();
        if !seen.insert(id_low) {
            return Err(format!("Duplicate {kind} id '{}'", entry.id));
        }
        if entry.name.trim().is_empty() {
            return Err(format!("{kind} '{}' has empty name", entry.id));
        }
        if !is_safe_folder_name(&entry.folder) {
            return Err(format!(
                "{kind} '{}' has unsafe folder name '{}'",
                entry.id, entry.folder
            ));
        }
        if entry.download_urls().is_empty() {
            return Err(format!(
                "{kind} '{}' must specify a url or drive_id",
                entry.id
            ));
        }
        if let Some(sha) = entry.expected_sha256() {
            if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!(
                    "{kind} '{}' has invalid sha256 '{}'",
                    entry.id, entry.sha256
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_manifest_is_valid() {
        let m = Manifest::from_json_str(EMBEDDED_MANIFEST_JSON).expect("embedded manifest valid");
        assert!(m.lekmod.len() >= 10);
        assert!(m.lekmap.len() >= 4);
        assert_eq!(m.default_lekmod_id(), Some("v35.4"));
        assert_eq!(m.default_lekmap_ids(), vec!["v6.3".to_string()]);
        let v354 = m.find_lekmod("v35.4").unwrap();
        assert!(v354.download_urls()[0].contains("drive.usercontent.google.com"));
        assert!(v354.expected_sha256().is_some());
    }

    #[test]
    fn rejects_unsafe_folder_and_bad_sha() {
        let bad_folder = r#"{
            "lekmod": [{ "id": "v1", "name": "LEKMOD", "folder": "../evil", "url": "https://example.com/a.zip" }],
            "lekmap": []
        }"#;
        assert!(Manifest::from_json_str(bad_folder).is_err());

        let bad_sha = r#"{
            "lekmod": [{ "id": "v1", "name": "LEKMOD", "folder": "LEKMOD_v1", "url": "https://example.com/a.zip", "sha256": "xyz" }],
            "lekmap": []
        }"#;
        assert!(Manifest::from_json_str(bad_sha).is_err());
    }

    #[test]
    fn prefers_direct_url_before_drive_id() {
        let entry = PackageEntry {
            id: "v1".into(),
            name: "Test".into(),
            folder: "LEKMOD_v1".into(),
            release_date: String::new(),
            drive_id: "abc123".into(),
            url: "https://example.com/mod.zip".into(),
            sha256: String::new(),
            default: false,
        };
        let urls = entry.download_urls();
        assert_eq!(urls.len(), 2);
        assert_eq!(urls[0], "https://example.com/mod.zip");
        assert!(urls[1].contains("abc123"));
    }
}
