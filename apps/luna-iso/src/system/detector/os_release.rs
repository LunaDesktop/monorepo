//! Parser `/etc/os-release`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::Result;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsRelease {
    pub name: String,
    pub version: String,
    pub version_id: String,
    pub id: String,
    pub id_like: Vec<String>,
    pub pretty_name: String,
    pub codename: Option<String>,
    pub home_url: Option<String>,
    pub logo: Option<String>,
}

impl OsRelease {
    /// Nazwa do wyświetlenia; zawsze niepusta.
    pub fn display_name(&self) -> String {
        if !self.pretty_name.is_empty() {
            self.pretty_name.clone()
        } else if !self.name.is_empty() {
            self.name.clone()
        } else if !self.id.is_empty() {
            self.id.clone()
        } else {
            "Unknown Linux".into()
        }
    }
}

/// Parsuje zawartość os-release zgodnie z regułami systemd (KEY=VALUE,
/// cudzysłowy, komentarze).
pub fn parse_os_release(content: &str) -> OsRelease {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if !key
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            continue;
        }
        map.insert(key.to_owned(), unquote(value.trim()));
    }
    let get = |key: &str| map.get(key).cloned().unwrap_or_default();
    OsRelease {
        name: get("NAME"),
        version: get("VERSION"),
        version_id: get("VERSION_ID"),
        id: get("ID"),
        id_like: get("ID_LIKE")
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
        pretty_name: get("PRETTY_NAME"),
        codename: map
            .get("VERSION_CODENAME")
            .cloned()
            .filter(|v| !v.is_empty()),
        home_url: map.get("HOME_URL").cloned().filter(|v| !v.is_empty()),
        logo: map.get("LOGO").cloned().filter(|v| !v.is_empty()),
    }
}

fn unquote(value: &str) -> String {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    if first != '"' && first != '\'' {
        // Niecytowana wartość: komentarz po whitespace nie jest częścią wartości.
        return value
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned();
    }
    let mut out = String::new();
    let mut escaped = false;
    for ch in chars {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if first == '"' => escaped = true,
            c if c == first => break,
            c => out.push(c),
        }
    }
    out
}

pub fn read_os_release(root: &Path) -> Result<OsRelease> {
    let candidates = [root.join("etc/os-release"), root.join("usr/lib/os-release")];
    for path in candidates {
        if let Ok(content) = std::fs::read_to_string(&path) {
            let parsed = parse_os_release(&content);
            if !parsed.name.is_empty() || !parsed.id.is_empty() {
                return Ok(parsed);
            }
        }
    }
    Ok(OsRelease::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_paganos_release() {
        let content = r#"
NAME="PaganOS Luna"
VERSION="0.6.0 Rolling 2026.11.20"
VERSION_ID="0.6.0.20261120"
ID=pagan
ID_LIKE="arch linux"
PRETTY_NAME="PaganOS Luna 0.6.0 Rolling 2026.11.20"
VERSION_CODENAME=rolling
HOME_URL="https://paganlinux.eu"
# komentarz
"#;
        let os = parse_os_release(content);
        assert_eq!(os.id, "pagan");
        assert_eq!(os.name, "PaganOS Luna");
        assert_eq!(os.id_like, vec!["arch", "linux"]);
        assert_eq!(os.codename.as_deref(), Some("rolling"));
        assert_eq!(os.version_id, "0.6.0.20261120");
    }

    #[test]
    fn handles_escapes_and_single_quotes() {
        let os = parse_os_release("NAME='Test \\'OS\\''\nID=test\n");
        assert_eq!(os.id, "test");
        let os2 = parse_os_release("PRETTY_NAME=\"A \\\"quoted\\\" OS\"\nID=x\n");
        assert_eq!(os2.pretty_name, "A \"quoted\" OS");
    }
}
