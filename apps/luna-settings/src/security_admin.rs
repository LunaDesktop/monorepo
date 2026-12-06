//! Włączanie/wyłączanie systemowego monitora `luna-security`.
//!
//! Flaga `/etc/luna/security.enabled` należy do roota, więc Ustawienia nie mogą
//! zapisać jej same. Najpierw `sudo -S -v` uwierzytelnia hasło administratora
//! (jedna linia stdin), a potem `sudo -n` uruchamia `luna-security set-enabled`,
//! który zapisuje flagę. Hasło nie trafia do `argv`.
//!
//! W podglądzie/testach `LUNA_SECURITY_FLAG` wskazuje zapisywalną ścieżkę —
//! wtedy zapis idzie bezpośrednio, bez `sudo`.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Ustawia systemowy włącznik monitora, używając hasła administratora.
pub fn set_enabled_with_password(enabled: bool, admin_password: &str) -> Result<(), String> {
    // Tryb podglądu/testów: jawna ścieżka flagi, bez autoryzacji.
    if std::env::var_os("LUNA_SECURITY_FLAG").is_some() {
        return luna::security::set_system_enabled(enabled).map_err(|err| {
            format!("{}: {err}", luna::security::system_flag_path().display())
        });
    }

    let helper = helper_path().ok_or_else(|| {
        "luna-security not found — install the environment (scripts/install.sh)".to_owned()
    })?;
    authenticate(admin_password)?;

    let child = Command::new("sudo")
        .args(["-n", "-p", "", "--"])
        .arg(&helper)
        .arg("set-enabled")
        .arg(if enabled { "on" } else { "off" })
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| match err.kind() {
            std::io::ErrorKind::NotFound => {
                "sudo is not available — use the system authorization dialog".to_owned()
            }
            _ => format!("sudo: {err}"),
        })?;

    let output = child
        .wait_with_output()
        .map_err(|err| format!("sudo: {err}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(last_error(&output.stderr).unwrap_or_else(|| "sudo rejected the password".to_owned()))
}

/// Uwierzytelnia `sudo` osobno, żeby pomocnik nie dostał hasła na stdin.
fn authenticate(admin_password: &str) -> Result<(), String> {
    let mut child = Command::new("sudo")
        .args(["-S", "-p", "", "-v"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| match err.kind() {
            std::io::ErrorKind::NotFound => {
                "sudo is not available — use the system authorization dialog".to_owned()
            }
            _ => format!("sudo: {err}"),
        })?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{admin_password}\n").as_bytes());
    }
    let output = child
        .wait_with_output()
        .map_err(|err| format!("sudo: {err}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(last_error(&output.stderr).unwrap_or_else(|| "sudo rejected the password".to_owned()))
}

fn last_error(stderr: &[u8]) -> Option<String> {
    String::from_utf8_lossy(stderr)
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

/// Szuka `luna-security`: zmienna, katalog binarki Ustawień, typowe prefiksy.
pub fn helper_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("LUNA_SECURITY_BIN") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("luna-security");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    [
        "/usr/local/bin/luna-security",
        "/usr/bin/luna-security",
        "/usr/lib/luna/luna-security",
    ]
    .into_iter()
    .map(PathBuf::from)
    .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_lookup_ignores_missing_paths() {
        if let Some(path) = helper_path() {
            assert!(path.is_absolute(), "pomocnik musi mieć ścieżkę bezwzględną");
            assert!(path.is_file());
        }
    }
}
