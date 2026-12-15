//! Uruchamianie backendu budowy ISO.
//!
//! Aplikacja nie montuje, nie formatuje i nie uruchamia `mksquashfs`/GRUB-a
//! sama. Zapisuje plan jako JSON i uruchamia `luna-iso-backend` przez `pkexec`
//! (gdy nie działa jako root). Backend wypisuje linie `STEP:`, `PROGRESS:`,
//! `ISO-OK:` i `ERROR:`, które UI pokazuje na żywo.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

use crate::model::IsoPlan;

/// Stan uprawnień administratora.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AuthState {
    #[default]
    Idle,
    /// Trwa pytanie o hasło / backend czeka na plan.
    Pending,
    Granted,
    Denied(String),
}

impl AuthState {
    pub fn is_granted(&self) -> bool {
        matches!(self, Self::Granted)
    }
}

/// Zdarzenie z procesu budowy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobEvent {
    /// Backend wystartował po uwierzytelnieniu i czeka na plan.
    AuthOk,
    /// Nie udało się uzyskać uprawnień administratora.
    AuthFailed(String),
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

/// Szuka backendu: zmienna środowiskowa, katalogi systemowe, katalog obok
/// aplikacji, repozytorium, `PATH`.
///
/// Wybierany jest pierwszy **kompatybilny** kandydat. Stara kopia w
/// `/usr/local/libexec/luna` nie znała protokołu `--plan -`, więc kończyła się
/// kodem 1, zanim aplikacja wysłała plan (patrz [`supports_auth_handshake`]).
pub fn locate_backend() -> Option<PathBuf> {
    if let Some(custom) = std::env::var_os("LUNA_ISO_BACKEND").filter(|v| !v.is_empty()) {
        let path = PathBuf::from(custom);
        if path.is_file() {
            return Some(path);
        }
    }

    let mut candidates = Vec::new();
    // 1. Instalacja systemowa (katalogi zaufane, root-owned).
    candidates.push(PathBuf::from("/usr/libexec/luna/luna-iso-backend"));
    candidates.push(PathBuf::from("/usr/lib/luna/luna-iso-backend"));
    candidates.push(PathBuf::from("/usr/local/libexec/luna/luna-iso-backend"));
    // 2. Backend dostarczony razem z aplikacją (instalacja --user).
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("luna-iso-backend"));
            candidates.push(dir.join("../libexec/luna/luna-iso-backend"));
            candidates.push(dir.join("../app/luna-iso/luna-iso-backend"));
        }
    }
    // 3. Wersja z repozytorium (build deweloperski).
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("data/luna-iso-backend"));
    // 4. Ostatnia szansa: `PATH` (helper roota nie powinien z niego korzystać,
    //    ale zachowujemy zgodność ze starymi instalacjami).
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            candidates.push(dir.join("luna-iso-backend"));
        }
    }

    candidates
        .into_iter()
        .find(|path| path.is_file() && supports_auth_handshake(path))
}

/// Czy backend obsługuje protokół `--plan -` (wypisuje `AUTH-OK`)?
///
/// Stara kopia `luna-iso-backend` przyjmowała tylko **ścieżkę** pliku planu:
/// `--plan -` kończyło się „plan is not a regular file” i kodem 1, zanim
/// aplikacja wysłała plan. UI pokazywało to jako „nie przyznano uprawnień
/// administratora (kod 1)”. Sprawdzamy więc treść skryptu — binarki ufamy bez
/// czytania (brak `AUTH-OK` w źródle nie oznacza braku protokołu).
fn supports_auth_handshake(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    if bytes.iter().any(|byte| *byte == 0) {
        return true; // prawdopodobnie binarka
    }
    let text = String::from_utf8_lossy(&bytes);
    if !text.starts_with("#!") {
        return true;
    }
    // Oceniamy tylko nasz backend; obce wrappery zostawiamy w spokoju.
    if !text.contains("def load_plan") {
        return true;
    }
    text.contains("AUTH-OK")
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

/// Wybiera program uruchamiający backend: sam plik, interpreter z shebangu
/// albo `/bin/sh` jako ostatnia deska ratunku.
///
/// Backend w repozytorium nie ma bitu `x`; uruchamianie go przez `/bin/sh`
/// kończyło się błędem składni, bo to skrypt Pythona.
fn script_runner(backend: &Path) -> (PathBuf, Vec<String>) {
    if let Ok(text) = std::fs::read_to_string(backend) {
        if let Some(spec) = text.lines().next().and_then(|line| line.strip_prefix("#!")) {
            let mut parts = spec.split_whitespace();
            if let Some(program) = parts.next() {
                return (
                    PathBuf::from(program),
                    parts.map(str::to_owned).collect::<Vec<_>>(),
                );
            }
        }
    }
    (PathBuf::from("/bin/sh"), Vec::new())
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
        let (runner, mut prefix) = script_runner(backend);
        prefix.push(backend.display().to_string());
        prefix.extend(args);
        args = prefix;
        runner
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

/// Buduje polecenie backendu czekającego na plan na standardowym wejściu.
pub fn build_auth_command(
    backend: &Path,
    root: bool,
    pkexec_available: bool,
    backend_executable: bool,
) -> SpawnPlan {
    let mut args = vec!["--plan".to_owned(), "-".to_owned()];
    let program = if backend_executable {
        backend.to_path_buf()
    } else {
        let (runner, mut prefix) = script_runner(backend);
        prefix.push(backend.display().to_string());
        prefix.extend(args);
        args = prefix;
        runner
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
    if trimmed == "AUTH-OK" {
        return JobEvent::AuthOk;
    }
    JobEvent::Line(line)
}

/// Uchwyt do uprawnionego backendu czekającego na plan.
///
/// Dzięki temu hasło administratora pytamy **raz, przy starcie**, a nie dopiero
/// przy budowie. Proces kończy się po wysłaniu planu albo po zamknięciu okna.
pub struct Authorization {
    rx: Option<Receiver<JobEvent>>,
    stdin: Option<ChildStdin>,
    pid: u32,
    started: bool,
    plan_sent: Arc<AtomicBool>,
    expected: Arc<Mutex<Option<PathBuf>>>,
}

impl Authorization {
    pub fn drain(&self) -> Vec<JobEvent> {
        let mut events = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(event) = rx.try_recv() {
                events.push(event);
            }
        }
        events
    }

    /// Wysyła plan do czekającego backendu i zamienia uchwyt w zadanie budowy.
    pub fn start(mut self, plan: &IsoPlan) -> Result<Job, String> {
        let mut stdin = self.stdin.take().ok_or_else(|| {
            crate::translations::t("The privileged ISO backend is no longer available.")
        })?;
        let json = plan.to_backend_json();
        stdin
            .write_all(json.as_bytes())
            .and_then(|_| stdin.write_all(b"\n"))
            .and_then(|_| stdin.flush())
            .map_err(|err| {
                crate::translations::t_args(
                    "Could not send the build plan: {error}",
                    &[("error", &err.to_string())],
                )
            })?;
        drop(stdin);
        if let Ok(mut expected) = self.expected.lock() {
            *expected = Some(PathBuf::from(&plan.build.output));
        }
        self.plan_sent.store(true, Ordering::SeqCst);
        self.started = true;
        let rx = self.rx.take().ok_or_else(|| {
            crate::translations::t("The ISO backend stopped before the build started.")
        })?;
        Ok(Job {
            rx,
            pid: Some(self.pid),
        })
    }
}

impl Drop for Authorization {
    fn drop(&mut self) {
        // Anulowanie kreatora przed budową nie może zostawić uprzywilejowanego
        // procesu w tle.
        if !self.started {
            unsafe {
                libc::kill(self.pid as libc::pid_t, libc::SIGTERM);
            }
        }
    }
}

/// Uruchamia backend przez `pkexec` (albo wprost jako root) i czeka, aż będzie
/// gotowy przyjąć plan. `AUTH-OK` z backendu oznacza, że autoryzacja się udała.
pub fn spawn_authorization() -> Result<Authorization, String> {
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

    let spawn = build_auth_command(&backend, root, pkexec, is_executable(&backend));
    let mut child = Command::new(&spawn.program)
        .args(&spawn.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            crate::translations::t_args(
                "Could not start the ISO backend: {error}",
                &[("error", &err.to_string())],
            )
        })?;

    let (tx, rx) = mpsc::channel();
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let pid = child.id();
    let err_tail = Arc::new(Mutex::new(Vec::<String>::new()));
    let out_tail = Arc::new(Mutex::new(Vec::<String>::new()));

    let out_tx = tx.clone();
    let out_reader_tail = Arc::clone(&out_tail);
    let out_reader = stdout.map(|stream| {
        thread::spawn(move || {
            let mut output = None;
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                if !line.trim().is_empty() {
                    if let Ok(mut tail) = out_reader_tail.lock() {
                        tail.push(line.clone());
                        if tail.len() > 8 {
                            tail.remove(0);
                        }
                    }
                }
                let event = parse_line(line, &mut output);
                let _ = out_tx.send(event);
            }
        })
    });
    let err_tx = tx.clone();
    let reader_tail = Arc::clone(&err_tail);
    let err_reader = stderr.map(|stream| {
        thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                if let Ok(mut tail) = reader_tail.lock() {
                    tail.push(line.clone());
                    if tail.len() > 8 {
                        tail.remove(0);
                    }
                }
                let _ = err_tx.send(JobEvent::Line(line));
            }
        })
    });

    let plan_sent = Arc::new(AtomicBool::new(false));
    let expected = Arc::new(Mutex::new(None));
    let waiter_sent = Arc::clone(&plan_sent);
    let waiter_expected = Arc::clone(&expected);
    let waiter_tail = Arc::clone(&err_tail);
    let waiter_out = Arc::clone(&out_tail);
    thread::spawn(move || {
        let status = child.wait();
        if let Some(handle) = out_reader {
            let _ = handle.join();
        }
        if let Some(handle) = err_reader {
            let _ = handle.join();
        }
        if !waiter_sent.load(Ordering::SeqCst) {
            let stderr_tail = waiter_tail
                .lock()
                .map(|lines| lines.join(" "))
                .unwrap_or_default();
            let stdout_tail = waiter_out
                .lock()
                .map(|lines| lines.join(" "))
                .unwrap_or_default();
            let code = status
                .as_ref()
                .ok()
                .and_then(|status| status.code())
                .unwrap_or(-1);
            // Backend, który coś wypisał, zdążył wystartować — to nie jest brak
            // uprawnień. Pokazujemy jego komunikat zamiast mylącego „kod 1”.
            let message = if !stderr_tail.is_empty() {
                stderr_tail
            } else if !stdout_tail.is_empty() {
                stdout_tail
            } else {
                crate::translations::t_args(
                    "Administrator rights were not granted (exit code {code}).",
                    &[("code", &code.to_string())],
                )
            };
            let _ = tx.send(JobEvent::AuthFailed(message));
            return;
        }
        let expected = waiter_expected
            .lock()
            .ok()
            .and_then(|path| path.clone())
            .unwrap_or_default();
        let result = match status {
            Ok(status) if status.success() => Ok(expected),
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

    Ok(Authorization {
        rx: Some(rx),
        stdin,
        pid,
        started: false,
        plan_sent,
        expected,
    })
}

/// Uruchamia budowę ISO (z nowym uwierzytelnieniem, gdy brak trwałego uchwytu).
pub fn start(plan: &IsoPlan) -> Result<Job, String> {
    spawn_authorization()?.start(plan)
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
    fn auth_command_waits_for_stdin_via_pkexec() {
        let spawn = build_auth_command(Path::new("/usr/libexec/luna/backend"), false, true, true);
        assert_eq!(spawn.program, PathBuf::from("pkexec"));
        assert_eq!(spawn.args, vec!["/usr/libexec/luna/backend", "--plan", "-"]);
    }

    #[test]
    fn locate_backend_supports_the_auth_handshake() {
        // Wybrany backend musi znać `--plan -`; inaczej stara kopia systemowa
        // kończy się kodem 1 i UI mylnie melduje brak uprawnień.
        if let Some(path) = locate_backend() {
            assert!(
                supports_auth_handshake(&path),
                "wybrany backend nie zna protokołu --plan -: {}",
                path.display()
            );
        }
    }

    #[test]
    fn stale_script_backend_is_rejected() {
        let path =
            std::env::temp_dir().join(format!("luna-iso-stale-backend-{}.py", std::process::id()));
        // Stara kopia: czyta plan jako ścieżkę i nie ma AUTH-OK.
        std::fs::write(
            &path,
            "#!/usr/bin/env python3\ndef load_plan(path):\n    pass\n",
        )
        .unwrap();
        assert!(!supports_auth_handshake(&path));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn auth_ok_is_parsed() {
        let mut output = None;
        assert_eq!(
            parse_line("AUTH-OK".to_owned(), &mut output),
            JobEvent::AuthOk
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
