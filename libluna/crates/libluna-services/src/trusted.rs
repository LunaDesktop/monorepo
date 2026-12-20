//! Trusted paths of system programs.
//!
//! Programs run as root (`sudo`, `pkexec`, `luna-accounts`,
//! `luna-greeter-config`, package managers) **must not** be resolved
//! via `PATH`, the binary's directory, or environment variables. This module provides a single
//! policy: the file must be a regular file, owned by `root`, have the
//! execute bit set, and not be writable by group or others.
//!
//! The paths are fixed and deliberately exclude user home directories.

use std::path::{Path, PathBuf};

/// Safe `PATH` for wrapper processes (`sudo`, `pkexec`).
pub const SAFE_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

const PROGRAM_DIRS: &[&str] = &[
    "/usr/local/sbin",
    "/usr/local/bin",
    "/usr/sbin",
    "/usr/bin",
    "/sbin",
    "/bin",
];

/// Directories where Luna system helpers may reside.
const HELPER_DIRS: &[&str] = &[
    "/usr/libexec/luna",
    "/usr/lib/luna",
    "/usr/local/libexec/luna",
    "/usr/local/lib/luna",
    "/usr/local/bin",
    "/usr/bin",
];

/// Whether `path` is a trusted root program: a file, `root:root`, `0755`-like,
/// without write permission for group/others.
#[cfg(unix)]
pub fn is_trusted_root_program(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    meta.is_file() && meta.uid() == 0 && meta.mode() & 0o022 == 0 && meta.mode() & 0o111 != 0
}

#[cfg(not(unix))]
pub fn is_trusted_root_program(_path: &Path) -> bool {
    false
}

/// Returns `path` if it is absolute and passes [`is_trusted_root_program`].
pub fn trusted_absolute_program(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() || !is_trusted_root_program(path) {
        return None;
    }
    Some(path.to_path_buf())
}

/// Searches for a program only in fixed system directories (without `PATH`).
///
/// `name` must be a bare name (no `/`), e.g. `pacman`, `sudo`, `true`.
pub fn trusted_program(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') {
        return None;
    }
    PROGRAM_DIRS
        .iter()
        .map(|dir| Path::new(dir).join(name))
        .find(|candidate| is_trusted_root_program(candidate))
}

/// Like [`trusted_program`], but additionally requires the setuid bit (e.g. `sudo`, `pkexec`).
#[cfg(unix)]
pub fn trusted_setuid_program(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;

    let path = trusted_program(name)?;
    let meta = std::fs::metadata(&path).ok()?;
    (meta.mode() & 0o4000 != 0).then_some(path)
}

#[cfg(not(unix))]
pub fn trusted_setuid_program(_name: &str) -> Option<PathBuf> {
    None
}

/// Searches for a Luna system helper in fixed installation directories.
///
/// Does not search `PATH`, does not use `current_exe()` or `LUNA_*_BIN` variables.
pub fn trusted_root_helper(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') {
        return None;
    }
    HELPER_DIRS
        .iter()
        .map(|dir| Path::new(dir).join(name))
        .find(|candidate| is_trusted_root_program(candidate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_path_has_only_system_dirs() {
        assert!(SAFE_PATH.contains("/usr/bin"));
        assert!(!SAFE_PATH.contains(".local"));
    }

    #[test]
    fn rejects_relative_and_traversing_names() {
        assert!(trusted_program("../bin/sh").is_none());
        assert!(trusted_program("").is_none());
        assert!(trusted_absolute_program(Path::new("relative")).is_none());
        assert!(trusted_root_helper("../../tmp/evil").is_none());
    }

    #[test]
    fn finds_standard_true_if_installed() {
        // `true` jest częścią coreutils; jeśli go nie ma, test nie wymusza wyniku.
        if Path::new("/usr/bin/true").is_file() {
            let found = trusted_program("true").expect("true powinien być zaufany");
            assert!(found.is_absolute());
            assert!(found.ends_with("true"));
        }
    }
}
