//! Ekstrakcja paczek: deb, rpm, Arch, tar i `.pag`.
//!
//! Preferujemy `bsdtar` (libarchive), bo czyta wszystkie te formaty. Gdy go
//! nie ma: deb przez `ar` + `tar`, tar/Arch przez `tar` (+ `zstd`), RPM przez
//! `rpm2cpio | cpio`. AppImage rozpakowuje własnym `--appimage-extract`.

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::bail;
use crate::error::Result;
use crate::format::Format;
use crate::util::{copy_tree, safe_entry, temp_dir, which};

/// `bsdtar` z `PATH` (albo `LUNA_PACKAGE_BSD_TAR`).
pub fn bsdtar() -> Option<PathBuf> {
    std::env::var_os("LUNA_PACKAGE_BSD_TAR")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .or_else(|| which("bsdtar"))
}

fn gnu_tar() -> Option<PathBuf> {
    which("tar")
}

fn zstd() -> Option<PathBuf> {
    which("zstd")
}

fn rpm2cpio() -> Option<PathBuf> {
    which("rpm2cpio")
}

fn cpio() -> Option<PathBuf> {
    which("cpio")
}

fn ar() -> Option<PathBuf> {
    which("ar")
}

fn os_args<S: AsRef<std::ffi::OsStr>>(items: &[S]) -> Vec<OsString> {
    items.iter().map(|item| item.as_ref().to_owned()).collect()
}

fn run_ok(program: &Path, argv: &[OsString], cwd: Option<&Path>) -> Result<std::process::Output> {
    let mut command = Command::new(program);
    command.args(argv).stdin(Stdio::null());
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    let output = command.output().map_err(|err| {
        crate::err!(
            "could not run {program}: {err}",
            program = program.display(),
            err = err
        )
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = stderr.trim();
        let label = program
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| program.display().to_string());
        bail!(
            "{label} failed: {message}",
            label = label,
            message = if message.is_empty() {
                output.status.to_string()
            } else {
                message.to_owned()
            }
        );
    }
    Ok(output)
}

fn lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(|line| line.trim_end_matches('\r').to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}

/// Lista wpisów archiwum (do walidacji ścieżek przed rozpakowaniem).
pub fn list_entries(archive: &Path) -> Result<Vec<String>> {
    if let Some(bsdtar) = bsdtar() {
        let argv = os_args(&[OsString::from("-tf"), archive.as_os_str().to_owned()]);
        let output = run_ok(&bsdtar, &argv, None)?;
        return Ok(lines(&output.stdout));
    }
    if let Some(tar) = gnu_tar() {
        let argv = os_args(&[OsString::from("-tf"), archive.as_os_str().to_owned()]);
        let output = run_ok(&tar, &argv, None)?;
        return Ok(lines(&output.stdout));
    }
    if let (Some(rpm2cpio), Some(cpio)) = (rpm2cpio(), cpio()) {
        return Ok(lines(&pipeline(
            &rpm2cpio,
            &[archive.as_os_str().to_owned()],
            &cpio,
            &[OsString::from("-it")],
        )?));
    }
    bail!("no archive reader available (install bsdtar / libarchive-tools)")
}

/// Sprawdza, czy archiwum nie próbuje pisać poza katalog docelowy.
pub fn validate_entries(archive: &Path) -> Result<()> {
    for entry in list_entries(archive)? {
        if !safe_entry(&entry) {
            bail!(
                "archive contains an unsafe path {entry} ({archive})",
                entry = entry,
                archive = archive.display()
            );
        }
    }
    Ok(())
}

fn is_rpm(path: &Path) -> bool {
    let mut head = [0u8; 4];
    fs::File::open(path)
        .and_then(|mut file| {
            use std::io::Read;
            file.read_exact(&mut head)
        })
        .map(|_| head == [0xed, 0xab, 0xee, 0xdb])
        .unwrap_or(false)
}

/// Rozpakowuje surowe archiwum (tar/zip/7z/rpm) do `dest`.
pub fn extract_raw(archive: &Path, dest: &Path) -> Result<()> {
    fs::create_dir_all(dest)?;

    // RPM: libarchive robi to najprościej; bez niego `rpm2cpio | cpio`.
    if is_rpm(archive) && bsdtar().is_none() {
        if let (Some(rpm2cpio), Some(cpio)) = (rpm2cpio(), cpio()) {
            let argv = os_args(&[OsString::from("-idm"), OsString::from("--quiet")]);
            return pipeline_in(
                &rpm2cpio,
                &[archive.as_os_str().to_owned()],
                &cpio,
                &argv,
                dest,
            );
        }
        bail!("`bsdtar` and `rpm2cpio` are missing — cannot unpack RPM");
    }

    if let Some(bsdtar) = bsdtar() {
        let argv = os_args(&[
            OsString::from("-xf"),
            archive.as_os_str().to_owned(),
            OsString::from("-C"),
            dest.as_os_str().to_owned(),
        ]);
        run_ok(&bsdtar, &argv, None)?;
        return Ok(());
    }

    if let Some(tar) = gnu_tar() {
        let argv = os_args(&[
            OsString::from("-xf"),
            archive.as_os_str().to_owned(),
            OsString::from("-C"),
            dest.as_os_str().to_owned(),
        ]);
        if run_ok(&tar, &argv, None).is_ok() {
            return Ok(());
        }
        // GNU tar bez wbudowanego zstd: `zstd -dc | tar -xf -`.
        if let Some(zstd) = zstd() {
            let tar_argv = os_args(&[
                OsString::from("-xf"),
                OsString::from("-"),
                OsString::from("-C"),
                dest.as_os_str().to_owned(),
            ]);
            let output = pipeline(
                &zstd,
                &[OsString::from("-dc"), archive.as_os_str().to_owned()],
                &tar,
                &tar_argv,
            )?;
            let _ = output;
            return Ok(());
        }
        // Powtórz pierwszy błąd, żeby użytkownik wiedział, co zawiodło.
        let argv = os_args(&[
            OsString::from("-xf"),
            archive.as_os_str().to_owned(),
            OsString::from("-C"),
            dest.as_os_str().to_owned(),
        ]);
        run_ok(&tar, &argv, None)?;
        return Ok(());
    }

    bail!("no archive unpacker available (install bsdtar / tar)")
}

/// Czyta pojedynczy plik z archiwum (bez rozpakowywania na dysk).
pub fn read_member(archive: &Path, members: &[&str]) -> Result<String> {
    let mut last_error = None;
    for member in members {
        let result = if let Some(bsdtar) = bsdtar() {
            let argv = os_args(&[
                OsString::from("-xOf"),
                archive.as_os_str().to_owned(),
                OsString::from(*member),
            ]);
            run_ok(&bsdtar, &argv, None)
        } else if let Some(tar) = gnu_tar() {
            let argv = os_args(&[
                OsString::from("-xOf"),
                archive.as_os_str().to_owned(),
                OsString::from(*member),
            ]);
            run_ok(&tar, &argv, None)
        } else {
            bail!("no archive reader available (install bsdtar / tar)")
        };
        match result {
            Ok(output) => return Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
            Err(err) => last_error = Some(err),
        }
    }
    Err(last_error.unwrap_or_else(|| crate::err!("file not found in archive")))
}

fn find_member(dir: &Path, prefix: &str) -> Result<PathBuf> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(prefix) {
            return Ok(entry.path());
        }
    }
    bail!(
        "archive is missing entry {prefix}* ({dir})",
        prefix = prefix,
        dir = dir.display()
    )
}

/// Rozpakowuje zewnętrzne `ar` z `.deb` (człony `control.tar.*`, `data.tar.*`).
fn extract_deb_outer(archive: &Path, dest: &Path) -> Result<()> {
    fs::create_dir_all(dest)?;
    if bsdtar().is_some() {
        return extract_raw(archive, dest);
    }
    let Some(ar) = ar() else {
        bail!("`bsdtar` and `ar` are missing — cannot unpack .deb")
    };
    let listing = run_ok(
        &ar,
        &os_args(&[OsString::from("t"), archive.as_os_str().to_owned()]),
        None,
    )?;
    for member in lines(&listing.stdout) {
        let output = run_ok(
            &ar,
            &os_args(&[
                OsString::from("p"),
                archive.as_os_str().to_owned(),
                OsString::from(member.as_str()),
            ]),
            None,
        )?;
        fs::write(dest.join(&member), output.stdout)?;
    }
    Ok(())
}

/// Wyciąga `control.tar.*` z `.deb` i zwraca tekst `control`.
pub fn deb_control(archive: &Path) -> Result<String> {
    let temp = temp_dir("deb-control")?;
    let result = (|| {
        extract_deb_outer(archive, &temp)?;
        let control = find_member(&temp, "control.tar")?;
        read_member(&control, &["./control", "control"])
    })();
    let _ = fs::remove_dir_all(&temp);
    result
}

/// Pełna ekstrakcja paczki do `dest`.
pub fn extract_to(source: &Path, format: Format, dest: &Path) -> Result<()> {
    fs::create_dir_all(dest)?;
    match format {
        Format::AppImage => extract_appimage(source, dest),
        Format::Deb => {
            let temp = temp_dir("deb")?;
            let result = (|| {
                extract_deb_outer(source, &temp)?;
                let data = find_member(&temp, "data.tar")?;
                validate_entries(&data)?;
                extract_raw(&data, dest)
            })();
            let _ = fs::remove_dir_all(&temp);
            result
        }
        Format::Pag => {
            let temp = temp_dir("pag")?;
            let result = (|| {
                validate_entries(source)?;
                extract_raw(source, &temp)?;
                let data = find_member(&temp, "data.tar")?;
                validate_entries(&data)?;
                extract_raw(&data, dest)
            })();
            let _ = fs::remove_dir_all(&temp);
            result
        }
        Format::Arch | Format::Tarball | Format::Rpm => {
            validate_entries(source)?;
            extract_raw(source, dest)
        }
        Format::Exe | Format::Msi => bail!(
            "{path} is a Windows application — run it via `luna-package run` (Wine), not `extract`",
            path = source.display()
        ),
        Format::Unknown => bail!("unknown package format: {path}", path = source.display()),
    }
}

fn extract_appimage(source: &Path, dest: &Path) -> Result<()> {
    // AppImage potrzebuje bitu wykonania, żeby uruchomić `--appimage-extract`.
    if let Ok(meta) = fs::metadata(source) {
        let mut permissions = meta.permissions();
        if permissions.mode() & 0o111 == 0 {
            permissions.set_mode(permissions.mode() | 0o111);
            let _ = fs::set_permissions(source, permissions);
        }
    }
    let temp = temp_dir("appimage")?;
    let status = Command::new(source)
        .arg("--appimage-extract")
        .current_dir(&temp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .status()
        .map_err(|err| crate::err!("could not run AppImage: {err}", err = err))?;
    if !status.success() {
        let _ = fs::remove_dir_all(&temp);
        bail!(
            "AppImage does not support --appimage-extract (code {status})",
            status = status
        );
    }
    let appdir = temp.join("squashfs-root");
    if !appdir.is_dir() {
        let _ = fs::remove_dir_all(&temp);
        bail!("AppImage did not create a squashfs-root directory");
    }
    let result = copy_tree(&appdir, dest);
    let _ = fs::remove_dir_all(&temp);
    result
}

fn pipeline(
    left: &Path,
    left_args: &[OsString],
    right: &Path,
    right_args: &[OsString],
) -> Result<Vec<u8>> {
    let mut left_child = Command::new(left)
        .args(left_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            crate::err!(
                "could not run {program}: {err}",
                program = left.display(),
                err = err
            )
        })?;
    let stdout = left_child
        .stdout
        .take()
        .ok_or_else(|| crate::err!("missing stdout pipe"))?;
    let right_output = Command::new(right)
        .args(right_args)
        .stdin(Stdio::from(stdout))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|err| {
            crate::err!(
                "could not run {program}: {err}",
                program = right.display(),
                err = err
            )
        })?;
    let left_output = left_child
        .wait_with_output()
        .map_err(|err| crate::err!("pipeline: {err}", err = err))?;
    if !left_output.status.success() {
        bail!(
            "{program} exited with code {status}: {stderr}",
            program = left.display(),
            status = left_output.status,
            stderr = String::from_utf8_lossy(&left_output.stderr).trim()
        );
    }
    if !right_output.status.success() {
        bail!(
            "{program} exited with code {status}: {stderr}",
            program = right.display(),
            status = right_output.status,
            stderr = String::from_utf8_lossy(&right_output.stderr).trim()
        );
    }
    Ok(right_output.stdout)
}

fn pipeline_in(
    left: &Path,
    left_args: &[OsString],
    right: &Path,
    right_args: &[OsString],
    cwd: &Path,
) -> Result<()> {
    let mut left_child = Command::new(left)
        .args(left_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            crate::err!(
                "could not run {program}: {err}",
                program = left.display(),
                err = err
            )
        })?;
    let stdout = left_child
        .stdout
        .take()
        .ok_or_else(|| crate::err!("missing stdout pipe"))?;
    let right_output = Command::new(right)
        .args(right_args)
        .current_dir(cwd)
        .stdin(Stdio::from(stdout))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|err| {
            crate::err!(
                "could not run {program}: {err}",
                program = right.display(),
                err = err
            )
        })?;
    let left_output = left_child
        .wait_with_output()
        .map_err(|err| crate::err!("pipeline: {err}", err = err))?;
    if !left_output.status.success() {
        bail!(
            "{program} exited with code {status}: {stderr}",
            program = left.display(),
            status = left_output.status,
            stderr = String::from_utf8_lossy(&left_output.stderr).trim()
        );
    }
    if !right_output.status.success() {
        bail!(
            "{program} exited with code {status}: {stderr}",
            program = right.display(),
            status = right_output.status,
            stderr = String::from_utf8_lossy(&right_output.stderr).trim()
        );
    }
    Ok(())
}
