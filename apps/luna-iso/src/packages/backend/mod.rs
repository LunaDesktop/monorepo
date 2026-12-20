//! Abstrakcja menedżera pakietów. MVP obsługuje PAG; inne backendy można
//! dodać później przez implementację `PackageManagerBackend`.

pub mod pag;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::core::{LunaError, Result, Runner};
use crate::packages::model::{BackendCapabilities, PackageGroup, PackageRecord};
use crate::system::PackageManagerInfo;
use crate::utils::{sha256_file, validate_package_name};

pub use pag::PagBackend;

/// Interfejs backendu pakietów. Metody nieobsługiwane zwracają `Unsupported`
/// i mają odpowiadające im `false` w capabilities.
pub trait PackageManagerBackend: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn root(&self) -> &Path;
    fn is_available(&self) -> bool;
    fn capabilities(&self) -> BackendCapabilities;

    fn list_installed(&self) -> Result<Vec<PackageRecord>>;
    fn list_available(&self) -> Result<Vec<PackageRecord>>;

    fn search(&self, query: &str) -> Result<Vec<PackageRecord>> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return self.list_available();
        }
        let mut records = self.list_available()?;
        records.retain(|r| {
            r.name.to_ascii_lowercase().contains(&needle)
                || r.description.to_ascii_lowercase().contains(&needle)
        });
        Ok(records)
    }

    fn package_info(&self, name: &str) -> Result<Option<PackageRecord>> {
        let mut records = self.list_installed()?;
        records.extend(self.list_available()?);
        Ok(records.into_iter().find(|r| r.name == name))
    }

    fn reverse_dependencies(&self, name: &str) -> Result<Vec<String>> {
        let mut records = self.list_installed()?;
        for record in self.list_available()? {
            if !records.iter().any(|r| r.name == record.name) {
                records.push(record);
            }
        }
        let mut result = Vec::new();
        for record in &records {
            let depends = record.dependencies.iter().any(|dep| {
                let dep_name = clean_dependency_name(dep);
                dep_name == name
                    || records
                        .iter()
                        .any(|r| r.name == name && r.provides.iter().any(|p| p == dep_name))
            });
            if depends && !result.contains(&record.name) {
                result.push(record.name.clone());
            }
        }
        result.sort();
        Ok(result)
    }

    fn orphan_packages(&self) -> Result<Vec<String>> {
        Err(LunaError::Unsupported(format!(
            "{}: wykrywanie pakietów osieroconych nie jest obsługiwane",
            self.id()
        )))
    }

    fn groups(&self) -> Result<Vec<PackageGroup>> {
        Ok(Vec::new())
    }

    fn explicit_packages(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn package_files(&self, _name: &str) -> Result<Vec<String>> {
        Err(LunaError::Unsupported(format!(
            "{}: lista plików pakietu nie jest obsługiwana",
            self.id()
        )))
    }

    fn download_to(
        &self,
        _package: &PackageRecord,
        _dest_dir: &Path,
        _runner: &Runner,
    ) -> Result<PathBuf> {
        Err(LunaError::Unsupported(format!(
            "{}: pobieranie pakietów nie jest obsługiwane",
            self.id()
        )))
    }

    fn extract_to_rootfs(&self, _archive: &Path, _rootfs: &Path, _runner: &Runner) -> Result<()> {
        Err(LunaError::Unsupported(format!(
            "{}: instalacja do rootfs nie jest obsługiwana",
            self.id()
        )))
    }

    fn verify_archive(&self, archive: &Path, expected_sha256: Option<&str>) -> Result<()> {
        if let Some(expected) = expected_sha256 {
            let actual = sha256_file(archive)?;
            if !actual.eq_ignore_ascii_case(expected) {
                return Err(LunaError::Security(format!(
                    "SHA-256 paczki {} nie zgadza się (oczekiwano {}, otrzymano {})",
                    archive.display(),
                    expected,
                    actual
                )));
            }
        }
        Ok(())
    }
}

/// Łączy listę zainstalowanych i dostępnych pakietów w jeden katalog.
pub fn merge_records(
    installed: Vec<PackageRecord>,
    available: Vec<PackageRecord>,
) -> Vec<PackageRecord> {
    let mut merged: BTreeMap<String, PackageRecord> = BTreeMap::new();
    for record in available {
        merged.insert(record.name.clone(), record);
    }
    for inst in installed {
        match merged.get_mut(&inst.name) {
            Some(existing) => {
                existing.installed = true;
                existing.installed_at = inst.installed_at.clone();
                if existing.description.is_empty() {
                    existing.description = inst.description.clone();
                }
                if existing.dependencies.is_empty() {
                    existing.dependencies = inst.dependencies.clone();
                }
                if existing.size_bytes == 0 {
                    existing.size_bytes = inst.size_bytes;
                }
                if existing.sha256.is_none() {
                    existing.sha256 = inst.sha256.clone();
                }
                if existing.repository.is_none() {
                    existing.repository = inst.repository.clone();
                }
                for provide in inst.provides {
                    if !existing.provides.contains(&provide) {
                        existing.provides.push(provide);
                    }
                }
            }
            None => {
                merged.insert(inst.name.clone(), inst);
            }
        }
    }
    merged.into_values().collect()
}

pub fn clean_dependency_name(dep: &str) -> &str {
    dep.split([' ', '>', '<', '=']).next().unwrap_or(dep).trim()
}

pub fn make_pag(root: &Path, verify_signatures: bool) -> Box<dyn PackageManagerBackend> {
    Box::new(PagBackend::new(root).with_signature_verification(verify_signatures))
}

pub fn backend_by_id(
    id: &str,
    root: &Path,
    verify_signatures: bool,
) -> Option<Box<dyn PackageManagerBackend>> {
    match id {
        "pag" => {
            let backend = make_pag(root, verify_signatures);
            backend.is_available().then_some(backend)
        }
        _ => None,
    }
}

/// Wybiera backend: preferowany (jeśli dostępny), inaczej PAG.
pub fn select_backend(
    root: &Path,
    preferred: Option<&str>,
    verify_signatures: bool,
) -> Result<Box<dyn PackageManagerBackend>> {
    if let Some(preferred) = preferred {
        if let Some(backend) = backend_by_id(preferred, root, verify_signatures) {
            return Ok(backend);
        }
    }
    if let Some(backend) = backend_by_id("pag", root, verify_signatures) {
        return Ok(backend);
    }
    Err(LunaError::NotFound(
        "nie znaleziono menedżera pakietów PAG".into(),
    ))
}

/// Wykryte backendy (MVP: PAG).
pub fn available_backends(root: &Path) -> Vec<PackageManagerInfo> {
    let backend = make_pag(root, false);
    if backend.is_available() {
        vec![PackageManagerInfo {
            backend_id: "pag".into(),
            display_name: "PAG (Pagan Linux Package Manager)".into(),
            version: None,
            available: true,
        }]
    } else {
        Vec::new()
    }
}

pub fn validate_package_for_download(package: &PackageRecord) -> Result<()> {
    validate_package_name(&package.name)?;
    if let Some(filename) = &package.filename {
        if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
            return Err(LunaError::Security(format!(
                "niebezpieczna nazwa pliku paczki: {filename:?}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_installed_and_available_metadata() {
        let installed = vec![PackageRecord {
            name: "foo".into(),
            version: "1.0".into(),
            installed: true,
            dependencies: vec!["bar".into()],
            size_bytes: 10,
            ..Default::default()
        }];
        let available = vec![PackageRecord {
            name: "foo".into(),
            version: "1.0".into(),
            available: true,
            filename: Some("foo-1.0-1.pag".into()),
            size_bytes: 10,
            ..Default::default()
        }];
        let merged = merge_records(installed, available);
        assert_eq!(merged.len(), 1);
        assert!(merged[0].installed);
        assert!(merged[0].available);
        assert_eq!(merged[0].dependencies, vec!["bar".to_string()]);
        assert_eq!(merged[0].filename.as_deref(), Some("foo-1.0-1.pag"));
    }

    #[test]
    fn dependency_names_strip_constraints() {
        assert_eq!(clean_dependency_name("glibc>=2.39"), "glibc");
        assert_eq!(clean_dependency_name("libfoo = 1.2"), "libfoo");
    }
}
