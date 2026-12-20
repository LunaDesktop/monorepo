//! Orkiestracja budowy (MVP): preflight, rootfs, ISO, weryfikacja, protokół
//! procesu uprzywilejowanego i historia buildów.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::core::{
    BuildEvent, BuildRecord, LogLevel, LogLine, LunaError, Result, Runner, find_trusted,
};
use crate::iso::{self, IsoBuildReport};
use crate::packages;
use crate::profiles::{BuildMode, Profile};
use crate::rootfs::{self, RootfsBuildResult, RootfsLayout, RootfsRequest, ValidationReport};
use crate::security;

/// Plan przekazywany procesowi uprzywilejowanemu (JSON, uprawnienia 0600).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildPlanFile {
    pub profile: Profile,
    #[serde(default)]
    pub dry_run: bool,
}

pub struct BuildInput {
    pub profile: Profile,
    pub dry_run: bool,
    pub cancel: Arc<AtomicBool>,
    pub events: Option<Sender<BuildEvent>>,
}

#[derive(Debug, Clone)]
pub struct BuildOutcome {
    pub record: BuildRecord,
    pub validation: ValidationReport,
    pub iso: Option<IsoBuildReport>,
    pub rootfs: Option<RootfsBuildResult>,
}

fn required_tools(profile: &Profile) -> Vec<&'static str> {
    let mut tools = vec!["xorriso", "mksquashfs", "grub-mkimage", "tar", "dracut"];
    if profile.base.mode == BuildMode::Snapshot {
        tools.push("rsync");
    } else {
        tools.push("curl");
    }
    if !profile.live.live_password.trim().is_empty() {
        tools.push("openssl");
    }
    tools
}

fn preflight(profile: &Profile, runner: &Runner) -> Result<()> {
    let i18n = crate::i18n::from_config();
    let issues = profile.validate();
    let blocking: Vec<String> = issues
        .iter()
        .filter(|i| i.blocking)
        .map(|i| format!("{}: {}", i.field, i.localized(&i18n)))
        .collect();
    if !blocking.is_empty() {
        return Err(LunaError::Validation(blocking.join("; ")));
    }
    for issue in issues.iter().filter(|i| !i.blocking) {
        runner.log(
            LogLevel::Warn,
            format!("Profil ({}): {}", issue.field, issue.localized(&i18n)),
        );
    }
    let mut missing = Vec::new();
    for tool in required_tools(profile) {
        if find_trusted(tool).is_none() {
            missing.push(tool);
        }
    }
    if !missing.is_empty() {
        if runner.dry_run() {
            runner.log(
                LogLevel::Warn,
                format!(
                    "[dry-run] brak narzędzi na hoście: {} (rzeczywista budowa wymaga ich)",
                    missing.join(", ")
                ),
            );
        } else {
            return Err(LunaError::MissingTool(missing.join(", ")));
        }
    }
    if !runner.dry_run() && !security::is_root() {
        return Err(LunaError::Permission(
            "rzeczywista budowa wymaga roota (uruchom przez pkexec)".into(),
        ));
    }
    Ok(())
}

/// Główny silnik budowy (dry-run w GUI lub pełna budowa jako root).
pub fn run_build(input: BuildInput) -> Result<BuildOutcome> {
    let started = Instant::now();
    let runner = Runner::new(
        input.dry_run,
        Some(input.cancel.clone()),
        input.events.clone(),
    )
    .with_verbose(input.profile.build.verbose_logging);
    let profile = input.profile.clone();

    runner.step(
        "Preflight",
        format!(
            "Profil {}, tryb {}, dry-run={}",
            profile.identity.name,
            profile.base.mode.label(),
            input.dry_run
        ),
    );
    runner.progress(2, "Preflight i walidacja profilu");

    let result = (|| -> Result<BuildOutcome> {
        preflight(&profile, &runner)?;

        let source_root = profile.base.source_root.clone();
        let preferred = if profile.base.package_manager.is_empty() {
            None
        } else {
            Some(profile.base.package_manager.as_str())
        };
        let backend =
            packages::select_backend(&source_root, preferred, profile.build.verify_signatures)?;
        runner.log(
            LogLevel::Info,
            format!(
                "Backend pakietów: {} ({})",
                backend.display_name(),
                backend.id()
            ),
        );
        let catalog = packages::load_catalog(backend.as_ref())?;
        runner.log(
            LogLevel::Info,
            format!(
                "Katalog: {} zainstalowanych, {} dostępnych, {} krytycznych",
                catalog.installed_count(),
                catalog.available_count(),
                catalog.analyzed.iter().filter(|a| a.critical).count()
            ),
        );
        runner.progress(6, "Katalog pakietów załadowany");

        let workspace = security::Workspace::create(
            profile.build.work_dir.as_deref(),
            input.dry_run,
            profile.build.keep_work_dir,
        )?;
        let layout = RootfsLayout::new(workspace.path());
        runner.log(
            LogLevel::Info,
            format!("Katalog roboczy: {}", workspace.path().display()),
        );

        runner.step("RootFS", "Przygotowanie rootfs i pakietów");
        let rootfs_result = rootfs::build_rootfs(RootfsRequest {
            profile: &profile,
            catalog: &catalog,
            backend: backend.as_ref(),
            layout: &layout,
            runner: &runner,
        })?;
        for note in &rootfs_result.notes {
            runner.log(LogLevel::Info, format!("RootFS: {note}"));
        }
        runner.progress(62, "Rootfs gotowy");

        if !rootfs_result.validation.ok() {
            let failures: Vec<String> = rootfs_result
                .validation
                .failures()
                .into_iter()
                .map(|c| format!("{}: {}", c.name, c.detail))
                .collect();
            return Err(LunaError::Validation(format!(
                "walidacja rootfs nie powiodła się: {}",
                failures.join("; ")
            )));
        }

        let output_iso = profile.iso.output_dir.join(&profile.iso.filename);
        runner.step("ISO", format!("Budowa {}", output_iso.display()));
        runner.progress(64, "Przygotowanie SquashFS i bootloadera");
        let iso_report = iso::build_iso(
            &profile,
            &layout.rootfs,
            &layout.iso_dir,
            &output_iso,
            &runner,
        )?;

        let mut record = BuildRecord::new(
            profile.identity.name.clone(),
            format!("{:?}", profile.base.mode),
            input.dry_run,
        );
        record.success = true;
        record.output_path = Some(iso_report.iso_path.display().to_string());
        record.sha256 = iso_report.sha256.clone();
        record.size_bytes = iso_report.size_bytes;
        record.duration_secs = started.elapsed().as_secs_f64();
        record.message = if input.dry_run {
            "Dry run zakończony — nic nie zapisano".into()
        } else if iso_report.verified {
            "ISO zbudowane i zweryfikowane (ISO9660 magic + SHA-256)".into()
        } else {
            "ISO zbudowane, ale weryfikacja ISO9660 nie powiodła się".into()
        };

        runner.step("Zakończono", record.message.clone());
        runner.progress(100, "Budowa zakończona");

        Ok(BuildOutcome {
            record,
            validation: rootfs_result.validation.clone(),
            iso: Some(iso_report),
            rootfs: Some(rootfs_result),
        })
    })();

    match &result {
        Ok(outcome) => runner.emit(BuildEvent::Completed(outcome.record.clone())),
        Err(LunaError::Cancelled) => runner.emit(BuildEvent::Cancelled),
        Err(error) => runner.emit(BuildEvent::Failed(error.to_string())),
    }
    result
}

// ---------------------------------------------------------------------------
// Protokół procesu headless (pkexec)
// ---------------------------------------------------------------------------

pub fn encode_event(event: &BuildEvent) -> String {
    match event {
        BuildEvent::Step { title, detail } => format!("STEP: {title}\t{detail}"),
        BuildEvent::Progress { percent, message } => format!("PROGRESS: {percent}\t{message}"),
        BuildEvent::Log(line) => format!("LOG: {}\t{}", line.level.as_str(), line.message),
        BuildEvent::Validation(checks) => checks
            .iter()
            .map(|(name, ok, detail)| {
                format!(
                    "VALIDATION: {}\t{}\t{}",
                    if *ok { "ok" } else { "fail" },
                    name,
                    detail.replace(['\t', '\n'], " ")
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        BuildEvent::Completed(record) => format!(
            "COMPLETED: {}",
            serde_json::to_string(record).unwrap_or_else(|_| "{}".into())
        ),
        BuildEvent::Failed(message) => format!("FAILED: {}", message.replace('\n', " ")),
        BuildEvent::Cancelled => "CANCELLED".into(),
    }
}

pub fn parse_worker_line(line: &str) -> Option<BuildEvent> {
    let line = line.trim_end_matches(['\r', '\n']);
    if line == "CANCELLED" {
        return Some(BuildEvent::Cancelled);
    }
    if let Some(rest) = line.strip_prefix("STEP: ") {
        let (title, detail) = rest.split_once('\t').unwrap_or((rest, ""));
        return Some(BuildEvent::Step {
            title: title.to_owned(),
            detail: detail.to_owned(),
        });
    }
    if let Some(rest) = line.strip_prefix("PROGRESS: ") {
        let (percent, message) = rest.split_once('\t').unwrap_or((rest, ""));
        let percent: u8 = percent.trim().parse().unwrap_or(0);
        return Some(BuildEvent::Progress {
            percent,
            message: message.to_owned(),
        });
    }
    if let Some(rest) = line.strip_prefix("LOG: ") {
        let (level, message) = rest.split_once('\t').unwrap_or(("INFO", rest));
        return Some(BuildEvent::Log(LogLine::new(
            LogLevel::parse(level),
            message.to_owned(),
        )));
    }
    if let Some(rest) = line.strip_prefix("VALIDATION: ") {
        let mut parts = rest.splitn(3, '\t');
        let status = parts.next().unwrap_or("fail");
        let name = parts.next().unwrap_or("check").to_owned();
        let detail = parts.next().unwrap_or("").to_owned();
        return Some(BuildEvent::Validation(vec![(name, status == "ok", detail)]));
    }
    if let Some(rest) = line.strip_prefix("COMPLETED: ") {
        match serde_json::from_str::<BuildRecord>(rest) {
            Ok(record) => return Some(BuildEvent::Completed(record)),
            Err(error) => {
                return Some(BuildEvent::Failed(format!(
                    "nieprawidłowy rekord COMPLETED: {error}"
                )));
            }
        }
    }
    if let Some(rest) = line.strip_prefix("FAILED: ") {
        return Some(BuildEvent::Failed(rest.to_owned()));
    }
    None
}

pub fn print_worker_event(event: &BuildEvent) {
    let encoded = encode_event(event);
    if !encoded.is_empty() {
        println!("{encoded}");
    }
    let _ = std::io::stdout().flush();
}

pub fn run_headless_plan(plan_path: &Path, dry_run_override: Option<bool>) -> Result<BuildOutcome> {
    let content = std::fs::read_to_string(plan_path).map_err(|error| {
        print_worker_event(&BuildEvent::Failed(format!(
            "nie można odczytać planu {}: {error}",
            plan_path.display()
        )));
        LunaError::Io(error)
    })?;
    let plan: BuildPlanFile = serde_json::from_str(&content).map_err(|error| {
        print_worker_event(&BuildEvent::Failed(format!(
            "nieprawidłowy plan JSON: {error}"
        )));
        LunaError::Json(error)
    })?;
    let dry_run = dry_run_override.unwrap_or(plan.dry_run);
    let (tx, rx): (Sender<BuildEvent>, Receiver<BuildEvent>) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let handle = thread::spawn(move || {
        run_build(BuildInput {
            profile: plan.profile,
            dry_run,
            cancel,
            events: Some(tx),
        })
    });
    for event in rx {
        print_worker_event(&event);
    }
    handle.join().map_err(|_| {
        let error = LunaError::Other("wątek budowy panikował".into());
        print_worker_event(&BuildEvent::Failed(error.to_string()));
        error
    })?
}

// ---------------------------------------------------------------------------
// Uruchamianie budowy z GUI (dry-run lub pkexec)
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct CancelHandle {
    flag: Arc<AtomicBool>,
    pid: Arc<Mutex<Option<u32>>>,
}

impl CancelHandle {
    pub fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
            pid: Arc::new(Mutex::new(None)),
        }
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
        if let Ok(pid) = self.pid.lock() {
            if let Some(pid) = *pid {
                let pid = pid as i32;
                if pid > 0 {
                    unsafe {
                        libc::kill(-pid, libc::SIGTERM);
                        libc::kill(pid, libc::SIGTERM);
                    }
                }
            }
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

impl Default for CancelHandle {
    fn default() -> Self {
        Self::new()
    }
}

pub struct BuildJobHandle {
    pub rx: Receiver<BuildEvent>,
    pub cancel: CancelHandle,
}

impl BuildJobHandle {
    pub fn drain(&self) -> Vec<BuildEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            events.push(event);
        }
        events
    }
}

pub fn spawn_build(plan: BuildPlanFile) -> Result<BuildJobHandle> {
    let (tx, rx) = mpsc::channel();
    let cancel = CancelHandle::new();

    let use_direct = plan.dry_run || security::is_root();
    if use_direct {
        let cancel_flag = cancel.flag.clone();
        let dry_run = plan.dry_run;
        thread::spawn(move || {
            let input = BuildInput {
                profile: plan.profile,
                dry_run,
                cancel: cancel_flag,
                events: Some(tx.clone()),
            };
            if let Err(error) = run_build(input) {
                let _ = tx.send(BuildEvent::Failed(error.to_string()));
            }
        });
        return Ok(BuildJobHandle { rx, cancel });
    }

    let plan_json = serde_json::to_string_pretty(&plan)?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let plan_path = PathBuf::from(format!(
        "/var/tmp/luna-iso-plan-{}-{}.json",
        std::process::id(),
        stamp
    ));
    security::write_private_file(&plan_path, plan_json.as_bytes())?;
    let exe = std::env::current_exe()
        .map_err(|e| LunaError::Other(format!("nie można ustalić ścieżki programu: {e}")))?;
    let pkexec = find_trusted("pkexec").ok_or_else(|| LunaError::MissingTool("pkexec".into()))?;

    let cancel_clone = cancel.clone();
    let plan_path_clone = plan_path.clone();
    thread::spawn(move || {
        let result = run_privileged(&pkexec, &exe, &plan_path_clone, &cancel_clone, tx.clone());
        if let Err(error) = result {
            let _ = tx.send(BuildEvent::Failed(error.to_string()));
        }
        let _ = std::fs::remove_file(&plan_path_clone);
    });

    Ok(BuildJobHandle { rx, cancel })
}

fn run_privileged(
    pkexec: &Path,
    exe: &Path,
    plan_path: &Path,
    cancel: &CancelHandle,
    tx: Sender<BuildEvent>,
) -> Result<()> {
    let mut command = Command::new(pkexec);
    command
        .arg(exe)
        .arg("--build-plan")
        .arg(plan_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    unsafe {
        command.pre_exec(|| {
            libc::setpgid(0, 0);
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    if let Ok(mut guard) = cancel.pid.lock() {
        *guard = Some(child.id());
    }
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let terminal = Arc::new(AtomicBool::new(false));
    let tx_out = tx.clone();
    let terminal_out = terminal.clone();
    let stdout_handle = thread::spawn(move || {
        if let Some(pipe) = stdout_pipe {
            let reader = BufReader::new(pipe);
            for line in reader.lines().map_while(std::result::Result::ok) {
                if let Some(event) = parse_worker_line(&line) {
                    if matches!(
                        event,
                        BuildEvent::Completed(_) | BuildEvent::Failed(_) | BuildEvent::Cancelled
                    ) {
                        terminal_out.store(true, Ordering::SeqCst);
                    }
                    let _ = tx_out.send(event);
                } else if !line.trim().is_empty() {
                    let _ = tx_out.send(BuildEvent::Log(LogLine::new(LogLevel::Info, line)));
                }
            }
        }
    });
    let tx_err = tx.clone();
    let stderr_handle = thread::spawn(move || {
        if let Some(pipe) = stderr_pipe {
            let reader = BufReader::new(pipe);
            for line in reader.lines().map_while(std::result::Result::ok) {
                if !line.trim().is_empty() {
                    let _ = tx_err.send(BuildEvent::Log(LogLine::new(LogLevel::Warn, line)));
                }
            }
        }
    });

    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(error) => return Err(LunaError::Io(error)),
        }
        if cancel.is_cancelled() {
            let pid = child.id() as i32;
            unsafe {
                libc::kill(-pid, libc::SIGTERM);
                libc::kill(pid, libc::SIGTERM);
            }
            thread::sleep(std::time::Duration::from_millis(150));
            let _ = child.kill();
            let _ = child.wait();
            let _ = tx.send(BuildEvent::Cancelled);
            terminal.store(true, Ordering::SeqCst);
            break None;
        }
        thread::sleep(std::time::Duration::from_millis(60));
    };
    let _ = stdout_handle.join();
    let _ = stderr_handle.join();
    if let Some(status) = status {
        if !status.success() && !terminal.load(Ordering::SeqCst) {
            let _ = tx.send(BuildEvent::Failed(format!(
                "pkexec zakończył się kodem {:?} (odmowa uprawnień lub błąd procesu)",
                status.code()
            )));
        }
    }
    if let Ok(mut guard) = cancel.pid.lock() {
        *guard = None;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Historia buildów
// ---------------------------------------------------------------------------

pub fn history_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from("/var/tmp"));
    base.join("luna-iso/history.json")
}

pub fn load_history() -> Vec<BuildRecord> {
    std::fs::read_to_string(history_path())
        .ok()
        .and_then(|content| serde_json::from_str::<Vec<BuildRecord>>(&content).ok())
        .unwrap_or_default()
}

pub fn append_history(record: &BuildRecord) -> Result<()> {
    let path = history_path();
    let mut history = load_history();
    history.push(record.clone());
    if history.len() > 50 {
        let drain = history.len() - 50;
        history.drain(0..drain);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&history)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_protocol_roundtrips() {
        let events = vec![
            BuildEvent::Step {
                title: "Krok".into(),
                detail: "opis".into(),
            },
            BuildEvent::Progress {
                percent: 42,
                message: "postęp".into(),
            },
            BuildEvent::Log(LogLine::new(LogLevel::Warn, "uwaga")),
            BuildEvent::Failed("błąd".into()),
            BuildEvent::Cancelled,
        ];
        for event in events {
            let encoded = encode_event(&event);
            let first_line = encoded.lines().next().unwrap();
            let parsed = parse_worker_line(first_line).unwrap();
            match (&event, parsed) {
                (
                    BuildEvent::Step { title, detail },
                    BuildEvent::Step {
                        title: t,
                        detail: d,
                    },
                ) => {
                    assert_eq!(title, &t);
                    assert_eq!(detail, &d);
                }
                (
                    BuildEvent::Progress { percent, message },
                    BuildEvent::Progress {
                        percent: p,
                        message: m,
                    },
                ) => {
                    assert_eq!(percent, &p);
                    assert_eq!(message, &m);
                }
                (BuildEvent::Log(l), BuildEvent::Log(p)) => {
                    assert_eq!(l.message, p.message);
                    assert_eq!(l.level, p.level);
                }
                (BuildEvent::Failed(_), BuildEvent::Failed(_)) => {}
                (BuildEvent::Cancelled, BuildEvent::Cancelled) => {}
                _ => panic!("niezgodny typ zdarzenia"),
            }
        }
    }

    #[test]
    fn completed_record_roundtrips() {
        let record = BuildRecord::new("Test", "Rebuild", true);
        let encoded = encode_event(&BuildEvent::Completed(record.clone()));
        match parse_worker_line(&encoded).unwrap() {
            BuildEvent::Completed(parsed) => {
                assert_eq!(parsed.profile_name, "Test");
                assert!(parsed.dry_run);
            }
            _ => panic!("oczekiwano Completed"),
        }
    }

    #[test]
    fn history_record_serializes() {
        let record = BuildRecord::new("Hist", "Snapshot", true);
        let json = serde_json::to_string(&vec![record]).unwrap();
        let loaded: Vec<BuildRecord> = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].profile_name, "Hist");
    }
}
