//! Plugin directories, safe archive installation and the remote catalog.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::manifest::{valid_id, valid_relative_path, Localized, Manifest, Placement};
use crate::runtime::PluginManager;
use crate::PluginError;

pub const DEFAULT_CATALOG_URL: &str = "https://luna.paganlinux.eu/api/v1/plugins.json";

const MAX_ARCHIVE_BYTES: usize = 8 * 1024 * 1024;
const MAX_FILES: usize = 256;
const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
const MAX_UNPACKED_BYTES: usize = 16 * 1024 * 1024;
const MAX_MANIFEST_BYTES: usize = 256 * 1024;

/// Default user plugin directory: `$XDG_DATA_HOME/luna/plugins`.
pub fn default_plugins_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from(".local/share"));
    base.join("luna").join("plugins")
}

/// Default plugin config directory: `$XDG_CONFIG_HOME/luna/plugins`.
pub fn default_config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("luna").join("plugins")
}

/// One entry from `https://luna.paganlinux.eu/api/v1/plugins.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogEntry {
    #[serde(flatten)]
    pub manifest: Manifest,
    pub download_url: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub approved_at: Option<String>,
    /// Public URLs of declared `images` (first one is the preview).
    #[serde(default)]
    pub image_urls: Vec<String>,
}

/// Public plugin catalog served by the verified registry.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Catalog {
    #[serde(default)]
    pub updated: Option<String>,
    #[serde(default)]
    pub plugins: Vec<CatalogEntry>,
}

impl Catalog {
    pub fn parse(text: &str) -> Result<Self, PluginError> {
        let mut catalog: Catalog = serde_json::from_str(text)
            .map_err(|err| PluginError(format!("invalid plugin catalog: {err}")))?;
        for entry in &mut catalog.plugins {
            entry
                .manifest
                .validate()
                .map_err(|err| PluginError(format!("catalog: {err}")))?;
        }
        Ok(catalog)
    }

    pub fn categories(&self, locale: &str) -> Vec<String> {
        let mut categories: Vec<String> = self
            .plugins
            .iter()
            .map(|entry| entry.manifest.category_label(locale))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        categories.sort();
        categories
    }

    pub fn by_category(&self, category: Option<&str>, locale: &str) -> Vec<&CatalogEntry> {
        self.plugins
            .iter()
            .filter(|entry| {
                category.is_none_or(|wanted| {
                    entry.manifest.category.eq_ignore_ascii_case(wanted)
                        || entry
                            .manifest
                            .category_label(locale)
                            .eq_ignore_ascii_case(wanted)
                })
            })
            .collect()
    }
}

/// Fetch the public catalog via `curl`/`wget`.
pub fn fetch_catalog(url: &str) -> Result<Catalog, PluginError> {
    let bytes = crate::net::fetch(url, 4 * 1024 * 1024)?;
    let text = String::from_utf8(bytes)
        .map_err(|err| PluginError(format!("invalid catalog UTF-8: {err}")))?;
    Catalog::parse(&text)
}

/// Install a plugin archive (`.tar.gz`) into `plugins_dir`.
///
/// The archive may contain `plugin.json` at its root or inside one top-level
/// directory. Symlinks, absolute paths, `..`, giant files and invalid manifests
/// are rejected before anything is written.
pub fn install_archive(bytes: &[u8], plugins_dir: &Path) -> Result<Manifest, PluginError> {
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err(PluginError(format!(
            "archive is too large ({} bytes > {MAX_ARCHIVE_BYTES})",
            bytes.len()
        )));
    }
    let decoder = GzDecoder::new(bytes);
    let mut archive = tar::Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|err| PluginError(format!("invalid archive: {err}")))?;
    let mut files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut unpacked = 0usize;
    for entry in entries {
        let mut entry = entry.map_err(|err| PluginError(format!("archive entry: {err}")))?;
        let path = entry
            .path()
            .map_err(|err| PluginError(format!("archive path: {err}")))?
            .into_owned();
        let text_path = path.to_string_lossy().replace('\\', "/");
        if text_path.starts_with('/') || text_path.split('/').any(|part| part == "..") {
            return Err(PluginError(format!("unsafe archive path `{text_path}`")));
        }
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            continue;
        }
        // Only regular files are installed: no symlinks, hard links, devices,
        // FIFOs or other special entries.
        if !(kind.is_file() || kind == tar::EntryType::Continuous) {
            return Err(PluginError(format!(
                "unsupported archive entry type at `{text_path}`"
            )));
        }
        if files.len() >= MAX_FILES {
            return Err(PluginError("archive contains too many files".to_owned()));
        }
        let size = entry.header().size().unwrap_or(0) as usize;
        if size > MAX_FILE_BYTES || unpacked + size > MAX_UNPACKED_BYTES {
            return Err(PluginError(format!(
                "archive entry `{text_path}` is too large"
            )));
        }
        let mut content = Vec::with_capacity(size);
        entry
            .read_to_end(&mut content)
            .map_err(|err| PluginError(format!("read `{text_path}`: {err}")))?;
        unpacked += content.len();
        files.push((path, content));
    }
    if files.is_empty() {
        return Err(PluginError("archive is empty".to_owned()));
    }
    let manifest_index = files
        .iter()
        .position(|(path, _)| path.file_name().is_some_and(|name| name == "plugin.json"))
        .ok_or_else(|| PluginError("archive has no plugin.json".to_owned()))?;
    let prefix = files[manifest_index]
        .0
        .parent()
        .unwrap_or(Path::new(""))
        .to_path_buf();
    if files[manifest_index].1.len() > MAX_MANIFEST_BYTES {
        return Err(PluginError(format!(
            "plugin.json is too large ({} bytes > {MAX_MANIFEST_BYTES})",
            files[manifest_index].1.len()
        )));
    }
    let manifest_text = std::str::from_utf8(&files[manifest_index].1)
        .map_err(|err| PluginError(format!("plugin.json is not UTF-8: {err}")))?;
    let manifest = Manifest::from_json(manifest_text).map_err(PluginError)?;
    let mut relative_files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (path, content) in files {
        let Ok(relative) = path.strip_prefix(&prefix) else {
            continue;
        };
        let rel = relative.to_string_lossy().replace('\\', "/");
        if !valid_relative_path(&rel) {
            return Err(PluginError(format!("unsafe path in archive `{rel}`")));
        }
        if relative_files.insert(rel.clone(), content).is_some() {
            return Err(PluginError(format!(
                "duplicate path in archive `{rel}`"
            )));
        }
    }
    if !relative_files.contains_key(&manifest.entry) {
        return Err(PluginError(format!(
            "archive is missing entry `{}`",
            manifest.entry
        )));
    }

    std::fs::create_dir_all(plugins_dir)
        .map_err(|err| PluginError(format!("{}: {err}", plugins_dir.display())))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp = plugins_dir.join(format!(".install-{}-{stamp}", manifest.id));
    let target = plugins_dir.join(&manifest.id);
    if temp.exists() {
        let _ = std::fs::remove_dir_all(&temp);
    }
    std::fs::create_dir_all(&temp)
        .map_err(|err| PluginError(format!("{}: {err}", temp.display())))?;
    for (relative, content) in &relative_files {
        let path = temp.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| PluginError(format!("{}: {err}", parent.display())))?;
        }
        std::fs::write(&path, content)
            .map_err(|err| PluginError(format!("{}: {err}", path.display())))?;
    }
    let backup = plugins_dir.join(format!(".old-{}-{stamp}", manifest.id));
    if target.exists() {
        std::fs::rename(&target, &backup)
            .map_err(|err| PluginError(format!("{}: {err}", target.display())))?;
    }
    if let Err(err) = std::fs::rename(&temp, &target) {
        if backup.exists() {
            let _ = std::fs::rename(&backup, &target);
        }
        let _ = std::fs::remove_dir_all(&temp);
        return Err(PluginError(format!(
            "cannot install `{}`: {err}",
            manifest.id
        )));
    }
    if backup.exists() {
        let _ = std::fs::remove_dir_all(&backup);
    }
    Ok(manifest)
}

/// Download, verify and install one catalog entry.
pub fn install_catalog_entry(
    manager: &mut PluginManager,
    entry: &CatalogEntry,
) -> Result<Manifest, PluginError> {
    let bytes = crate::net::fetch(&entry.download_url, MAX_ARCHIVE_BYTES)?;
    let expected = entry.sha256.trim();
    if expected.is_empty() {
        return Err(PluginError(format!(
            "catalog entry `{}` has no sha256 checksum",
            entry.manifest.id
        )));
    }
    let got = hex_sha256(&bytes);
    if !got.eq_ignore_ascii_case(expected) {
        return Err(PluginError(format!(
            "sha256 mismatch for {}: expected {expected}, got {got}",
            entry.manifest.id
        )));
    }
    let manifest = install_archive(&bytes, manager.plugins_dir())?;
    if manifest.id != entry.manifest.id {
        // A mismatched archive must never replace or install a different plugin.
        let _ = remove_plugin(manager.plugins_dir(), &manifest.id);
        manager.refresh();
        let _ = manager.sync_pseudo_apps();
        return Err(PluginError(format!(
            "archive manifest id `{}` does not match catalog entry `{}`",
            manifest.id, entry.manifest.id
        )));
    }
    manager.refresh();
    // Pseudo-app desktop entries are best-effort: a read-only applications dir
    // must not fail plugin installation.
    let _ = manager.sync_pseudo_apps();
    Ok(manifest)
}

/// Remove an installed plugin directory.
pub fn remove_plugin(plugins_dir: &Path, id: &str) -> Result<(), PluginError> {
    if !valid_id(id) {
        return Err(PluginError(format!("invalid plugin id `{id}`")));
    }
    let target = plugins_dir.join(id);
    if !target.is_dir() {
        return Err(PluginError(format!("plugin `{id}` is not installed")));
    }
    std::fs::remove_dir_all(&target).map_err(|err| PluginError(format!("remove `{id}`: {err}")))
}

pub fn remove_catalog_plugin(manager: &mut PluginManager, id: &str) -> Result<(), PluginError> {
    remove_plugin(manager.plugins_dir(), id)?;
    manager.refresh();
    let _ = manager.sync_pseudo_apps();
    Ok(())
}

pub fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Helper used by the site/test tooling: build a plugin archive from files.
pub fn pack_archive(files: &[(&str, &[u8])]) -> Result<Vec<u8>, PluginError> {
    let mut out = Vec::new();
    {
        let encoder = flate2::write::GzEncoder::new(&mut out, flate2::Compression::default());
        let mut builder = tar::Builder::new(encoder);
        for (name, content) in files {
            if !valid_relative_path(name) {
                return Err(PluginError(format!("invalid archive path `{name}`")));
            }
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, *name, *content)
                .map_err(|err| PluginError(format!("archive: {err}")))?;
        }
        builder
            .finish()
            .map_err(|err| PluginError(format!("archive: {err}")))?;
    }
    Ok(out)
}

/// Convenience for browsers/UI: category list from the catalog JSON.
pub fn catalog_categories(text: &str, locale: &str) -> Result<Vec<String>, PluginError> {
    Ok(Catalog::parse(text)?.categories(locale))
}

/// Placeholder to keep `Localized` and `Placement` part of the public catalog
/// surface even when callers only deserialize catalog entries.
#[allow(dead_code)]
fn _public_types(_: Option<Localized>, _: Option<Placement>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::PLUGIN_API;

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "libluna-plugins-install-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn sample_archive() -> Vec<u8> {
        let manifest = format!(
            r#"{{"id":"weather","name":"Weather","version":"1.0.0","description":"Forecast","category":"Widgets","placements":["desktop"],"api":{PLUGIN_API}}}"#
        );
        let script = r#"function render(ctx) return { title = "Weather" } end"#;
        pack_archive(&[
            ("plugin.json", manifest.as_bytes()),
            ("main.lua", script.as_bytes()),
        ])
        .unwrap()
    }

    #[test]
    fn installs_and_removes_plugin_archive() {
        let root = temp_dir("archive");
        let plugins = root.join("plugins");
        let config = root.join("config");
        let manifest = install_archive(&sample_archive(), &plugins).unwrap();
        assert_eq!(manifest.id, "weather");
        assert!(plugins.join("weather/plugin.json").is_file());
        assert!(plugins.join("weather/main.lua").is_file());

        let mut manager = PluginManager::load(plugins.clone(), config);
        assert_eq!(manager.plugins().len(), 1);
        remove_catalog_plugin(&mut manager, "weather").unwrap();
        assert!(manager.plugins().is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_path_traversal_and_bad_manifest() {
        let root = temp_dir("unsafe");
        let plugins = root.join("plugins");

        assert!(pack_archive(&[("../evil.lua", b"x")]).is_err());

        let bad = pack_archive(&[(
            "plugin.json",
            br#"{"id":"../evil","name":"X","placements":["desktop"]}"#,
        )])
        .unwrap();
        assert!(install_archive(&bad, &plugins).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_duplicate_paths_in_archive() {
        let root = temp_dir("dupes");
        let plugins = root.join("plugins");
        let manifest = format!(
            r#"{{"id":"weather","name":"Weather","version":"1.0.0","description":"Forecast","category":"Widgets","placements":["desktop"],"api":{PLUGIN_API}}}"#
        );
        let archive = pack_archive(&[
            ("plugin.json", manifest.as_bytes()),
            ("main.lua", b"function render(ctx) return {} end".as_slice()),
            ("main.lua", b"function render(ctx) return { title = 'x' } end".as_slice()),
        ])
        .unwrap();
        let err = install_archive(&archive, &plugins).unwrap_err();
        assert!(err.0.contains("duplicate"), "{}", err.0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn catalog_parses_and_filters_categories() {
        let json = r#"{
          "updated": "2026-12-27T00:00:00Z",
          "plugins": [
            {"id":"weather","name":"Weather","version":"1.0.0","description":"d","category":"Widgets","placements":["desktop"],"download_url":"https://luna.paganlinux.eu/dl/weather.tar.gz","sha256":"abc","api":1},
            {"id":"clock2","name":"Clock","version":"1.0.0","description":"d","category":"Utilities","placements":["desktop"],"download_url":"https://luna.paganlinux.eu/dl/clock2.tar.gz","sha256":"def","api":1}
          ]
        }"#;
        let catalog = Catalog::parse(json).unwrap();
        assert_eq!(catalog.plugins.len(), 2);
        assert_eq!(catalog.by_category(Some("Widgets"), "en").len(), 1);
        assert_eq!(
            catalog.categories("en"),
            vec!["Utilities".to_owned(), "Widgets".to_owned()]
        );
    }
}
