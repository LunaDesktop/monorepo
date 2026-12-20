//! Archiwa: rozpoznawanie formatu, budowa poleceń i uruchamianie narzędzi systemowych.
//!
//! Świadomie korzystamy z `bsdtar`/`tar`/`zip`/`7z`/`unrar` zamiast wciągać do
//! aplikacji kilka ciężkich bibliotek: libarchive obsługuje ZIP, TAR (gz/xz/bz2),
//! 7z i RAR, a tworzenie archiwów robią natywne narzędzia. Gdy któregoś brakuje,
//! wybieramy dostępny zamiennik (`bsdtar` też **pisze** ZIP i tar.gz/xz/bz2),
//! więc brak pakietu `zip` nie blokuje pakowania plików.

use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use libluna_i18n::LunaI18n;

/// Format archiwum rozpoznawany po nazwie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Zip,
    Tar,
    TarGz,
    TarXz,
    TarBz2,
    SevenZ,
    Rar,
}

impl Format {
    /// Rozszerzenie używane przy tworzeniu archiwum (bez kropki).
    pub fn extension(self) -> &'static str {
        match self {
            Format::Zip => "zip",
            Format::Tar => "tar",
            Format::TarGz => "tar.gz",
            Format::TarXz => "tar.xz",
            Format::TarBz2 => "tar.bz2",
            Format::SevenZ => "7z",
            Format::Rar => "rar",
        }
    }
}

/// Czy plik wygląda na archiwum obsługiwanego formatu.
pub fn is_archive(path: &Path) -> bool {
    format_of(path).is_some()
}

/// Format archiwum na podstawie nazwy (małe/duże litery bez znaczenia).
pub fn format_of(path: &Path) -> Option<Format> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    // Kolejność ma znaczenie: `.tar.gz` przed `.gz`.
    let suffixes: [(&str, Format); 7] = [
        (".tar.gz", Format::TarGz),
        (".tgz", Format::TarGz),
        (".tar.xz", Format::TarXz),
        (".txz", Format::TarXz),
        (".tar.bz2", Format::TarBz2),
        (".tbz2", Format::TarBz2),
        (".zip", Format::Zip),
    ];
    for (suffix, format) in suffixes {
        if name.ends_with(suffix) {
            return Some(format);
        }
    }
    if name.ends_with(".tar") {
        return Some(Format::Tar);
    }
    if name.ends_with(".7z") {
        return Some(Format::SevenZ);
    }
    if name.ends_with(".rar") {
        return Some(Format::Rar);
    }
    None
}

/// Nazwa archiwum bez rozszerzenia (`projekt.tar.gz` → `projekt`).
pub fn archive_stem(path: &Path) -> String {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return String::new();
    };
    let lower = name.to_ascii_lowercase();
    for suffix in [
        ".tar.gz", ".tar.xz", ".tar.bz2", ".tgz", ".txz", ".tbz2", ".zip", ".tar", ".7z", ".rar",
    ] {
        if lower.ends_with(suffix) {
            return name[..name.len() - suffix.len()].to_owned();
        }
    }
    name
}

/// Polecenie do uruchomienia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub program: String,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
}

impl Plan {
    fn new(program: impl Into<String>, args: Vec<OsString>) -> Self {
        Self {
            program: program.into(),
            args,
            cwd: None,
        }
    }
}

/// Buduje polecenie pakowania `items` do `dest` (format z rozszerzenia `dest`).
pub fn compress_plan(items: &[PathBuf], dest: &Path) -> io::Result<Plan> {
    let i18n = crate::i18n::new("en");
    compress_plan_with_i18n(items, dest, &i18n)
}

/// Buduje polecenie pakowania z komunikatami w instancji i18n aplikacji.
pub fn compress_plan_with_i18n(
    items: &[PathBuf],
    dest: &Path,
    i18n: &LunaI18n,
) -> io::Result<Plan> {
    let Some(format) = format_of(dest) else {
        return Err(invalid(i18n.tr("Unsupported archive format")));
    };
    if items.is_empty() {
        return Err(invalid(i18n.tr("Nothing selected")));
    }
    let parent = items[0]
        .parent()
        .ok_or_else(|| invalid(i18n.tr("Invalid path")))?
        .to_path_buf();
    if items.iter().any(|p| p.parent() != Some(parent.as_path())) {
        return Err(invalid(i18n.tr("Selected items must share one folder")));
    }
    // `zip`/`tar`/`7z` zapisują ścieżki względne — podajemy same nazwy, a katalog
    // roboczy ustawiamy na wspólny rodzic. Dzięki temu archiwum nie zawiera
    // `/home/u/...`, tylko wybrane pliki.
    let names: Vec<OsString> = items
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_os_string()))
        .collect();
    if names.len() != items.len() {
        return Err(invalid(i18n.tr("Invalid path")));
    }
    let dest_name = if dest.parent() == Some(parent.as_path()) {
        dest.file_name()
            .map(|n| n.to_os_string())
            .ok_or_else(|| invalid(i18n.tr("Invalid path")))?
    } else {
        dest.as_os_str().to_os_string()
    };

    let mut plan = match format {
        Format::Zip => zip_plan(dest_name, &names, i18n)?,
        Format::SevenZ => {
            if !on_path("7z") {
                return Err(missing_tool("7z", i18n));
            }
            let mut args = vec![
                OsString::from("a"),
                OsString::from("-t7z"),
                OsString::from("-bd"),
                OsString::from("-y"),
                dest_name,
                OsString::from("--"),
            ];
            args.extend(names);
            Plan::new("7z", args)
        }
        Format::Tar | Format::TarGz | Format::TarXz | Format::TarBz2 => {
            if on_path("tar") {
                let flag = match format {
                    Format::Tar => "-cf",
                    Format::TarGz => "-czf",
                    Format::TarXz => "-cJf",
                    Format::TarBz2 => "-cjf",
                    _ => unreachable!(),
                };
                let mut args = vec![OsString::from(flag), dest_name, OsString::from("--")];
                args.extend(names);
                Plan::new("tar", args)
            } else if on_path("bsdtar") {
                // `-a` dobiera format i kompresję z rozszerzenia (`x.tar.xz` → xz).
                let mut args = vec![
                    OsString::from("-a"),
                    OsString::from("-cf"),
                    dest_name,
                    OsString::from("--"),
                ];
                args.extend(names);
                Plan::new("bsdtar", args)
            } else {
                return Err(missing_tool("tar / bsdtar", i18n));
            }
        }
        // RAR tworzymy tylko przez własnościowe `rar`; nasze archiwa tworzymy
        // w formatach otwartych — RAR obsługujemy wyłącznie do wypakowania.
        Format::Rar => return Err(invalid(i18n.tr("Unsupported archive format"))),
    };
    plan.cwd = Some(parent);
    Ok(plan)
}

/// Buduje polecenie pakowania ZIP dostępnym narzędziem.
///
/// Kolejność: `zip` (natywne, `-y` zachowuje symlinki) → `bsdtar` (libarchive
/// pisze ZIP, a `-a` wybiera format z rozszerzenia) → `7z` (p7zip). Dzięki temu
/// brak pakietu `zip` w systemie nie blokuje tworzenia archiwów.
fn zip_plan(dest: OsString, names: &[OsString], i18n: &LunaI18n) -> io::Result<Plan> {
    if on_path("zip") {
        let mut args = vec![
            OsString::from("-r"),
            OsString::from("-y"), // symlinki bez podążania
            OsString::from("-q"),
            dest,
        ];
        args.extend_from_slice(names);
        return Ok(Plan::new("zip", args));
    }
    if on_path("bsdtar") {
        let mut args = vec![
            OsString::from("-a"),
            OsString::from("-cf"),
            dest,
            OsString::from("--"),
        ];
        args.extend_from_slice(names);
        return Ok(Plan::new("bsdtar", args));
    }
    if on_path("7z") {
        let mut args = vec![
            OsString::from("a"),
            OsString::from("-tzip"),
            OsString::from("-bd"),
            OsString::from("-y"),
            dest,
            OsString::from("--"),
        ];
        args.extend_from_slice(names);
        return Ok(Plan::new("7z", args));
    }
    Err(missing_tool("zip / bsdtar / 7z", i18n))
}

fn missing_tool(tools: &str, i18n: &LunaI18n) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        format!("{}: {tools}", i18n.tr("Archive tool not found")),
    )
}

/// Buduje polecenie wypakowania `archive` do katalogu `dest`.
pub fn extract_plan(archive: &Path, dest: &Path) -> io::Result<Plan> {
    let i18n = crate::i18n::new("en");
    extract_plan_with_i18n(archive, dest, &i18n)
}

/// Buduje polecenie wypakowania z komunikatami w instancji i18n aplikacji.
pub fn extract_plan_with_i18n(archive: &Path, dest: &Path, i18n: &LunaI18n) -> io::Result<Plan> {
    let Some(format) = format_of(archive) else {
        return Err(invalid(i18n.tr("Unsupported archive format")));
    };
    let mut plan = if on_path("bsdtar") {
        // libarchive: ZIP, TAR (gz/xz/bz2), 7z, RAR — jedna ścieżka dla wszystkiego.
        Plan::new(
            "bsdtar",
            vec![
                OsString::from("-xf"),
                archive.as_os_str().to_os_string(),
                OsString::from("-C"),
                dest.as_os_str().to_os_string(),
            ],
        )
    } else {
        match format {
            Format::Zip => Plan::new(
                "unzip",
                vec![
                    OsString::from("-q"),
                    OsString::from("-o"),
                    archive.as_os_str().to_os_string(),
                    OsString::from("-d"),
                    dest.as_os_str().to_os_string(),
                ],
            ),
            Format::SevenZ => Plan::new(
                "7z",
                vec![
                    OsString::from("x"),
                    OsString::from("-y"),
                    OsString::from("-bd"),
                    OsString::from(format!("-o{}", dest.display())),
                    archive.as_os_str().to_os_string(),
                ],
            ),
            Format::Rar => Plan::new(
                "unrar",
                vec![
                    OsString::from("x"),
                    OsString::from("-o+"),
                    archive.as_os_str().to_os_string(),
                    dest.as_os_str().to_os_string(),
                ],
            ),
            Format::Tar | Format::TarGz | Format::TarXz | Format::TarBz2 => Plan::new(
                "tar",
                vec![
                    OsString::from("-xf"),
                    archive.as_os_str().to_os_string(),
                    OsString::from("-C"),
                    dest.as_os_str().to_os_string(),
                ],
            ),
        }
    };
    // `unrar`/`7z` przyjmują katalog docelowy jako argument; tar/bsdtar przez `-C`.
    plan.cwd = None;
    Ok(plan)
}

/// Pakuje `items` do `dest`. Blokuje wątek operacji; `cancel` zatrzymuje proces.
pub fn compress(items: &[PathBuf], dest: &Path, cancel: &AtomicBool) -> io::Result<()> {
    let i18n = crate::i18n::new("en");
    compress_with_i18n(items, dest, cancel, &i18n)
}

/// Pakuje `items` do `dest` z komunikatami w instancji i18n aplikacji.
pub fn compress_with_i18n(
    items: &[PathBuf],
    dest: &Path,
    cancel: &AtomicBool,
    i18n: &LunaI18n,
) -> io::Result<()> {
    let plan = compress_plan_with_i18n(items, dest, i18n)?;
    run(&plan, cancel, i18n)
}

/// Wypakowuje `archive` do `dest` (katalog tworzony, jeśli nie istnieje).
pub fn extract(archive: &Path, dest: &Path, cancel: &AtomicBool) -> io::Result<()> {
    let i18n = crate::i18n::new("en");
    extract_with_i18n(archive, dest, cancel, &i18n)
}

/// Wypakowuje `archive` do `dest` z komunikatami w instancji i18n aplikacji.
pub fn extract_with_i18n(
    archive: &Path,
    dest: &Path,
    cancel: &AtomicBool,
    i18n: &LunaI18n,
) -> io::Result<()> {
    validate_archive_with_i18n(archive, i18n)?;
    std::fs::create_dir_all(dest)?;
    let plan = extract_plan_with_i18n(archive, dest, i18n)?;
    run(&plan, cancel, i18n)
}

/// Sprawdza wpisy archiwum przed rozpakowaniem.
///
/// Wymaga `bsdtar` (libarchive), bo lista verbose daje typ wpisu, nazwę i cel
/// dowiązania. Odrzucamy ścieżki absolutne, `..`, urządzenia/FIFO, dowiązania
/// poza drzewem oraz wpisy zagnieżdżone pod dowiązaniem (klasyczny escape).
fn validate_archive_with_i18n(archive: &Path, i18n: &LunaI18n) -> io::Result<()> {
    if !on_path("bsdtar") {
        return Err(invalid(
            i18n.tr("Safe archive extraction requires bsdtar (libarchive)"),
        ));
    }
    let output = Command::new("bsdtar")
        .arg("-tvf")
        .arg(archive)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            i18n.tr("Cannot list archive entries").to_owned(),
        ));
    }
    let listing = String::from_utf8_lossy(&output.stdout);
    let mut symlinks: Vec<String> = Vec::new();
    for line in listing.lines() {
        let Some((kind, rest)) = split_verbose_entry(line) else {
            return Err(invalid(i18n.tr("Unrecognized archive entry")));
        };
        let (name, link) = match rest.rsplit_once(" -> ") {
            Some((name, target)) => (name.trim(), Some(target.trim())),
            None => (rest.trim(), None),
        };
        if !safe_entry_name(name) {
            return Err(invalid(i18n.tr("Archive entry escapes the destination")));
        }
        let normalized = name.replace('\\', "/");
        if symlinks
            .iter()
            .any(|prefix| normalized == *prefix || normalized.starts_with(&format!("{prefix}/")))
        {
            return Err(invalid(i18n.tr("Archive entry is nested under a symlink")));
        }
        match kind {
            'l' | 'h' => {
                let Some(target) = link else {
                    return Err(invalid(i18n.tr("Archive link has no target")));
                };
                if !safe_entry_name(target) {
                    return Err(invalid(i18n.tr("Archive link escapes the destination")));
                }
                let resolved = if kind == 'h' {
                    normalize_relative(Path::new(target))
                } else {
                    let parent = Path::new(&normalized)
                        .parent()
                        .unwrap_or_else(|| Path::new(""));
                    normalize_relative(&parent.join(target))
                };
                if resolved.is_none() {
                    return Err(invalid(i18n.tr("Archive link escapes the destination")));
                }
                if kind == 'l' {
                    symlinks.push(normalized);
                }
            }
            'b' | 'c' | 'p' | 's' => {
                return Err(invalid(i18n.tr("Archive contains a special file")));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Pierwszy znak typu i resztę linii `bsdtar -tvf` (bez 8 pól metadanych).
fn split_verbose_entry(line: &str) -> Option<(char, &str)> {
    let kind = line.chars().next()?;
    let mut index = 0;
    let bytes = line.as_bytes();
    let mut fields = 0;
    while fields < 8 {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        while index < bytes.len() && !bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        fields += 1;
    }
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    (index < bytes.len()).then_some((kind, &line[index..]))
}

fn safe_entry_name(name: &str) -> bool {
    if name.is_empty() || name.contains('\0') {
        return false;
    }
    let normalized = name.replace('\\', "/");
    !normalized.starts_with('/') && !normalized.split('/').any(|component| component == "..")
}

fn normalize_relative(path: &Path) -> Option<PathBuf> {
    use std::path::Component;

    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => return None,
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            Component::Normal(part) => out.push(part),
        }
    }
    Some(out)
}

/// Wolna nazwa w `dir`: `base.zip`, `base (2).zip`, …
pub fn unique_path(dir: &Path, base: &str, extension: &str) -> PathBuf {
    for n in 1.. {
        let name = if n == 1 {
            format!("{base}.{extension}")
        } else {
            format!("{base} ({n}).{extension}")
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!()
}

fn run(plan: &Plan, cancel: &AtomicBool, i18n: &LunaI18n) -> io::Result<()> {
    let mut cmd = Command::new(&plan.program);
    cmd.args(&plan.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if let Some(cwd) = &plan.cwd {
        cmd.current_dir(cwd);
    }
    let mut child = cmd.spawn().map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("{}: {}", i18n.tr("Archive tool not found"), plan.program),
        )
    })?;
    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                i18n.tr("Cancelled").to_owned(),
            ));
        }
        match child.try_wait()? {
            Some(status) => {
                let mut stderr = String::new();
                if let Some(mut pipe) = child.stderr.take() {
                    let _ = pipe.read_to_string(&mut stderr);
                }
                if status.success() {
                    return Ok(());
                }
                let message = stderr.trim();
                return Err(io::Error::other(if message.is_empty() {
                    format!("{}: {status}", plan.program)
                } else {
                    message.to_owned()
                }));
            }
            None => std::thread::sleep(Duration::from_millis(60)),
        }
    }
}

/// Czy program jest w `PATH` (żeby wybrać `bsdtar` zamiast `unzip`/`tar`).
fn on_path(program: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| {
        let candidate = dir.join(program);
        candidate.is_file()
    })
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("luna-files-archive-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn zip_roundtrip_with_real_tool() {
        // Rozpakowanie zawsze wymaga `bsdtar` (bezpieczna walidacja wpisów).
        if !on_path("bsdtar") {
            return; // środowisko bez narzędzi — reszta testów pokrywa plany
        }
        let dir = temp_dir("zip-roundtrip");
        let src = dir.join("hello.txt");
        std::fs::write(&src, b"luna").unwrap();
        let dest = dir.join("pack.zip");
        let cancel = AtomicBool::new(false);
        compress(std::slice::from_ref(&src), &dest, &cancel).unwrap();
        assert!(dest.is_file());
        std::fs::remove_file(&src).unwrap();
        let out = dir.join("out");
        extract(&dest, &out, &cancel).unwrap();
        assert_eq!(std::fs::read(out.join("hello.txt")).unwrap(), b"luna");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tar_gz_roundtrip_with_real_tool() {
        if !on_path("bsdtar") {
            return;
        }
        let dir = temp_dir("tar-roundtrip");
        let src = dir.join("nested.txt");
        std::fs::write(&src, b"selene").unwrap();
        let dest = dir.join("pack.tar.gz");
        let cancel = AtomicBool::new(false);
        compress(std::slice::from_ref(&src), &dest, &cancel).unwrap();
        std::fs::remove_file(&src).unwrap();
        let out = dir.join("out");
        extract(&dest, &out, &cancel).unwrap();
        assert_eq!(std::fs::read(out.join("nested.txt")).unwrap(), b"selene");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_archive_formats_case_insensitively() {
        assert_eq!(format_of(&p("a.zip")), Some(Format::Zip));
        assert_eq!(format_of(&p("A.TAR.GZ")), Some(Format::TarGz));
        assert_eq!(format_of(&p("x.tgz")), Some(Format::TarGz));
        assert_eq!(format_of(&p("x.tar.xz")), Some(Format::TarXz));
        assert_eq!(format_of(&p("x.tbz2")), Some(Format::TarBz2));
        assert_eq!(format_of(&p("x.7z")), Some(Format::SevenZ));
        assert_eq!(format_of(&p("x.rar")), Some(Format::Rar));
        assert_eq!(format_of(&p("x.txt")), None);
    }

    #[test]
    fn archive_stem_strips_double_extension() {
        assert_eq!(archive_stem(&p("projekt.tar.gz")), "projekt");
        assert_eq!(archive_stem(&p("projekt.ZIP")), "projekt");
        assert_eq!(archive_stem(&p("bez-rozszerzenia")), "bez-rozszerzenia");
    }

    #[test]
    fn zip_plan_uses_relative_names_and_parent_cwd() {
        if !on_path("zip") && !on_path("bsdtar") && !on_path("7z") {
            return;
        }
        let items = vec![p("/home/u/dir/a.txt"), p("/home/u/dir/b")];
        let plan = compress_plan(&items, &p("/home/u/dir/pack.zip")).unwrap();
        assert!(
            matches!(plan.program.as_str(), "zip" | "bsdtar" | "7z"),
            "nieoczekiwane narzędzie: {}",
            plan.program
        );
        assert_eq!(plan.cwd.as_deref(), Some(Path::new("/home/u/dir")));
        let args: Vec<String> = plan
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"pack.zip".to_owned()));
        assert!(args.contains(&"a.txt".to_owned()));
        assert!(args.contains(&"b".to_owned()));
        assert!(!args.iter().any(|a| a.starts_with("/home/u")));
    }

    #[test]
    fn tar_plan_picks_compression_flag() {
        if !on_path("tar") && !on_path("bsdtar") {
            return;
        }
        let items = vec![p("/tmp/x")];
        let plan = compress_plan(&items, &p("/tmp/x.tar.xz")).unwrap();
        if on_path("tar") {
            assert_eq!(plan.program, "tar");
            assert!(plan.args[0].to_string_lossy().contains("J"));
        } else {
            assert_eq!(plan.program, "bsdtar");
            assert!(plan.args.iter().any(|a| a.to_string_lossy() == "-a"));
        }
    }

    #[test]
    fn zip_plan_prefers_available_tool() {
        if !on_path("zip") && !on_path("bsdtar") && !on_path("7z") {
            return;
        }
        let items = vec![p("/tmp/dir/a")];
        let plan = compress_plan(&items, &p("/tmp/dir/x.zip")).unwrap();
        let expected = if on_path("zip") {
            "zip"
        } else if on_path("bsdtar") {
            "bsdtar"
        } else {
            "7z"
        };
        assert_eq!(plan.program, expected);
    }

    #[test]
    fn extract_plan_contains_archive_and_destination() {
        let plan = extract_plan(&p("/tmp/a.zip"), &p("/tmp/out")).unwrap();
        let args: Vec<String> = plan
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.iter().any(|a| a == "/tmp/a.zip"));
        assert!(args.iter().any(|a| a == "/tmp/out"));
    }

    #[test]
    fn rejects_items_from_different_folders() {
        let items = vec![p("/tmp/a/one"), p("/tmp/b/two")];
        assert!(compress_plan(&items, &p("/tmp/a/x.zip")).is_err());
    }

    #[test]
    fn unique_path_numbers_collisions() {
        let dir = std::env::temp_dir().join("luna-files-archive-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Paczka.zip"), b"x").unwrap();
        let next = unique_path(&dir, "Paczka", "zip");
        assert_eq!(next.file_name().unwrap(), "Paczka (2).zip");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn python_tar(path: &Path, script: &str) -> bool {
        let Ok(status) = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        else {
            return false;
        };
        status.success()
    }

    #[test]
    fn rejects_parent_traversal_before_extracting() {
        if !on_path("bsdtar") {
            return;
        }
        let dir = temp_dir("evil-traversal");
        let archive = dir.join("evil.tar");
        let script = r#"
import io, sys, tarfile
with tarfile.open(sys.argv[1], 'w') as t:
    info = tarfile.TarInfo('../escaped')
    data = b'pwn'
    info.size = len(data)
    t.addfile(info, io.BytesIO(data))
"#;
        if !python_tar(&archive, script) {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let out = dir.join("out");
        let cancel = AtomicBool::new(false);
        assert!(extract(&archive, &out, &cancel).is_err());
        assert!(!dir.join("escaped").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_symlink_escape_before_extracting() {
        if !on_path("bsdtar") {
            return;
        }
        let dir = temp_dir("evil-symlink");
        let archive = dir.join("evil.tar");
        let script = r#"
import sys, tarfile
with tarfile.open(sys.argv[1], 'w') as t:
    info = tarfile.TarInfo('link')
    info.type = tarfile.SYMTYPE
    info.linkname = '/etc/passwd'
    t.addfile(info)
"#;
        if !python_tar(&archive, script) {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let out = dir.join("out");
        let cancel = AtomicBool::new(false);
        assert!(extract(&archive, &out, &cancel).is_err());
        assert!(!out.join("link").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
