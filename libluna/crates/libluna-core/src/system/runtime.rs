//! Runtime directory (`XDG_RUNTIME_DIR`) — shared by the compositor and clients.
//!
//! The Wayland socket lives in `XDG_RUNTIME_DIR`. The session manager (logind/`pam_systemd`)
//! usually sets this variable, but when it does not (e.g. `pam_systemd` did not create
//! a session), both the compositor and clients must choose the **same** directory — otherwise a client
//! will not find the socket and will report `NoCompositor`. This module provides one consistent logic.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Current uid — owner of `/proc/self` (without depending on libc/rustix).
fn current_uid() -> Option<u32> {
    fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// Whether `path` is an existing, absolute directory owned by `uid`, mode `0700`
/// (no access for group and others)?
pub fn is_private_dir_owned_by(path: &Path, uid: u32) -> bool {
    path.is_absolute()
        && fs::metadata(path)
            .map(|m| m.is_dir() && m.uid() == uid && m.mode() & 0o077 == 0)
            .unwrap_or(false)
}

/// Ensures a valid `XDG_RUNTIME_DIR`.
///
/// If the variable is already set and points to a private directory of our user —
/// we do not change anything. Otherwise we choose `/run/user/<uid>`. We **never** create
/// runtime in `/tmp` — a predictable directory in a shared `/tmp` could be
/// hijacked by another user.
///
/// Returns `Some(directory)` when the variable had to be set (useful for diagnostics),
/// `None` when it was already valid or when the uid could not be determined.
pub fn ensure_runtime_dir() -> std::io::Result<Option<PathBuf>> {
    let Some(uid) = current_uid() else {
        return Ok(None);
    };

    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        if is_private_dir_owned_by(Path::new(&dir), uid) {
            return Ok(None);
        }
    }

    let run_user = PathBuf::from(format!("/run/user/{uid}"));
    if !is_private_dir_owned_by(&run_user, uid) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "brak prywatnego XDG_RUNTIME_DIR ani /run/user/{uid} (0700, właściciel uid {uid})"
            ),
        ));
    }

    std::env::set_var("XDG_RUNTIME_DIR", &run_user);
    Ok(Some(run_user))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    #[test]
    fn private_dir_of_our_uid_is_accepted() {
        let uid = current_uid().expect("uid na Linuksie");
        let dir = std::env::temp_dir().join(format!("luna-runtime-test-{}", std::process::id()));
        let mut builder = fs::DirBuilder::new();
        builder.mode(0o700);
        builder.create(&dir).unwrap();

        assert!(is_private_dir_owned_by(&dir, uid));
        // Obcy uid.
        assert!(!is_private_dir_owned_by(&dir, uid.wrapping_add(1)));
        // Zbyt otwarte uprawnienia.
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!is_private_dir_owned_by(&dir, uid));
        // Nieistniejąca ścieżka i ścieżka względna.
        assert!(!is_private_dir_owned_by(&dir.join("missing"), uid));
        assert!(!is_private_dir_owned_by(Path::new("relative/dir"), uid));

        fs::remove_dir_all(&dir).ok();
    }
}
