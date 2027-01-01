//! Luna Welcome — powitanie w środowisku Luna.
//!
//! Aplikacja pokazuje wersję systemu, najnowsze zmiany i — na obrazie live —
//! wyraźne przejście do instalatora. Nie zmienia dysku ani ustawień: potrafi
//! tylko uruchomić inne programy (`luna-installer`, `luna-store`,
//! `luna-settings`) albo otworzyć dokumentację.

pub mod app;
pub mod live;
pub mod news;
pub mod os_info;
pub mod settings;
pub mod steps;
pub mod ui;

pub use app::{Action, App, Page};
pub use live::LiveEnvironment;
pub use news::{Notes, Release};
pub use settings::WelcomeSettings;

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use libluna_core::ThemeSettings;
use libluna_platform::{run, AppConfig, Frame};

/// Uruchamia okno powitania (binarka `luna-welcome`).
pub fn run_welcome() -> Result<(), Box<dyn Error>> {
    let i18n = Rc::new(RefCell::new(crate::i18n::from_config()));
    let title = i18n.borrow().tr("Welcome to Luna").to_owned();
    let poll_i18n = Rc::clone(&i18n);

    let settings = ThemeSettings::load();
    let system_dark = libluna_core::system_dark();

    let mut app = App::new_with_i18n(i18n);

    let config = AppConfig::new(title)
        .poll(move || poll_i18n.borrow_mut().poll_config())
        .app_id("eu.luna.Welcome")
        .initial_size(1320, 860)
        .settings(settings)
        .system_dark(system_dark)
        .escape_to_exit(true);

    let mut ui_language = app.language_code();

    run(config, move |frame: &mut Frame| {
        let language = app.language_code();
        if language != ui_language {
            ui_language = language;
            frame.set_title(app.tr("Welcome to Luna"));
        }

        crate::ui::handle_events(&mut app, frame.events, frame.size, &frame.theme, frame.text);
        app.tick(frame.delta_time());
        let scroll_anim = app.scroll.tick(frame.delta_time());
        crate::ui::paint(&app, frame.scene, frame.size, &frame.theme, frame.text);
        app.apply_pending(frame);

        if scroll_anim {
            frame.request_frame();
        } else if app.needs_frames() {
            frame.request_frame_after(Duration::from_millis(250));
        }
    })
}

pub mod i18n;
