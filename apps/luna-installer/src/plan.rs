//! Plan instalacji: region, klawiatura, partycjonowanie, szyfrowanie i konto.
//!
//! Plan jest czysty (poza wykrywaniem domyślnych wartości), więc można go
//! testować bez dysków i roota. Hasła nie trafiają do `argv`: backend dostaje
//! je osobnymi liniami na `stdin`.

use libluna_i18n::LunaI18n;

use crate::disk::{self, Disk, MIN_FREE_BYTES};

/// Tryb partycjonowania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartitionMode {
    EraseDisk,
    FreeSpace,
    Manual,
}

impl PartitionMode {
    pub fn as_arg(self) -> &'static str {
        match self {
            Self::EraseDisk => "erase",
            Self::FreeSpace => "free",
            Self::Manual => "manual",
        }
    }

    pub fn label(self, i18n: &LunaI18n) -> String {
        match self {
            Self::EraseDisk => i18n
                .tr("Automatic partitioning — erase the disk")
                .to_owned(),
            Self::FreeSpace => i18n.tr("Install alongside — use free space").to_owned(),
            Self::Manual => i18n.tr("Manual partitioning").to_owned(),
        }
    }

    pub fn description(self, i18n: &LunaI18n) -> String {
        match self {
            Self::EraseDisk => i18n
                .tr("Creates a new partition table and removes every partition on the disk.")
                .to_owned(),
            Self::FreeSpace => i18n
                .tr("Keeps existing systems and installs into unallocated space (at least 20 GiB).")
                .to_owned(),
            Self::Manual => i18n
                .tr("Choose the root partition yourself; existing partitions are not resized.")
                .to_owned(),
        }
    }
}

/// System plików dla root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileSystem {
    Ext4,
    Btrfs,
    Xfs,
}

impl FileSystem {
    pub const ALL: [FileSystem; 3] = [Self::Ext4, Self::Btrfs, Self::Xfs];

    pub fn as_arg(self) -> &'static str {
        match self {
            Self::Ext4 => "ext4",
            Self::Btrfs => "btrfs",
            Self::Xfs => "xfs",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ext4 => "ext4",
            Self::Btrfs => "Btrfs",
            Self::Xfs => "XFS",
        }
    }
}

/// Dodatkowe grupy pakietów instalowane z repozytorium.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageGroup {
    Office,
    Internet,
    Multimedia,
    Utilities,
    Development,
}

impl PackageGroup {
    pub const ALL: [PackageGroup; 5] = [
        Self::Office,
        Self::Internet,
        Self::Multimedia,
        Self::Utilities,
        Self::Development,
    ];

    pub fn as_arg(self) -> &'static str {
        match self {
            Self::Office => "office",
            Self::Internet => "internet",
            Self::Multimedia => "multimedia",
            Self::Utilities => "utilities",
            Self::Development => "development",
        }
    }

    pub fn label(self, i18n: &LunaI18n) -> String {
        match self {
            Self::Office => i18n.tr("Office (LibreOffice)").to_owned(),
            Self::Internet => i18n.tr("Internet (Firefox, Thunderbird)").to_owned(),
            Self::Multimedia => i18n.tr("Multimedia (VLC, GIMP)").to_owned(),
            Self::Utilities => i18n
                .tr("Utilities (KeePassXC, Flameshot, GParted)")
                .to_owned(),
            Self::Development => i18n.tr("Development (Geany, Git)").to_owned(),
        }
    }

    pub fn packages(self) -> &'static [&'static str] {
        match self {
            Self::Office => &["libreoffice"],
            Self::Internet => &["firefox", "thunderbird"],
            Self::Multimedia => &["vlc", "gimp"],
            Self::Utilities => &["keepassxc", "flameshot", "gparted"],
            Self::Development => &["geany", "git"],
        }
    }
}

/// Środowisko graficzne instalowane z repozytorium.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopEnvironment {
    Keep,
    None,
    Luna,
    Xfce,
}

/// Pakiety środowiska Luna: metapakiet oraz usługi systemowe, których
/// wymaga pulpit (sieć, dźwięk, energia, druk, kolory, portale).
const LUNA_DESKTOP_PACKAGES: &[&str] = &[
    "luna-desktop",
    "networkmanager",
    "bluez",
    "polkit",
    "pipewire",
    "wireplumber",
    "upower",
    "power-profiles-daemon",
    "cups",
    "colord",
    "xdg-utils",
    "xdg-desktop-portal",
    "xdg-desktop-portal-gtk",
    "xdg-desktop-portal-luna",
];

/// Pakiety Xfce: meta-pakiet, menedżer logowania, motyw/układ PaganOS i usługi.
const XFCE_DESKTOP_PACKAGES: &[&str] = &[
    "xfce4",
    "lightdm",
    "lightdm-gtk-greeter",
    "pagan-xfce-look",
    "pagan-xfce-panel-layout",
    "networkmanager",
    "network-manager-applet",
    "pipewire",
    "wireplumber",
    "pavucontrol",
    "polkit-gnome",
    "upower",
    "bluez",
    "cups",
    "colord",
    "xdg-utils",
    "xdg-desktop-portal",
    "xdg-desktop-portal-gtk",
];

impl DesktopEnvironment {
    pub const ALL: [DesktopEnvironment; 4] = [Self::Keep, Self::Luna, Self::Xfce, Self::None];

    pub fn as_arg(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::None => "none",
            Self::Luna => "luna",
            Self::Xfce => "xfce",
        }
    }

    pub fn label(self, i18n: &LunaI18n) -> String {
        match self {
            Self::Keep => i18n
                .tr("Keep the live image (no package changes)")
                .to_owned(),
            Self::None => i18n.tr("Minimal — no desktop environment").to_owned(),
            Self::Luna => i18n.tr("Luna Desktop").to_owned(),
            Self::Xfce => i18n.tr("Xfce").to_owned(),
        }
    }

    pub fn description(self, i18n: &LunaI18n) -> String {
        match self {
            Self::Keep => i18n
                .tr("Copy the live system as-is. No extra packages are installed.")
                .to_owned(),
            Self::None => i18n
                .tr("Base system only — choose this with a minimal ISO to install without a desktop.")
                .to_owned(),
            Self::Luna => i18n
                .tr("Selene compositor, Luna shell and applications with system services.")
                .to_owned(),
            Self::Xfce => i18n
                .tr("Lightweight Xfce with the PaganOS look, LightDM and common tools.")
                .to_owned(),
        }
    }

    pub fn packages(self) -> &'static [&'static str] {
        match self {
            Self::Keep | Self::None => &[],
            Self::Luna => LUNA_DESKTOP_PACKAGES,
            Self::Xfce => XFCE_DESKTOP_PACKAGES,
        }
    }

    pub fn installs_packages(self) -> bool {
        !matches!(self, Self::Keep | Self::None)
    }
}

/// Pakiety sterownika NVIDIA (moduły gotowe pod rolling kernel + warstwa
/// użytkownika/DKMS, dekodowanie VA-API i narzędzia Vulkan).
pub const NVIDIA_PACKAGES: &[&str] = &[
    "nvidia-kernel",
    "nvidia",
    "nvidia-vaapi-driver",
    "vulkan-tools",
];

/// Swap: automatyczny, brak albo plik wymiany o wybranym rozmiarze.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwapChoice {
    Auto,
    None,
    Gb2,
    Gb4,
    Gb8,
}

impl SwapChoice {
    pub const ALL: [SwapChoice; 5] = [Self::Auto, Self::None, Self::Gb2, Self::Gb4, Self::Gb8];

    pub fn as_arg(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::None => "0",
            Self::Gb2 => "2",
            Self::Gb4 => "4",
            Self::Gb8 => "8",
        }
    }

    pub fn label(self, i18n: &LunaI18n) -> String {
        match self {
            Self::Auto => i18n.tr("Automatic swap file (based on RAM)").to_owned(),
            Self::None => i18n.tr("No swap file").to_owned(),
            Self::Gb2 => i18n.tr("2 GiB swap file").to_owned(),
            Self::Gb4 => i18n.tr("4 GiB swap file").to_owned(),
            Self::Gb8 => i18n.tr("8 GiB swap file").to_owned(),
        }
    }
}

/// Bootloader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bootloader {
    /// GRUB on UEFI, EXTLINUX on legacy BIOS.
    Grub,
    /// systemd-boot (`bootctl`) — UEFI only.
    SystemdBoot,
    /// Limine — UEFI and legacy BIOS.
    Limine,
    None,
}

impl Bootloader {
    /// Choices offered for the current firmware (systemd-boot is UEFI-only).
    pub const fn choices(uefi: bool) -> &'static [Bootloader] {
        const UEFI: [Bootloader; 4] = [
            Bootloader::Grub,
            Bootloader::SystemdBoot,
            Bootloader::Limine,
            Bootloader::None,
        ];
        const BIOS: [Bootloader; 3] = [Bootloader::Grub, Bootloader::Limine, Bootloader::None];
        if uefi {
            &UEFI
        } else {
            &BIOS
        }
    }

    pub fn as_arg(self) -> &'static str {
        match self {
            Self::Grub => "grub",
            Self::SystemdBoot => "systemd-boot",
            Self::Limine => "limine",
            Self::None => "none",
        }
    }

    pub fn label(self, i18n: &LunaI18n) -> String {
        match self {
            Self::Grub => i18n.tr("GRUB").to_owned(),
            Self::SystemdBoot => "systemd-boot".to_owned(),
            Self::Limine => "Limine".to_owned(),
            Self::None => i18n.tr("Do not install a boot loader").to_owned(),
        }
    }

    /// Label shown on the form and summary with the real firmware target.
    pub fn display_label(self, i18n: &LunaI18n, uefi: bool) -> String {
        match self {
            Self::Grub if uefi => format!("{} (UEFI)", self.label(i18n)),
            // On legacy BIOS the backend installs EXTLINUX, not GRUB.
            Self::Grub => "EXTLINUX (BIOS)".to_owned(),
            Self::SystemdBoot => "systemd-boot (UEFI)".to_owned(),
            Self::Limine => format!("Limine ({})", if uefi { "UEFI" } else { "BIOS" }),
            Self::None => self.label(i18n),
        }
    }
}

/// Sposób ustawienia hasła roota.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootMode {
    Locked,
    SamePassword,
    Custom,
}

impl RootMode {
    pub fn as_arg(self) -> &'static str {
        match self {
            Self::Locked => "locked",
            Self::SamePassword => "same",
            Self::Custom => "custom",
        }
    }

    pub fn label(self, i18n: &LunaI18n) -> String {
        match self {
            Self::Locked => i18n.tr("Lock the root account").to_owned(),
            Self::SamePassword => i18n.tr("Use the user password for root").to_owned(),
            Self::Custom => i18n.tr("Set a separate root password").to_owned(),
        }
    }
}

/// Dane konta, regionu i klawiatury.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub full_name: String,
    pub username: String,
    pub hostname: String,
    pub password: String,
    pub locale: String,
    pub timezone: String,
    pub keyboard_layout: String,
    pub keyboard_variant: String,
    pub keyboard_model: String,
    pub autologin: bool,
    pub root_mode: RootMode,
    pub root_password: String,
}

impl Default for Account {
    fn default() -> Self {
        Self {
            full_name: String::new(),
            username: default_username(),
            hostname: default_hostname(),
            password: String::new(),
            locale: default_locale(),
            timezone: detect_timezone(),
            keyboard_layout: "us".to_owned(),
            keyboard_variant: String::new(),
            keyboard_model: "pc105".to_owned(),
            autologin: false,
            root_mode: RootMode::Locked,
            root_password: String::new(),
        }
    }
}

/// Opcje partycjonowania i instalacji.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallOptions {
    pub mode: PartitionMode,
    pub filesystem: FileSystem,
    pub swap: SwapChoice,
    pub encrypt: bool,
    pub luks_passphrase: String,
    pub bootloader: Bootloader,
    pub update_system: bool,
    pub uefi: bool,
    pub desktop: DesktopEnvironment,
    pub package_groups: Vec<PackageGroup>,
    pub nvidia_driver: bool,
    pub root_partition: Option<String>,
    pub efi_partition: Option<String>,
    pub swap_partition: Option<String>,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            mode: PartitionMode::EraseDisk,
            filesystem: FileSystem::Ext4,
            swap: SwapChoice::Auto,
            encrypt: false,
            luks_passphrase: String::new(),
            bootloader: Bootloader::Grub,
            update_system: false,
            uefi: crate::checks::is_uefi(),
            desktop: DesktopEnvironment::Keep,
            package_groups: Vec::new(),
            nvidia_driver: false,
            root_partition: None,
            efi_partition: None,
            swap_partition: None,
        }
    }
}

impl InstallOptions {
    /// Konkretne pakiety do zainstalowania (bez duplikatów, w stabilnej kolejności).
    pub fn selected_packages(&self) -> Vec<String> {
        let mut packages: Vec<String> = Vec::new();
        let mut add = |name: &str| {
            if !packages.iter().any(|existing| existing == name) {
                packages.push(name.to_owned());
            }
        };
        for package in self.desktop.packages() {
            add(package);
        }
        for group in &self.package_groups {
            for package in group.packages() {
                add(package);
            }
        }
        if self.nvidia_driver {
            for package in NVIDIA_PACKAGES {
                add(package);
            }
        }
        packages
    }

    /// Czy instalacja wymaga pobrania pakietów z repozytorium.
    pub fn requires_network(&self) -> bool {
        self.desktop.installs_packages() || !self.package_groups.is_empty() || self.nvidia_driver
    }
}

/// Kompletny plan przekazywany do backendu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallPlan {
    pub disk: Disk,
    pub account: Account,
    pub options: InstallOptions,
}

impl InstallPlan {
    pub fn new(disk: Disk, account: Account, options: InstallOptions) -> Self {
        Self {
            disk,
            account,
            options,
        }
    }

    /// Argumenty backendu; hasła **nie** są tu przekazywane.
    pub fn backend_args(&self) -> Vec<String> {
        let mut args = vec![
            "--mode".to_owned(),
            self.options.mode.as_arg().to_owned(),
            "--disk".to_owned(),
            self.disk.path.clone(),
            "--filesystem".to_owned(),
            self.options.filesystem.as_arg().to_owned(),
            "--swap".to_owned(),
            self.options.swap.as_arg().to_owned(),
            "--encrypt".to_owned(),
            if self.options.encrypt { "yes" } else { "no" }.to_owned(),
            "--bootloader".to_owned(),
            self.options.bootloader.as_arg().to_owned(),
            "--update".to_owned(),
            if self.options.update_system {
                "yes"
            } else {
                "no"
            }
            .to_owned(),
            "--firmware".to_owned(),
            if self.options.uefi { "uefi" } else { "bios" }.to_owned(),
            "--hostname".to_owned(),
            self.account.hostname.clone(),
            "--username".to_owned(),
            self.account.username.clone(),
            "--full-name".to_owned(),
            self.account.full_name.clone(),
            "--locale".to_owned(),
            self.account.locale.clone(),
            "--timezone".to_owned(),
            self.account.timezone.clone(),
            "--keyboard-layout".to_owned(),
            self.account.keyboard_layout.clone(),
            "--keyboard-variant".to_owned(),
            self.account.keyboard_variant.clone(),
            "--keyboard-model".to_owned(),
            self.account.keyboard_model.clone(),
            "--autologin".to_owned(),
            if self.account.autologin { "yes" } else { "no" }.to_owned(),
            "--root-mode".to_owned(),
            self.account.root_mode.as_arg().to_owned(),
            "--desktop".to_owned(),
            self.options.desktop.as_arg().to_owned(),
            "--packages".to_owned(),
            self.options.selected_packages().join(","),
        ];
        if let Some(partition) = &self.options.root_partition {
            args.push("--root-partition".to_owned());
            args.push(partition.clone());
        }
        if let Some(partition) = &self.options.efi_partition {
            args.push("--efi-partition".to_owned());
            args.push(partition.clone());
        }
        if let Some(partition) = &self.options.swap_partition {
            args.push("--swap-partition".to_owned());
            args.push(partition.clone());
        }
        args
    }

    /// Sekrety na `stdin` w kolejności: user, root (opcjonalnie), LUKS (opcjonalnie).
    pub fn secrets(&self) -> Vec<String> {
        let root = if self.account.root_mode == RootMode::Custom {
            self.account.root_password.clone()
        } else {
            String::new()
        };
        let luks = if self.options.encrypt {
            self.options.luks_passphrase.clone()
        } else {
            String::new()
        };
        vec![self.account.password.clone(), root, luks]
    }

    /// Pary etykieta/wartość do ekranu podsumowania.
    pub fn summary(&self, i18n: &LunaI18n) -> Vec<(String, String)> {
        let mode = match self.options.mode {
            PartitionMode::Manual => {
                let root = self
                    .options
                    .root_partition
                    .clone()
                    .unwrap_or_else(|| "—".to_owned());
                format!("{} → {root}", self.options.mode.label(i18n))
            }
            _ => self.options.mode.label(i18n),
        };
        let encryption = if self.options.encrypt {
            i18n.tr("LUKS2 encryption enabled").to_owned()
        } else {
            i18n.tr("No encryption").to_owned()
        };
        let bootloader = self
            .options
            .bootloader
            .display_label(i18n, self.options.uefi);
        let root_mode = match self.account.root_mode {
            RootMode::Locked => RootMode::Locked.label(i18n),
            RootMode::SamePassword => RootMode::SamePassword.label(i18n),
            RootMode::Custom => RootMode::Custom.label(i18n),
        };
        let swap = if let Some(partition) = &self.options.swap_partition {
            format!("{} ({partition})", i18n.tr("Swap partition"))
        } else {
            self.options.swap.label(i18n)
        };
        vec![
            (
                i18n.tr("Disk").to_owned(),
                format!("{} ({})", self.disk.path, self.disk.size_label()),
            ),
            (i18n.tr("Partitioning").to_owned(), mode),
            (
                i18n.tr("Filesystem").to_owned(),
                self.options.filesystem.label().to_owned(),
            ),
            (i18n.tr("Swap").to_owned(), swap),
            (i18n.tr("Encryption").to_owned(), encryption),
            (i18n.tr("Boot loader").to_owned(), bootloader),
            (
                i18n.tr("System update").to_owned(),
                if self.options.update_system {
                    i18n.tr("Update during installation").to_owned()
                } else {
                    i18n.tr("Skip updates").to_owned()
                },
            ),
            (
                i18n.tr("Desktop environment").to_owned(),
                self.options.desktop.label(i18n),
            ),
            (
                i18n.tr("Graphics driver").to_owned(),
                if self.options.nvidia_driver {
                    i18n.tr("NVIDIA proprietary driver").to_owned()
                } else {
                    i18n.tr("Default").to_owned()
                },
            ),
            (
                i18n.tr("Additional packages").to_owned(),
                if self.options.package_groups.is_empty() {
                    i18n.tr("None").to_owned()
                } else {
                    self.options
                        .package_groups
                        .iter()
                        .map(|group| group.label(i18n))
                        .collect::<Vec<_>>()
                        .join(", ")
                },
            ),
            (i18n.tr("Language").to_owned(), self.account.locale.clone()),
            (
                i18n.tr("Keyboard").to_owned(),
                format!(
                    "{}{}, {}",
                    self.account.keyboard_layout,
                    if self.account.keyboard_variant.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", self.account.keyboard_variant)
                    },
                    self.account.keyboard_model
                ),
            ),
            (
                i18n.tr("Timezone").to_owned(),
                self.account.timezone.clone(),
            ),
            (
                i18n.tr("Full name").to_owned(),
                self.account.full_name.clone(),
            ),
            (
                i18n.tr("Username").to_owned(),
                self.account.username.clone(),
            ),
            (
                i18n.tr("Hostname").to_owned(),
                self.account.hostname.clone(),
            ),
            (
                i18n.tr("Automatic login").to_owned(),
                if self.account.autologin {
                    i18n.tr("Enabled").to_owned()
                } else {
                    i18n.tr("Disabled").to_owned()
                },
            ),
            (i18n.tr("Root account").to_owned(), root_mode),
        ]
    }
}

/// Pola formularza i pól wyszukiwania.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    FullName,
    Username,
    Hostname,
    Password,
    ConfirmPassword,
    RootPassword,
    RootConfirm,
    LuksPassword,
    LuksConfirm,
    LayoutSearch,
    TimezoneSearch,
    WifiPassword,
    Disk,
    Confirmation,
}

/// Błąd walidacji.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub field: Field,
    pub message: String,
}

impl Issue {
    fn new(field: Field, message: impl Into<String>) -> Self {
        Self {
            field,
            message: message.into(),
        }
    }
}

/// Waliduje cały plan.
pub fn validate(plan: &InstallPlan, i18n: &LunaI18n) -> Vec<Issue> {
    let mut issues = Vec::new();
    if !plan.disk.can_install() {
        issues.push(Issue::new(
            Field::Disk,
            plan.disk
                .protection
                .clone()
                .unwrap_or_else(|| i18n.tr("This disk cannot be used").to_owned()),
        ));
    }
    issues.extend(validate_options(&plan.options, i18n));
    issues.extend(validate_account(&plan.account, i18n));
    issues
}

/// Waliduje opcje partycjonowania.
pub fn validate_options(options: &InstallOptions, i18n: &LunaI18n) -> Vec<Issue> {
    let mut issues = Vec::new();
    if options.mode == PartitionMode::Manual {
        if options.root_partition.as_deref().unwrap_or("").is_empty() {
            issues.push(Issue::new(
                Field::Disk,
                i18n.tr("Choose a root partition").to_owned(),
            ));
        }
        if options.uefi && options.efi_partition.as_deref().unwrap_or("").is_empty() {
            issues.push(Issue::new(
                Field::Disk,
                i18n.tr("Choose the EFI system partition").to_owned(),
            ));
        }
    }
    if options.mode == PartitionMode::FreeSpace && !crate::checks::in_path("parted") {
        issues.push(Issue::new(
            Field::Disk,
            i18n.tr("parted is required to install into free space")
                .to_owned(),
        ));
    }
    for partition in [
        options.root_partition.as_deref(),
        options.efi_partition.as_deref(),
        options.swap_partition.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if !partition.starts_with("/dev/") || partition.contains("..") {
            issues.push(Issue::new(
                Field::Disk,
                i18n.tr("Invalid partition path").to_owned(),
            ));
        }
    }
    if options.encrypt {
        if let Some(message) = luks_error(&options.luks_passphrase, i18n) {
            issues.push(Issue::new(Field::LuksPassword, message));
        }
        if !crate::checks::in_path("cryptsetup") {
            issues.push(Issue::new(
                Field::LuksPassword,
                i18n.tr("cryptsetup is not available on this live image")
                    .to_owned(),
            ));
        }
    }
    match options.filesystem {
        FileSystem::Btrfs if !crate::checks::in_path("mkfs.btrfs") => issues.push(Issue::new(
            Field::Disk,
            i18n.tr("mkfs.btrfs is not available on this live image")
                .to_owned(),
        )),
        FileSystem::Xfs if !crate::checks::in_path("mkfs.xfs") => issues.push(Issue::new(
            Field::Disk,
            i18n.tr("mkfs.xfs is not available on this live image")
                .to_owned(),
        )),
        _ => {}
    }
    match options.bootloader {
        Bootloader::Grub if options.uefi => {
            if !crate::checks::in_path("grub-install") {
                issues.push(Issue::new(
                    Field::Disk,
                    i18n.tr("grub-install is not available on this live image")
                        .to_owned(),
                ));
            }
        }
        Bootloader::Grub => {
            if !crate::checks::in_path("extlinux") {
                issues.push(Issue::new(
                    Field::Disk,
                    i18n.tr("extlinux is not available on this live image")
                        .to_owned(),
                ));
            }
        }
        Bootloader::SystemdBoot => {
            if !options.uefi {
                issues.push(Issue::new(
                    Field::Disk,
                    i18n.tr("systemd-boot requires UEFI firmware").to_owned(),
                ));
            } else if !crate::checks::in_path("bootctl")
                && !asset_exists(&[
                    "/usr/lib/systemd/boot/efi/systemd-bootx64.efi",
                    "/usr/share/systemd/boot/efi/systemd-bootx64.efi",
                ])
            {
                issues.push(Issue::new(
                    Field::Disk,
                    i18n.tr("systemd-boot is not available on this live image")
                        .to_owned(),
                ));
            }
        }
        Bootloader::Limine => {
            let available = if options.uefi {
                asset_exists(&[
                    "/usr/share/limine/BOOTX64.EFI",
                    "/usr/local/share/limine/BOOTX64.EFI",
                ]) || crate::checks::in_path("limine")
            } else {
                crate::checks::in_path("limine")
                    && asset_exists(&[
                        "/usr/share/limine/limine-bios.sys",
                        "/usr/local/share/limine/limine-bios.sys",
                        "/usr/lib/limine/limine-bios.sys",
                    ])
            };
            if !available {
                issues.push(Issue::new(
                    Field::Disk,
                    i18n.tr("Limine is not available on this live image")
                        .to_owned(),
                ));
            }
        }
        Bootloader::None => {}
    }
    issues
}

/// Whether any of the candidate payload files exists on the live image.
fn asset_exists(candidates: &[&str]) -> bool {
    candidates
        .iter()
        .any(|path| std::path::Path::new(path).is_file())
}

/// Waliduje plan z uwzględnieniem wolnego miejsca na dysku.
pub fn validate_with_disk(plan: &InstallPlan, i18n: &LunaI18n) -> Vec<Issue> {
    let mut issues = validate(plan, i18n);
    if plan.options.mode == PartitionMode::FreeSpace && plan.disk.free_bytes < MIN_FREE_BYTES {
        issues.push(Issue::new(
            Field::Disk,
            i18n.tr_args(
                "Not enough unallocated space on {disk} (need at least 20 GiB)",
                &[("disk", &disk::format_size(plan.disk.free_bytes))],
            ),
        ));
    }
    if plan.account.root_mode == RootMode::Custom {
        if let Some(message) =
            password_error(&plan.account.root_password, &plan.account.username, i18n)
        {
            issues.push(Issue::new(Field::RootPassword, message));
        }
    }
    issues
}

/// Waliduje konto (bez opcji dysku).
pub fn validate_account(account: &Account, i18n: &LunaI18n) -> Vec<Issue> {
    let mut issues = Vec::new();
    if let Some(message) = full_name_error(&account.full_name, i18n) {
        issues.push(Issue::new(Field::FullName, message));
    }
    if let Some(message) = username_error(&account.username, i18n) {
        issues.push(Issue::new(Field::Username, message));
    }
    if let Some(message) = hostname_error(&account.hostname, i18n) {
        issues.push(Issue::new(Field::Hostname, message));
    }
    if let Some(message) = password_error(&account.password, &account.username, i18n) {
        issues.push(Issue::new(Field::Password, message));
    }
    if let Some(message) = locale_error(&account.locale, i18n) {
        issues.push(Issue::new(Field::Password, message));
    }
    if let Some(message) = timezone_error(&account.timezone, i18n) {
        issues.push(Issue::new(Field::Password, message));
    }
    if !crate::keyboard::valid_code(&account.keyboard_layout) {
        issues.push(Issue::new(
            Field::Password,
            i18n.tr("Invalid keyboard layout").to_owned(),
        ));
    }
    if !account.keyboard_variant.is_empty()
        && !crate::keyboard::valid_code(&account.keyboard_variant)
    {
        issues.push(Issue::new(
            Field::Password,
            i18n.tr("Invalid keyboard variant").to_owned(),
        ));
    }
    if !crate::keyboard::valid_code(&account.keyboard_model) {
        issues.push(Issue::new(
            Field::Password,
            i18n.tr("Invalid keyboard model").to_owned(),
        ));
    }
    issues
}

pub fn full_name_error(value: &str, i18n: &LunaI18n) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Some(i18n.tr("Enter your name").to_owned());
    }
    if trimmed.chars().count() > 64 {
        return Some(i18n.tr("Name is too long").to_owned());
    }
    if trimmed.chars().any(char::is_control) {
        return Some(i18n.tr("Name contains invalid characters").to_owned());
    }
    None
}

pub fn username_error(value: &str, i18n: &LunaI18n) -> Option<String> {
    if value.len() < 3 {
        return Some(i18n.tr("Use at least 3 characters").to_owned());
    }
    if value.len() > 32 {
        return Some(i18n.tr("Use at most 32 characters").to_owned());
    }
    let mut chars = value.chars();
    let first = chars.next().unwrap_or('_');
    if !(first.is_ascii_lowercase() || first == '_') {
        return Some(i18n.tr("Start with a lowercase letter or _").to_owned());
    }
    if !value
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Some(i18n.tr("Use lowercase letters, digits, - and _").to_owned());
    }
    const RESERVED: &[&str] = &[
        "root",
        "daemon",
        "bin",
        "sys",
        "sync",
        "games",
        "man",
        "lp",
        "mail",
        "news",
        "uucp",
        "proxy",
        "www-data",
        "backup",
        "list",
        "irc",
        "gnats",
        "nobody",
        "systemd-network",
        "systemd-resolve",
        "messagebus",
        "polkitd",
        "sshd",
    ];
    if RESERVED.contains(&value) {
        return Some(i18n.tr("This username is reserved").to_owned());
    }
    None
}

fn hostname_rule_error(value: &str) -> Option<&'static str> {
    if value.is_empty() {
        return Some("Enter a computer name");
    }
    if value.len() > 63 {
        return Some("Use at most 63 characters");
    }
    if value.starts_with('-') || value.ends_with('-') {
        return Some("Cannot start or end with -");
    }
    if !value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Some("Use letters, digits and -");
    }
    if value.chars().all(|c| c.is_ascii_digit()) {
        return Some("Computer name cannot be only digits");
    }
    None
}

pub fn hostname_error(value: &str, i18n: &LunaI18n) -> Option<String> {
    hostname_rule_error(value).map(|key| i18n.tr(key).to_owned())
}

pub fn password_error(value: &str, username: &str, i18n: &LunaI18n) -> Option<String> {
    if value.chars().count() < 8 {
        return Some(i18n.tr("Use at least 8 characters").to_owned());
    }
    if value.chars().any(char::is_control) {
        return Some(i18n.tr("Password contains invalid characters").to_owned());
    }
    if !username.is_empty() && value.eq_ignore_ascii_case(username) {
        return Some(i18n.tr("Password cannot be the username").to_owned());
    }
    None
}

pub fn luks_error(value: &str, i18n: &LunaI18n) -> Option<String> {
    if value.chars().count() < 8 {
        return Some(i18n.tr("Use at least 8 characters").to_owned());
    }
    if value.chars().any(char::is_control) {
        return Some(i18n.tr("Passphrase contains invalid characters").to_owned());
    }
    None
}

pub fn locale_error(value: &str, i18n: &LunaI18n) -> Option<String> {
    let valid = !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '@'));
    (!valid).then(|| i18n.tr("Invalid language code").to_owned())
}

fn timezone_is_valid(value: &str) -> bool {
    !value.is_empty()
        && !value.contains("..")
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+'))
}

pub fn timezone_error(value: &str, i18n: &LunaI18n) -> Option<String> {
    (!timezone_is_valid(value)).then(|| i18n.tr("Invalid timezone").to_owned())
}

/// Proponowana nazwa użytkownika z `$USER`/`$LOGNAME`.
pub fn default_username() -> String {
    let raw = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_default();
    let mut out: String = raw
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_' || *c == '-')
        .take(32)
        .collect();
    if out.len() < 3 {
        out = "luna".to_owned();
    }
    if !out
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
    {
        out.insert(0, 'l');
    }
    out
}

/// Nazwa komputera z `/etc/hostname` lub „luna”.
pub fn default_hostname() -> String {
    let raw = std::fs::read_to_string("/etc/hostname").unwrap_or_default();
    let candidate: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    if hostname_rule_error(&candidate).is_none() {
        candidate
    } else {
        "luna".to_owned()
    }
}

/// Język systemu w formacie locale (np. `pl_PL.UTF-8`).
pub fn default_locale() -> String {
    let language = libluna_i18n::preferred_locale().language().to_owned();
    crate::translations::locale_for(&language, &libluna_core::region::system_locales())
}

/// Strefa czasowa: `/etc/timezone` albo dowiązanie `/etc/localtime`.
pub fn detect_timezone() -> String {
    if let Ok(value) = std::fs::read_to_string("/etc/timezone") {
        let value = value.trim();
        if timezone_is_valid(value) {
            return value.to_owned();
        }
    }
    if let Ok(link) = std::fs::read_link("/etc/localtime") {
        let text = link.to_string_lossy();
        if let Some((_, zone)) = text.split_once("zoneinfo/") {
            if timezone_is_valid(zone) {
                return zone.to_owned();
            }
        }
    }
    "UTC".to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn i18n() -> LunaI18n {
        crate::i18n::new("en")
    }

    fn account(username: &str, password: &str) -> Account {
        Account {
            full_name: "Luna Tester".to_owned(),
            username: username.to_owned(),
            hostname: "luna-pc".to_owned(),
            password: password.to_owned(),
            locale: "pl_PL.UTF-8".to_owned(),
            timezone: "Europe/Warsaw".to_owned(),
            keyboard_layout: "pl".to_owned(),
            keyboard_variant: String::new(),
            keyboard_model: "pc105".to_owned(),
            autologin: false,
            root_mode: RootMode::Locked,
            root_password: String::new(),
        }
    }

    fn disk() -> Disk {
        let mut disk = Disk {
            name: "sda".to_owned(),
            path: "/dev/sda".to_owned(),
            size_bytes: 64_000_000_000,
            model: String::new(),
            removable: false,
            free_bytes: 30 * 1024 * 1024 * 1024,
            protection: None,
        };
        disk.free_bytes = MIN_FREE_BYTES;
        disk
    }

    #[test]
    fn valid_account_passes() {
        let i18n = i18n();
        assert!(validate_account(&account("luna", "bardzo-tajne"), &i18n).is_empty());
    }

    #[test]
    fn username_rules_are_enforced() {
        let i18n = i18n();
        assert!(username_error("ab", &i18n).is_some());
        assert!(username_error("Luna", &i18n).is_some());
        assert!(username_error("root", &i18n).is_some());
        assert!(username_error("luna user", &i18n).is_some());
        assert!(username_error("luna", &i18n).is_none());
    }

    #[test]
    fn password_needs_eight_characters_and_no_controls() {
        let i18n = i18n();
        assert!(password_error("short", "luna", &i18n).is_some());
        assert!(password_error("luna", "luna", &i18n).is_some());
        assert!(password_error("dobre-haslo", "luna", &i18n).is_none());
        assert!(password_error("zle\nhaslo", "luna", &i18n).is_some());
    }

    #[test]
    fn hostname_rules_are_enforced() {
        let i18n = i18n();
        assert!(hostname_error("-luna", &i18n).is_some());
        assert!(hostname_error("luna_pc", &i18n).is_some());
        assert!(hostname_error("1234", &i18n).is_some());
        assert!(hostname_error("luna-pc", &i18n).is_none());
    }

    #[test]
    fn timezone_rejects_path_traversal() {
        let i18n = i18n();
        assert!(timezone_error("../../etc", &i18n).is_some());
        assert!(timezone_error("Europe/Warsaw", &i18n).is_none());
    }

    #[test]
    fn backend_arguments_never_contain_secrets() {
        let plan = InstallPlan::new(
            disk(),
            account("luna", "tajne-haslo"),
            InstallOptions::default(),
        );
        let args = plan.backend_args().join(" ");
        assert!(args.contains("--disk /dev/sda"));
        assert!(!args.contains("tajne-haslo"));
        assert_eq!(plan.secrets()[0], "tajne-haslo");
    }

    #[test]
    fn bootloader_choices_follow_firmware_and_use_explicit_labels() {
        let i18n = crate::i18n::new("en");
        let uefi = Bootloader::choices(true);
        assert!(uefi.contains(&Bootloader::SystemdBoot));
        assert!(uefi.contains(&Bootloader::Limine));
        let bios = Bootloader::choices(false);
        assert!(!bios.contains(&Bootloader::SystemdBoot));
        assert!(bios.contains(&Bootloader::Limine));
        assert_eq!(Bootloader::SystemdBoot.as_arg(), "systemd-boot");
        assert_eq!(Bootloader::Limine.as_arg(), "limine");
        assert_eq!(Bootloader::Grub.display_label(&i18n, true), "GRUB (UEFI)");
        assert_eq!(Bootloader::Grub.display_label(&i18n, false), "EXTLINUX (BIOS)");
        assert_eq!(
            Bootloader::SystemdBoot.display_label(&i18n, true),
            "systemd-boot (UEFI)"
        );
        assert_eq!(Bootloader::Limine.display_label(&i18n, false), "Limine (BIOS)");
    }

    #[test]
    fn automatic_swap_is_the_default() {
        let options = InstallOptions::default();
        assert_eq!(options.swap, SwapChoice::Auto);
        assert_eq!(options.swap.as_arg(), "auto");
        assert!(SwapChoice::ALL.contains(&SwapChoice::Auto));
        assert!(SwapChoice::ALL.contains(&SwapChoice::Gb8));
    }

    #[test]
    fn options_are_passed_to_the_backend() {
        let mut options = InstallOptions::default();
        options.mode = PartitionMode::FreeSpace;
        options.filesystem = FileSystem::Btrfs;
        options.swap = SwapChoice::Gb4;
        options.encrypt = true;
        options.luks_passphrase = "bardzo-tajne".to_owned();
        options.bootloader = Bootloader::None;
        options.update_system = true;
        options.uefi = true;
        options.desktop = DesktopEnvironment::Xfce;
        options.package_groups = vec![PackageGroup::Office, PackageGroup::Internet];
        let plan = InstallPlan::new(disk(), account("luna", "tajne-haslo"), options);
        let args = plan.backend_args();
        assert!(args.windows(2).any(|pair| pair == ["--mode", "free"]));
        assert!(args
            .windows(2)
            .any(|pair| pair == ["--filesystem", "btrfs"]));
        assert!(args.windows(2).any(|pair| pair == ["--swap", "4"]));
        assert!(args.windows(2).any(|pair| pair == ["--encrypt", "yes"]));
        assert!(args.windows(2).any(|pair| pair == ["--bootloader", "none"]));
        assert!(args.windows(2).any(|pair| pair == ["--update", "yes"]));
        assert!(args.windows(2).any(|pair| pair == ["--firmware", "uefi"]));
        assert!(args.windows(2).any(|pair| pair == ["--desktop", "xfce"]));
        let packages = args
            .windows(2)
            .find(|pair| pair[0] == "--packages")
            .map(|pair| pair[1].clone())
            .expect("package list");
        assert!(packages.split(',').any(|name| name == "xfce4"));
        assert!(packages.split(',').any(|name| name == "libreoffice"));
        assert!(packages.split(',').any(|name| name == "firefox"));
        assert!(packages.split(',').all(|name| name != "lutris"));
        assert!(!args.join(" ").contains("bardzo-tajne"));
        assert_eq!(plan.secrets()[2], "bardzo-tajne");
    }

    #[test]
    fn selected_packages_are_deduplicated() {
        let mut options = InstallOptions::default();
        options.desktop = DesktopEnvironment::Luna;
        options.package_groups = vec![PackageGroup::Office, PackageGroup::Office];
        let packages = options.selected_packages();
        let mut unique = packages.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), packages.len());
        assert!(packages.iter().any(|name| name == "luna-desktop"));
        assert!(packages.iter().any(|name| name == "libreoffice"));
    }

    #[test]
    fn nvidia_driver_adds_packages_and_requires_network() {
        let mut options = InstallOptions::default();
        assert!(!options.requires_network());
        options.nvidia_driver = true;
        assert!(options.requires_network());
        let packages = options.selected_packages();
        for name in ["nvidia", "nvidia-kernel", "nvidia-vaapi-driver"] {
            assert!(packages.iter().any(|pkg| pkg == name), "missing {name}");
        }
    }

    #[test]
    fn keep_desktop_does_not_require_network() {
        let options = InstallOptions::default();
        assert!(!options.requires_network());
        let mut with_group = options.clone();
        with_group.package_groups = vec![PackageGroup::Office];
        assert!(with_group.requires_network());
    }

    #[test]
    fn protected_disk_blocks_plan() {
        let mut disk = disk();
        disk.protection = Some("Contains the running system".to_owned());
        let plan = InstallPlan::new(
            disk,
            account("luna", "tajne-haslo"),
            InstallOptions::default(),
        );
        let i18n = i18n();
        assert!(validate(&plan, &i18n)
            .iter()
            .any(|issue| issue.field == Field::Disk));
    }

    #[test]
    fn free_space_mode_requires_enough_space() {
        let mut disk = disk();
        disk.free_bytes = 10 * 1024 * 1024 * 1024;
        let mut options = InstallOptions::default();
        options.mode = PartitionMode::FreeSpace;
        let plan = InstallPlan::new(disk, account("luna", "tajne-haslo"), options);
        let i18n = i18n();
        assert!(validate_with_disk(&plan, &i18n)
            .iter()
            .any(|issue| issue.field == Field::Disk));
    }

    #[test]
    fn manual_mode_requires_root_partition() {
        let mut options = InstallOptions::default();
        options.mode = PartitionMode::Manual;
        options.uefi = false;
        let i18n = i18n();
        let issues = validate_options(&options, &i18n);
        assert!(issues.iter().any(|issue| issue.field == Field::Disk));
    }

    #[test]
    fn custom_root_password_is_validated() {
        let mut account = account("luna", "tajne-haslo");
        account.root_mode = RootMode::Custom;
        account.root_password = "krotkie".to_owned();
        let plan = InstallPlan::new(disk(), account, InstallOptions::default());
        let i18n = i18n();
        assert!(validate_with_disk(&plan, &i18n)
            .iter()
            .any(|issue| issue.field == Field::RootPassword));
    }
}
