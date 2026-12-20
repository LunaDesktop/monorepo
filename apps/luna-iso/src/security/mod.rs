//! Bezpieczeństwo: uprawnienia, workspace budowy, sekrety, ścieżki chronione.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::core::{LunaError, Result};
use crate::utils::paths::{is_within, safe_join};

static WORKSPACE_COUNTER: AtomicU64 = AtomicU64::new(0);

pub const WORKSPACE_MARKER: &str = ".luna-iso-workspace";
const WORKSPACE_ROOTS: &[&str] = &["/var/tmp", "/tmp"];

pub fn is_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

/// Katalogi hosta, których nigdy nie wolno traktować jako rootfs ani usuwać.
pub fn is_protected_host_path(path: &Path) -> bool {
    let Ok(canonical) = path.canonicalize() else {
        // Dla nieistniejącej ścieżki sprawdzamy leksykalnie.
        let text = path.to_string_lossy();
        return matches!(
            text.as_ref(),
            "/" | "/usr"
                | "/etc"
                | "/home"
                | "/root"
                | "/var"
                | "/boot"
                | "/lib"
                | "/bin"
                | "/sbin"
        );
    };
    if canonical == Path::new("/") {
        return true;
    }
    const PROTECTED: &[&str] = &[
        "/usr", "/etc", "/home", "/root", "/var", "/boot", "/proc", "/sys", "/dev", "/run", "/bin",
        "/sbin", "/lib", "/lib64", "/opt", "/srv", "/mnt", "/media", "/tmp", "/var/tmp",
    ];
    PROTECTED.iter().any(|p| canonical == Path::new(p))
}

/// Sprawdza, że `rootfs` jest katalogiem roboczym budowy, a nie systemem hosta.
pub fn assert_safe_rootfs(rootfs: &Path) -> Result<()> {
    if !rootfs.exists() || !rootfs.is_dir() {
        return Err(LunaError::Validation(format!(
            "rootfs nie istnieje: {}",
            rootfs.display()
        )));
    }
    let canonical = rootfs.canonicalize()?;
    if is_protected_host_path(&canonical) {
        return Err(LunaError::Security(format!(
            "odmowa operacji na chronionej ścieżce hosta: {}",
            canonical.display()
        )));
    }
    // Musi leżeć pod dozwolonym katalogiem roboczym albo mieć marker workspace.
    let under_allowed = WORKSPACE_ROOTS
        .iter()
        .any(|root| canonical.starts_with(root))
        || std::env::var_os("LUNA_ISO_ALLOW_CUSTOM_WORKSPACE").is_some();
    let has_marker = canonical.join(WORKSPACE_MARKER).exists()
        || canonical
            .parent()
            .map(|p| p.join(WORKSPACE_MARKER).exists())
            .unwrap_or(false);
    if !under_allowed && !has_marker {
        return Err(LunaError::Security(format!(
            "rootfs {} nie jest katalogiem roboczym Luna-ISO",
            canonical.display()
        )));
    }
    Ok(())
}

/// Zapisuje plik z uprawnieniami 0600 (plany budowy, sekrety tymczasowe).
pub fn write_private_file(path: &Path, content: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(content)?;
    file.flush()?;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    Ok(())
}

/// Izolowany katalog roboczy budowy. `Drop` usuwa go tylko wtedy, gdy ma
/// marker Luna-ISO i leży w dozwolonym katalogu.
pub struct Workspace {
    path: PathBuf,
    created: bool,
    keep: bool,
}

impl Workspace {
    /// Tworzy workspace pod `base` (albo `/var/tmp`) w trybie rzeczywistym.
    /// W dry-run zwraca zaplanowaną ścieżkę i nic nie tworzy.
    pub fn create(base: Option<&Path>, dry_run: bool, keep: bool) -> Result<Self> {
        let parent = match base {
            Some(path) => {
                if !path.is_absolute() {
                    return Err(LunaError::Validation(
                        "katalog roboczy musi być ścieżką absolutną".into(),
                    ));
                }
                path.to_path_buf()
            }
            None => PathBuf::from("/var/tmp"),
        };
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let id = WORKSPACE_COUNTER.fetch_add(1, Ordering::SeqCst);
        let name = format!("luna-iso-work-{stamp}-{}-{id}", std::process::id());
        let path = parent.join(name);
        if dry_run {
            return Ok(Self {
                path,
                created: false,
                keep: true,
            });
        }
        std::fs::create_dir_all(&path)?;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700));
        let marker = path.join(WORKSPACE_MARKER);
        let mut file = File::create(&marker)?;
        writeln!(file, "luna-iso workspace\npid={}", std::process::id())?;
        Ok(Self {
            path,
            created: true,
            keep,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn was_created(&self) -> bool {
        self.created
    }

    pub fn remove_now(&mut self) -> Result<()> {
        if self.created {
            remove_workspace(&self.path)?;
            self.created = false;
        }
        Ok(())
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        if self.created && !self.keep {
            let _ = remove_workspace(&self.path);
        }
    }
}

/// Usuwa katalog roboczy wyłącznie po weryfikacji markera i położenia.
pub fn remove_workspace(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let canonical = path.canonicalize()?;
    if is_protected_host_path(&canonical) {
        return Err(LunaError::Security(format!(
            "odmowa usunięcia chronionej ścieżki: {}",
            canonical.display()
        )));
    }
    let under_allowed = WORKSPACE_ROOTS
        .iter()
        .any(|root| canonical.starts_with(root))
        || std::env::var_os("LUNA_ISO_ALLOW_CUSTOM_WORKSPACE").is_some();
    if !under_allowed {
        return Err(LunaError::Security(format!(
            "katalog {} leży poza dozwolonymi katalogami roboczymi",
            canonical.display()
        )));
    }
    if !canonical.join(WORKSPACE_MARKER).exists() {
        return Err(LunaError::Security(format!(
            "brak markera Luna-ISO w {}; odmowa usunięcia",
            canonical.display()
        )));
    }
    std::fs::remove_dir_all(&canonical)?;
    Ok(())
}

/// Wykrywa ścieżki, których nigdy nie wolno kopiować (hasła, tokeny, klucze,
/// historia przeglądarek, dane sesji).
pub fn sensitive_reason(relative: &Path) -> Option<&'static str> {
    let lower = relative.to_string_lossy().to_ascii_lowercase();
    let components: Vec<&str> = lower.split('/').filter(|c| !c.is_empty()).collect();
    let file_name = components.last().copied().unwrap_or("");

    if components.iter().any(|c| *c == ".ssh" || *c == "ssh") {
        return Some("klucze SSH");
    }
    if components
        .iter()
        .any(|c| *c == ".gnupg" || *c == "gnupg" || *c == "keyrings" || *c == "keyring")
    {
        return Some("klucze/kręgiel");
    }
    if components
        .iter()
        .any(|c| c.contains("wallet") || c.contains("keyring") || c.contains("keyrings"))
    {
        return Some("portfel haseł");
    }
    if file_name == "id_rsa"
        || file_name == "id_dsa"
        || file_name == "id_ecdsa"
        || file_name == "id_ed25519"
        || file_name == "authorized_keys"
        || file_name == "known_hosts"
    {
        return Some("klucze SSH");
    }
    if components.iter().any(|c| {
        *c == "tokens"
            || *c == "token"
            || *c == "credentials"
            || *c == "secrets"
            || *c == "secret"
            || *c == "auth"
    }) {
        return Some("tokeny/poświadczenia");
    }
    if file_name.contains("token")
        || file_name.contains("credential")
        || file_name.contains("secret")
        || file_name.contains("password")
        || file_name == ".netrc"
        || file_name.contains("logins.json")
        || file_name.contains("key4.db")
        || file_name.contains("cert9.db")
    {
        return Some("hasła/tokeny");
    }
    if components.iter().any(|c| {
        *c == "cookies"
            || *c == "cookie"
            || *c == "history"
            || *c == "sessions"
            || *c == "sessionstore"
            || *c == "session"
            || *c == "local storage"
            || *c == "indexeddb"
            || *c == "cache"
            || *c == "cache2"
    }) {
        return Some("historia/dane sesji przeglądarki");
    }
    if file_name.contains("cookies")
        || file_name.contains("history")
        || file_name.contains("places.sqlite")
        || file_name.contains("formhistory")
        || file_name.contains("login data")
        || file_name.contains("webkit") && file_name.contains("data")
    {
        return Some("historia/dane sesji przeglądarki");
    }
    if file_name.ends_with(".key")
        || file_name.ends_with(".pem")
        || file_name.ends_with(".p12")
        || file_name.ends_with(".pfx")
        || file_name.ends_with(".kdbx")
    {
        return Some("klucz/certyfikat prywatny");
    }
    if components.iter().any(|c| {
        c.contains("google-chrome")
            || c.contains("chromium")
            || c.contains("bravesoftware")
            || c.contains("mozilla")
            || c.contains("firefox")
            || c.contains("zen")
            || c.contains("vivaldi")
            || c.contains("opera")
    }) && components.len() > 1
    {
        return Some("dane przeglądarki");
    }
    if components
        .iter()
        .any(|c| *c == "accounts" || *c == "accounts.db" || c.contains("login data"))
    {
        return Some("dane kont");
    }
    None
}

/// Konwertuje ścieżkę względną do bezpiecznego zapisu w rootfs.
pub fn rootfs_path(rootfs: &Path, relative: &Path) -> Result<PathBuf> {
    if !safe_is_normal(relative) {
        return Err(LunaError::Security(format!(
            "niedozwolona ścieżka w rootfs: {}",
            relative.display()
        )));
    }
    let joined = safe_join(rootfs, relative)?;
    if rootfs.exists() && !is_within(rootfs, &joined) {
        return Err(LunaError::Security(format!(
            "ścieżka {} wychodzi poza rootfs",
            relative.display()
        )));
    }
    Ok(joined)
}

fn safe_is_normal(path: &Path) -> bool {
    !path.is_absolute()
        && path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_secrets() {
        assert!(sensitive_reason(Path::new(".ssh/id_ed25519")).is_some());
        assert!(sensitive_reason(Path::new(".config/google-chrome/Default/History")).is_some());
        assert!(sensitive_reason(Path::new(".local/share/keyrings/login.keyring")).is_some());
        assert!(sensitive_reason(Path::new(".config/luna/config.toml")).is_none());
        assert!(sensitive_reason(Path::new(".config/kitty/kitty.conf")).is_none());
    }

    #[test]
    fn refuses_root_and_host_paths() {
        assert!(is_protected_host_path(Path::new("/")));
        assert!(is_protected_host_path(Path::new("/etc")));
        assert!(assert_safe_rootfs(Path::new("/")).is_err());
        assert!(assert_safe_rootfs(Path::new("/etc")).is_err());
    }

    #[test]
    fn workspace_requires_marker_to_remove() {
        let dir = tempfile::tempdir_in("/var/tmp").unwrap();
        let path = dir.path().join("fake-work");
        std::fs::create_dir_all(&path).unwrap();
        assert!(remove_workspace(&path).is_err());

        let work = Workspace::create(Some(dir.path()), false, false).unwrap();
        let work_path = work.path().to_path_buf();
        assert!(work_path.join(WORKSPACE_MARKER).exists());
        drop(work);
        assert!(!work_path.exists());
    }

    #[test]
    fn private_file_is_0600() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plan.json");
        write_private_file(&path, b"{}").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
