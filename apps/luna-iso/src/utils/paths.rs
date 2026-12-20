//! Walidacja ścieżek i ochrona przed path traversal.

use std::path::{Component, Path, PathBuf};

use crate::core::{LunaError, Result};

/// Sprawdza, że ścieżka jest względna, bez `..`, korzenia i prefiksu.
pub fn validate_relative_path(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty() {
        return Err(LunaError::Security("pusta ścieżka względna".into()));
    }
    for component in path.components() {
        match component {
            Component::Normal(_) => {}
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(LunaError::Security(format!(
                    "niedozwolony element ścieżki: {}",
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

/// Bezpiecznie łączy ścieżkę względną z katalogiem bazowym.
/// Sprawdza też istniejących przodków, aby symlink nie wyprowadził poza bazę.
pub fn safe_join(base: &Path, relative: &Path) -> Result<PathBuf> {
    validate_relative_path(relative)?;
    let joined = base.join(relative);
    if !base.exists() {
        // W trybie dry-run baza może jeszcze nie istnieć — walidacja leksykalna
        // (bez `..`) wystarcza; rzeczywiste zapisy wymagają istniejącej bazy.
        return Ok(joined);
    }

    let base_abs = base.canonicalize()?;
    let mut probe = joined.clone();
    loop {
        if probe.exists() {
            let canonical = probe.canonicalize()?;
            if !canonical.starts_with(&base_abs) {
                return Err(LunaError::Security(format!(
                    "ścieżka {} wychodzi poza {}",
                    relative.display(),
                    base.display()
                )));
            }
            break;
        }
        match probe.parent() {
            Some(parent) if parent != probe => probe = parent.to_path_buf(),
            _ => break,
        }
    }
    Ok(joined)
}

/// Sprawdza, czy `candidate` (istniejący lub planowany) leży w `root`.
pub fn is_within(root: &Path, candidate: &Path) -> bool {
    let root_abs = root
        .canonicalize()
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(root));
    if let Ok(canonical) = candidate.canonicalize() {
        return canonical.starts_with(&root_abs);
    }
    let mut probe = candidate.to_path_buf();
    loop {
        if probe.exists() {
            if let Ok(canonical) = probe.canonicalize() {
                return canonical.starts_with(&root_abs);
            }
            return false;
        }
        match probe.parent() {
            Some(parent) if parent != probe => probe = parent.to_path_buf(),
            _ => return false,
        }
    }
}

/// Bezpieczna nazwa pliku (bez separatorów i `..`).
pub fn sanitize_component(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return Err(LunaError::Validation(format!(
            "nieprawidłowa nazwa: {value:?}"
        )));
    }
    Ok(trimmed.to_owned())
}

/// Waliduje nazwę pakietu (PAG/Arch/APT/DNF friendly, ale bez ścieżek).
pub fn validate_package_name(name: &str) -> Result<()> {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 128 {
        return Err(LunaError::Validation(format!(
            "nieprawidłowa nazwa pakietu: {name:?}"
        )));
    }
    let first = bytes[0] as char;
    if !first.is_ascii_alphanumeric() {
        return Err(LunaError::Validation(format!(
            "nieprawidłowa nazwa pakietu: {name:?}"
        )));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "@+._:-".contains(c))
    {
        return Err(LunaError::Validation(format!(
            "nieprawidłowa nazwa pakietu: {name:?}"
        )));
    }
    Ok(())
}

/// Waliduje etykietę woluminu ISO9660 (A-Z, 0-9, _, -, max 32 znaki).
pub fn validate_iso_label(label: &str) -> Result<String> {
    let normalized: String = label
        .trim()
        .chars()
        .map(|c| match c {
            'a'..='z' => c.to_ascii_uppercase(),
            'A'..='Z' | '0'..='9' | '_' | '-' => c,
            ' ' => '_',
            _ => '_',
        })
        .collect();
    let normalized: String = normalized.chars().take(32).collect();
    if normalized.is_empty() {
        return Err(LunaError::Validation(
            "etykieta ISO nie może być pusta".into(),
        ));
    }
    Ok(normalized)
}

/// Waliduje prostą nazwę użytkownika/hostname/strefy/locale.
pub fn validate_simple_name(value: &str, what: &str) -> Result<()> {
    if value.is_empty() || value.len() > 64 {
        return Err(LunaError::Validation(format!(
            "nieprawidłowa wartość {what}: {value:?}"
        )));
    }
    if !value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "._+-@".contains(c))
    {
        return Err(LunaError::Validation(format!(
            "nieprawidłowa wartość {what}: {value:?}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_traversal() {
        assert!(validate_relative_path(Path::new("../etc/passwd")).is_err());
        assert!(validate_relative_path(Path::new("/etc/passwd")).is_err());
        assert!(validate_relative_path(Path::new("etc/passwd")).is_ok());
    }

    #[test]
    fn safe_join_blocks_symlink_escape() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
        assert!(safe_join(dir.path(), Path::new("link/file")).is_err());
        assert!(!is_within(dir.path(), &dir.path().join("link/file")));
    }

    #[test]
    fn package_names_are_validated() {
        assert!(validate_package_name("luna-calculator").is_ok());
        assert!(validate_package_name("g++").is_ok());
        assert!(validate_package_name("../evil").is_err());
        assert!(validate_package_name("").is_err());
    }

    #[test]
    fn iso_label_is_normalized() {
        assert_eq!(validate_iso_label("luna iso").unwrap(), "LUNA_ISO");
    }
}
