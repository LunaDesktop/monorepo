//! Konfiguracja logowania `tracing` (stderr + opcjonalny plik).

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::prelude::*;

use crate::core::Result;

static INIT: Once = Once::new();

#[derive(Clone)]
struct SharedFile(Arc<Mutex<std::fs::File>>);

struct SharedFileWriter(Arc<Mutex<std::fs::File>>);

impl<'a> MakeWriter<'a> for SharedFile {
    type Writer = SharedFileWriter;

    fn make_writer(&'a self) -> Self::Writer {
        SharedFileWriter(self.0.clone())
    }
}

impl Write for SharedFileWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self.0.lock() {
            Ok(mut file) => file.write(buf),
            Err(_) => Err(io::Error::other("log lock poisoned")),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.0.lock() {
            Ok(mut file) => file.flush(),
            Err(_) => Err(io::Error::other("log lock poisoned")),
        }
    }
}

/// Domyślny katalog logów użytkownika (albo `/var/log/luna-iso` jako root).
pub fn default_log_dir() -> PathBuf {
    if crate::security::is_root() {
        return PathBuf::from("/var/log/luna-iso");
    }
    if let Some(state) = std::env::var_os("XDG_STATE_HOME") {
        return PathBuf::from(state).join("luna-iso/logs");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local/state/luna-iso/logs");
    }
    PathBuf::from("/tmp/luna-iso-logs")
}

pub fn open_log_file(directory: &Path, label: &str) -> Option<PathBuf> {
    std::fs::create_dir_all(directory).ok()?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let path = directory.join(format!("{label}-{stamp}-{}.log", std::process::id()));
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok()
        .map(|_| path)
}

/// Inicjalizuje `tracing`. Bezpieczne do wielokrotnego wywołania.
pub fn init_logging(verbose: bool, log_file: Option<&Path>) -> Result<()> {
    INIT.call_once(|| {
        let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
            EnvFilter::new(if verbose {
                "luna_iso=debug,info"
            } else {
                "luna_iso=info,warn"
            })
        });

        let file_layer = log_file.and_then(|path| {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()?;
            let shared = SharedFile(Arc::new(Mutex::new(file)));
            Some(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_target(false)
                    .with_writer(shared),
            )
        });

        let registry = tracing_subscriber::registry().with(filter);
        if let Some(file_layer) = file_layer {
            let _ = registry
                .with(
                    tracing_subscriber::fmt::layer()
                        .with_target(false)
                        .with_writer(io::stderr),
                )
                .with(file_layer)
                .try_init();
        } else {
            let _ = registry
                .with(
                    tracing_subscriber::fmt::layer()
                        .with_target(false)
                        .with_writer(io::stderr),
                )
                .try_init();
        }
    });
    Ok(())
}
