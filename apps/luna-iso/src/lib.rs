//! Luna ISO — Advanced Linux Distribution Builder & Live ISO Creator.
//!
//! Architektura jest modularna: GUI (`app`, `ui`) komunikuje się z silnikami
//! (`system`, `packages`, `rootfs`, `snapshot`, `iso`, `build`) przez zdarzenia
//! i czyste struktury danych. Operacje wymagające roota są oddzielone od GUI
//! i uruchamiane przez kontrolowany mechanizm `pkexec` z planem JSON 0600.

pub mod app;
pub mod bootloader;
pub mod build;
pub mod core;
pub mod i18n;
pub mod iso;
pub mod live;
pub mod logging;
pub mod packages;
pub mod profiles;
pub mod rootfs;
pub mod security;
pub mod snapshot;
pub mod system;
pub mod ui;
pub mod utils;

pub use app::{AppSettings, LunaIsoApp, Page, ThemeMode};
pub use core::{BuildEvent, BuildRecord, LunaError, Result};
pub use profiles::Profile;

/// Uruchamia tryb graficzny (egui/eframe).
pub fn run_gui() -> Result<()> {
    let settings = AppSettings::load();
    let log_file = logging::open_log_file(&logging::default_log_dir(), "gui");
    logging::init_logging(settings.verbose_logging, log_file.as_deref())?;

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Luna ISO")
            .with_app_id("eu.luna.Iso")
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([980.0, 660.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Luna ISO",
        options,
        Box::new(|cc| Ok(Box::new(LunaIsoApp::new(cc)))),
    )
    .map_err(|error| LunaError::Other(format!("uruchomienie GUI nie powiodło się: {error}")))
}
