//! Printer data types, parsers and validation shared with `libluna-services`.
//!
//! This module is pure and side-effect free: it models CUPS state and parses
//! `lpstat` output. Running `lpstat`/`lpadmin` and submitting jobs live in
//! `libluna-services::printers`.

use std::collections::HashMap;

/// Longest printer name accepted by CUPS.
pub const MAX_NAME: usize = 127;

/// A single printer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printer {
    pub name: String,
    /// Status text from `lpstat -p` (e.g. `is idle.` or `disabled since …`).
    pub info: String,
    pub is_default: bool,
    /// Whether the printer accepts jobs (it is not `disabled`).
    pub enabled: bool,
    /// Device URI from `lpstat -v` (e.g. `socket://…`, `ipp://…`).
    pub uri: Option<String>,
}

/// Snapshot of printers for the panel/Settings.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub available: bool,
    pub printers: Vec<Printer>,
    pub default: Option<String>,
    pub error: Option<String>,
}

/// Builds a snapshot from `lpstat -p -d` and `lpstat -v` output (pure).
pub fn parse_snapshot(status: &str, uris: &str) -> Snapshot {
    let uris = parse_uris(uris);
    let (printers, default) = printers_from(status, &uris);
    Snapshot {
        available: true,
        printers,
        default,
        error: None,
    }
}

/// Builds printers from `lpstat` output (pure logic, testable without CUPS).
fn printers_from(status: &str, uris: &HashMap<String, String>) -> (Vec<Printer>, Option<String>) {
    let default = parse_default(status);
    let mut printers: Vec<Printer> = parse_status(status)
        .into_iter()
        .map(|(name, enabled, info)| {
            let is_default = default.as_deref() == Some(name.as_str());
            Printer {
                uri: uris.get(&name).cloned(),
                is_default,
                enabled,
                info,
                name,
            }
        })
        .collect();
    sort_printers(&mut printers);
    (printers, default)
}

/// Parses `lpstat -p` → `(name, enabled, status text)`.
fn parse_status(output: &str) -> Vec<(String, bool, String)> {
    let mut printers = Vec::new();
    for line in output.lines() {
        let Some(rest) = line.strip_prefix("printer ") else {
            continue;
        };
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let name = &rest[..end];
        if name.is_empty() {
            continue;
        }
        let info = rest[end..].trim().to_owned();
        let enabled = !rest.contains("disabled");
        printers.push((name.to_owned(), enabled, info));
    }
    printers
}

/// Parses "system default destination: <name>".
fn parse_default(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        line.strip_prefix("system default destination:")
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
    })
}

/// Parses `lpstat -v` → map name → URI.
fn parse_uris(output: &str) -> HashMap<String, String> {
    let mut uris = HashMap::new();
    for line in output.lines() {
        let Some(rest) = line.strip_prefix("device for ") else {
            continue;
        };
        let Some(colon) = rest.find(':') else {
            continue;
        };
        let name = rest[..colon].trim();
        let uri = rest[colon + 1..].trim();
        if !name.is_empty() && !uri.is_empty() {
            uris.insert(name.to_owned(), uri.to_owned());
        }
    }
    uris
}

/// Default printer first, the rest alphabetically (case-insensitive).
fn sort_printers(printers: &mut [Printer]) {
    printers.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

/// Printer name: `[A-Za-z0-9_.-]`, 1..=127 characters.
pub fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > MAX_NAME {
        return Err("Nazwa drukarki musi mieć od 1 do 127 znaków".to_owned());
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
    {
        return Err("Nazwa drukarki może zawierać tylko litery, cyfry, _, . i -".to_owned());
    }
    Ok(())
}

/// Device URI: non-empty, no whitespace, does not start with `-`.
pub fn validate_uri(uri: &str) -> Result<(), String> {
    if uri.is_empty() {
        return Err("URI urządzenia nie może być puste".to_owned());
    }
    if uri.starts_with('-') {
        return Err("URI nie może zaczynać się od -".to_owned());
    }
    if uri.chars().any(char::is_whitespace) {
        return Err("URI nie może zawierać białych znaków".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = r#"printer Office_HP is idle.  enabled since Thu 02 Jan 2025 12:00:00 PM
printer Old_Laser disabled since Mon 30 Dec 2024 09:00:00 AM -
printer Kitchen now printing Kitchen-123.  enabled since Thu 02 Jan 2025 12:05:00 PM
system default destination: Office_HP
"#;

    #[test]
    fn parses_status_and_default() {
        let printers = parse_status(STATUS);
        assert_eq!(printers.len(), 3);
        assert_eq!(printers[0].0, "Office_HP");
        assert!(printers[0].1);
        assert_eq!(
            printers[0].2,
            "is idle.  enabled since Thu 02 Jan 2025 12:00:00 PM"
        );
        assert_eq!(printers[1].0, "Old_Laser");
        assert!(!printers[1].1);
        assert_eq!(printers[2].0, "Kitchen");
        assert!(printers[2].1);
        assert_eq!(parse_default(STATUS).as_deref(), Some("Office_HP"));
    }

    #[test]
    fn parses_device_uris() {
        let uris = parse_uris(
            "device for Office_HP: socket://192.168.1.50\ndevice for Kitchen: ipps://kitchen.local/ipp/print\n",
        );
        assert_eq!(
            uris.get("Office_HP").map(String::as_str),
            Some("socket://192.168.1.50")
        );
        assert_eq!(
            uris.get("Kitchen").map(String::as_str),
            Some("ipps://kitchen.local/ipp/print")
        );
        assert!(!uris.contains_key("Old_Laser"));
    }

    #[test]
    fn merges_uris_and_flags_default() {
        let uris = parse_uris("device for Office_HP: socket://1.2.3.4\n");
        let (printers, default) = printers_from(STATUS, &uris);
        assert_eq!(default.as_deref(), Some("Office_HP"));
        assert_eq!(printers.len(), 3);
        // Domyślna drukarka jest pierwsza.
        assert_eq!(printers[0].name, "Office_HP");
        let office = printers.iter().find(|p| p.name == "Office_HP").unwrap();
        assert!(office.is_default);
        assert_eq!(office.uri.as_deref(), Some("socket://1.2.3.4"));
        let old = printers.iter().find(|p| p.name == "Old_Laser").unwrap();
        assert!(old.uri.is_none());
        assert!(!old.enabled);
    }

    #[test]
    fn validates_names() {
        for name in [
            "office",
            "Office_HP",
            "x.y-z",
            "-x",
            "a".repeat(127).as_str(),
        ] {
            assert!(validate_name(name).is_ok(), "{name}");
        }
        for name in ["", "a b", "a:b", "a@b", "a".repeat(128).as_str()] {
            assert!(validate_name(name).is_err(), "{name}");
        }
    }

    #[test]
    fn validates_uris() {
        for uri in ["socket://1.2.3.4", "ipp://host/ipp", "everywhere"] {
            assert!(validate_uri(uri).is_ok(), "{uri}");
        }
        for uri in ["", "-socket://x", "ipp://a b"] {
            assert!(validate_uri(uri).is_err(), "{uri}");
        }
    }
}
