//! Warstwa pakietów: backendy, analiza, resolver.

pub mod backend;
pub mod model;
pub mod resolver;
pub mod scanner;

pub use backend::{
    PackageManagerBackend, available_backends, backend_by_id, merge_records, select_backend,
};
pub use model::{
    AnalyzedPackage, BackendCapabilities, PackageCatalog, PackageCategory, PackageGroup,
    PackageRecord,
};
pub use resolver::{
    Conflict, MissingDependency, RemovalImpact, ResolutionPlan, removal_impact, resolve,
};

use crate::core::Result;

/// Wczytuje pełny katalog z backendu, łączy dane i wykonuje analizę.
pub fn load_catalog(backend: &dyn PackageManagerBackend) -> Result<PackageCatalog> {
    let capabilities = backend.capabilities();
    let installed = backend.list_installed()?;
    let available = if capabilities.list_available {
        backend.list_available().unwrap_or_default()
    } else {
        Vec::new()
    };
    let records = merge_records(installed, available);
    let analyzed = scanner::analyze(records.clone());
    let orphan_packages = if capabilities.orphans {
        backend.orphan_packages().unwrap_or_default()
    } else {
        Vec::new()
    };
    let groups = if capabilities.groups {
        backend.groups().unwrap_or_default()
    } else {
        Vec::new()
    };
    let world = backend.explicit_packages().unwrap_or_default();

    Ok(PackageCatalog {
        backend_id: backend.id().to_owned(),
        backend_name: backend.display_name().to_owned(),
        capabilities,
        records,
        analyzed,
        orphan_packages,
        groups,
        world,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packages::backend::PagBackend;

    #[test]
    fn loads_catalog_from_pag_fixture() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("var/lib/pag")).unwrap();
        std::fs::create_dir_all(dir.path().join("var/cache/pag/repos")).unwrap();
        std::fs::create_dir_all(dir.path().join("etc/pag")).unwrap();
        std::fs::write(
            dir.path().join("etc/pag/repos.conf"),
            "https://example.invalid/repo\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("var/lib/pag/installed.json"),
            r#"{"bash":{"version":"5.3","release":"1","description":"shell","dependencies":[]}}"#,
        )
        .unwrap();
        let backend = PagBackend::new(dir.path());
        let catalog = load_catalog(&backend).unwrap();
        assert_eq!(catalog.backend_id, "pag");
        assert!(catalog.find("bash").is_some());
    }
}
