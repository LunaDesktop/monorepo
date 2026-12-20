//! Rdzeń aplikacji: błędy, zdarzenia, bezpieczne uruchamianie procesów.

pub mod error;
pub mod event;
pub mod process;

pub use error::{LunaError, Result};
pub use event::{BuildEvent, BuildRecord, LogLevel, LogLine};
pub use process::{ProcessResult, ProcessSpec, Runner, find_trusted, run_capture};
