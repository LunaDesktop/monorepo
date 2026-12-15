//! `luna-package-gui` — okno do zarządzania paczkami z innych dystrybucji.

mod app;
mod picker;
mod ui;

use std::error::Error;
use std::time::Duration;

use libluna::core::ThemeSettings;
use libluna::platform::{run as run_app, AppConfig, Frame};

fn main() -> Result<(), Box<dyn Error>> {
    let settings = ThemeSettings::load();
    let system_dark = libluna::core::appearance::system_dark();
    let config = AppConfig::new("Paczki")
        .app_id("eu.luna.Package")
        .initial_size(980, 700)
        .settings(settings)
        .system_dark(system_dark)
        .escape_to_exit(false);

    let mut app = app::App::new();
    let args: Vec<String> = std::env::args().skip(1).collect();
    app.open_from_cli(&args);
    run_app(config, move |frame: &mut Frame| {
        let theme = frame.settings().resolve_themed(frame.system_dark());
        ui::handle_events(&mut app, frame.events, frame.size, &theme, frame.text);
        app.update_detection();
        app.poll_run();
        ui::paint(&mut app, frame.scene, frame.size, &theme, frame.text);

        // Proces uruchomiony z GUI sprawdzamy w tle — dopóki trwa okres próbny,
        // prosimy o kolejne klatki, żeby pokazać błąd (np. brak biblioteki).
        if app.run_pending() {
            frame.request_frame_after(Duration::from_millis(150));
        }

        if app.pending_close {
            app.pending_close = false;
            frame.close();
        }
        if app.pending_minimize {
            app.pending_minimize = false;
            frame.minimize();
        }
        if app.pending_maximize {
            app.pending_maximize = false;
            frame.toggle_maximize();
        }
        if app.pending_move {
            app.pending_move = false;
            frame.begin_move();
        }
        if app.pending_paste {
            app.pending_paste = false;
            frame.paste_from_clipboard();
        }
    })
}
