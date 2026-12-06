//! Uruchamianie backendu budowy ISO.
//!
//! Aplikacja nie montuje, nie formatuje i nie uruchamia `mksquashfs`/GRUB-a
//! sama. Zapisuje plan jako JSON i uruchamia `luna-iso-backend` przez `pkexec`
//! (gdy nie działa jako root). Backend wypisuje linie `STEP:`, `PROGRESS:`,
//! `ISO-OK:` i `ERROR:`, które UI pokazuje na żywo.

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use crate::model::IsoPlan;

/// Zdarzenie z procesu budowy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobEvent {
    Line(String),
    Step(String),
    Progress(u8),
    Output(String),
    Finished(Result<PathBuf, String>),
}

/// Uchwyt do działającej budowy.
pub struct Job {
    rx: Receiver<JobEvent>,
    pub pid: Option<u32>,
}

impl Job {
    pub fn drain(&self) -> Vec<JobEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            events.push(event);
        }
        events
    }
}

/// Gotowe polecenie do uruchomienia (testowalne bez procesu).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnPlan {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl SpawnPlan {
    pub fn display(&self) -> String {
        let mut parts = vec![self.program.display().to_string()];
        parts.extend(self.args.iter().cloned());
        parts.join(" ")
    }
}

/// Szuka backendu: zmienna środowiskowa, `PATH`, katalogi systemowe, katalog
/// obok binarki i ścieżka deweloperska z repozytorium.
pub fn locate_backend() -> Option<PathBuf> {
    if let Some(custom) = std::env::var_os("LUNA_ISO_BACKEND").filter(|v| !v.is_empty()) {
        let path = PathBuf::from(custom);
        if path.is_file() {
            return Some(path);
        }
    }

    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            candidates.push(dir.join("luna-iso-backend"));
        }
    }
    candidates.push(PathBuf::from("/usr/libexec/luna/luna-iso-backend"));
    candidates.push(PathBuf::from("/usr/lib/luna/luna-iso-backend"));
    candidates.push(PathBuf::from("/usr/local/libexec/luna/luna-iso-backend"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("luna-iso-backend"));
            candidates.push(dir.join("../libexec/luna/luna-iso-backend"));
            candidates.push(dir.join("../app/luna-iso/luna-iso-backend"));
        }
    }
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("data/luna-iso-backend"));

    candidates.into_iter().find(|path| path.is_file())
}

fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

fn in_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .any(|candidate| candidate.is_file())
}

/// Buduje polecenie bez uruchamiania go.
pub fn build_command(
    backend: &Path,
    plan_path: &Path,
    root: bool,
    pkexec_available: bool,
    backend_executable: bool,
) -> SpawnPlan {
    let mut args = vec!["--plan".to_owned(), plan_path.display().to_string()];
    let program = if backend_executable {
        backend.to_path_buf()
    } else {
        args.insert(0, backend.display().to_string());
        PathBuf::from("/bin/sh")
    };

    if root {
        SpawnPlan { program, args }
    } else if pkexec_available {
        let mut wrapped = Vec::with_capacity(args.len() + 1);
        wrapped.push(program.display().to_string());
        wrapped.extend(args);
        SpawnPlan {
            program: PathBuf::from("pkexec"),
            args: wrapped,
        }
    } else {
        SpawnPlan { program, args }
    }
}

/// Zapisuje plan do prywatnego pliku tymczasowego.
pub fn write_plan_file(plan: &IsoPlan) -> Result<PathBuf, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let path =
        std::env::temp_dir().join(format!("luna-iso-plan-{}-{stamp}.json", std::process::id()));
    std::fs::write(&path, plan.to_backend_json())
        .map_err(|err| format!("cannot write build plan: {err}"))?;
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    Ok(path)
}

fn parse_line(line: String, output: &mut Option<PathBuf>) -> JobEvent {
    let trimmed = line.trim();
    if let Some(value) = trimmed.strip_prefix("PROGRESS:") {
        if let Ok(percent) = value.trim().parse::<f64>() {
            return JobEvent::Progress(percent.clamp(0.0, 100.0) as u8);
        }
    }
    if let Some(value) = trimmed.strip_prefix("STEP:") {
        return JobEvent::Step(value.trim().to_owned());
    }
    if let Some(value) = trimmed.strip_prefix("ISO-OK:") {
        let path = PathBuf::from(value.trim());
        *output = Some(path.clone());
        return JobEvent::Output(path.display().to_string());
    }
    JobEvent::Line(line)
}

/// Uruchamia budowę ISO. Plan trafia do pliku tymczasowego (0600), nie do `argv`.
pub fn start(plan: &IsoPlan) -> Result<Job, String> {
    let backend = locate_backend().ok_or_else(|| {
        crate::translations::t(
            "ISO backend not found (luna-iso-backend). Install it or run from the repository.",
        )
    })?;
    let backend = std::fs::canonicalize(&backend).unwrap_or(backend);
    let root = unsafe { libc::geteuid() } == 0;
    let pkexec = in_path("pkexec");
    if !root && !pkexec {
        return Err(crate::translations::t(
            "pkexec was not found — creating an ISO needs administrator rights.",
        ));
    }

    let plan_path = write_plan_file(plan)?;
    let spawn = build_command(&backend, &plan_path, root, pkexec, is_executable(&backend));
    let mut child = Command::new(&spawn.program)
        .args(&spawn.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            let _ = std::fs::remove_file(&plan_path);
            crate::translations::t_args(
                "Could not start the ISO backend: {error}",
                &[("error", &err.to_string())],
            )
        })?;

    let (tx, rx) = mpsc::channel();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let out_tx = tx.clone();
    let out_reader = stdout.map(|stream| {
        thread::spawn(move || {
            let mut output = None;
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                let event = parse_line(line, &mut output);
                let _ = out_tx.send(event);
            }
        })
    });
    let err_tx = tx.clone();
    let err_reader = stderr.map(|stream| {
        thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                let _ = err_tx.send(JobEvent::Line(line));
            }
        })
    });

    let pid = Some(child.id());
    let expected_output = PathBuf::from(&plan.build.output);
    thread::spawn(move || {
        // Linie są parsowane w app (STEP/PROGRESS) — tutaj tylko sprzątamy.
        let status = child.wait();
        if let Some(handle) = out_reader {
            let _ = handle.join();
        }
        if let Some(handle) = err_reader {
            let _ = handle.join();
        }
        let _ = std::fs::remove_file(&plan_path);
        let result = match status {
            Ok(status) if status.success() => Ok(expected_output),
            Ok(status) => Err(crate::translations::t_args(
                "ISO build failed (exit code {code}).",
                &[("code", &status.code().unwrap_or(-1).to_string())],
            )),
            Err(err) => Err(crate::translations::t_args(
                "Lost contact with the ISO backend: {error}",
                &[("error", &err.to_string())],
            )),
        };
        let _ = tx.send(JobEvent::Finished(result));
    });

    Ok(Job { rx, pid })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> IsoPlan {
        IsoPlan::default()
    }

    #[test]
    fn command_runs_backend_directly_as_root() {
        let spawn = build_command(
            Path::new("/repo/data/backend"),
            Path::new("/tmp/p.json"),
            true,
            true,
            true,
        );
        assert_eq!(spawn.program, PathBuf::from("/repo/data/backend"));
        assert_eq!(spawn.args, vec!["--plan", "/tmp/p.json"]);
    }

    #[test]
    fn command_uses_sh_for_non_executable_backend() {
        let spawn = build_command(
            Path::new("/repo/data/backend"),
            Path::new("/tmp/p.json"),
            true,
            false,
            false,
        );
        assert_eq!(spawn.program, PathBuf::from("/bin/sh"));
        assert_eq!(
            spawn.args,
            vec!["/repo/data/backend", "--plan", "/tmp/p.json"]
        );
    }

    #[test]
    fn command_wraps_in_pkexec_for_non_root() {
        let spawn = build_command(
            Path::new("/usr/libexec/luna/backend"),
            Path::new("/tmp/p.json"),
            false,
            true,
            true,
        );
        assert_eq!(spawn.program, PathBuf::from("pkexec"));
        assert_eq!(
            spawn.args,
            vec!["/usr/libexec/luna/backend", "--plan", "/tmp/p.json"]
        );
    }

    #[test]
    fn progressed_lines_are_parsed() {
        let mut output = None;
        assert_eq!(
            parse_line("PROGRESS: 42".to_owned(), &mut output),
            JobEvent::Progress(42)
        );
        assert_eq!(
            parse_line("STEP: Copying base system".to_owned(), &mut output),
            JobEvent::Step("Copying base system".to_owned())
        );
        assert_eq!(
            parse_line("ISO-OK: /tmp/a.iso".to_owned(), &mut output),
            JobEvent::Output("/tmp/a.iso".to_owned())
        );
        assert_eq!(output, Some(PathBuf::from("/tmp/a.iso")));
        assert_eq!(
            parse_line("hello".to_owned(), &mut output),
            JobEvent::Line("hello".to_owned())
        );
    }

    #[test]
    fn plan_file_is_private_and_contains_json() {
        let path = write_plan_file(&plan()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"repositories\""));
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let _ = std::fs::remove_file(path);
    }
}
