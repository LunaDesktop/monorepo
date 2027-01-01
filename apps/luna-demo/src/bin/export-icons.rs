//! Eksport pastelowego zestawu `luna-icons` do formatu freedesktop (PNG + SVG).
//!
//! Ikony w środowisku są rysowane wektorowo, ale ten sam kod można wyeksportować
//! do prawdziwego pakietu ikon, którego użyją też aplikacje GTK/Qt/KDE:
//!
//! ```sh
//! cargo run --manifest-path apps/luna-demo/Cargo.toml --bin export-icons
//! # → assets/icons/Luna-Icons/{16x16,…,512x512}/{apps,places,…}/*.png
//! # → assets/icons/Luna-Icons/scalable/{apps,places,…}/*.svg
//! ```
//!
//! SVG powstaje z tej samej sceny co PNG, więc paski aplikacji, launcher
//! i ikony systemowe mają identyczne kształty oraz paletę.
//! Aliasy (np. `x-office-document` → `text-x-generic`) są dowiązaniami
//! symbolicznymi, więc pakiet nie powiela tych samych plików.

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use libluna_core::{Color, IconTheme, Rect, Theme};
use libluna_render::{scene_to_svg, Scene, SoftwareRenderer, TextEngine, TextLayout};
use libluna_widgets::{icon, paint_icon, IconName, PaintCtx};

#[path = "export-icons/art.rs"]
mod art;

use art::{Badge, Hue, PageKind, TermStyle};

/// Rozmiary katalogów zgodne z konwencją freedesktop.
const SIZES: [u32; 8] = [16, 24, 32, 48, 64, 128, 256, 512];

/// Nominalny rozmiar siatki ikon wektorowych (wartość `viewBox` w SVG).
const SVG_SIZE: u32 = 24;

/// Co narysować dla danej pozycji pakietu.
#[derive(Clone, Copy)]
enum Art {
    Icon(IconName),
    Folder,
    /// Ikona aplikacji w stylu kafelkowym (rysunek w `export-icons/art.rs`).
    Badge(Badge),
}

/// Jedna ikona kanoniczna + aliasy w innych katalogach/kontekstach.
struct Export {
    art: Art,
    context: &'static str,
    name: &'static str,
    /// `(kontekst, nazwa)` — dowiązania do ikony kanonicznej.
    aliases: &'static [(&'static str, &'static str)],
}

/// Skrót dla pozycji w kontekście `apps`.
const fn app(
    art: Art,
    name: &'static str,
    aliases: &'static [(&'static str, &'static str)],
) -> Export {
    Export {
        art,
        context: "apps",
        name,
        aliases,
    }
}

/// Zakres zestawu: aplikacje, miejsca, typy plików, urządzenia i status.
///
/// Nazwy pochodzą ze specyfikacji freedesktop i pokrywają się z tym, czego
/// szuka `libluna-widgets::paint_icon` oraz typowe aplikacje GTK/Qt.
const EXPORTS: &[Export] = &[
    Export {
        art: Art::Icon(IconName::Files),
        context: "apps",
        name: "system-file-manager",
        aliases: &[],
    },
    Export {
        art: Art::Folder,
        context: "places",
        name: "folder",
        aliases: &[("places", "inode-directory")],
    },
    Export {
        art: Art::Icon(IconName::Home),
        context: "places",
        name: "user-home",
        aliases: &[("places", "folder-home")],
    },
    Export {
        art: Art::Icon(IconName::Settings),
        context: "apps",
        name: "preferences-system",
        aliases: &[("categories", "preferences-desktop")],
    },
    Export {
        art: Art::Icon(IconName::Terminal),
        context: "apps",
        name: "utilities-terminal",
        aliases: &[("apps", "terminal")],
    },
    Export {
        art: Art::Icon(IconName::Music),
        context: "mimetypes",
        name: "audio-x-generic",
        aliases: &[("apps", "multimedia-audio-player")],
    },
    Export {
        art: Art::Icon(IconName::Document),
        context: "mimetypes",
        name: "text-x-generic",
        aliases: &[
            ("mimetypes", "x-office-document"),
            ("mimetypes", "application-pdf"),
        ],
    },
    Export {
        art: Art::Icon(IconName::Image),
        context: "mimetypes",
        name: "image-x-generic",
        aliases: &[("apps", "image-viewer")],
    },
    Export {
        art: Art::Icon(IconName::Video),
        context: "mimetypes",
        name: "video-x-generic",
        aliases: &[("apps", "video-player")],
    },
    Export {
        art: Art::Icon(IconName::Archive),
        context: "mimetypes",
        name: "package-x-generic",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::Code),
        context: "mimetypes",
        name: "text-x-script",
        aliases: &[("apps", "applications-development")],
    },
    Export {
        art: Art::Icon(IconName::Calculator),
        context: "apps",
        name: "accessories-calculator",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::Game),
        context: "apps",
        name: "applications-games",
        aliases: &[("devices", "input-gaming")],
    },
    Export {
        art: Art::Icon(IconName::Store),
        context: "apps",
        name: "system-software-install",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::Globe),
        context: "apps",
        name: "applications-internet",
        aliases: &[("apps", "web-browser")],
    },
    Export {
        art: Art::Icon(IconName::Mail),
        context: "apps",
        name: "internet-mail",
        aliases: &[("apps", "mail-message-new")],
    },
    Export {
        art: Art::Icon(IconName::Chat),
        context: "apps",
        name: "internet-chat",
        aliases: &[("status", "user-available")],
    },
    Export {
        art: Art::Icon(IconName::Clock),
        context: "apps",
        name: "preferences-system-time",
        aliases: &[
            ("apps", "appointment-new"),
            ("apps", "clock"),
            ("mimetypes", "x-office-calendar"),
        ],
    },
    Export {
        art: Art::Icon(IconName::Edit),
        context: "apps",
        name: "accessories-text-editor",
        aliases: &[("apps", "text-editor")],
    },
    Export {
        art: Art::Icon(IconName::Clipboard),
        context: "apps",
        name: "edit-paste",
        aliases: &[("apps", "edit-copy")],
    },
    Export {
        art: Art::Icon(IconName::Star),
        context: "emblems",
        name: "emblem-favorite",
        aliases: &[("actions", "starred")],
    },
    Export {
        art: Art::Icon(IconName::User),
        context: "apps",
        name: "system-users",
        aliases: &[("apps", "user-info")],
    },
    Export {
        art: Art::Icon(IconName::Info),
        context: "apps",
        name: "help-about",
        aliases: &[("status", "dialog-information")],
    },
    Export {
        art: Art::Icon(IconName::Wifi),
        context: "status",
        name: "network-wireless",
        aliases: &[("status", "network-wireless-signal-excellent")],
    },
    Export {
        art: Art::Icon(IconName::Volume),
        context: "status",
        name: "audio-volume-high",
        aliases: &[("status", "audio-speakers")],
    },
    Export {
        art: Art::Icon(IconName::Battery),
        context: "status",
        name: "battery-good",
        aliases: &[("status", "battery-full")],
    },
    Export {
        art: Art::Icon(IconName::Power),
        context: "actions",
        name: "system-shutdown",
        aliases: &[("actions", "system-log-out")],
    },
    Export {
        art: Art::Icon(IconName::Printer),
        context: "devices",
        name: "printer",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::Bluetooth),
        context: "devices",
        name: "bluetooth",
        aliases: &[("devices", "bluetooth-active")],
    },
    Export {
        art: Art::Icon(IconName::Monitor),
        context: "devices",
        name: "video-display",
        aliases: &[
            ("devices", "computer"),
            ("apps", "utilities-system-monitor"),
        ],
    },
    Export {
        art: Art::Icon(IconName::Component),
        context: "apps",
        name: "luna-plugin",
        aliases: &[("apps", "application-x-addon")],
    },
    Export {
        art: Art::Icon(IconName::Screenshot),
        context: "apps",
        name: "applets-screenshooter",
        aliases: &[("devices", "camera-photo")],
    },
    Export {
        art: Art::Icon(IconName::Sliders),
        context: "apps",
        name: "preferences-other",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::Play),
        context: "actions",
        name: "media-playback-start",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::Pause),
        context: "actions",
        name: "media-playback-pause",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::Refresh),
        context: "actions",
        name: "view-refresh",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::Moon),
        context: "status",
        name: "weather-clear-night",
        aliases: &[("status", "night-light")],
    },
    Export {
        art: Art::Icon(IconName::Moon),
        context: "apps",
        name: "luna",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::App),
        context: "apps",
        name: "libluna",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::Monitor),
        context: "apps",
        name: "selene",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::Auto),
        context: "apps",
        name: "theme-auto",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::Brightness),
        context: "status",
        name: "display-brightness",
        aliases: &[],
    },
    Export {
        art: Art::Icon(IconName::App),
        context: "apps",
        name: "application-x-executable",
        aliases: &[],
    },
    Export {
        art: Art::Badge(Badge::Disc {
            palette: Hue::Orange,
        }),
        context: "mimetypes",
        name: "application-x-cd-image",
        aliases: &[],
    },

    // ── Przeglądarki ──
    app(Art::Badge(Badge::Fox { palette: Hue::Orange }), "firefox-esr", &[("apps", "firefox"), ("apps", "firefox-developer-edition"), ("apps", "firefox-nightly")]),
    app(Art::Badge(Badge::Fox { palette: Hue::Indigo }), "librewolf", &[]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Lilac, letter: 'Z' }), "zen-browser", &[("apps", "zen")]),
    app(Art::Badge(Badge::Chromium { palette: Hue::Sky }), "chromium", &[("apps", "chromium-browser")]),
    app(Art::Badge(Badge::Chrome), "google-chrome", &[("apps", "chrome"), ("apps", "google-chrome-stable")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Orange, letter: 'B' }), "brave-browser", &[("apps", "brave"), ("apps", "brave-browser-stable")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Red, letter: 'V' }), "vivaldi", &[("apps", "vivaldi-stable")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Sky, letter: 'e' }), "microsoft-edge", &[("apps", "microsoft-edge-stable"), ("apps", "edge")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Rose, letter: 'O' }), "opera", &[("apps", "opera-stable")]),
    app(Art::Badge(Badge::Tor), "tor-browser", &[("apps", "torbrowser"), ("apps", "tor-browser-launcher")]),
    app(Art::Badge(Badge::Globe { palette: Hue::Sky }), "epiphany", &[("apps", "org.gnome.Epiphany"), ("apps", "gnome-web")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Periwinkle, letter: 'F' }), "falkon", &[("apps", "falkon-browser")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Green, letter: 'Q' }), "qutebrowser", &[]),
    app(Art::Badge(Badge::Fox { palette: Hue::Sky }), "waterfox", &[]),

    // ── Terminale ──
    app(Art::Badge(Badge::Terminal { palette: Hue::Slate, style: TermStyle::Prompt }), "gnome-terminal", &[("apps", "org.gnome.Terminal"), ("apps", "kgx"), ("apps", "gnome-console")]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Indigo, style: TermStyle::Prompt }), "konsole", &[("apps", "org.kde.konsole")]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Periwinkle, style: TermStyle::Prompt }), "xfce4-terminal", &[("apps", "xfce-terminal")]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Orange, style: TermStyle::Prompt }), "alacritty", &[("apps", "Alacritty")]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Rose, style: TermStyle::Cat }), "kitty", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Green, style: TermStyle::Prompt }), "foot", &[("apps", "footclient")]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Lilac, style: TermStyle::Prompt }), "wezterm", &[("apps", "org.wezfurlong.wezterm"), ("apps", "wezterm-gui")]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Slate, style: TermStyle::Prompt }), "urxvt", &[("apps", "rxvt-unicode"), ("apps", "urxvt-unicode")]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Charcoal, style: TermStyle::Prompt }), "xterm", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Red, style: TermStyle::Grid }), "terminator", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Mint, style: TermStyle::Split }), "tilix", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Butter, style: TermStyle::Prompt }), "guake", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Peach, style: TermStyle::Prompt }), "sakura", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Sky, style: TermStyle::Prompt }), "lxterminal", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Periwinkle, style: TermStyle::Prompt }), "tilda", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Indigo, style: TermStyle::Prompt }), "yakuake", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Charcoal, style: TermStyle::Ghost }), "ghostty", &[("apps", "com.mitchellh.ghostty")]),

    // ── Edytory i IDE ──
    app(Art::Badge(Badge::Vscode { palette: Hue::Sky }), "code", &[("apps", "code-oss"), ("apps", "vscode"), ("apps", "visual-studio-code")]),
    app(Art::Badge(Badge::Vscode { palette: Hue::Indigo }), "vscodium", &[("apps", "codium"), ("apps", "vscodium-bin")]),
    app(Art::Badge(Badge::Zed), "zed", &[("apps", "zed-editor"), ("apps", "dev.zed.Zed")]),
    app(Art::Badge(Badge::Neovim), "neovim", &[("apps", "nvim")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Green, letter: 'V' }), "vim", &[("apps", "gvim"), ("apps", "vim-gtk3")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Lilac, letter: 'E' }), "emacs", &[("apps", "emacsclient")]),
    app(Art::Badge(Badge::Sublime), "sublime-text", &[("apps", "sublime_text"), ("apps", "sublimetext"), ("apps", "sublime")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Periwinkle, letter: 'K' }), "kate", &[("apps", "org.kde.kate")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Orange, letter: 'G' }), "geany", &[]),
    app(Art::Badge(Badge::Page { palette: Hue::Butter, kind: PageKind::Notepad }), "gedit", &[("apps", "org.gnome.gedit"), ("apps", "org.gnome.TextEditor"), ("apps", "gnome-text-editor")]),
    app(Art::Badge(Badge::Page { palette: Hue::Periwinkle, kind: PageKind::Notepad }), "mousepad", &[]),
    app(Art::Badge(Badge::Page { palette: Hue::Mint, kind: PageKind::Notepad }), "xed", &[]),
    app(Art::Badge(Badge::Feather { palette: Hue::Mint }), "featherpad", &[]),
    app(Art::Badge(Badge::Fish { palette: Hue::Sky }), "bluefish", &[]),
    app(Art::Badge(Badge::Page { palette: Hue::Green, kind: PageKind::Notepad }), "notepad-next", &[("apps", "notepadnext"), ("apps", "notepad--")]),
    app(Art::Badge(Badge::Arduino), "arduino-ide", &[("apps", "arduino-ide-v2"), ("apps", "arduino")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Green, letter: 'Q' }), "qtcreator", &[("apps", "qt-creator")]),
    app(Art::Badge(Badge::Blocks { palette: Hue::Sky }), "codeblocks", &[]),
    app(Art::Badge(Badge::Krita), "krita", &[("apps", "org.kde.krita")]),

    // ── Menedżery plików ──
    app(Art::Badge(Badge::Folder { palette: Hue::Sky }), "nautilus", &[("apps", "org.gnome.Nautilus")]),
    app(Art::Badge(Badge::Folder { palette: Hue::Periwinkle }), "thunar", &[("apps", "Thunar")]),
    app(Art::Badge(Badge::Folder { palette: Hue::Indigo }), "dolphin", &[("apps", "org.kde.dolphin")]),
    app(Art::Badge(Badge::Folder { palette: Hue::Green }), "pcmanfm", &[("apps", "pcmanfm-qt")]),
    app(Art::Badge(Badge::Folder { palette: Hue::Mint }), "nemo", &[]),
    app(Art::Badge(Badge::Folder { palette: Hue::Butter }), "caja", &[]),
    app(Art::Badge(Badge::Folder { palette: Hue::Orange }), "xfe", &[]),
    app(Art::Badge(Badge::Folder { palette: Hue::Rose }), "rox-filer", &[("apps", "rox")]),
    app(Art::Badge(Badge::Folder { palette: Hue::Slate }), "ranger", &[]),
    app(Art::Badge(Badge::Folder { palette: Hue::Lilac }), "vifm", &[]),

    // ── Multimedia i grafika ──
    app(Art::Badge(Badge::Gimp), "gimp", &[("apps", "org.gimp.GIMP"), ("apps", "gimp-2.10")]),
    app(Art::Badge(Badge::Inkscape), "inkscape", &[("apps", "org.inkscape.Inkscape")]),
    app(Art::Badge(Badge::Camera { palette: Hue::Slate }), "darktable", &[]),
    app(Art::Badge(Badge::Camera { palette: Hue::Orange }), "rawtherapee", &[]),
    app(Art::Badge(Badge::Scissors { palette: Hue::Indigo }), "shotcut", &[]),
    app(Art::Badge(Badge::Vlc), "vlc", &[("apps", "org.videolan.VLC")]),
    app(Art::Badge(Badge::Play { palette: Hue::Indigo }), "mpv", &[("apps", "io.mpv.Mpv")]),
    app(Art::Badge(Badge::Play { palette: Hue::Green }), "celluloid", &[("apps", "io.github.celluloid_player.Celluloid")]),
    app(Art::Badge(Badge::Play { palette: Hue::Orange }), "totem", &[("apps", "org.gnome.Totem"), ("apps", "videos")]),
    app(Art::Badge(Badge::Note { palette: Hue::Butter }), "rhythmbox", &[("apps", "org.gnome.Rhythmbox3")]),
    app(Art::Badge(Badge::Note { palette: Hue::Rose }), "audacious", &[]),
    app(Art::Badge(Badge::Note { palette: Hue::Red }), "deadbeef", &[]),
    app(Art::Badge(Badge::Note { palette: Hue::Green }), "cmus", &[]),
    app(Art::Badge(Badge::Spotify), "spotify", &[("apps", "com.spotify.Client")]),
    app(Art::Badge(Badge::Play { palette: Hue::Red }), "freetube", &[("apps", "io.freetubeapp.FreeTube")]),
    app(Art::Badge(Badge::Play { palette: Hue::Lilac }), "yt-dlp", &[("apps", "youtube-dl")]),
    app(Art::Badge(Badge::Record { palette: Hue::Sky }), "peek", &[]),
    app(Art::Badge(Badge::Image { palette: Hue::Orange }), "viewnior", &[]),
    app(Art::Badge(Badge::Image { palette: Hue::Butter }), "ristretto", &[]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Sky, letter: 'Q' }), "qbittorrent", &[("apps", "org.qbittorrent.qBittorrent")]),
    app(Art::Badge(Badge::Transfer { palette: Hue::Red }), "transmission", &[("apps", "transmission-gtk"), ("apps", "transmission-qt"), ("apps", "com.transmissionbt.Transmission")]),
    app(Art::Badge(Badge::Blender), "blender", &[("apps", "org.blender.Blender")]),
    app(Art::Badge(Badge::Obs), "obs-studio", &[("apps", "com.obsproject.Studio")]),

    // ── Biuro i dokumenty ──
    app(Art::Badge(Badge::LibreOffice), "libreoffice", &[("apps", "libreoffice-startcenter"), ("apps", "libreoffice6.4"), ("apps", "libreoffice7.0")]),
    app(Art::Badge(Badge::Page { palette: Hue::Sky, kind: PageKind::Doc }), "libreoffice-writer", &[]),
    app(Art::Badge(Badge::Page { palette: Hue::Mint, kind: PageKind::Grid }), "libreoffice-calc", &[]),
    app(Art::Badge(Badge::Page { palette: Hue::Orange, kind: PageKind::Slide }), "libreoffice-impress", &[]),
    app(Art::Badge(Badge::Page { palette: Hue::Rose, kind: PageKind::Shapes }), "libreoffice-draw", &[]),
    app(Art::Badge(Badge::Page { palette: Hue::Periwinkle, kind: PageKind::Bookmark }), "zathura", &[("apps", "org.pwmt.zathura")]),
    app(Art::Badge(Badge::Page { palette: Hue::Red, kind: PageKind::Doc }), "evince", &[("apps", "org.gnome.Evince")]),
    app(Art::Badge(Badge::Page { palette: Hue::Sky, kind: PageKind::Doc }), "okular", &[("apps", "org.kde.okular")]),
    app(Art::Badge(Badge::Page { palette: Hue::Mint, kind: PageKind::Doc }), "atril", &[]),
    app(Art::Badge(Badge::Page { palette: Hue::Green, kind: PageKind::Doc }), "xreader", &[]),
    app(Art::Badge(Badge::Page { palette: Hue::Rose, kind: PageKind::Doc }), "mupdf", &[("apps", "com.artifex.mupdf")]),
    app(Art::Badge(Badge::Page { palette: Hue::Peach, kind: PageKind::Book }), "calibre", &[("apps", "calibre-gui"), ("apps", "calibre-ebook-viewer")]),
    app(Art::Badge(Badge::Page { palette: Hue::Green, kind: PageKind::Grid }), "gnucash", &[]),
    app(Art::Badge(Badge::Page { palette: Hue::Butter, kind: PageKind::Grid }), "gnumeric", &[]),
    app(Art::Badge(Badge::Page { palette: Hue::Butter, kind: PageKind::Shapes }), "scribus", &[]),

    // ── Komunikacja ──
    app(Art::Badge(Badge::Thunderbird), "thunderbird", &[("apps", "org.mozilla.Thunderbird")]),
    app(Art::Badge(Badge::Telegram), "telegram-desktop", &[("apps", "telegram"), ("apps", "org.telegram.desktop")]),
    app(Art::Badge(Badge::Discord), "discord", &[("apps", "discord-canary")]),
    app(Art::Badge(Badge::Signal), "signal-desktop", &[("apps", "signal")]),
    app(Art::Badge(Badge::Whatsapp), "whatsapp-for-linux", &[("apps", "whatsapp")]),
    app(Art::Badge(Badge::Element), "element-desktop", &[("apps", "element")]),
    app(Art::Badge(Badge::Hash { palette: Hue::Indigo }), "hexchat", &[]),
    app(Art::Badge(Badge::Chat { palette: Hue::Lilac }), "pidgin", &[]),
    app(Art::Badge(Badge::Envelope { palette: Hue::Orange }), "claws-mail", &[]),
    app(Art::Badge(Badge::Envelope { palette: Hue::Green }), "balsa", &[]),
    app(Art::Badge(Badge::People { palette: Hue::Indigo }), "teams", &[("apps", "teams-for-linux")]),

    // ── Narzędzia systemowe ──
    app(Art::Badge(Badge::Disk { palette: Hue::Sky }), "gparted", &[("apps", "org.gnome.gparted")]),
    app(Art::Badge(Badge::Sparkle { palette: Hue::Green }), "bleachbit", &[]),
    app(Art::Badge(Badge::Bars { palette: Hue::Indigo }), "xfce4-taskmanager", &[]),
    app(Art::Badge(Badge::Bars { palette: Hue::Lilac }), "utilities-system-monitor", &[]),
    app(Art::Badge(Badge::Chip { palette: Hue::Sky }), "hardinfo", &[]),
    app(Art::Badge(Badge::Waves { palette: Hue::Sky }), "wireshark", &[("apps", "org.wireshark.Wireshark")]),
    app(Art::Badge(Badge::Server { palette: Hue::Indigo }), "virt-manager", &[("apps", "org.virt_manager.virt-manager")]),
    app(Art::Badge(Badge::Cube { palette: Hue::Indigo }), "virtualbox", &[("apps", "org.virtualbox.VirtualBox")]),
    app(Art::Badge(Badge::Key { palette: Hue::Green }), "keepassxc", &[("apps", "org.keepassxc.KeePassXC")]),
    app(Art::Badge(Badge::Flame { palette: Hue::Orange }), "flameshot", &[]),
    app(Art::Badge(Badge::Camera { palette: Hue::Charcoal }), "scrot", &[]),
    app(Art::Badge(Badge::Record { palette: Hue::Red }), "vokoscreen", &[("apps", "vokoscreenNG")]),
    app(Art::Badge(Badge::Speaker { palette: Hue::Sky }), "pavucontrol", &[("apps", "org.pulseaudio.pavucontrol")]),
    app(Art::Badge(Badge::Speaker { palette: Hue::Mint }), "volumeicon", &[]),
    app(Art::Badge(Badge::Bluetooth { palette: Hue::Sky }), "blueman", &[("apps", "blueman-manager")]),
    app(Art::Badge(Badge::Printer { palette: Hue::Sky }), "system-config-printer", &[]),
    app(Art::Badge(Badge::Key { palette: Hue::Slate }), "pass", &[("apps", "password-store")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Lilac, letter: 'F' }), "fontforge", &[("apps", "org.fontforge.FontForge")]),
    app(Art::Badge(Badge::Page { palette: Hue::Butter, kind: PageKind::Notepad }), "xpad", &[]),
    app(Art::Badge(Badge::Monitor { palette: Hue::Sky }), "remmina", &[("apps", "org.remmina.Remmina")]),
    app(Art::Badge(Badge::Disc { palette: Hue::Orange }), "xfburn", &[]),
    app(Art::Badge(Badge::Sun { palette: Hue::Orange }), "redshift", &[("apps", "redshift-gtk")]),

    // ── Gry ──
    app(Art::Badge(Badge::Steam), "steam", &[("apps", "steam-native"), ("apps", "com.valvesoftware.Steam")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Orange, letter: 'L' }), "lutris", &[("apps", "net.lutris.Lutris")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Indigo, letter: 'H' }), "heroic-games-launcher", &[("apps", "heroic")]),
    app(Art::Badge(Badge::Cube { palette: Hue::Green }), "prismlauncher", &[("apps", "PrismLauncher"), ("apps", "prism-launcher")]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Charcoal, style: TermStyle::Prompt }), "dosbox", &[("apps", "dosbox-staging")]),
    app(Art::Badge(Badge::Train { palette: Hue::Green }), "openttd", &[("apps", "org.openttd.OpenTTD")]),
    app(Art::Badge(Badge::Penguin { palette: Hue::Sky }), "pingus", &[]),
    app(Art::Badge(Badge::Bomb { palette: Hue::Red }), "bomberclone", &[]),
    app(Art::Badge(Badge::Gamepad { palette: Hue::Red }), "nestopia", &[]),
    app(Art::Badge(Badge::Pawn { palette: Hue::Butter }), "gnuchess", &[("apps", "chess")]),

    // ── Narzędzia deweloperskie ──
    app(Art::Badge(Badge::Tentacle { palette: Hue::Indigo }), "gitkraken", &[]),
    app(Art::Badge(Badge::Branch { palette: Hue::Orange }), "git", &[("apps", "git-gui"), ("apps", "gitk")]),
    app(Art::Badge(Badge::Branch { palette: Hue::Green }), "mercurial", &[("apps", "hg")]),
    app(Art::Badge(Badge::Transfer { palette: Hue::Sky }), "syncrosvn", &[]),

    // ── Dodatkowe popularne aplikacje ──
    app(Art::Badge(Badge::Fox { palette: Hue::Lilac }), "palemoon", &[]),
    app(Art::Badge(Badge::Globe { palette: Hue::Green }), "midori", &[]),
    app(Art::Badge(Badge::Globe { palette: Hue::Periwinkle }), "netsurf", &[]),
    app(Art::Badge(Badge::Globe { palette: Hue::Orange }), "seamonkey", &[]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Lilac, letter: 'L' }), "luakit", &[]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Slate, letter: 'N' }), "nyxt", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Peach, style: TermStyle::Prompt }), "qterminal", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Red, style: TermStyle::Prompt }), "st", &[("apps", "simpleterminal")]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Charcoal, style: TermStyle::Prompt }), "terminology", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Butter, style: TermStyle::Prompt }), "cool-retro-term", &[]),
    app(Art::Badge(Badge::Terminal { palette: Hue::Sky, style: TermStyle::Prompt }), "deepin-terminal", &[]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Green, letter: 'K' }), "kdevelop", &[("apps", "org.kde.kdevelop")]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Slate, letter: 'A' }), "atom", &[]),
    app(Art::Badge(Badge::Monogram { palette: Hue::Sky, letter: 'B' }), "brackets", &[]),
    app(Art::Badge(Badge::Image { palette: Hue::Sky }), "eog", &[("apps", "org.gnome.eog")]),
    app(Art::Badge(Badge::Image { palette: Hue::Green }), "gthumb", &[]),
    app(Art::Badge(Badge::Image { palette: Hue::Periwinkle }), "geeqie", &[]),
    app(Art::Badge(Badge::Image { palette: Hue::Charcoal }), "feh", &[]),
    app(Art::Badge(Badge::Image { palette: Hue::Slate }), "sxiv", &[]),
    app(Art::Badge(Badge::Play { palette: Hue::Peach }), "kdenlive", &[]),
    app(Art::Badge(Badge::Play { palette: Hue::Periwinkle }), "openshot", &[]),
    app(Art::Badge(Badge::Note { palette: Hue::Orange }), "clementine", &[]),
    app(Art::Badge(Badge::Note { palette: Hue::Sky }), "strawberry", &[]),
    app(Art::Badge(Badge::Note { palette: Hue::Periwinkle }), "elisa", &[("apps", "org.gnome.Elisa")]),
    app(Art::Badge(Badge::Note { palette: Hue::Indigo }), "audacity", &[]),
    app(Art::Badge(Badge::Hash { palette: Hue::Rose }), "slack", &[("apps", "com.slack.Slack")]),
    app(Art::Badge(Badge::Chat { palette: Hue::Sky }), "messenger", &[]),
    app(Art::Badge(Badge::Chat { palette: Hue::Lilac }), "viber", &[]),
    app(Art::Badge(Badge::Chat { palette: Hue::Periwinkle }), "skype", &[]),
    app(Art::Badge(Badge::Disk { palette: Hue::Indigo }), "gnome-disks", &[("apps", "org.gnome.DiskUtility")]),
    app(Art::Badge(Badge::Disk { palette: Hue::Orange }), "baobab", &[("apps", "org.gnome.baobab")]),
    app(Art::Badge(Badge::Bars { palette: Hue::Green }), "htop", &[]),
    app(Art::Badge(Badge::Bars { palette: Hue::Red }), "btop", &[]),
];


fn main() -> Result<(), Box<dyn Error>> {
    let root = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("assets/icons/Luna-Icons"));

    // Eksportujemy zawsze pastelowy, wbudowany zestaw — bez zależności od
    // konfiguracji użytkownika i bez wybranego zestawu zewnętrznego.
    libluna_core::icons::set_active_icon_set(None);
    libluna_core::icons::set_active_icon_theme(IconTheme::Luna);

    let theme = Theme::light();
    let text = TextEngine::none();
    let contexts: BTreeSet<&str> = EXPORTS
        .iter()
        .flat_map(|e| {
            std::iter::once(e.context).chain(e.aliases.iter().map(|(context, _)| *context))
        })
        .collect();

    let mut rendered = 0usize;
    let mut linked = 0usize;
    for size in SIZES {
        let mut renderer = SoftwareRenderer::new(size, size);
        let mut scene = Scene::new();
        for export in EXPORTS {
            let dir = root.join(format!("{size}x{size}")).join(export.context);
            fs::create_dir_all(&dir)?;

            scene.clear();
            {
                let mut ctx = PaintCtx::new(&mut scene, &theme, &text);
                draw_art(&mut ctx, export.art, size);
            }
            renderer.draw(&scene, 1.0, Color::TRANSPARENT);
            let png = renderer.encode_png().ok_or("nie udało się zakodować PNG")?;
            fs::write(dir.join(format!("{}.png", export.name)), png)?;
            rendered += 1;

            for (alias_context, alias_name) in export.aliases {
                let alias_dir = root.join(format!("{size}x{size}")).join(alias_context);
                fs::create_dir_all(&alias_dir)?;
                let link = alias_dir.join(format!("{alias_name}.png"));
                let _ = fs::remove_file(&link);
                let target = if *alias_context == export.context {
                    format!("{}.png", export.name)
                } else {
                    format!("../{}/{}.png", export.context, export.name)
                };
                make_symlink(Path::new(&target), &link)?;
                linked += 1;
            }
        }
    }

    write_index(&root, &contexts)?;
    let (svg_written, svg_linked) = export_svg(&root, &theme, &text)?;
    println!(
        "luna-icons: {} PNG + {} SVG + {} dowiązań w {}",
        rendered,
        svg_written,
        linked + svg_linked,
        root.display()
    );
    Ok(())
}

/// Eksportuje skalowalne wersje ikon (`scalable/<kontekst>/<nazwa>.svg`).
///
/// Rysujemy w nominalnej siatce 24×24 — tej samej, w której powstają ikony
/// interfejsu — więc współrzędne i grubości linii są identyczne z PNG.
fn export_svg(
    root: &Path,
    theme: &Theme,
    text: &dyn TextLayout,
) -> Result<(usize, usize), Box<dyn Error>> {
    let mut written = 0usize;
    let mut linked = 0usize;
    for export in EXPORTS {
        let dir = root.join("scalable").join(export.context);
        fs::create_dir_all(&dir)?;

        let mut scene = Scene::new();
        {
            let mut ctx = PaintCtx::new(&mut scene, theme, text);
            draw_art(&mut ctx, export.art, SVG_SIZE);
        }
        let svg = scene_to_svg(&scene, SVG_SIZE as f64, SVG_SIZE as f64);
        fs::write(dir.join(format!("{}.svg", export.name)), svg)?;
        written += 1;

        for (alias_context, alias_name) in export.aliases {
            let alias_dir = root.join("scalable").join(alias_context);
            fs::create_dir_all(&alias_dir)?;
            let link = alias_dir.join(format!("{alias_name}.svg"));
            let _ = fs::remove_file(&link);
            let target = if *alias_context == export.context {
                format!("{}.svg", export.name)
            } else {
                format!("../{}/{}.svg", export.context, export.name)
            };
            make_symlink(Path::new(&target), &link)?;
            linked += 1;
        }
    }
    Ok((written, linked))
}

/// Rysuje pojedynczą ikonę w kwadracie `size × size`.
fn draw_art(ctx: &mut PaintCtx, art: Art, size: u32) {
    let s = size as f64;
    match art {
        Art::Icon(name) => paint_icon(ctx, name, Rect::from_xywh(0.0, 0.0, s, s), Color::BLACK),
        Art::Folder => icon::folder(
            ctx,
            Color::BLACK,
            Rect::from_xywh(s * 0.125, s * 0.21, s * 0.75, s * 0.625),
        ),
        Art::Badge(badge) => art::paint_badge(&mut *ctx.scene, badge, s),
    }
}

#[cfg(unix)]
fn make_symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(not(unix))]
fn make_symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    // Poza Uniksem nie ma tanich dowiązań — kopiujemy plik docelowy.
    fs::copy(link.parent().unwrap_or(Path::new(".")).join(target), link).map(|_| ())
}

/// Zapisuje `index.theme` z listą katalogów i opisem kontekstów.
fn write_index(root: &Path, contexts: &BTreeSet<&str>) -> std::io::Result<()> {
    let mut dirs = Vec::new();
    for size in SIZES {
        for context in contexts {
            dirs.push(format!("{size}x{size}/{context}"));
        }
    }
    for context in contexts {
        dirs.push(format!("scalable/{context}"));
    }

    let mut text = String::from("[Icon Theme]\nName=Luna Icons\n");
    text.push_str("Comment=Pastelowe ikony środowiska Luna\n");
    text.push_str("Inherits=hicolor\n");
    text.push_str("Example=folder\n");
    text.push_str(&format!("Directories={}\n", dirs.join(",")));

    for size in SIZES {
        for context in contexts {
            text.push_str(&format!(
                "\n[{size}x{size}/{context}]\nSize={size}\nContext={}\nType=Fixed\n",
                context_name(context)
            ));
        }
    }
    for context in contexts {
        text.push_str(&format!(
            "\n[scalable/{context}]\nSize={SVG_SIZE}\nMinSize=16\nMaxSize=512\nContext={}\nType=Scalable\n",
            context_name(context)
        ));
    }
    fs::write(root.join("index.theme"), text)
}

fn context_name(context: &str) -> &'static str {
    match context {
        "apps" => "Applications",
        "places" => "Places",
        "devices" => "Devices",
        "mimetypes" => "MimeTypes",
        "actions" => "Actions",
        "status" => "Status",
        "categories" => "Categories",
        "emblems" => "Emblems",
        _ => "Applications",
    }
}
