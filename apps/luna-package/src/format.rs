//! Rozpoznawanie formatu paczki po nazwie i pierwszych bajtach.

use std::fs;
use std::io::Read;
use std::path::Path;

/// Obsługiwane formaty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Samodzielny obraz AppImage (ELF z magicznym `AI\x01`/`AI\x02`).
    AppImage,
    /// Archiwum Debiana (`ar` z `data.tar.*`).
    Deb,
    /// Paczka RPM (magic `\xed\xab\xee\xdb`).
    Rpm,
    /// Paczka Arch (`*.pkg.tar.*`).
    Arch,
    /// PaganOS (`*.pag`: tar.xz z `metadata.json` + `data.tar.*`).
    Pag,
    /// Windows PE (`.exe`) — uruchamiany przez Wine.
    Exe,
    /// Instalator Windows (`.msi`) — uruchamiany przez Wine.
    Msi,
    /// Zwykłe archiwum tar (przydatne do testów i „portable” zestawów).
    Tarball,
    /// Nieznany format.
    Unknown,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::AppImage => "AppImage",
            Format::Deb => "deb",
            Format::Rpm => "rpm",
            Format::Arch => "Arch",
            Format::Pag => "pag",
            Format::Exe => "exe",
            Format::Msi => "msi",
            Format::Tarball => "tar",
            Format::Unknown => "nieznany",
        }
    }

    pub fn is_supported(self) -> bool {
        self != Format::Unknown
    }

    /// Format na podstawie nazwy pliku i nagłówka.
    pub fn detect(path: &Path) -> Format {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut head = [0u8; 16];
        let read = fs::File::open(path)
            .and_then(|mut file| file.read(&mut head))
            .unwrap_or(0);
        Self::detect_from(&name, &head[..read])
    }

    /// Czysta funkcja wykrywania (testowalna bez systemu plików).
    pub fn detect_from(name: &str, head: &[u8]) -> Format {
        let lower = name.to_ascii_lowercase();

        // AppImage: ELF + znacznik typu `AI\x01`/`AI\x02` na offsecie 8.
        if head.len() >= 11
            && &head[0..4] == b"\x7fELF"
            && (&head[8..11] == b"AI\x01" || &head[8..11] == b"AI\x02")
        {
            return Format::AppImage;
        }
        if lower.ends_with(".appimage") {
            return Format::AppImage;
        }

        // Windows PE / instalator MSI (Wine).
        if head.starts_with(b"MZ") || lower.ends_with(".exe") {
            return Format::Exe;
        }
        if lower.ends_with(".msi") {
            return Format::Msi;
        }

        if head.len() >= 4 && head[0..4] == [0xed, 0xab, 0xee, 0xdb] {
            return Format::Rpm;
        }
        if head.len() >= 8 && &head[0..8] == b"!<arch>\n" && lower.ends_with(".deb") {
            return Format::Deb;
        }
        if lower.ends_with(".deb") {
            return Format::Deb;
        }
        if lower.ends_with(".pag") {
            return Format::Pag;
        }
        if lower.contains(".pkg.tar") {
            return Format::Arch;
        }
        if lower.ends_with(".tar")
            || lower.ends_with(".tar.gz")
            || lower.ends_with(".tgz")
            || lower.ends_with(".tar.xz")
            || lower.ends_with(".txz")
            || lower.ends_with(".tar.bz2")
            || lower.ends_with(".tbz2")
            || lower.ends_with(".tar.zst")
            || lower.ends_with(".tzst")
        {
            return Format::Tarball;
        }

        Format::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elf_with_marker(marker: &[u8]) -> Vec<u8> {
        let mut head = vec![0u8; 16];
        head[0..4].copy_from_slice(b"\x7fELF");
        head[8..8 + marker.len()].copy_from_slice(marker);
        head
    }

    #[test]
    fn detects_appimage_by_magic() {
        let head = elf_with_marker(b"AI\x02");
        assert_eq!(Format::detect_from("program.bin", &head), Format::AppImage);
    }

    #[test]
    fn detects_deb_by_ar_magic_and_extension() {
        assert_eq!(
            Format::detect_from("hello.deb", b"!<arch>\nrest"),
            Format::Deb
        );
        // Samo `ar` bez `.deb` to nie paczka Debiana.
        assert_eq!(
            Format::detect_from("libfoo.a", b"!<arch>\nrest"),
            Format::Unknown
        );
    }

    #[test]
    fn detects_rpm_magic() {
        assert_eq!(
            Format::detect_from("x.rpm", &[0xed, 0xab, 0xee, 0xdb]),
            Format::Rpm
        );
    }

    #[test]
    fn detects_arch_and_pag_by_name() {
        assert_eq!(Format::detect_from("luna.pkg.tar.zst", b""), Format::Arch);
        assert_eq!(Format::detect_from("luna-1.0-1.pag", b""), Format::Pag);
        assert_eq!(Format::detect_from("data.tar.xz", b""), Format::Tarball);
        assert_eq!(Format::detect_from("unknown.bin", b""), Format::Unknown);
    }

    #[test]
    fn detects_windows_executables_and_msi() {
        assert_eq!(Format::detect_from("setup.exe", b"MZ\x90\x00"), Format::Exe);
        assert_eq!(Format::detect_from("app.exe", b""), Format::Exe);
        assert_eq!(
            Format::detect_from("program.bin", b"MZ\x90\x00"),
            Format::Exe
        );
        assert_eq!(Format::detect_from("setup.msi", b""), Format::Msi);
    }
}
