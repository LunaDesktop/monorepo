//! Luna ISO — kreator własnej dystrybucji Linux opartej na PaganOS.
//!
//! Aplikacja jest kreatorem (wizardem): wykrywa bazowy system i niezbędne
//! narzędzia, pozwala nazwać dystrybucję, dodać repozytoria PAG, wybrać
//! dodatkowe pakiety, sklonować styl Luna i wygenerować live ISO z
//! `luna-installer`. Cała praca z dyskiem (rsync, squashfs, GRUB, dracut)
//! jest w backendzie `luna-iso-backend` uruchamianym przez `pkexec`.
//!
//! ```no_run
//! luna_iso::run().unwrap();
//! ```

pub mod app;
pub mod backend;
pub mod model;
pub mod system;
pub mod translations;
pub mod ui;

pub use app::{App, Step};
pub use model::{BuildOptions, Field, Identity, IsoPlan, Issue, Repository, StyleOptions};
pub use system::{CatalogPackage, CriticalTool, InstalledPackage, SystemFacts};

use std::error::Error;
use std::time::Duration;

use libluna_core::ThemeSettings;
use libluna_i18n::set_locale;
use libluna_platform::{run as platform_run, AppConfig, Frame};

/// Tytuł okna kreatora.
pub fn app_title() -> String {
    translations::t_args(
        "Create a {system} ISO",
        &[("system", &libluna_core::os_name())],
    )
}

/// Uruchamia okno `luna-iso`.
pub fn run() -> Result<(), Box<dyn Error>> {
    set_locale(libluna_i18n::preferred_locale());
    libluna_i18n::load_catalogs_from_dirs();
    translations::install();

    let settings = ThemeSettings::load();
    let system_dark = libluna_core::system_dark();

    let mut app = App::new();
    // Administrator rights are requested once, when the wizard opens.
    //
    // O uprawnienia administratora pytamy raz, przy otwarciu kreatora.
    app.request_admin();
    let mut ui_language = libluna_i18n::locale().language().to_owned();

    let config = AppConfig::new(app_title())
        .app_id("eu.luna.Iso")
        .initial_size(1060, 760)
        .settings(settings)
        .system_dark(system_dark)
        .escape_to_exit(false);

    platform_run(config, move |frame: &mut Frame| {
        let language = libluna_i18n::locale().language().to_owned();
        if language != ui_language {
            ui_language = language;
            frame.set_title(app_title());
        }

        app.poll_job();
        app.handle_events(frame.events, frame.size, &frame.theme, frame.text);
        app.tick(frame.delta_time());
        ui::paint(&app, frame.scene, frame.size, &frame.theme, frame.text);
        app.apply_pending(frame);

        if app.needs_frames() {
            frame.request_frame_after(Duration::from_millis(80));
        } else {
            frame.request_frame_after(Duration::from_secs(1));
        }
    })
}
