//! CUPS operations — printers via `lpstat`, `lpadmin` and `lp`.
//!
//! Types, parsers and validation live in `libluna-core::printers`; this module
//! performs the system calls after validating names and URIs.

use std::io::{self, Read};
use std::process::{Command, Stdio};

pub use libluna_core::printers::*;

/// Runs a program: stdout as the result, the last non-empty stderr line as the error.
fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .env("LC_ALL", "C")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|err| format!("{program}: {err}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("nieznany błąd");
    Err(format!("{program}: {detail}"))
}

/// Snapshot of printers: `lpstat -p -d` + `lpstat -v`.
pub fn snapshot() -> Snapshot {
    let status = match run("lpstat", &["-p", "-d"]) {
        Ok(out) => out,
        Err(err) => {
            return Snapshot {
                error: Some(err),
                ..Snapshot::default()
            };
        }
    };
    let uris = run("lpstat", &["-v"]).unwrap_or_default();
    parse_snapshot(&status, &uris)
}

/// Sets the default printer (`lpadmin -d`).
pub fn set_default(name: &str) -> Result<(), String> {
    validate_name(name)?;
    run("pkexec", &["lpadmin", "-d", name]).map(|_| ())
}

/// Enables/stops accepting jobs (`cupsenable`/`cupsdisable`).
pub fn set_enabled(name: &str, enabled: bool) -> Result<(), String> {
    validate_name(name)?;
    let command = if enabled { "cupsenable" } else { "cupsdisable" };
    run("pkexec", &[command, name]).map(|_| ())
}

/// Removes a printer (`lpadmin -x`).
pub fn remove(name: &str) -> Result<(), String> {
    validate_name(name)?;
    run("pkexec", &["lpadmin", "-x", name]).map(|_| ())
}

/// Adds a printer (`lpadmin -p … -E -v … -m …`); `model` may be `everywhere`.
pub fn add(name: &str, uri: &str, model: &str) -> Result<(), String> {
    validate_name(name)?;
    validate_uri(uri)?;
    if model.is_empty() || model.starts_with('-') || model.chars().any(char::is_whitespace) {
        return Err("Nieprawidłowy model drukarki".to_owned());
    }
    run(
        "pkexec",
        &["lpadmin", "-p", name, "-E", "-v", uri, "-m", model],
    )
    .map(|_| ())
}

/// Queues print data from `reader` to printer `name` (`lp -d name -t title -`).
///
/// Data goes through standard input, so no temporary file is created,
/// and the printer name is validated as with the other CUPS operations.
pub fn submit_reader<R: Read>(name: &str, title: &str, mut reader: R) -> Result<(), String> {
    validate_name(name)?;
    let mut command = Command::new("lp");
    command.env("LC_ALL", "C").arg("-d").arg(name);
    if !title.trim().is_empty() {
        command.arg("-t").arg(title);
    }
    command
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|err| format!("lp: {err}"))?;
    let copy_result = match child.stdin.take() {
        Some(mut stdin) => io::copy(&mut reader, &mut stdin).map(|_| ()),
        None => Ok(()),
    };
    let output = child
        .wait_with_output()
        .map_err(|err| format!("lp: {err}"))?;
    if output.status.success() {
        return Ok(());
    }
    if let Err(err) = copy_result {
        return Err(format!("lp: {err}"));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("nieznany błąd");
    Err(format!("lp: {detail}"))
}
