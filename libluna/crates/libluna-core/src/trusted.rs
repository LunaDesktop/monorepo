//! Zaufane ścieżki programów systemowych.
//!
//! Programy uruchamiane jako root (`sudo`, `pkexec`, `luna-accounts`,
//! `luna-greeter-config`, menedżery pakietów) **nie mogą** być rozwiązywane
//! przez `PATH`, katalog binarki ani zmienne środowiskowe. Ten moduł daje jedną
//! politykę: plik musi być zwykłym plikiem, należeć do `root`, mieć bit
//! wykonania i nie być zapisywalny dla grupy ani innych.
//!
//! Ścieżki są stałe i celowo nie obejmują katalogów domowych użytkownika.

use std::path::{Path, PathBuf};

/// Bezpieczny `PATH` dla procesów opakowujących (`sudo`, `pkexec`).
pub const SAFE_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

const PROGRAM_DIRS: &[&str] = &[
    "/usr/local/sbin",
    "/usr/local/bin",
    "/usr/sbin",
    "/usr/bin",
    "/sbin",
    "/bin",
];

/// Katalogi, w których mogą leżeć pomocniki systemowe Luny.
const HELPER_DIRS: &[&str] = &[
    "/usr/libexec/luna",
    "/usr/lib/luna",
    "/usr/local/libexec/luna",
    "/usr/local/lib/luna",
    "/usr/local/bin",
    "/usr/bin",
];

/// Czy `path` jest zaufanym programem roota: plik, `root:root`, `0755`-podobny,
/// bez praw zapisu dla grupy/innych.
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

/// Zwraca `path`, jeśli jest bezwzględna i przechodzi [`is_trusted_root_program`].
pub fn trusted_absolute_program(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() || !is_trusted_root_program(path) {
        return None;
    }
    Some(path.to_path_buf())
}

/// Szuka programu wyłącznie w stałych katalogach systemowych (bez `PATH`).
///
/// `name` musi być samą nazwą (bez `/`), np. `pacman`, `sudo`, `true`.
pub fn trusted_program(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') {
        return None;
    }
    PROGRAM_DIRS
        .iter()
        .map(|dir| Path::new(dir).join(name))
        .find(|candidate| is_trusted_root_program(candidate))
}

/// Jak [`trusted_program`], ale dodatkowo wymaga bitu setuid (np. `sudo`, `pkexec`).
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

/// Szuka pomocnika systemowego Luny w stałych katalogach instalacji.
///
/// Nie przeszukuje `PATH`, nie używa `current_exe()` ani zmiennych `LUNA_*_BIN`.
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
