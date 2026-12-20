//! System operations for local user accounts.
//!
//! Pure data types and parsers live in `libluna-core::accounts`; this module
//! reads `/etc/passwd`, `/etc/group` and AccountsService files.

use std::path::{Path, PathBuf};

pub use libluna_core::accounts::*;

/// Reads local accounts from the system (current user from `USER`/`LOGNAME`).
pub fn local_users() -> Vec<UserAccount> {
    let current = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_default();
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let groups = std::fs::read_to_string("/etc/group").unwrap_or_default();
    parse_accounts(&passwd, &groups, &current)
}

/// Path to the account's profile picture.
///
/// Order: `Icon=` from AccountsService → `/var/lib/AccountsService/icons/<login>`
/// → `~/.face` → `~/.config/luna/avatar.png` → `~/.local/share/luna/avatar/current.png`.
/// Thanks to this, the panel and login screen show the same image.
pub fn avatar_path(login: &str) -> Option<PathBuf> {
    if login.is_empty() {
        return None;
    }
    let base = Path::new("/var/lib/AccountsService");
    let configured = std::fs::read_to_string(base.join("users").join(login))
        .ok()
        .and_then(|text| configured_icon(&text));
    let mut candidates = Vec::new();
    if let Some(path) = configured {
        candidates.push(if path.is_absolute() {
            path
        } else {
            base.join(path)
        });
    }
    candidates.push(base.join("icons").join(login));
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        candidates.push(home.join(".face"));
        candidates.push(home.join(".config").join("luna").join("avatar.png"));
        candidates.push(
            home.join(".local")
                .join("share")
                .join("luna")
                .join("avatar")
                .join("current.png"),
        );
    }
    candidates.into_iter().find(|path| path.is_file())
}

/// `Icon=...` from the AccountsService user file (only the `[User]` section).
fn configured_icon(text: &str) -> Option<PathBuf> {
    let mut in_user = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_user = line == "[User]";
            continue;
        }
        if in_user {
            if let Some(value) = line.strip_prefix("Icon=") {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(PathBuf::from(value));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_icon_reads_only_the_user_section() {
        let text = "[User]\nIcon=/tmp/a.png\n[Other]\nIcon=/tmp/b.png\n";
        assert_eq!(configured_icon(text), Some(PathBuf::from("/tmp/a.png")));
        assert_eq!(configured_icon("Icon=/tmp/b.png\n"), None);
        assert_eq!(avatar_path(""), None);
    }
}
