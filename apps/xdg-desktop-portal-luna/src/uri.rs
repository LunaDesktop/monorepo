//! Ścieżki systemowe ↔ URI `file://` dla portalu `FileChooser`.
//!
//! `xdg-desktop-portal` przekazuje i oczekuje URI zgodnych z RFC 8089, więc
//! bajty spoza zbioru bezpiecznych (spacje, znaki narodowe, `#`, `?`…) muszą
//! zostać zakodowane procentowo. Nazwy plików w Linuksie nie muszą być UTF-8,
//! dlatego kodujemy surowe bajty `OsStr`, a nie `str`.

use std::os::unix::ffi::OsStrExt;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

/// Zamienia ścieżkę absolutną na URI `file://`.
pub fn path_to_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        match byte {
            b'/' => uri.push('/'),
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                uri.push(byte as char);
            }
            _ => {
                use std::fmt::Write as _;
                let _ = write!(uri, "%{byte:02X}");
            }
        }
    }
    uri
}

/// Zamienia URI `file://` na ścieżkę lokalną (z dekodowaniem procentowym).
pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = percent_decode(rest.as_bytes())?;
    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

fn percent_decode(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        if input[index] == b'%' {
            if index + 2 >= input.len() {
                return None;
            }
            let high = (input[index + 1] as char).to_digit(16)?;
            let low = (input[index + 2] as char).to_digit(16)?;
            out.push((high * 16 + low) as u8);
            index += 3;
        } else {
            out.push(input[index]);
            index += 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn plain_absolute_path() {
        assert_eq!(
            path_to_uri(&PathBuf::from("/home/luna/plik.txt")),
            "file:///home/luna/plik.txt"
        );
    }

    #[test]
    fn encodes_spaces_and_national_characters() {
        assert_eq!(
            path_to_uri(&PathBuf::from("/tmp/zażółć gęślą.txt")),
            "file:///tmp/za%C5%BC%C3%B3%C5%82%C4%87%20g%C4%99%C5%9Bl%C4%85.txt"
        );
    }

    #[test]
    fn encodes_uri_reserved_characters() {
        assert_eq!(
            path_to_uri(&PathBuf::from("/tmp/a#b?c&d")),
            "file:///tmp/a%23b%3Fc%26d"
        );
    }

    #[test]
    fn uri_to_path_decodes_percent_encoding() {
        assert_eq!(
            uri_to_path("file:///tmp/za%C5%BC%C3%B3%C5%82%C4%87%20g%C4%99%C5%9Bl%C4%85.txt"),
            Some(PathBuf::from("/tmp/zażółć gęślą.txt"))
        );
        assert_eq!(
            uri_to_path("file://localhost/a%23b%3Fc"),
            Some(PathBuf::from("/a#b?c"))
        );
        assert!(uri_to_path("https://example.com/a").is_none());
        assert!(uri_to_path("file:///bad%2").is_none());
    }

    #[test]
    fn encodes_sub_delimiters() {
        assert_eq!(
            path_to_uri(&PathBuf::from("/a/-_.~!*'()")),
            "file:///a/-_.~%21%2A%27%28%29"
        );
    }
}
