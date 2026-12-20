//! Uruchamianie paczek: AppImage bezpośrednio, reszta w sandboxie `bwrap`.
//!
//! Sandbox montuje rozpakowaną paczkę jako nowy root (`/`), a biblioteki
//! systemu gospodarza pod `/run/host/usr`. Dzięki temu pliki paczki trafiają
//! pod swoje oryginalne ścieżki (`/usr/share/...`), a jednocześnie dostępne są
//! biblioteki, fonty i narzędzia gospodarza. To najlepszy kompromis bez
//! pobierania całego rootfs dystrybucji.

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::bail;
use crate::error::Result;
use crate::format::Format;
use crate::util::{current_uid, home_dir, is_executable, on_path, which};

#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    /// Uruchom w przygotowanym rootfs dystrybucji (Debian/Fedora/Arch).
    /// Rezerwa pod przyszłą opcję `--rootfs`.
    #[allow(dead_code)]
    pub rootfs: Option<PathBuf>,
    /// Wymuś program (ścieżka względem roota albo nazwa w PATH).
    pub exec: Option<String>,
    /// Bez `bwrap` (bezpośrednio, z `LD_LIBRARY_PATH`).
    pub no_sandbox: bool,
    /// Udostępnij prawdziwy katalog domowy zamiast prywatnego.
    pub share_home: bool,
    /// Bez sieci w sandboxie.
    pub no_network: bool,
    /// AppImage: wymuś rozpakowanie (`APPIMAGE_EXTRACT_AND_RUN=1`).
    pub extract_and_run: bool,
    /// Kod języka interfejsu do komunikatów ostrzegawczych biblioteki.
    pub language: Option<String>,
}

pub struct RunContext<'a> {
    pub root: &'a Path,
    /// Ścieżka programu wewnątrz roota, np. `/usr/bin/app`.
    pub exec: &'a str,
    /// Katalog gospodarza montowany jako `/home/user`.
    pub home: &'a Path,
    pub rootfs: bool,
    pub opts: &'a RunOptions,
}

/// Uruchamia AppImage wprost (jest samowystarczalny).
pub fn run_appimage(source: &Path, args: &[String], opts: &RunOptions) -> Result<i32> {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = fs::metadata(source) {
        let mut permissions = meta.permissions();
        if permissions.mode() & 0o111 == 0 {
            permissions.set_mode(permissions.mode() | 0o111);
            let _ = fs::set_permissions(source, permissions);
        }
    }

    let mut command = Command::new(source);
    command.args(args);
    if opts.extract_and_run || !fuse_available() {
        command.env("APPIMAGE_EXTRACT_AND_RUN", "1");
    }
    let status = command
        .status()
        .map_err(|err| crate::err!("could not run AppImage: {err}", err = err))?;
    Ok(status.code().unwrap_or(1))
}

fn fuse_available() -> bool {
    fs::metadata("/dev/fuse")
        .map(|meta| meta.file_type().is_char_device())
        .unwrap_or(false)
}

/// Uruchamia program z rozpakniętej paczki.
pub fn run_in_context(context: &RunContext<'_>, args: &[String]) -> Result<i32> {
    if current_uid() == 0 && std::env::var_os("LUNA_PACKAGE_ALLOW_ROOT").is_none() {
        bail!("refusing to run packages as root (set LUNA_PACKAGE_ALLOW_ROOT to 1 if you know what you are doing)");
    }

    fs::create_dir_all(context.home)?;
    prepare_root(context.root, context.rootfs)?;

    if context.opts.no_sandbox || !on_path("bwrap") {
        if !context.opts.no_sandbox {
            let language = context.opts.language.as_deref().unwrap_or("en");
            eprintln!("{}", crate::i18n::no_sandbox_warning(language));
        }
        return run_direct(context, args);
    }

    let mut command = Command::new("bwrap");
    command.args(sandbox_args(context)?);
    command.arg("--").arg(context.exec);
    command.args(args);

    let status = command
        .status()
        .map_err(|err| crate::err!("could not run bwrap: {err}", err = err))?;
    Ok(status.code().unwrap_or(1))
}

/// Bezpośrednie uruchomienie (fallback/debug): pakietowe biblioteki na przodzie.
fn run_direct(context: &RunContext<'_>, args: &[String]) -> Result<i32> {
    let program = context.root.join(context.exec.trim_start_matches('/'));
    let mut command = Command::new(&program);
    command.current_dir(context.home).args(args);

    let mut paths: Vec<PathBuf> = Vec::new();
    for dir in ["usr/lib", "usr/lib64", "lib", "lib64"] {
        let candidate = context.root.join(dir);
        if candidate.is_dir() {
            paths.push(candidate);
        }
    }
    if let Some(existing) = std::env::var_os("LD_LIBRARY_PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    // Bez sandboxa też uzupełniamy braki z runtime'ów Flatpak (host ma pierwszeństwo).
    paths.extend(flatpak_library_dirs());
    if let Ok(joined) = std::env::join_paths(paths) {
        command.env("LD_LIBRARY_PATH", joined);
    }
    let mut bin_paths = vec![
        context.root.join("usr/bin"),
        context.root.join("usr/local/bin"),
        context.root.join("bin"),
    ];
    if let Some(existing) = std::env::var_os("PATH") {
        bin_paths.extend(std::env::split_paths(&existing));
    }
    if let Ok(joined) = std::env::join_paths(bin_paths) {
        command.env("PATH", joined);
    }
    command.env("HOME", context.home);
    let mut data_paths = vec![context.root.join("usr/share")];
    if let Some(existing) = std::env::var_os("XDG_DATA_DIRS") {
        data_paths.extend(std::env::split_paths(&existing));
    } else {
        data_paths.push(PathBuf::from("/usr/share"));
    }
    if let Ok(joined) = std::env::join_paths(data_paths) {
        command.env("XDG_DATA_DIRS", joined);
    }

    let status = command.status().map_err(|err| {
        crate::err!(
            "could not run {program}: {err}",
            program = program.display(),
            err = err
        )
    })?;
    Ok(status.code().unwrap_or(1))
}

/// Tworzy punkty montowania w rozpakowanym rootcie (przed `--ro-bind`).
fn prepare_root(root: &Path, rootfs: bool) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    for dir in [
        "proc",
        "sys",
        "dev",
        "dev/shm",
        "dev/dri",
        "dev/snd",
        "tmp",
        "tmp/.X11-unix",
        "run",
        "run/host",
        "run/host/usr",
        "run/host/etc",
        "home",
        "home/user",
        "etc",
    ] {
        fs::create_dir_all(root.join(dir))?;
    }

    if !rootfs {
        // Katalogi na biblioteki i narzędzia gospodarza.
        for dir in [
            "run/host/usr/lib",
            "run/host/usr/lib64",
            "run/host/lib",
            "run/host/lib64",
            // bwrap tworzy punkty montowania, ale root jest read-only —
            // liście `/run/host/bin` i `/run/host/sbin` muszą istnieć wcześniej.
            "run/host/bin",
            "run/host/sbin",
        ] {
            fs::create_dir_all(root.join(dir))?;
        }
        link_host_paths(root)?;
        // Hostowy loader dynamiczny musi być pod /lib64 (albo /lib) — inaczej
        // każdy ELF z paczki nie wystartuje.
        if Path::new("/lib64").is_dir() {
            fs::create_dir_all(root.join("lib64"))?;
        }
        if Path::new("/lib").is_dir() {
            fs::create_dir_all(root.join("lib"))?;
        }
    }

    // Puste pliki-mountpointy dla /etc z gospodarza.
    for file in [
        "resolv.conf",
        "passwd",
        "group",
        "hosts",
        "nsswitch.conf",
        "mime.types",
    ] {
        let path = root.join("etc").join(file);
        if !path.exists() {
            fs::File::create(&path)?;
        }
    }
    for dir in ["ssl", "fonts"] {
        fs::create_dir_all(root.join("etc").join(dir))?;
    }

    // Skrypty z `#!/bin/sh` potrzebują powłoki. Jeśli paczka jej nie ma,
    // dowiązujemy hostową powłokę spod /run/host.
    for (dest, host) in [
        ("bin/sh", "/run/host/bin/sh"),
        ("bin/bash", "/run/host/bin/bash"),
        ("usr/bin/env", "/run/host/usr/bin/env"),
    ] {
        let path = root.join(dest);
        if !path.exists() {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            let _ = std::os::unix::fs::symlink(host, &path);
        }
    }

    // Wykonywalne pliki w rozpakowanym rootcie muszą mieć bit +x także po
    // rozpakowaniu przez `ar`/`tar` z zachowaniem praw (na wszelki wypadek).
    let _ = fs::metadata(root).map(|meta| {
        let mut permissions = meta.permissions();
        permissions.set_mode(permissions.mode() | 0o755);
        let _ = fs::set_permissions(root, permissions);
    });

    Ok(())
}

/// Dowiązuje brakujące zasoby gospodarza pod ich oryginalne ścieżki
/// (`/usr/lib/...`, `/usr/share/...`).
///
/// W sandboxie `/` to root paczki, więc `/usr` należy do paczki. Część
/// bibliotek i programów gospodarza odwołuje się jednak do **bezwzględnych**
/// ścieżek (`libwebkit2gtk` → `/usr/lib/libsqlite3.so`, `xkbcommon` →
/// `/usr/share/X11/xkb`, locale → `/usr/lib/locale`), których
/// `LD_LIBRARY_PATH`/`XDG_DATA_DIRS` nie ominie. Brakujące wpisy dowiązujemy
/// do `/run/host/...`, nie nadpisując plików paczki. Marker sprawia, że
/// robimy to raz na dany root.
fn link_host_paths(root: &Path) -> Result<()> {
    let marker = root.join(".luna-host-paths");
    if marker.exists() {
        return Ok(());
    }

    for host_dir in [
        "/usr/lib",
        "/usr/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/local/lib",
        "/usr/share",
        "/usr/local/share",
        "/usr/libexec",
    ] {
        let Ok(entries) = fs::read_dir(host_dir) else {
            continue;
        };
        let relative = host_dir.trim_start_matches('/');
        let dest_dir = root.join(relative);
        fs::create_dir_all(&dest_dir)?;

        for entry in entries.flatten() {
            let dest = dest_dir.join(entry.file_name());
            // Pliki i katalogi paczki mają pierwszeństwo; dowiązujemy tylko braki.
            if fs::symlink_metadata(&dest).is_ok() {
                continue;
            }
            let target = Path::new("/run/host")
                .join(relative)
                .join(entry.file_name());
            let _ = std::os::unix::fs::symlink(target, &dest);
        }
    }

    let _ = fs::write(marker, "1");
    Ok(())
}

/// Katalogi bibliotek z runtime'ów Flatpak (systemowych i użytkownika).
/// Puste, gdy `LUNA_PACKAGE_NO_FLATPAK_LIBS=1` albo brak runtime'ów.
fn flatpak_library_dirs() -> Vec<PathBuf> {
    if std::env::var_os("LUNA_PACKAGE_NO_FLATPAK_LIBS").is_some() {
        return Vec::new();
    }
    let mut roots = Vec::new();
    if let Some(home) = home_dir() {
        roots.push(home.join(".local/share/flatpak/runtime"));
    }
    roots.push(PathBuf::from("/var/lib/flatpak/runtime"));

    let mut dirs = Vec::new();
    for family in ["org.gnome.Platform", "org.freedesktop.Platform"] {
        for root in &roots {
            if let Some(dir) = newest_runtime_lib(root, family) {
                if !dirs.contains(&dir) {
                    dirs.push(dir);
                }
            }
        }
    }
    dirs
}

fn newest_runtime_lib(root: &Path, family: &str) -> Option<PathBuf> {
    let arch_dir = root.join(family).join("x86_64");
    let mut versions: Vec<(String, PathBuf)> = fs::read_dir(&arch_dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let version = entry.file_name().to_string_lossy().into_owned();
            let lib = runtime_lib_dir(&entry.path())?;
            Some((version, lib))
        })
        .collect();
    versions.sort_by(|a, b| a.0.cmp(&b.0));
    versions.pop().map(|(_, lib)| lib)
}

fn runtime_lib_dir(version_dir: &Path) -> Option<PathBuf> {
    for hash in fs::read_dir(version_dir).ok()?.flatten() {
        for relative in ["files/lib/x86_64-linux-gnu", "files/lib64", "files/lib"] {
            let candidate = hash.path().join(relative);
            if candidate.is_dir() && dir_has_libs(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

fn dir_has_libs(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().contains(".so"))
        })
        .unwrap_or(false)
}

fn sandbox_args(context: &RunContext<'_>) -> Result<Vec<OsString>> {
    let mut args: Vec<OsString> = Vec::new();
    let flatpak_libs = if context.rootfs {
        Vec::new()
    } else {
        flatpak_library_dirs()
    };
    let push = |args: &mut Vec<OsString>, items: &[&str]| {
        args.extend(items.iter().map(OsString::from));
    };

    args.push(OsString::from("--ro-bind"));
    args.push(context.root.as_os_str().to_owned());
    args.push(OsString::from("/"));

    if !context.rootfs {
        let bind_ro = |args: &mut Vec<OsString>, source: &str, dest: &str| {
            if Path::new(source).exists() {
                args.push(OsString::from("--ro-bind"));
                args.push(OsString::from(source));
                args.push(OsString::from(dest));
            }
        };
        // Biblioteki i narzędzia gospodarza widoczne pod /run/host.
        bind_ro(&mut args, "/usr", "/run/host/usr");
        bind_ro(&mut args, "/bin", "/run/host/bin");
        bind_ro(&mut args, "/sbin", "/run/host/sbin");
        bind_ro(&mut args, "/lib", "/lib");
        bind_ro(&mut args, "/lib64", "/lib64");
        bind_ro(&mut args, "/etc/fonts", "/etc/fonts");
        bind_ro(&mut args, "/etc/ssl", "/etc/ssl");
        // Fonty pod oryginalną ścieżką — aplikacje GUI ich szukają.
        // `link_host_paths` mógł już dowiązać katalog do `/run/host`; wtedy
        // nie tworzymy go ponownie (create_dir_all na dowiązaniu dałby EEXIST).
        let fonts = context.root.join("usr/share/fonts");
        if fs::symlink_metadata(&fonts).is_err() {
            fs::create_dir_all(&fonts)?;
            bind_ro(&mut args, "/usr/share/fonts", "/usr/share/fonts");
        }

        // Runtime'y Flatpak mają często biblioteki, których brakuje w systemie
        // (np. libavif/enchant dla hostowego webkitu). Montujemy je read-only;
        // `LD_LIBRARY_PATH` stawia je po katalogach gospodarza, więc host ma
        // pierwszeństwo, a runtime służy tylko jako uzupełnienie braków.
        for (index, dir) in flatpak_libs.iter().enumerate() {
            let mount = format!("/run/luna-libs/{index}");
            fs::create_dir_all(context.root.join(format!("run/luna-libs/{index}")))?;
            args.push(OsString::from("--ro-bind"));
            args.push(dir.as_os_str().to_owned());
            args.push(OsString::from(mount));
        }
    }

    push(&mut args, &["--dev", "/dev"]);
    push(&mut args, &["--proc", "/proc"]);
    push(&mut args, &["--tmpfs", "/tmp"]);
    push(&mut args, &["--tmpfs", "/dev/shm"]);
    if Path::new("/dev/dri").exists() {
        push(&mut args, &["--dev-bind", "/dev/dri", "/dev/dri"]);
    }
    if Path::new("/dev/snd").exists() {
        push(&mut args, &["--dev-bind", "/dev/snd", "/dev/snd"]);
    }

    // Sesja Waylanda/i3: te same ścieżki co na gospodarzu, żeby zmienne
    // środowiska (`WAYLAND_DISPLAY`, `DBUS_SESSION_BUS_ADDRESS`) działały.
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        let runtime = PathBuf::from(runtime);
        if runtime.is_dir() {
            let dest = context
                .root
                .join(runtime.strip_prefix("/").unwrap_or(&runtime));
            fs::create_dir_all(&dest)?;
            args.push(OsString::from("--bind"));
            args.push(runtime.as_os_str().to_owned());
            args.push(runtime.as_os_str().to_owned());
        }
    }
    if Path::new("/tmp/.X11-unix").exists() {
        push(
            &mut args,
            &["--ro-bind", "/tmp/.X11-unix", "/tmp/.X11-unix"],
        );
    }

    // Prywatny (albo współdzielony) katalog domowy.
    args.push(OsString::from("--bind"));
    args.push(context.home.as_os_str().to_owned());
    args.push(OsString::from("/home/user"));

    // Podstawowe pliki systemowe gospodarza (użytkownicy, DNS, NSS).
    for file in [
        "resolv.conf",
        "passwd",
        "group",
        "hosts",
        "nsswitch.conf",
        "mime.types",
    ] {
        let source = format!("/etc/{file}");
        if Path::new(&source).exists() {
            args.push(OsString::from("--ro-bind"));
            args.push(OsString::from(&source));
            args.push(OsString::from(&source));
        }
    }

    push(&mut args, &["--unshare-all"]);
    if !context.opts.no_network {
        push(&mut args, &["--share-net"]);
    }
    push(&mut args, &["--die-with-parent"]);

    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/run/user/0".to_owned());
    let path_dirs = if context.rootfs {
        "/usr/bin:/usr/local/bin:/bin:/usr/sbin:/sbin".to_owned()
    } else {
        "/usr/bin:/usr/local/bin:/bin:/usr/sbin:/sbin:/run/host/usr/bin:/run/host/bin:/run/host/sbin".to_owned()
    };
    let library_dirs = if context.rootfs {
        "/usr/lib:/usr/lib64:/lib:/lib64".to_owned()
    } else {
        "/usr/lib:/usr/lib64:/lib:/lib64:/run/host/usr/lib:/run/host/usr/lib64:/run/host/lib:/run/host/lib64".to_owned()
    };
    let mut library_dirs = library_dirs;
    if !context.rootfs {
        for index in 0..flatpak_libs.len() {
            library_dirs.push_str(&format!(":/run/luna-libs/{index}"));
        }
    }
    let data_dirs = if context.rootfs {
        "/usr/share:/usr/local/share".to_owned()
    } else {
        "/usr/share:/usr/local/share:/run/host/usr/share".to_owned()
    };

    for (key, value) in [
        ("HOME", "/home/user".to_owned()),
        ("USER", "luna".to_owned()),
        ("LOGNAME", "luna".to_owned()),
        ("XDG_RUNTIME_DIR", runtime),
        ("XDG_CONFIG_HOME", "/home/user/.config".to_owned()),
        ("XDG_DATA_HOME", "/home/user/.local/share".to_owned()),
        ("XDG_CACHE_HOME", "/home/user/.cache".to_owned()),
        ("XDG_STATE_HOME", "/home/user/.local/state".to_owned()),
        ("PATH", path_dirs),
        ("LD_LIBRARY_PATH", library_dirs),
        ("XDG_DATA_DIRS", data_dirs),
        ("FONTCONFIG_PATH", "/etc/fonts".to_owned()),
    ] {
        args.push(OsString::from("--setenv"));
        args.push(OsString::from(key));
        args.push(OsString::from(value));
    }

    push(&mut args, &["--chdir", "/home/user"]);
    Ok(args)
}

/// Znajduje program do uruchomienia w rozpakowanym rootcie.
/// Zwraca ścieżkę wewnątrz roota, np. `/usr/bin/hello`.
pub fn find_executable(root: &Path, hint: Option<&str>, package_name: &str) -> Result<String> {
    if let Some(hint) = hint {
        let candidate = if hint.starts_with('/') {
            root.join(hint.trim_start_matches('/'))
        } else {
            root.join(hint)
        };
        if candidate.is_file() {
            return Ok(format!("/{}", hint.trim_start_matches('/')));
        }
        // Nazwa bez ścieżki: poszukaj w typowych katalogach.
        for dir in ["usr/bin", "usr/local/bin", "bin", "sbin", "usr/sbin"] {
            let candidate = root.join(dir).join(hint);
            if candidate.is_file() {
                return Ok(format!("/{dir}/{hint}"));
            }
        }
        bail!("program `{hint}` not found in package", hint = hint);
    }

    let direct = [
        format!("usr/bin/{package_name}"),
        format!("bin/{package_name}"),
        format!("usr/local/bin/{package_name}"),
        format!("opt/{package_name}/{package_name}"),
        format!("opt/{package_name}/bin/{package_name}"),
    ];
    for candidate in direct {
        if root.join(&candidate).is_file() {
            return Ok(format!("/{candidate}"));
        }
    }

    let mut found = Vec::new();
    for dir in ["usr/bin", "bin", "usr/local/bin", "sbin", "usr/sbin"] {
        collect_executables(root, &root.join(dir), &mut found, 0);
    }
    collect_opt_executables(root, &root.join("opt"), &mut found, 0);

    match found.len() {
        0 => bail!("no executable found — specify one with --exec"),
        1 => Ok(found.remove(0)),
        _ => {
            let list = found
                .iter()
                .take(12)
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            bail!(
                "package contains several programs ({list}); choose one with --exec",
                list = list
            )
        }
    }
}

/// Wybiera program dla AppImage: `AppRun`, potem `Exec=` z pliku `.desktop`,
/// a na końcu zwykłe heurystyki. Dzięki temu AppImage z wieloma programami
/// instaluje się poprawnie (kanoniczne wejście AppImage to `AppRun`).
pub fn find_appimage_executable(
    root: &Path,
    hint: Option<&str>,
    package_name: &str,
) -> Result<String> {
    if hint.is_some() {
        return find_executable(root, hint, package_name);
    }
    if root.join("AppRun").is_file() {
        return Ok("/AppRun".to_owned());
    }
    if let Some(program) = desktop_exec(root) {
        if let Some(path) = resolve_program(root, &program) {
            return Ok(path);
        }
    }
    find_executable(root, None, package_name)
}

/// Pierwszy `Exec=` z plików `.desktop` w rootcie AppImage.
fn desktop_exec(root: &Path) -> Option<String> {
    for dir in [root.to_path_buf(), root.join("usr/share/applications")] {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .map(|ext| ext.to_string_lossy() == "desktop")
                    .unwrap_or(false)
            })
            .collect();
        files.sort();
        for file in files {
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            for line in text.lines() {
                if let Some(exec) = line.strip_prefix("Exec=") {
                    if let Some(program) = first_program(exec) {
                        return Some(program);
                    }
                }
            }
        }
    }
    None
}

/// Pierwszy token `Exec=` (z pominięciem `env` i `KLUCZ=wartość`).
fn first_program(exec: &str) -> Option<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for ch in exec.chars() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }

    let mut iter = tokens.into_iter();
    let mut program = iter.next()?;
    if program == "env" {
        program = loop {
            let token = iter.next()?;
            if token.contains('=') {
                continue;
            }
            break token;
        };
    }
    let program = program.trim_start_matches("./");
    if program.is_empty() || program.starts_with('%') {
        return None;
    }
    Some(program.to_owned())
}

/// Zamienia nazwę z `Exec=` na ścieżkę wewnątrz roota AppImage.
fn resolve_program(root: &Path, program: &str) -> Option<String> {
    let program = program.trim();
    if program.is_empty() {
        return None;
    }
    if let Some(rel) = program.strip_prefix('/') {
        return root.join(rel).is_file().then(|| format!("/{rel}"));
    }

    let rel = program.trim_start_matches("./");
    if root.join(rel).is_file() {
        return Some(format!("/{rel}"));
    }
    for dir in ["usr/bin", "bin", "usr/local/bin", "sbin", "usr/sbin"] {
        if root.join(dir).join(rel).is_file() {
            return Some(format!("/{dir}/{rel}"));
        }
    }
    if let Ok(entries) = fs::read_dir(root.join("opt")) {
        for entry in entries.flatten() {
            let base = entry.path();
            for candidate in [base.join(rel), base.join("bin").join(rel)] {
                if candidate.is_file() {
                    if let Ok(relative) = candidate.strip_prefix(root) {
                        return Some(format!("/{}", relative.display()));
                    }
                }
            }
        }
    }
    None
}

fn collect_executables(root: &Path, dir: &Path, out: &mut Vec<String>, depth: usize) {
    if depth > 2 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_executables(root, &path, out, depth + 1);
        } else if is_executable(&path) {
            if let Ok(relative) = path.strip_prefix(root) {
                out.push(format!("/{}", relative.display()));
            }
        }
    }
}

fn collect_opt_executables(root: &Path, dir: &Path, out: &mut Vec<String>, depth: usize) {
    if depth > 3 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_opt_executables(root, &path, out, depth + 1);
        } else if is_executable(&path) {
            if let Ok(relative) = path.strip_prefix(root) {
                out.push(format!("/{}", relative.display()));
            }
        }
    }
}

/// Domyślny prywatny HOME/stan dla paczki uruchamianej ad hoc.
pub fn ephemeral_state(source: &Path) -> Result<(PathBuf, PathBuf)> {
    let name = crate::util::sanitize_name(&crate::util::name_from_filename(source));
    let base = crate::util::package_cache_dir().join(format!("{name}-run"));
    let home = base.join("home");
    fs::create_dir_all(&home)?;
    Ok((base, home))
}

/// Domyślny współdzielony HOME (gdy `--share-home`).
pub fn host_home() -> Result<PathBuf> {
    home_dir().ok_or_else(|| crate::err!("no $HOME"))
}

/// Prefiks Wine dla paczki uruchamianej ad hoc (cache).
pub fn wine_prefix_for(source: &Path) -> Result<PathBuf> {
    let name = crate::util::sanitize_name(&crate::util::name_from_filename(source));
    let prefix = crate::util::package_cache_dir()
        .join(format!("{name}-wine"))
        .join("prefix");
    fs::create_dir_all(&prefix)?;
    Ok(prefix)
}

enum WineBackend {
    Native(PathBuf),
    Flatpak,
}

fn find_wine() -> Option<WineBackend> {
    for name in ["wine", "wine64"] {
        if let Some(path) = which(name) {
            return Some(WineBackend::Native(path));
        }
    }
    if which("flatpak").is_some() && flatpak_has_wine() {
        return Some(WineBackend::Flatpak);
    }
    None
}

fn flatpak_has_wine() -> bool {
    Command::new("flatpak")
        .args(["info", "org.winehq.Wine"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// Czy PE jest 32-bit (PE32) — `None`, gdy nie da się odczytać nagłówka.
fn pe_is_32bit(path: &Path) -> Option<bool> {
    let bytes = fs::read(path).ok()?;
    if bytes.len() < 0x40 || &bytes[0..2] != b"MZ" {
        return None;
    }
    let offset = u32::from_le_bytes(bytes.get(0x3c..0x40)?.try_into().ok()?) as usize;
    if bytes.get(offset..offset + 4)? != b"PE\0\0" {
        return None;
    }
    let magic = u16::from_le_bytes(bytes.get(offset + 24..offset + 26)?.try_into().ok()?);
    match magic {
        0x10b => Some(true),
        0x20b => Some(false),
        _ => None,
    }
}

/// Uruchamia `.exe`/`.msi` przez Wine (natywne albo Flatpak `org.winehq.Wine`).
///
/// Prefix jest prywatny dla paczki, więc aplikacje nie mieszają rejestrów.
/// To **nie jest** sandbox `bwrap` — Wine potrzebuje szerokiego dostępu do hosta.
pub fn run_wine(source: &Path, prefix: &Path, format: Format, args: &[String]) -> Result<i32> {
    if current_uid() == 0 && std::env::var_os("LUNA_PACKAGE_ALLOW_ROOT").is_none() {
        bail!("refusing to run packages as root (set LUNA_PACKAGE_ALLOW_ROOT to 1 if you know what you are doing)");
    }
    if !source.is_file() {
        bail!("file not found: {path}", path = source.display());
    }
    fs::create_dir_all(prefix)?;

    let Some(backend) = find_wine() else {
        bail!(
            "Wine not found — install `wine` or Flatpak: flatpak install flathub org.winehq.Wine"
        );
    };

    let is_msi = format == Format::Msi;
    let arch = if is_msi { None } else { pe_is_32bit(source) };
    // `WINEARCH` wolno ustawić tylko przy tworzeniu prefixu.
    let arch_env = if prefix.join("system.reg").exists() {
        None
    } else {
        arch.map(|is32| if is32 { "win32" } else { "win64" })
    };

    let mut command = match &backend {
        WineBackend::Native(program) => {
            let mut command = Command::new(program);
            command.env("WINEPREFIX", prefix);
            if let Some(arch) = arch_env {
                command.env("WINEARCH", arch);
            }
            command
        }
        WineBackend::Flatpak => {
            let mut command = Command::new("flatpak");
            command.arg("run");
            command.arg(format!("--env=WINEPREFIX={}", prefix.display()));
            if let Some(arch) = arch_env {
                command.arg(format!("--env=WINEARCH={arch}"));
            }
            command.arg("--command=wine");
            command.arg("org.winehq.Wine");
            command
        }
    };

    if is_msi {
        command.arg("msiexec").arg("/i").arg(source);
    } else {
        command.arg(source);
    }
    command.args(args);

    let status = command
        .status()
        .map_err(|err| crate::err!("could not run Wine: {err}", err = err))?;
    Ok(status.code().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_program_handles_env_and_quotes() {
        assert_eq!(first_program("hello %U").as_deref(), Some("hello"));
        assert_eq!(
            first_program("env APPDIR=/x LD_LIBRARY_PATH=/y ./usr/bin/app --flag").as_deref(),
            Some("usr/bin/app")
        );
        assert_eq!(
            first_program("\"/opt/My App/app\" %F").as_deref(),
            Some("/opt/My App/app")
        );
    }

    #[test]
    fn resolves_desktop_program_inside_root() {
        let base = std::env::temp_dir().join(format!("luna-run-tests-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("usr/bin")).unwrap();
        fs::write(base.join("usr/bin/tool"), b"#!/bin/sh\n").unwrap();

        assert_eq!(
            resolve_program(&base, "tool").as_deref(),
            Some("/usr/bin/tool")
        );
        assert_eq!(
            resolve_program(&base, "/usr/bin/tool").as_deref(),
            Some("/usr/bin/tool")
        );
        assert_eq!(resolve_program(&base, "missing"), None);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn appimage_prefers_apprun_then_desktop_exec() {
        let base = std::env::temp_dir().join(format!("luna-appimage-tests-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("usr/bin")).unwrap();

        fs::write(base.join("AppRun"), b"#!/bin/sh\n").unwrap();
        assert_eq!(
            find_appimage_executable(&base, None, "app").unwrap(),
            "/AppRun"
        );

        fs::remove_file(base.join("AppRun")).unwrap();
        fs::write(
            base.join("app.desktop"),
            b"[Desktop Entry]\nExec=usr/bin/tool %U\n",
        )
        .unwrap();
        fs::write(base.join("usr/bin/tool"), b"#!/bin/sh\n").unwrap();
        assert_eq!(
            find_appimage_executable(&base, None, "app").unwrap(),
            "/usr/bin/tool"
        );
        assert_eq!(
            find_appimage_executable(&base, Some("usr/bin/tool"), "app").unwrap(),
            "/usr/bin/tool"
        );

        let _ = fs::remove_dir_all(&base);
    }
}
