//! Klasyfikacja pakietów: kategorie oraz ważność systemowa.
//!
//! Klasyfikacja uwzględnia nie tylko nazwę, ale też zależności: pakiety
//! wymagane przez pakiety krytyczne stają się krytyczne (z podaniem powodu).

use std::collections::{HashMap, HashSet, VecDeque};

use crate::packages::model::{AnalyzedPackage, PackageCategory, PackageRecord};

/// Rdzenie krytyczne systemu (nazwa, powód). Nie można ich odznaczyć.
pub const CRITICAL_ROOT_NAMES: &[(&str, &str)] = &[
    ("kernel", "jądro systemu jest wymagane do uruchomienia"),
    ("systemd", "PID 1 — system nie wystartuje bez niego"),
    (
        "glibc",
        "podstawowa biblioteka C używana przez każdy program",
    ),
    ("bash", "powłoka systemowa używana przez skrypty startowe"),
    ("coreutils", "podstawowe narzędzia systemowe"),
    ("util-linux", "narzędzia montowania i obsługi systemu"),
    ("mount", "montowanie filesystemów"),
    ("kmod", "obsługa modułów jądra"),
    ("pag", "menedżer pakietów używany do aktualizacji i naprawy"),
    ("pagan-initramfs", "buduje initramfs systemu i live"),
    ("pagan-release", "tożsamość i metadane wydania PaganOS"),
    (
        "grub",
        "bootloader wymagany do uruchomienia zainstalowanego systemu",
    ),
    ("efibootmgr", "zarządzanie wpisami startowymi UEFI"),
    ("dracut", "generowanie initramfs"),
    ("luna", "powłoka środowiska Luna"),
    ("luna-desktop", "metapakiet środowiska Luna"),
    ("luna-greeter", "ekran logowania"),
    ("luna-branding", "branding i domyślna konfiguracja Luny"),
    ("selene", "kompozytor Wayland środowiska Luna"),
    ("greetd", "menedżer logowania dla Luna Greeter"),
    ("libluna", "toolkit środowiska Luna"),
    ("wayland", "serwer wyświetlania"),
    ("dbus", "magistrala systemowa"),
    ("shadow", "konta użytkowników i hasła"),
    ("pam", "uwierzytelnianie systemowe"),
    ("ca-certificates", "zaufane certyfikaty HTTPS"),
    (
        "e2fsprogs",
        "narzędzia ext4 wymagane przy starcie/instalacji",
    ),
];

pub fn critical_root_reason(name: &str) -> Option<&'static str> {
    CRITICAL_ROOT_NAMES
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(_, reason)| *reason)
}

fn starts_any(name: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|prefix| name.starts_with(prefix))
}

fn name_has(name: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| name.contains(needle))
}

/// Kategoria bazowa na podstawie nazwy/opisu pakietu.
pub fn classify_name(name: &str, description: &str) -> PackageCategory {
    let name = name.to_ascii_lowercase();
    let desc = description.to_ascii_lowercase();

    if critical_root_reason(&name).is_some() {
        return PackageCategory::SystemCritical;
    }

    // Systemowe / ważne
    if starts_any(
        &name,
        &[
            "systemd",
            "libsystemd",
            "udev",
            "pam",
            "shadow",
            "util-linux",
            "e2fsprogs",
            "btrfs-progs",
            "xfsprogs",
            "dosfstools",
            "gptfdisk",
            "parted",
            "mdadm",
            "lvm2",
            "cryptsetup",
            "kmod",
            "linux-firmware",
            "grub",
            "efibootmgr",
            "os-prober",
            "polkit",
            "sudo",
            "ca-certificates",
            "tzdata",
            "kbd",
            "console-setup",
            "busybox",
            "filesystem",
            "dhcpcd",
            "dbus",
            "dbus-",
            "seatd",
            "rtkit",
            "nss",
            "linux-firmware",
            "pciutils",
            "usbutils",
            "hwdata",
            "lvm2",
            "mdadm",
            "quota",
        ],
    ) || name.ends_with("-firmware")
    {
        return PackageCategory::SystemImportant;
    }
    if name.contains("firmware") {
        return PackageCategory::SystemImportant;
    }

    // Aplikacje środowiska Luna (luna-editor, luna-calculator, ...) są
    // aplikacjami użytkownika, a nie rdzeniem środowiska graficznego.
    if name.starts_with("luna-")
        && !name.starts_with("luna-desktop")
        && !name.starts_with("luna-greeter")
        && !name.starts_with("luna-branding")
        && !name.starts_with("luna-session")
    {
        return PackageCategory::UserApplication;
    }

    // Środowiska graficzne i komponenty pulpitu
    if starts_any(
        &name,
        &[
            "luna",
            "selene",
            "plasma",
            "kde",
            "gnome",
            "gtk",
            "xfce",
            "xfwm",
            "xfdesktop",
            "xfconf",
            "thunar",
            "garcon",
            "exo",
            "tumbler",
            "lxqt",
            "labwc",
            "hypr",
            "sway",
            "waybar",
            "wofi",
            "rofi",
            "mako",
            "dunst",
            "greetd",
            "lightdm",
            "sddm",
            "gdm",
            "wayland",
            "xwayland",
            "wlroots",
            "seatd",
            "xdg-",
            "desktop-file-utils",
            "shared-mime-info",
            "qt",
            "qt6",
            "qml",
            "kf5",
            "kf6",
            "libwnck",
            "libgtk",
            "libadwaita",
            "gtk-layer-shell",
            "startup-notification",
            "enchant",
            "at-spi",
            "accountsservice",
            "xdg-desktop-portal",
            "gtk-layer-shell",
        ],
    ) {
        return PackageCategory::DesktopEnvironment;
    }

    // Sieć
    if starts_any(
        &name,
        &[
            "network",
            "nm-",
            "networkmanager",
            "wpa",
            "iw",
            "wireless",
            "iproute2",
            "iptables",
            "nftables",
            "curl",
            "wget",
            "openssh",
            "samba",
            "nfs-",
            "cifs",
            "dnsmasq",
            "avahi",
            "connman",
            "modemmanager",
            "mobile-broadband",
            "libcurl",
            "nghttp",
            "bind",
            "whois",
        ],
    ) {
        return PackageCategory::Network;
    }

    // Audio
    if starts_any(
        &name,
        &[
            "alsa",
            "pipewire",
            "pulse",
            "pavu",
            "wireplumber",
            "sof-firmware",
            "webrtc-audio",
            "libpulse",
            "libasound",
            "mpd",
            "mpg123",
        ],
    ) {
        return PackageCategory::Audio;
    }

    // Grafika
    if starts_any(
        &name,
        &[
            "mesa",
            "vulkan",
            "libgl",
            "libdrm",
            "nvidia",
            "amdgpu",
            "xf86-video",
            "intel-media",
            "cairo",
            "pango",
            "freetype",
            "harfbuzz",
            "fontconfig",
            "libpng",
            "libjpeg",
            "libwebp",
            "libavif",
            "libtiff",
            "libexif",
            "opengl",
            "glvnd",
            "xorg",
            "xcb-",
            "xkeyboard",
            "xwininfo",
            "libx",
            "imagemagick",
            "graphicsmagick",
            "wayland-protocols",
        ],
    ) {
        return PackageCategory::Graphics;
    }

    // Programowanie
    if starts_any(
        &name,
        &[
            "gcc",
            "clang",
            "llvm",
            "make",
            "cmake",
            "ninja",
            "meson",
            "git",
            "rust",
            "cargo",
            "python",
            "perl",
            "ruby",
            "nodejs",
            "binutils",
            "pkgconf",
            "autoconf",
            "automake",
            "libtool",
            "dkms",
            "vala",
            "gdb",
            "strace",
            "binutils",
            "flex",
            "bison",
            "gawk",
            "gettext",
            "intltool",
            "cmake",
            "m4",
            "patch",
            "pkg-config",
        ],
    ) {
        return PackageCategory::Development;
    }

    // Multimedia
    if starts_any(
        &name,
        &[
            "ffmpeg",
            "gstreamer",
            "vlc",
            "mpv",
            "mplayer",
            "libav",
            "libsdl",
            "sdl",
            "gtk-vnc",
            "mplayer",
            "rhythmbox",
            "audacious",
            "kdenlive",
            "obs-",
            "webkit",
            "webkit2gtk",
            "qt6-multimedia",
        ],
    ) {
        return PackageCategory::Multimedia;
    }

    // Aplikacje użytkownika
    if name.starts_with("luna-")
        || name_has(
            &name,
            &[
                "firefox",
                "zen-browser",
                "chromium",
                "brave",
                "vivaldi",
                "thunderbird",
                "steam",
                "lutris",
                "heroic",
                "discord",
                "telegram",
                "code",
                "vscode",
                "libreoffice",
                "gimp",
                "inkscape",
                "blender",
                "alacritty",
                "kitty",
                "terminator",
                "tilix",
                "filezilla",
                "transmission",
                "qalculate",
                "keepass",
                "signal",
                "element",
                "spotify",
                "audacity",
            ],
        )
        || starts_any(
            &name,
            &[
                "luna-",
                "xfce4-terminal",
                "xfce4-appfinder",
                "thunar",
                "mousepad",
            ],
        )
    {
        return PackageCategory::UserApplication;
    }

    if starts_any(
        &name,
        &[
            "htop",
            "btop",
            "nvtop",
            "neofetch",
            "fastfetch",
            "lsof",
            "tcpdump",
            "wireshark",
            "valgrind",
            "perf",
            "sysstat",
            "iotop",
            "ncdu",
            "tree",
            "less",
            "nano",
            "vim",
            "vim-",
            "emacs",
            "man-db",
            "man-",
            "nano",
            "tmux",
            "screen",
            "unzip",
            "zip",
            "p7zip",
            "unrar",
            "rsync",
            "jq",
            "yq",
        ],
    ) || name.ends_with("-doc")
        || name.ends_with("-debug")
        || name.ends_with("-devel")
        || desc.contains("documentation")
        || desc.contains("dokumentacja")
    {
        return PackageCategory::Optional;
    }

    PackageCategory::Unknown
}

/// Buduje pełną analizę katalogu: kategorie, wymagane przez, krytyczność
/// propagowaną po zależnościach.
pub fn analyze(records: Vec<PackageRecord>) -> Vec<AnalyzedPackage> {
    let mut by_name: HashMap<String, usize> = HashMap::new();
    let mut provider_index: HashMap<String, Vec<String>> = HashMap::new();
    for (idx, record) in records.iter().enumerate() {
        by_name.insert(record.name.clone(), idx);
        for provide in record.provider_names() {
            provider_index
                .entry(provide.to_owned())
                .or_default()
                .push(record.name.clone());
        }
    }

    // Reverse dependencies (bezpośrednie).
    let mut required_by: Vec<Vec<String>> = vec![Vec::new(); records.len()];
    for (idx, record) in records.iter().enumerate() {
        for dep in &record.dependencies {
            let dep_name = dep.split([' ', '>', '<', '=']).next().unwrap_or(dep);
            let candidates: Vec<String> = if let Some(targets) = provider_index.get(dep_name) {
                targets.clone()
            } else if by_name.contains_key(dep_name) {
                vec![dep_name.to_owned()]
            } else {
                Vec::new()
            };
            for target in candidates {
                if let Some(&target_idx) = by_name.get(&target) {
                    if target_idx != idx && !required_by[target_idx].contains(&record.name) {
                        required_by[target_idx].push(record.name.clone());
                    }
                }
            }
        }
    }
    for list in &mut required_by {
        list.sort();
        list.dedup();
    }

    let mut analyzed: Vec<AnalyzedPackage> = records
        .iter()
        .enumerate()
        .map(|(idx, record)| {
            let category = classify_name(&record.name, &record.description);
            let reason = critical_root_reason(&record.name).map(str::to_owned);
            AnalyzedPackage {
                record: record.clone(),
                category: if reason.is_some() {
                    PackageCategory::SystemCritical
                } else {
                    category
                },
                critical: reason.is_some(),
                critical_reason: reason,
                required_by: required_by[idx].clone(),
                selected: record.installed,
            }
        })
        .collect();

    // Propagacja krytyczności po zależnościach rdzeni krytycznych.
    let mut queue: VecDeque<(String, String)> = analyzed
        .iter()
        .filter(|a| a.critical)
        .map(|a| (a.record.name.clone(), a.record.name.clone()))
        .collect();
    let mut seen: HashSet<String> = queue.iter().map(|(n, _)| n.clone()).collect();
    while let Some((name, root)) = queue.pop_front() {
        let Some(record) = records_by_name(&analyzed, &name) else {
            continue;
        };
        let deps = record.dependencies.clone();
        for dep in deps {
            let dep_name = dep
                .split([' ', '>', '<', '='])
                .next()
                .unwrap_or(&dep)
                .to_owned();
            let resolved: Vec<String> = if let Some(targets) = provider_index.get(&dep_name) {
                targets.clone()
            } else if by_name.contains_key(&dep_name) {
                vec![dep_name.clone()]
            } else {
                Vec::new()
            };
            for target in resolved {
                if seen.insert(target.clone()) {
                    if let Some(pkg) = analyzed.iter_mut().find(|a| a.record.name == target) {
                        pkg.critical = true;
                        if pkg.critical_reason.is_none() {
                            pkg.critical_reason =
                                Some(format!("wymagany przez pakiet krytyczny {root}"));
                        }
                        if pkg.category != PackageCategory::SystemCritical
                            && pkg.category != PackageCategory::SystemImportant
                        {
                            pkg.category = PackageCategory::SystemImportant;
                        }
                    }
                    queue.push_back((target, root.clone()));
                }
            }
        }
    }

    analyzed
}

fn records_by_name<'a>(analyzed: &'a [AnalyzedPackage], name: &str) -> Option<&'a PackageRecord> {
    analyzed
        .iter()
        .find(|a| a.record.name == name)
        .map(|a| &a.record)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(name: &str, deps: &[&str], provides: &[&str]) -> PackageRecord {
        PackageRecord {
            name: name.into(),
            version: "1.0".into(),
            dependencies: deps.iter().map(|s| s.to_string()).collect(),
            provides: provides.iter().map(|s| s.to_string()).collect(),
            installed: true,
            available: true,
            ..Default::default()
        }
    }

    #[test]
    fn critical_roots_and_dependency_propagation() {
        let records = vec![
            record("systemd", &["libsystemd", "dbus"], &[]),
            record("libsystemd", &[], &[]),
            record("dbus", &[], &[]),
            record("dbus-helper", &[], &[]),
            record("some-random", &[], &[]),
        ];
        let analyzed = analyze(records);
        let systemd = analyzed.iter().find(|a| a.name() == "systemd").unwrap();
        assert!(systemd.critical);
        assert_eq!(systemd.category, PackageCategory::SystemCritical);
        let lib = analyzed.iter().find(|a| a.name() == "libsystemd").unwrap();
        assert!(lib.critical);
        assert!(lib.critical_reason.as_deref().unwrap().contains("systemd"));
        let random = analyzed.iter().find(|a| a.name() == "some-random").unwrap();
        assert!(!random.critical);
    }

    #[test]
    fn classifies_common_packages() {
        assert_eq!(
            classify_name("networkmanager", ""),
            PackageCategory::Network
        );
        assert_eq!(classify_name("pipewire", ""), PackageCategory::Audio);
        assert_eq!(classify_name("gcc", ""), PackageCategory::Development);
        assert_eq!(
            classify_name("luna-editor", ""),
            PackageCategory::UserApplication
        );
        assert_eq!(
            classify_name("mystery-package", ""),
            PackageCategory::Unknown
        );
    }

    #[test]
    fn computes_reverse_dependencies_with_provides() {
        let records = vec![
            record("app", &["virtual-shell"], &[]),
            record("bash", &[], &["virtual-shell"]),
        ];
        let analyzed = analyze(records);
        let bash = analyzed.iter().find(|a| a.name() == "bash").unwrap();
        assert_eq!(bash.required_by, vec!["app".to_string()]);
    }
}
