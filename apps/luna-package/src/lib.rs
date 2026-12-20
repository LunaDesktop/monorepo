//! `luna-package` — logika uniwersalnego launchera paczek.
//!
//! Biblioteka współdzielona przez CLI (`luna-package`) i GUI (`luna-package-gui`):
//! rozpoznawanie formatów, ekstrakcja, metadane, rejestr i uruchamianie w sandboxie.

pub mod cli;
pub mod error;
pub mod extract;
pub mod format;
pub mod i18n;
pub mod metadata;
pub mod registry;
pub mod run;
pub mod util;
