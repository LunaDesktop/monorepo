//! Renderuje Luna Welcome do PNG — podgląd bez kompozytora Wayland.
//!
//! Użycie:
//!   `cargo run --bin welcome-render -- [--dark] [--lang CODE] [--live|--installed] [--page home|steps|updates|apps|customize|help|about] [--scale 100|125|150] [--focus N] [wyjście.png]`

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;

use libluna_core::{Accent, AccessibilitySettings, Size, ThemePreference};
use libluna_i18n::LunaI18n;
use libluna_render::{Scene, SoftwareRenderer, TextEngine};
use luna_welcome::live::LiveEnvironment;
use luna_welcome::{news, ui, App, Page};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut dark = false;
    let mut lang = "pl".to_owned();
    let mut live: Option<bool> = None;
    let mut out: Option<String> = None;
    let mut focus: Option<usize> = None;
    let mut page = Page::Home;
    let mut size = (1280_u32, 820_u32);
    let mut text_scale: u8 = 100;

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--dark" => {
                dark = true;
                index += 1;
            }
            "--live" => {
                live = Some(true);
                index += 1;
            }
            "--installed" => {
                live = Some(false);
                index += 1;
            }
            "--size" => {
                if let Some(value) = args.get(index + 1) {
                    if let Some((w, h)) = value.split_once(['x', 'X']) {
                        if let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) {
                            size = (w.max(320), h.max(320));
                        }
                    }
                }
                index += 2;
            }
            "--lang" => {
                if let Some(value) = args.get(index + 1) {
                    lang = value.clone();
                }
                index += 2;
            }
            "--page" => {
                if let Some(value) = args.get(index + 1) {
                    page = match value.as_str() {
                        "steps" | "first-steps" => Page::FirstSteps,
                        "updates" => Page::Updates,
                        "apps" | "capabilities" => Page::Apps,
                        "customize" => Page::Customize,
                        "help" | "docs" => Page::Help,
                        "about" => Page::About,
                        _ => Page::Home,
                    };
                }
                index += 2;
            }
            "--scale" => {
                if let Some(value) = args.get(index + 1) {
                    if let Ok(percent) = value.parse::<u8>() {
                        text_scale = percent;
                    }
                }
                index += 2;
            }
            "--focus" => {
                if let Some(value) = args.get(index + 1) {
                    focus = value.parse().ok();
                }
                index += 2;
            }
            other => {
                out = Some(other.to_owned());
                index += 1;
            }
        }
    }

    let out = out.unwrap_or_else(|| {
        if dark {
            "luna-welcome-dark.png".to_owned()
        } else {
            "luna-welcome.png".to_owned()
        }
    });

    let i18n = Rc::new(RefCell::new(luna_welcome::i18n::new(lang.as_str())));

    let detected = LiveEnvironment::detect();
    let live = live.unwrap_or(detected.live);
    let environment = LiveEnvironment { live, ..detected };
    let notes = news::load(i18n.borrow().language_code());
    let version = news::system_version(&notes);
    let mut app = App::with_environment_and_i18n(environment, notes, version, i18n);
    app.page = page;
    if let Some(index) = focus {
        let theme_probe = ThemePreference::Dark.resolve(false, Accent::Blue);
        let text_probe = TextEngine::system();
        let actions = ui::layout(&app, Size::new(1280.0, 820.0), &theme_probe, &text_probe)
            .actions
            .len();
        app.focus.set_count(actions);
        app.focus.focus(index);
    }

    let preference = if dark {
        ThemePreference::Dark
    } else {
        ThemePreference::Light
    };
    let theme =
        preference
            .resolve(false, Accent::Blue)
            .with_accessibility(&AccessibilitySettings {
                text_scale,
                ..AccessibilitySettings::default()
            });
    let (width, height) = size;
    let size = Size::new(width as f64, height as f64);
    let text = TextEngine::system();
    let mut scene = Scene::new();
    ui::paint(&app, &mut scene, size, &theme, &text);

    let mut renderer = SoftwareRenderer::new(width, height);
    renderer.draw(&scene, 1.0, theme.colors.window_bg);
    let png = renderer.encode_png().ok_or("failed to encode PNG")?;
    std::fs::write(&out, png)?;
    println!(
        "saved {out} ({}x{}, lang={lang}, live={live})",
        width, height
    );
    Ok(())
}
