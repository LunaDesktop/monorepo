//! Ścieżki systemowe ↔ URI `file://` dla portalu `FileChooser`.
//!
//! `xdg-desktop-portal` przekazuje i oczekuje URI zgodnych z RFC 8089, więc
//! bajty spoza zbioru bezpiecznych (spacje, znaki narodowe, `#`, `?`…) muszą
//! zostać zakodowane procentowo. Nazwy plików w Linuksie nie muszą być UTF-8,
//! dlatego kodujemy surowe bajty `OsStr`, a nie `str`.

use std::os::unix::ffi::OsStrExt;
use std::path::Path;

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
    fn encodes_sub_delimiters() {
        assert_eq!(
            path_to_uri(&PathBuf::from("/a/-_.~!*'()")),
            "file:///a/-_.~%21%2A%27%28%29"
        );
    }
}
