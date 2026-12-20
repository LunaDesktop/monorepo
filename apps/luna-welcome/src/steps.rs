//! Weryfikacja „pierwszych kroków” i możliwości środowiska.
//!
//! Ekran powitalny nie zgaduje postępu — każdy krok jest sprawdzany na
//! podstawie realnego stanu systemu:
//!
//! - **Aktualizacje** — dziennik operacji Sklepu zakończony sukcesem albo
//!   szybka sonda menedżera pakietów (pacman / apt / dnf / checkupdates),
//! - **Aplikacje** — dodatkowe wpisy `.desktop` poza podstawowymi aplikacjami Luny,
//! - **Wygląd** — zmienione `theme.conf` albo pliki tapety/ikon/czcionek,
//! - **Możliwości Luny** — użytkownik odwiedził stronę „Aplikacje i możliwości”
//!   (zapisywane w `welcome.conf` jako `explored = true`).
//!
//! Wszystkie sondaże mają warianty czyste/testowalne (`verify_with`, `log_has_*`).

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Nazwy poleceń aplikacji ekosystemu Luny używane do wykrywania możliwości.
pub const ECOSYSTEM_COMMANDS: &[&str] = &[
    "luna-files",
    "luna-editor",
    "luna-terminal",
    "luna-store",
    "luna-settings",
    "luna-media",
    "luna-clock",
    "luna-calculator",
    "luna-installer",
];

/// Wynik weryfikacji pierwszych kroków.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StepState {
    pub update_done: bool,
    pub apps_done: bool,
    pub appearance_done: bool,
    pub explore_done: bool,
    /// Liczba dodatkowych aplikacji (poza podstawowymi Luny).
    pub extra_apps: usize,
}

impl StepState {
    /// Ile kroków jest już zrobionych (0–4).
    pub fn completed(&self) -> usize {
        usize::from(self.update_done)
            + usize::from(self.apps_done)
            + usize::from(self.appearance_done)
            + usize::from(self.explore_done)
    }
}

/// Możliwości wykryte w bieżącym środowisku (strona „Aplikacje i możliwości”).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Capabilities {
    pub wayland: bool,
    pub session: String,
    pub desktop: String,
    pub compositor: bool,
    pub architecture: String,
    pub available_commands: Vec<&'static str>,
    pub missing_commands: Vec<&'static str>,
}

impl Capabilities {
    pub fn libluna_ready(&self) -> bool {
        !self.available_commands.is_empty()
    }
}

/// Sprawdza wszystkie pierwsze kroki.
pub fn verify(explored: bool) -> StepState {
    let extra_apps = count_extra_apps();
    StepState {
        update_done: system_updated(),
        apps_done: extra_apps >= 1,
        appearance_done: appearance_customized(),
        explore_done: explored,
        extra_apps,
    }
}

/// Wariant czysty (bez dotykania systemu) — używany w testach i podglądzie.
pub fn verify_with(
    log: Option<&str>,
    pending_updates: Option<usize>,
    extra_apps: usize,
    theme_customized: bool,
    explored: bool,
) -> StepState {
    let update_from_log = log.is_some_and(log_has_successful_update);
    let update_done = update_from_log || pending_updates == Some(0);
    StepState {
        update_done,
        apps_done: extra_apps >= 1,
        appearance_done: theme_customized,
        explore_done: explored,
        extra_apps,
    }
}

/// Czy dziennik operacji Sklepu zawiera zakończoną sukcesem aktualizację.
pub fn log_has_successful_update(text: &str) -> bool {
    let mut in_update = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("==") {
            let lower = line.to_lowercase();
            in_update =
                lower.contains("aktualiz") || lower.contains("updat") || lower.contains("upgrade");
            continue;
        }
        if let Some(command) = line.strip_prefix("$ ") {
            let lower = command.to_lowercase();
            if lower.contains("-syu")
                || lower.contains("full-upgrade")
                || lower.contains("dist-upgrade")
                || lower.contains(" upgrade")
                || lower.contains(" update")
                || lower.contains(" zypper up")
                || lower.contains(" up\n")
            {
                in_update = true;
            }
            continue;
        }
        if line.starts_with("[exit ") {
            if in_update && line.contains("[exit 0]") {
                return true;
            }
            in_update = false;
        }
    }
    false
}

/// Czy system jest aktualny (dziennik Sklepu albo sonda menedżera pakietów).
pub fn system_updated() -> bool {
    if operations_log_text().is_some_and(|text| log_has_successful_update(&text)) {
        return true;
    }
    pending_updates() == Some(0)
}

fn operations_log_text() -> Option<String> {
    let path = store_log_path()?;
    std::fs::read_to_string(path).ok()
}

fn store_log_path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        return Some(
            PathBuf::from(dir)
                .join("luna")
                .join("store")
                .join("operations.log"),
        );
    }
    let home = std::env::var_os("HOME").filter(|v| !v.is_empty())?;
    Some(
        PathBuf::from(home)
            .join(".cache")
            .join("luna")
            .join("store")
            .join("operations.log"),
    )
}

/// Szybka sonda: liczba oczekujących aktualizacji (`None` = nie da się sprawdzić).
pub fn pending_updates() -> Option<usize> {
    if command_in_path("checkupdates") {
        if let Some((_, out)) = run_quick("checkupdates", &[], Duration::from_millis(900)) {
            return Some(nonempty_lines(&out));
        }
    }
    if command_in_path("pacman") {
        if let Some((_, out)) = run_quick("pacman", &["-Qu"], Duration::from_millis(900)) {
            return Some(nonempty_lines(&out));
        }
    }
    if command_in_path("apt-get") {
        if let Some((code, out)) =
            run_quick("apt-get", &["-s", "upgrade"], Duration::from_millis(900))
        {
            if code == 0 {
                if out.contains("0 upgraded") {
                    return Some(0);
                }
                let pending = out
                    .lines()
                    .filter(|line| line.trim_start().starts_with("Inst "))
                    .count();
                return Some(pending);
            }
        }
    }
    if command_in_path("dnf") {
        if let Some((code, out)) =
            run_quick("dnf", &["-q", "check-update"], Duration::from_millis(1200))
        {
            if code == 100 {
                return Some(nonempty_lines(&out));
            }
            if code == 0 {
                return Some(0);
            }
        }
    }
    None
}

fn nonempty_lines(text: &str) -> usize {
    text.lines().filter(|line| !line.trim().is_empty()).count()
}

/// Uruchamia polecenie z limitem czasu (bez zawieszania startu powitania).
fn run_quick(program: &str, args: &[&str], timeout: Duration) -> Option<(i32, String)> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("LC_ALL", "C")
        .spawn()
        .ok()?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait().ok()? {
            Some(status) => break status,
            None if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(12)),
        }
    };
    let mut out = String::new();
    if let Some(stdout) = child.stdout.take() {
        let _ = stdout.take(64 * 1024).read_to_string(&mut out);
    }
    Some((status.code().unwrap_or(-1), out))
}

/// Liczba dodatkowych aplikacji wykrytych w katalogach `.desktop`.
pub fn count_extra_apps() -> usize {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(data) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(data).join("applications"));
    } else if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }
    dirs.push(PathBuf::from("/usr/local/share/applications"));
    dirs.push(PathBuf::from("/usr/share/applications"));
    if let Some(values) = std::env::var_os("XDG_DATA_DIRS").filter(|v| !v.is_empty()) {
        for dir in std::env::split_paths(&values) {
            dirs.push(dir.join("applications"));
        }
    }
    count_extra_apps_in(&dirs)
}

pub fn count_extra_apps_in(dirs: &[PathBuf]) -> usize {
    let mut seen: HashSet<String> = HashSet::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if is_core_luna_app(stem) {
                continue;
            }
            if !seen.insert(stem.to_ascii_lowercase()) {
                continue;
            }
        }
    }
    seen.len()
}

fn is_core_luna_app(stem: &str) -> bool {
    let lower = stem.to_ascii_lowercase();
    lower.starts_with("eu.luna.")
        || lower.starts_with("luna-")
        || lower == "selene"
        || lower == "luna-showcase"
}

/// Czy wygląd systemu został zmieniony przez użytkownika.
pub fn appearance_customized() -> bool {
    let theme = libluna_core::ThemeSettings::load();
    if theme != libluna_core::ThemeSettings::default() {
        return true;
    }
    for name in [
        "theme.conf",
        "wallpaper.conf",
        "icons.conf",
        "font.conf",
        "accessibility.conf",
    ] {
        if let Some(path) = libluna_core::config::config_file(name) {
            if path.is_file() {
                return true;
            }
        }
    }
    false
}

/// Wykrywa możliwości bieżącego środowiska Luny.
pub fn detect_capabilities() -> Capabilities {
    let wayland = std::env::var("XDG_SESSION_TYPE")
        .map(|v| v.eq_ignore_ascii_case("wayland"))
        .unwrap_or(false)
        || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let session = crate::os_info::session_name();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "Luna".to_owned());
    let compositor = desktop.to_ascii_lowercase().contains("luna")
        || command_in_path("selene")
        || std::env::var_os("SELENE_BACKEND").is_some();
    let mut available_commands = Vec::new();
    let mut missing_commands = Vec::new();
    for command in ECOSYSTEM_COMMANDS {
        if command_in_path(command) {
            available_commands.push(*command);
        } else {
            missing_commands.push(*command);
        }
    }
    Capabilities {
        wayland,
        session,
        desktop,
        compositor,
        architecture: crate::os_info::architecture(),
        available_commands,
        missing_commands,
    }
}

/// Szuka polecenia w `PATH` (bez wywoływania powłoki).
pub fn command_in_path(command: &str) -> bool {
    if command.contains('/') {
        return Path::new(command).is_file();
    }
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| dir.join(command).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_detects_successful_package_update() {
        let log = "\
== Updating all sources… ==
$ pkexec pacman -Syu --noconfirm
:: Synchronizing package databases...
[exit 0]
";
        assert!(log_has_successful_update(log));
    }

    #[test]
    fn log_ignores_failed_or_unrelated_operations() {
        let failed = "\
== Updating all sources… ==
$ pkexec pacman -Syu --noconfirm
error: target not found
[exit 1]
";
        assert!(!log_has_successful_update(failed));
        let install = "\
$ pacman -S firefox --noconfirm
[exit 0]
";
        assert!(!log_has_successful_update(install));
    }

    #[test]
    fn step_state_uses_real_signals() {
        let state = verify_with(
            Some("== Updating… ==\n$ apt-get upgrade\n[exit 0]\n"),
            None,
            2,
            true,
            true,
        );
        assert!(state.update_done);
        assert!(state.apps_done);
        assert!(state.appearance_done);
        assert!(state.explore_done);
        assert_eq!(state.completed(), 4);

        let state = verify_with(None, Some(5), 0, false, false);
        assert!(!state.update_done);
        assert!(!state.apps_done);
        assert_eq!(state.completed(), 0);

        let state = verify_with(None, Some(0), 0, false, false);
        assert!(
            state.update_done,
            "brak oczekujących aktualizacji = aktualny system"
        );
    }

    #[test]
    fn core_luna_desktop_files_are_not_extra_apps() {
        let dir = std::env::temp_dir().join(format!("luna-welcome-apps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in [
            "eu.luna.Files.desktop",
            "eu.luna.Store.desktop",
            "luna-showcase.desktop",
        ] {
            std::fs::write(dir.join(name), "[Desktop Entry]\n").unwrap();
        }
        assert_eq!(count_extra_apps_in(std::slice::from_ref(&dir)), 0);
        std::fs::write(dir.join("firefox.desktop"), "[Desktop Entry]\n").unwrap();
        assert_eq!(count_extra_apps_in(std::slice::from_ref(&dir)), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn capabilities_include_architecture_and_commands() {
        let capabilities = detect_capabilities();
        assert!(!capabilities.architecture.is_empty());
        assert!(!capabilities.session.is_empty());
        assert_eq!(
            capabilities.available_commands.len() + capabilities.missing_commands.len(),
            ECOSYSTEM_COMMANDS.len()
        );
    }
}
