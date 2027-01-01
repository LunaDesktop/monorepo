//! Luna Installer — kreator instalacji systemu Luna z obrazu live.
//!
//! Aplikacja zbiera plan (dysk, konto, region), waliduje go i uruchamia
//! `luna-install-backend`. Sama nie formatuje dysków — cała praca z urządzeniami
//! jest w backendzie uruchamianym przez `pkexec`. Dzięki temu UI można testować
//! bez uprawnień roota, a dystrybucja może podmienić backend bez przebudowy
//! instalatora.

pub mod app;
pub mod backend;
pub mod checks;
pub mod disk;
pub mod gpu;
pub mod keyboard;
pub mod live;
pub mod network;
pub mod plan;
pub mod translations;
pub mod ui;

pub use app::{App, Hit, Step};
pub use checks::Check;
pub use disk::{Disk, Partition};
pub use gpu::Graphics;
pub use keyboard::Keyboard;
pub use live::LiveEnvironment;
pub use network::NetworkState;
pub use plan::{
    Account, Bootloader, DesktopEnvironment, Field, FileSystem, InstallOptions, InstallPlan, Issue,
    PackageGroup, PartitionMode, RootMode, SwapChoice,
};

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use libluna_core::ThemeSettings;
use libluna_i18n::LunaI18n;
use libluna_platform::{run, AppConfig, Frame};

/// Tytuł instalatora z nazwą systemu operacyjnego.
pub fn app_title(i18n: &LunaI18n) -> String {
    let system = libluna_services::os::name();
    i18n.tr_args("Install {system}", &[("system", &system)])
}

/// Uruchamia okno instalatora (binarka `luna-installer`).
pub fn run_installer() -> Result<(), Box<dyn Error>> {
    let i18n = Rc::new(RefCell::new(crate::i18n::from_config()));
    let title = app_title(&i18n.borrow());
    let poll_i18n = Rc::clone(&i18n);

    let settings = ThemeSettings::load();
    let system_dark = libluna_core::system_dark();

    let mut app = App::with_i18n(i18n);
    let mut ui_language = app.language_code();

    let config = AppConfig::new(title)
        .poll(move || poll_i18n.borrow_mut().poll_config())
        .app_id("eu.luna.Installer")
        .initial_size(980, 720)
        .settings(settings)
        .system_dark(system_dark)
        .escape_to_exit(false);

    run(config, move |frame: &mut Frame| {
        let language = app.language_code();
        if language != ui_language {
            ui_language = language;
            frame.set_title(app_title(&app.i18n().borrow()));
        }

        app.poll_job();
        crate::ui::handle_events(&mut app, frame.events, frame.size, &frame.theme, frame.text);
        app.tick(frame.delta_time());
        let dt = frame.delta_time();
        let scroll_anim = app.scroll.tick(dt)
            | app
                .picker
                .as_mut()
                .map(|picker| picker.scroll.tick(dt))
                .unwrap_or(false);
        crate::ui::paint(&app, frame.scene, frame.size, &frame.theme, frame.text);
        app.apply_pending(frame);

        if scroll_anim {
            frame.request_frame();
        } else if app.needs_frames() {
            frame.request_frame_after(Duration::from_millis(80));
        } else {
            frame.request_frame_after(Duration::from_secs(1));
        }
    })
}

pub mod i18n;
