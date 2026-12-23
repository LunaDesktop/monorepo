//! `luna-greeter` — ekran logowania Luny dla greetd.
//!
//! Uruchomienie produkcyjne (przez greetd / `luna-greeter-session`):
//! `luna-greeter`
//!
//! Podgląd na zwykłym pulpicie (bez przejmowania ekranu, bez logowania):
//! `luna-greeter --preview`

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;

use libluna_core::ThemeSettings;
use libluna_platform::{run, AppConfig, Frame, LayerConfig};
use luna_greeter::app::GreeterApp;
use luna_greeter::{greetd, sessions, users};

fn main() -> Result<(), Box<dyn Error>> {
    let mut preview = std::env::var("LUNA_GREETER_PREVIEW")
        .map(|v| !v.is_empty() && v != "0")
        .unwrap_or(false);
    let mut list = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--preview" | "--demo" => preview = true,
            "--list" => list = true,
            "-h" | "--help" => {
                println!(
                    "luna-greeter — ekran logowania Luny (greetd)\n\n\
                     Użycie: luna-greeter [--preview] [--list]\n\n\
                     Opcje:\n  \
                       --preview   okno podglądu bez logowania (do testów UI)\n  \
                       --list      wypisz wykryte konta i sesje systemowe\n\n\
                     Zmienne:\n  \
                       GREETD_SOCK             gniazdo greetd (domyślnie /run/greetd-ipc)\n  \
                       LUNA_GREETER_SESSION    dodatkowa sesja / fallback\n  \
                       LUNA_GREETER_PREVIEW=1  to samo co --preview\n"
                );
                return Ok(());
            }
            _ => {}
        }
    }

    let i18n = Rc::new(RefCell::new(luna_greeter::i18n::from_config()));

    if list {
        println!("Sesje:");
        let language = i18n.borrow().language_code().to_owned();
        for session in sessions::system_sessions_for(&language) {
            println!(
                "  {:<24} {:<7} {}",
                session.name,
                session.kind.label(),
                session.command.join(" ")
            );
        }
        println!("Konta:");
        let local = users::local_users();
        let avatars = luna_greeter::avatars::Avatars::load(&local);
        for user in local {
            let avatar = avatars
                .get(&user.name)
                .map(|image| format!("awatar {}×{}", image.width, image.height))
                .unwrap_or_else(|| "inicjały".to_owned());
            println!("  {:<20} {:<32} {}", user.name, user.display, avatar);
        }
        let settings = libluna_core::GreeterSettings::load();
        println!("Ekran logowania:");
        println!(
            "  konfiguracja: {}",
            libluna_core::GreeterSettings::config_path().display()
        );
        println!(
            "  tapeta:      {}",
            settings
                .wallpaper
                .as_deref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "gradient akcentu".to_owned())
        );
        println!(
            "  motyw:       {} (akcent: {}, zegar: {})",
            settings.theme.name(),
            settings
                .accent
                .map(|accent| accent.name())
                .unwrap_or("domyślny"),
            if settings.show_clock { "tak" } else { "nie" }
        );
        return Ok(());
    }

    let system_dark = std::env::var("LUNA_SYSTEM_DARK")
        .map(|v| !v.is_empty() && v != "0")
        .unwrap_or(false);

    let socket = greetd::socket_path();
    let title = i18n.borrow().tr("Luna Greeter").to_owned();
    let poll_i18n = Rc::clone(&i18n);
    let mut app = GreeterApp::new_with_i18n(socket, preview, i18n);

    // Motyw i akcent ekranu logowania pochodzą z `/etc/luna/greeter.conf`
    // (Ustawienia → Ekran logowania). Reszta wyglądu — z ustawień greetera.
    let mut theme_settings = ThemeSettings::load();
    theme_settings.set_preference(app.settings.theme);
    if let Some(accent) = app.settings.accent {
        theme_settings.set_accent(accent);
    }

    let mut config = AppConfig::new(title)
        .poll(move || poll_i18n.borrow_mut().poll_config())
        .app_id("eu.luna.Greeter")
        .settings(theme_settings)
        .system_dark(system_dark)
        // Esc czyści pole, ale nie może zostawić systemu bez ekranu logowania.
        .escape_to_exit(false);
    if preview {
        // Podgląd uruchamiamy jako zwykłe okno — nie przejmujemy ekranu.
        config = config.initial_size(1200, 800);
    } else {
        config = config.layer(LayerConfig::lock_screen("luna-greeter"));
    }

    run(config, move |frame: &mut Frame| {
        app.update(frame);
        let theme = frame.theme;
        app.paint(frame.scene, frame.size, &theme, frame.text);
    })
}
