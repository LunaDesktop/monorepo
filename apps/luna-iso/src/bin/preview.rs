//! Headless-podglądy kreatora Luna ISO (bez kompozytora).
//!
//! Uruchom: `cargo run --bin preview`
//! → `docs/images/iso-base.png`, `iso-identity.png`, `iso-packages.png`,
//!   `iso-style.png`, `iso-build.png`, `iso-summary.png`.

use std::error::Error;
use std::path::PathBuf;

use libluna_core::{Size, Theme};
use libluna_i18n::{set_locale, Locale};
use libluna_render::{Scene, SoftwareRenderer, TextEngine};
use luna_iso::app::{App, Step};
use luna_iso::backend::AuthState;
use luna_iso::model::{IsoPlan, DESKTOP_OPTIONS};
use luna_iso::system::{CatalogPackage, CriticalTool, InstalledPackage, SystemFacts};
use luna_iso::ui;

const SIZE: Size = Size {
    width: 1060.0,
    height: 760.0,
};

fn main() -> Result<(), Box<dyn Error>> {
    set_locale(Locale::new("pl"));
    let text = TextEngine::system();
    let theme = Theme::dark();

    let plan = demo_plan();
    let facts = demo_facts();

    let mut base = App::with_facts(facts.clone(), plan.clone());
    base.auth_state = AuthState::Granted;
    save(&base, &theme, &text, "iso-base.png")?;

    let mut identity = App::with_facts(facts.clone(), plan.clone());
    identity.step = Step::Identity;
    identity.auth_state = AuthState::Granted;
    save(&identity, &theme, &text, "iso-identity.png")?;

    let mut packages = App::with_facts(facts.clone(), plan.clone());
    packages.step = Step::Packages;
    packages.auth_state = AuthState::Granted;
    save(&packages, &theme, &text, "iso-packages.png")?;

    let mut extra = App::with_facts(facts.clone(), plan.clone());
    extra.step = Step::Packages;
    extra.auth_state = AuthState::Granted;
    extra.scroll = 520.0;
    save(&extra, &theme, &text, "iso-packages-extra.png")?;

    let mut style = App::with_facts(facts.clone(), plan.clone());
    style.step = Step::Style;
    style.auth_state = AuthState::Granted;
    save(&style, &theme, &text, "iso-style.png")?;

    let mut build = App::with_facts(facts.clone(), plan.clone());
    build.step = Step::Build;
    build.auth_state = AuthState::Granted;
    save(&build, &theme, &text, "iso-build.png")?;

    let mut summary = App::with_facts(facts, plan);
    summary.step = Step::Summary;
    summary.auth_state = AuthState::Granted;
    save(&summary, &theme, &text, "iso-summary.png")?;

    Ok(())
}

fn demo_plan() -> IsoPlan {
    let mut plan = IsoPlan::default();
    plan.identity.name = "PaganOS Luna".to_owned();
    plan.identity.id = "luna".to_owned();
    plan.identity.version = "1.0".to_owned();
    plan.identity.version_id = "1.0".to_owned();
    plan.identity.pretty_name = "PaganOS Luna 1.0".to_owned();
    plan.identity.locale = "pl_PL.UTF-8".to_owned();
    plan.identity.timezone = "Europe/Warsaw".to_owned();
    plan.identity.keyboard_layout = "pl".to_owned();
    plan.identity.keyboard_model = "pc105".to_owned();
    plan.identity.live_user = "szkpatt".to_owned();
    plan.identity.live_full_name = "Patryk Szkudlarek".to_owned();
    plan.source_desktop = "luna".to_owned();
    plan.desktop_environment = "luna".to_owned();
    plan.packages = vec!["firefox".to_owned(), "vlc".to_owned(), "git".to_owned()];
    plan.exclude_packages = vec!["vim".to_owned(), "htop".to_owned()];
    plan
}

fn demo_facts() -> SystemFacts {
    let mut facts = SystemFacts::empty();
    facts.os_name = "PaganOS Luna".to_owned();
    facts.os_version = "1.0".to_owned();
    facts.os_pretty = "PaganOS Luna 1.0".to_owned();
    facts.tools = vec![
        tool("kernel", "/boot/vmlinuz-7.3.5-pagan", true, true),
        tool("initramfs", "/boot/initramfs-live.img", true, true),
        tool("luna-installer", "/usr/bin/luna-installer", true, true),
        tool("pag", "/usr/bin/pag", true, true),
        tool("dracut", "/usr/bin/dracut", true, true),
        tool("mksquashfs", "/usr/bin/mksquashfs", true, true),
        tool("grub-mkrescue", "/usr/bin/grub-mkrescue", true, true),
        tool("xorriso", "/usr/bin/xorriso", true, true),
        tool("mtools", "/usr/bin/mtools", true, false),
        tool("rsync", "/usr/bin/rsync", true, true),
    ];
    for (name, version, size, description) in [
        ("bash", "5.3", 1_200_000, "The GNU Bourne Again shell"),
        ("kernel", "7.3.5", 693_845_128, "Pagan Linux kernel"),
        ("glibc", "2.42", 45_000_000, "GNU C Library"),
        ("systemd", "258", 12_000_000, "System and service manager"),
        ("firefox", "145.0", 95_000_000, "Web browser"),
        ("git", "2.56", 12_000_000, "Distributed version control"),
        ("vim", "9.1", 4_500_000, "Vi Improved editor"),
        ("htop", "3.4", 900_000, "Interactive process viewer"),
        ("luna-desktop", "0.6", 8_400_000, "Luna desktop surface"),
        ("greetd", "0.10", 300_000, "Login manager"),
    ] {
        facts.installed.insert(
            name.to_owned(),
            InstalledPackage {
                name: name.to_owned(),
                version: version.to_owned(),
                description: description.to_owned(),
                size_bytes: size,
            },
        );
    }
    for (name, version, size, description) in [
        ("firefox", "145.0", 95_000_000, "Web browser"),
        ("vlc", "3.0.21", 42_000_000, "Media player"),
        ("gimp", "3.0", 78_000_000, "Image editor"),
        ("libreoffice", "25.2", 210_000_000, "Office suite"),
        ("steam", "1.0", 5_000_000, "Game platform"),
    ] {
        facts.catalog.push(CatalogPackage {
            name: name.to_owned(),
            version: version.to_owned(),
            description: description.to_owned(),
            size_bytes: size,
            depends: Vec::new(),
            provides: Vec::new(),
            installed_version: None,
            from_system: false,
        });
    }
    facts.current_theme = String::new();
    facts.current_accent = "purple".to_owned();
    facts.current_wallpaper = String::new();
    facts.current_locale = "pl_PL.UTF-8".to_owned();
    facts.current_timezone = "Europe/Warsaw".to_owned();
    facts.keyboard_layout = "pl".to_owned();
    facts.keyboard_model = "pc105".to_owned();
    facts.desktop.id = "luna".to_owned();
    facts.desktop.name = "Luna".to_owned();
    facts
}

fn tool(label: &str, detail: &str, ok: bool, required: bool) -> CriticalTool {
    CriticalTool {
        label: label.to_owned(),
        detail: detail.to_owned(),
        ok,
        required,
    }
}

fn save(app: &App, theme: &Theme, text: &TextEngine, name: &str) -> Result<(), Box<dyn Error>> {
    let mut scene = Scene::new();
    ui::paint(app, &mut scene, SIZE, theme, text);

    let width = SIZE.width.round() as u32;
    let height = SIZE.height.round() as u32;
    let mut renderer = SoftwareRenderer::new(width, height);
    renderer.draw(&scene, 1.0, theme.colors.window_bg);
    let png = renderer.encode_png().ok_or("nie udało się zakodować PNG")?;
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/images")
        .join(name);
    std::fs::write(&path, png)?;
    println!("saved {}", path.display());
    Ok(())
}

// Podgląd pokazuje też wybór środowiska z modelu (zgodność nazw).
#[allow(dead_code)]
fn desktop_options() -> &'static [luna_iso::model::DesktopOption] {
    DESKTOP_OPTIONS
}
