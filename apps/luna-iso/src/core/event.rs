//! Zdarzenia między silnikiem budowania a GUI.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_uppercase().as_str() {
            "DEBUG" | "DBG" => Self::Debug,
            "WARN" | "WARNING" => Self::Warn,
            "ERROR" | "ERR" => Self::Error,
            _ => Self::Info,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    pub level: LogLevel,
    pub message: String,
    pub timestamp: String,
}

impl LogLine {
    pub fn new(level: LogLevel, message: impl Into<String>) -> Self {
        Self {
            level,
            message: message.into(),
            timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
        }
    }
}

/// Zdarzenia emitowane przez silnik budowania. Trafiają do UI i do
/// protokołu procesu uprzywilejowanego (`STEP:`, `PROGRESS:`, `LOG:`, ...).
#[derive(Debug, Clone)]
pub enum BuildEvent {
    Step { title: String, detail: String },
    Progress { percent: u8, message: String },
    Log(LogLine),
    Validation(Vec<(String, bool, String)>),
    Completed(BuildRecord),
    Failed(String),
    Cancelled,
}

/// Zapis historii budowania i wynik procesu budowy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildRecord {
    pub timestamp: String,
    pub profile_name: String,
    pub mode: String,
    pub dry_run: bool,
    pub success: bool,
    pub output_path: Option<String>,
    pub sha256: Option<String>,
    pub size_bytes: u64,
    pub duration_secs: f64,
    pub message: String,
}

impl BuildRecord {
    pub fn new(profile_name: impl Into<String>, mode: impl Into<String>, dry_run: bool) -> Self {
        Self {
            timestamp: chrono::Local::now().to_rfc3339(),
            profile_name: profile_name.into(),
            mode: mode.into(),
            dry_run,
            success: false,
            output_path: None,
            sha256: None,
            size_bytes: 0,
            duration_secs: 0.0,
            message: String::new(),
        }
    }
}
