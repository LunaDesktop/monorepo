//! Pomocnicze funkcje: ścieżki XDG, wykrywanie narzędzi, bezpieczne nazwy.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::error::{Error, Result};

/// `true`, jeśli program jest w `PATH`.
pub fn on_path(program: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| dir.join(program).is_file())
}

/// Ścieżka narzędzia z `PATH` albo `None`.
pub fn which(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

/// Unikalny katalog tymczasowy w `$TMPDIR` (sprzątanie po stronie wołającego).
pub fn temp_dir(prefix: &str) -> Result<PathBuf> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let base = std::env::temp_dir();
    for _ in 0..10_000 {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = base.join(format!("luna-package-{prefix}-{}-{n}", std::process::id()));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(Error::new(format!("katalog tymczasowy: {err}"))),
        }
    }
    Err(Error::new("nie można utworzyć katalogu tymczasowego"))
}

/// Ścieżka binaru `luna-package` (CLI) — launchery muszą wołać CLI, nie GUI.
pub fn cli_executable() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("LUNA_PACKAGE_BIN") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if exe
            .file_name()
            .map(|name| name == "luna-package")
            .unwrap_or(false)
        {
            return Some(exe);
        }
        // Instalacja obok siebie: `~/.local/bin/luna-package` + `luna-package-gui`.
        let sibling = exe.with_file_name("luna-package");
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    which("luna-package")
}

/// `$XDG_DATA_HOME` (domyślnie `~/.local/share`).
pub fn data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// `$XDG_CACHE_HOME` (domyślnie `~/.cache`).
pub fn cache_home() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Katalog z danymi zainstalowanych paczek.
pub fn package_data_dir() -> PathBuf {
    std::env::var_os("LUNA_PACKAGE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| data_home().join("luna-package"))
}

/// Katalog cache dla paczek uruchamianych bez instalacji.
pub fn package_cache_dir() -> PathBuf {
    std::env::var_os("LUNA_PACKAGE_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| cache_home().join("luna-package"))
}

pub fn current_uid() -> u32 {
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Uid:") {
                if let Some(first) = rest.split_whitespace().next() {
                    if let Ok(uid) = first.parse() {
                        return uid;
                    }
                }
            }
        }
    }
    0
}

/// Nazwa bezpieczna jako fragment ścieżki i nazwa pliku.
pub fn sanitize_name(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            out.push(ch);
        } else if ch.is_whitespace() || ch == '/' || ch == '\\' {
            out.push('-');
        }
    }
    let out = out.trim_matches(['.', '-']).to_owned();
    if out.is_empty() {
        "package".to_owned()
    } else {
        out
    }
}

/// Nazwa paczki z nazwy pliku (bez rozszerzeń formatu).
pub fn name_from_filename(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "package".to_owned());
    let lower = name.to_ascii_lowercase();
    for suffix in [
        ".appimage",
        ".pkg.tar.zst",
        ".pkg.tar.xz",
        ".pkg.tar.gz",
        ".pkg.tar.bz2",
        ".pkg.tar",
        ".tar.gz",
        ".tar.xz",
        ".tar.bz2",
        ".tar.zst",
        ".tgz",
        ".txz",
        ".tbz2",
        ".tzst",
        ".tar",
        ".deb",
        ".rpm",
        ".pag",
        ".exe",
        ".msi",
    ] {
        if lower.ends_with(suffix) {
            return name[..name.len() - suffix.len()].to_owned();
        }
    }
    name
}

/// Czy wpis archiwum jest bezpieczny (względny, bez `..` i korzenia).
pub fn safe_entry(raw: &str) -> bool {
    let raw = raw.trim();
    if raw.is_empty() || raw == "." || raw == "./" {
        return true;
    }
    // Niektóre archiwa poprzedzają ścieżki `./` — to nadal ścieżka względna.
    let trimmed = raw.trim_start_matches("./");
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return false;
    }
    let path = Path::new(trimmed);
    path.components().all(|component| match component {
        Component::Normal(_) | Component::CurDir => true,
        Component::ParentDir | Component::RootDir | Component::Prefix(_) => false,
    })
}

/// Czy plik ma bit wykonania.
pub fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// Rekurencyjne kopiowanie drzewa (używane po `--appimage-extract`).
pub fn copy_tree(source: &Path, dest: &Path) -> Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = dest.join(entry.file_name());
        if file_type.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if file_type.is_symlink() {
            let link = fs::read_link(entry.path())?;
            let _ = fs::remove_file(&target);
            std::os::unix::fs::symlink(link, &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
            let permissions = entry.metadata()?.permissions();
            fs::set_permissions(&target, permissions)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_entries_are_relative() {
        assert!(safe_entry("./usr/bin/app"));
        assert!(safe_entry("usr/lib/libfoo.so"));
        assert!(safe_entry("."));
        assert!(safe_entry("./"));
        assert!(!safe_entry("a/../b"));
        assert!(!safe_entry("../etc/passwd"));
        assert!(!safe_entry("/etc/passwd"));
        assert!(!safe_entry("a/../../b"));
    }

    #[test]
    fn name_strips_known_suffixes() {
        assert_eq!(name_from_filename(Path::new("/x/hello.deb")), "hello");
        assert_eq!(name_from_filename(Path::new("/x/foo.pkg.tar.zst")), "foo");
        assert_eq!(
            name_from_filename(Path::new("/x/Program.AppImage")),
            "Program"
        );
        assert_eq!(
            name_from_filename(Path::new("/x/luna-0.0.17-7.pag")),
            "luna-0.0.17-7"
        );
        assert_eq!(name_from_filename(Path::new("/x/setup.exe")), "setup");
        assert_eq!(name_from_filename(Path::new("/x/setup.msi")), "setup");
    }

    #[test]
    fn sanitize_keeps_safe_characters() {
        assert_eq!(sanitize_name("hello world/tool"), "hello-world-tool");
        assert_eq!(sanitize_name("../evil"), "evil");
        assert_eq!(sanitize_name(""), "package");
    }
}
