//! Odczyt metadanych paczki (nazwa, wersja, opis) bez zależności JSON.

use std::path::{Path, PathBuf};

use crate::extract;
use crate::format::Format;
use crate::util::name_from_filename;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageMeta {
    pub name: String,
    pub version: String,
    pub description: String,
    pub format: Format,
    pub source: PathBuf,
}

impl PackageMeta {
    pub fn id(&self) -> String {
        let version = if self.version.is_empty() {
            String::new()
        } else {
            format!("-{}", self.version)
        };
        format!("{}{version}", crate::util::sanitize_name(&self.name))
    }
}

/// Czyta metadane; przy braku/awarii metadanych zwraca wartości z nazwy pliku.
pub fn read(path: &Path, format: Format) -> PackageMeta {
    let fallback_name = name_from_filename(path);
    let parsed = match format {
        Format::Pag => read_pag(path),
        Format::Deb => read_deb(path),
        Format::Arch => read_arch(path),
        _ => None,
    };
    match parsed {
        Some((name, version, description)) => PackageMeta {
            name: if name.is_empty() { fallback_name } else { name },
            version,
            description,
            format,
            source: path.to_path_buf(),
        },
        None => PackageMeta {
            name: fallback_name,
            version: String::new(),
            description: String::new(),
            format,
            source: path.to_path_buf(),
        },
    }
}

fn read_pag(path: &Path) -> Option<(String, String, String)> {
    let json = extract::read_member(path, &["metadata.json", "./metadata.json"]).ok()?;
    let name = json_string(&json, "name").unwrap_or_default();
    let mut version = json_string(&json, "version").unwrap_or_default();
    if let Some(release) = json_number(&json, "release") {
        if !version.is_empty() {
            version.push('-');
        }
        version.push_str(&release);
    }
    let description = json_string(&json, "description").unwrap_or_default();
    Some((name, version, description))
}

fn read_deb(path: &Path) -> Option<(String, String, String)> {
    let control = extract::deb_control(path).ok()?;
    Some(parse_control(&control))
}

fn read_arch(path: &Path) -> Option<(String, String, String)> {
    let info = extract::read_member(path, &[".PKGINFO", "./.PKGINFO"]).ok()?;
    Some(parse_pkginfo(&info))
}

/// Pola `control` z `.deb` (`Klucz: wartość`).
pub(crate) fn parse_control(text: &str) -> (String, String, String) {
    let mut name = String::new();
    let mut version = String::new();
    let mut description = String::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "package" => name = value.to_owned(),
            "version" => version = value.to_owned(),
            "description" if description.is_empty() => {
                description = value.to_owned();
            }
            _ => {}
        }
    }
    (name, version, description)
}

/// Pola `.PKGINFO` z paczki Arch (`klucz = wartość`).
pub(crate) fn parse_pkginfo(text: &str) -> (String, String, String) {
    let mut name = String::new();
    let mut version = String::new();
    let mut description = String::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "pkgname" => name = value.to_owned(),
            "pkgver" => version = value.to_owned(),
            "pkgdesc" if description.is_empty() => description = value.to_owned(),
            _ => {}
        }
    }
    (name, version, description)
}

/// Wartość tekstowa z prostego JSON-a (z obsługą `\"`, `\\`, `\n`, `\uXXXX`).
pub(crate) fn json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let start = json.find(&needle)? + needle.len();
    let rest = json[start..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let mut chars = rest.strip_prefix('"')?.chars();
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{0008}'),
                'f' => out.push('\u{000c}'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(code)?);
                }
                other => out.push(other),
            },
            other => out.push(other),
        }
    }
    None
}

/// Wartość liczbowa (`"release": 7` albo `"release": "7"`).
pub(crate) fn json_number(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let start = json.find(&needle)? + needle.len();
    let rest = json[start..].trim_start().strip_prefix(':')?.trim_start();
    if let Some(rest) = rest.strip_prefix('"') {
        return rest.split('"').next().map(str::to_owned);
    }
    let digits: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    (!digits.is_empty()).then_some(digits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pag_json_metadata() {
        let json = r#"{
            "name": "luna",
            "version": "0.0.17",
            "release": 7,
            "description": "Powłoka \u2014 panel i launcher"
        }"#;
        assert_eq!(json_string(json, "name").as_deref(), Some("luna"));
        assert_eq!(json_string(json, "version").as_deref(), Some("0.0.17"));
        assert_eq!(json_number(json, "release").as_deref(), Some("7"));
        assert_eq!(
            json_string(json, "description").as_deref(),
            Some("Powłoka — panel i launcher")
        );
    }

    #[test]
    fn parses_deb_control() {
        let text = "Package: hello\nVersion: 1.2-3\nDescription: Test package\n long text\n";
        assert_eq!(
            parse_control(text),
            (
                "hello".to_owned(),
                "1.2-3".to_owned(),
                "Test package".to_owned()
            )
        );
    }

    #[test]
    fn parses_arch_pkginfo() {
        let text = "pkgname = hello\npkgver = 1.0-1\npkgdesc = Test\n";
        assert_eq!(
            parse_pkginfo(text),
            ("hello".to_owned(), "1.0-1".to_owned(), "Test".to_owned())
        );
    }

    #[test]
    fn id_contains_version() {
        let meta = PackageMeta {
            name: "Foo Bar".to_owned(),
            version: "1.0".to_owned(),
            description: String::new(),
            format: Format::Deb,
            source: PathBuf::from("/tmp/x.deb"),
        };
        assert_eq!(meta.id(), "Foo-Bar-1.0");
    }
}
