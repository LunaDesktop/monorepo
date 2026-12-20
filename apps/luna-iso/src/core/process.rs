//! Bezpieczne uruchamianie procesów: bez powłoki, z walidacją programu,
//! czystym środowiskiem, logowaniem, limitem czasu i anulowaniem.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use crate::core::error::{LunaError, Result};
use crate::core::event::{BuildEvent, LogLevel, LogLine};

/// Katalogi zaufane dla programów uruchamianych przez backend.
/// Nie używamy `PATH` odziedziczonego po użytkowniku.
pub const TRUSTED_DIRS: &[&str] = &[
    "/usr/local/sbin",
    "/usr/local/bin",
    "/usr/sbin",
    "/usr/bin",
    "/sbin",
    "/bin",
];

pub const TRUSTED_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

fn is_executable(path: &Path) -> bool {
    match std::fs::metadata(path) {
        Ok(meta) => meta.is_file() && (meta.permissions().mode() & 0o111 != 0),
        Err(_) => false,
    }
}

/// Rozwiązuje nazwę programu w zaufanych katalogach systemowych.
pub fn find_trusted(program: &str) -> Option<PathBuf> {
    if program.is_empty() || program.contains('\0') {
        return None;
    }
    let path = Path::new(program);
    if path.is_absolute() {
        return is_executable(path).then(|| path.to_path_buf());
    }
    if program.contains('/') {
        return None;
    }
    TRUSTED_DIRS
        .iter()
        .map(|dir| Path::new(dir).join(program))
        .find(|candidate| is_executable(candidate))
}

fn resolve_program(program: &str, dry_run: bool) -> Result<PathBuf> {
    if let Some(found) = find_trusted(program) {
        return Ok(found);
    }
    if dry_run {
        return Ok(PathBuf::from(program));
    }
    Err(LunaError::MissingTool(program.to_owned()))
}

/// Opis polecenia. Argumenty są zawsze przekazywane jako osobne elementy
/// (bez interpolacji powłoki).
#[derive(Debug, Clone)]
pub struct ProcessSpec {
    pub program: String,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(OsString, OsString)>,
    pub timeout: Option<Duration>,
    pub stdin: Option<String>,
}

impl ProcessSpec {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            timeout: None,
            stdin: None,
        }
    }

    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn cwd(mut self, path: impl Into<PathBuf>) -> Self {
        self.cwd = Some(path.into());
        self
    }

    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    pub fn stdin(mut self, input: impl Into<String>) -> Self {
        self.stdin = Some(input.into());
        self
    }

    /// Czytelna reprezentacja polecenia do logu i trybu dry-run.
    pub fn display(&self) -> String {
        let mut out = String::new();
        out.push_str(&self.program);
        for arg in &self.args {
            out.push(' ');
            out.push_str(&shell_quote(&arg.to_string_lossy()));
        }
        out
    }
}

fn shell_quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=+,@%".contains(c))
    {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProcessResult {
    pub success: bool,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub dry_run: bool,
    pub timed_out: bool,
    pub cancelled: bool,
}

impl ProcessResult {
    pub fn stdout_trimmed(&self) -> &str {
        self.stdout.trim()
    }

    pub fn last_error_line(&self) -> Option<&str> {
        self.stderr
            .lines()
            .rev()
            .chain(self.stdout.lines().rev())
            .map(str::trim)
            .find(|line| !line.is_empty())
    }
}

/// Wykonawca poleceń współdzielony przez silniki. W trybie dry-run nic nie
/// uruchamia, tylko opisuje planowane polecenia.
#[derive(Clone)]
pub struct Runner {
    dry_run: bool,
    cancel: Option<Arc<AtomicBool>>,
    events: Option<Sender<BuildEvent>>,
    verbose: bool,
}

impl Runner {
    pub fn new(
        dry_run: bool,
        cancel: Option<Arc<AtomicBool>>,
        events: Option<Sender<BuildEvent>>,
    ) -> Self {
        Self {
            dry_run,
            cancel,
            events,
            verbose: false,
        }
    }

    pub fn with_verbose(mut self, verbose: bool) -> Self {
        self.verbose = verbose;
        self
    }

    pub fn dry_run(&self) -> bool {
        self.dry_run
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .map(|flag| flag.load(Ordering::SeqCst))
            .unwrap_or(false)
    }

    fn check_cancel(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(LunaError::Cancelled)
        } else {
            Ok(())
        }
    }

    pub fn emit(&self, event: BuildEvent) {
        if let Some(tx) = &self.events {
            let _ = tx.send(event);
        }
    }

    pub fn progress(&self, percent: u8, message: impl Into<String>) {
        self.emit(BuildEvent::Progress {
            percent: percent.min(100),
            message: message.into(),
        });
    }

    pub fn step(&self, title: impl Into<String>, detail: impl Into<String>) {
        self.emit(BuildEvent::Step {
            title: title.into(),
            detail: detail.into(),
        });
    }

    pub fn log(&self, level: LogLevel, message: impl Into<String>) {
        let message = message.into();
        match level {
            LogLevel::Error => tracing::error!(target: "luna_iso", "{}", message),
            LogLevel::Warn => tracing::warn!(target: "luna_iso", "{}", message),
            LogLevel::Debug => tracing::debug!(target: "luna_iso", "{}", message),
            LogLevel::Info => tracing::info!(target: "luna_iso", "{}", message),
        }
        if let Some(tx) = &self.events {
            let _ = tx.send(BuildEvent::Log(LogLine::new(level, message)));
        }
    }

    /// Uruchamia polecenie i zwraca błąd dla niezerowego kodu wyjścia.
    pub fn run(&self, spec: &ProcessSpec) -> Result<ProcessResult> {
        let result = self.run_raw(spec)?;
        if result.dry_run || result.success {
            return Ok(result);
        }
        if result.cancelled {
            return Err(LunaError::Cancelled);
        }
        if result.timed_out {
            return Err(LunaError::Command(format!(
                "przekroczono limit czasu: {}",
                spec.display()
            )));
        }
        let detail = result
            .last_error_line()
            .unwrap_or("brak komunikatu błędu")
            .to_owned();
        Err(LunaError::Command(format!(
            "{} (kod {:?}): {}",
            spec.program, result.code, detail
        )))
    }

    /// Uruchamia polecenie i zwraca wynik nawet przy niezerowym kodzie.
    pub fn run_allow_fail(&self, spec: &ProcessSpec) -> Result<ProcessResult> {
        self.run_raw(spec)
    }

    fn run_raw(&self, spec: &ProcessSpec) -> Result<ProcessResult> {
        self.check_cancel()?;

        let display = spec.display();
        self.log(LogLevel::Info, format!("+ {display}"));

        let program = resolve_program(&spec.program, self.dry_run)?;
        if self.dry_run {
            let exists =
                find_trusted(&spec.program).is_some() || Path::new(&spec.program).is_file();
            let note = if exists {
                String::new()
            } else {
                format!(" (uwaga: brak narzędzia {:?})", spec.program)
            };
            return Ok(ProcessResult {
                success: true,
                code: Some(0),
                stdout: format!("[dry-run] {display}{note}\n"),
                stderr: String::new(),
                dry_run: true,
                timed_out: false,
                cancelled: false,
            });
        }

        let mut command = Command::new(&program);
        command
            .args(&spec.args)
            .env_clear()
            .env("PATH", TRUSTED_PATH)
            .env(
                "HOME",
                if crate::security::is_root() {
                    "/root"
                } else {
                    "/tmp"
                },
            )
            .env("LANG", "C.UTF-8")
            .env("LC_ALL", "C.UTF-8")
            .env("TMPDIR", "/var/tmp")
            .stdin(if spec.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(cwd) = &spec.cwd {
            command.current_dir(cwd);
        }
        for (key, value) in &spec.env {
            command.env(key, value);
        }
        // Własna grupa procesów, aby anulowanie zabijało também dzieci.
        unsafe {
            command.pre_exec(|| {
                libc::setpgid(0, 0);
                Ok(())
            });
        }

        let mut child = command.spawn().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                LunaError::MissingTool(spec.program.clone())
            } else {
                LunaError::Io(error)
            }
        })?;

        if let Some(input) = &spec.stdin {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(input.as_bytes());
            }
        }

        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();
        let events_tx = self.events.clone();
        let collect = !self.verbose && events_tx.is_none();
        let stdout_handle = thread::spawn(move || {
            read_pipe(stdout_pipe, events_tx.clone(), LogLevel::Info, collect)
        });
        let events_rx = self.events.clone();
        let stderr_handle =
            thread::spawn(move || read_pipe(stderr_pipe, events_rx, LogLevel::Info, collect));

        let started = Instant::now();
        let mut timed_out = false;
        let mut cancelled = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {}
                Err(error) => return Err(LunaError::Io(error)),
            }
            if self.is_cancelled() {
                cancelled = true;
                kill_child_group(&mut child);
                break child.wait().ok();
            }
            if let Some(limit) = spec.timeout {
                if started.elapsed() > limit {
                    timed_out = true;
                    kill_child_group(&mut child);
                    break child.wait().ok();
                }
            }
            thread::sleep(Duration::from_millis(40));
        };

        let stdout = stdout_handle.join().unwrap_or_default();
        let stderr = stderr_handle.join().unwrap_or_default();
        let code = status.and_then(|s| s.code());
        Ok(ProcessResult {
            success: !cancelled && !timed_out && code == Some(0),
            code,
            stdout,
            stderr,
            dry_run: false,
            timed_out,
            cancelled,
        })
    }
}

fn kill_child_group(child: &mut Child) {
    let pid = child.id() as i32;
    if pid > 0 {
        unsafe {
            libc::kill(-pid, libc::SIGTERM);
        }
        thread::sleep(Duration::from_millis(150));
        if matches!(child.try_wait(), Ok(None)) {
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
                libc::kill(pid, libc::SIGKILL);
            }
        }
    }
    let _ = child.kill();
}

fn read_pipe<R: Read>(
    pipe: Option<R>,
    events: Option<Sender<BuildEvent>>,
    level: LogLevel,
    collect: bool,
) -> String {
    let Some(pipe) = pipe else {
        return String::new();
    };
    let mut output = String::new();
    let mut reader = BufReader::new(pipe);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let trimmed = line.trim_end_matches(['\r', '\n']);
                if collect || events.is_some() {
                    output.push_str(trimmed);
                    output.push('\n');
                }
                if let Some(tx) = &events {
                    let _ = tx.send(BuildEvent::Log(LogLine::new(level, trimmed.to_owned())));
                }
            }
            Err(_) => break,
        }
    }
    output
}

/// Szybkie uruchomienie polecenia bez zdarzeń i bez trybu dry-run (do
/// wykrywania systemu / odczytu metadanych).
pub fn run_capture(program: &str, args: &[&str], timeout: Duration) -> Result<ProcessResult> {
    let spec = ProcessSpec::new(program)
        .args(args.iter().copied())
        .timeout(timeout);
    let runner = Runner::new(false, None, None);
    runner.run_allow_fail(&spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_system_binary_in_trusted_path() {
        assert!(find_trusted("tar").is_some());
        assert!(find_trusted("definitely-not-a-real-binary-xyz").is_none());
        assert!(find_trusted("../bin/sh").is_none());
    }

    #[test]
    fn dry_run_does_not_execute() {
        let marker = tempfile::NamedTempFile::new().unwrap();
        let path = marker.path().to_owned();
        let spec = ProcessSpec::new("touch").arg(&path);
        let runner = Runner::new(true, None, None);
        let result = runner.run(&spec).unwrap();
        assert!(result.dry_run);
        assert!(result.stdout.contains("dry-run"));
    }

    #[test]
    fn arguments_are_not_shell_interpolated() {
        let runner = Runner::new(false, None, None);
        let spec = ProcessSpec::new("printf")
            .arg("%s")
            .arg("; echo hacked")
            .timeout(Duration::from_secs(5));
        let result = runner.run(&spec).unwrap();
        assert_eq!(result.stdout.trim_end(), "; echo hacked");
    }

    #[test]
    fn nonzero_exit_returns_error() {
        let runner = Runner::new(false, None, None);
        let spec = ProcessSpec::new("false");
        assert!(runner.run(&spec).is_err());
    }

    #[test]
    fn timeout_kills_process() {
        let runner = Runner::new(false, None, None);
        let spec = ProcessSpec::new("sleep")
            .arg("5")
            .timeout(Duration::from_millis(150));
        let result = runner.run_allow_fail(&spec).unwrap();
        assert!(result.timed_out);
        assert!(!result.success);
    }
}
