//! Wbudowane tłumaczenia interfejsu Luna ISO (PL/EN).
//!
//! Klucz to angielski napis — brak tłumaczenia degraduje się łagodnie do
//! angielskiego, a potem do wspólnego katalogu libLuny.

use std::collections::HashMap;
use std::sync::OnceLock;

const EN: &[(&str, &str)] = &[
    ("Base system", "Base system"),
    ("Identity", "Identity"),
    ("Repositories", "Repositories"),
    ("Packages", "Packages"),
    ("Style", "Style"),
    ("Build ISO", "Build ISO"),
    ("Progress", "Progress"),
    ("Done", "Done"),
    ("Back", "Back"),
    ("Next", "Next"),
    ("Create ISO", "Create ISO"),
    ("Cancel", "Cancel"),
    ("Close", "Close"),
    ("Retry", "Retry"),
    ("Open folder", "Open folder"),
    ("Base system source", "Base system source"),
    (
        "The ISO is assembled from the current system.",
        "The ISO is assembled from the current system.",
    ),
    (
        "Live session detected — its root filesystem is used as the base.",
        "Live session detected — its root filesystem is used as the base.",
    ),
    ("Installed packages", "Installed packages"),
    ("Packages in the catalog", "Packages in the catalog"),
    ("Required tools", "Required tools"),
    ("Required packages", "Required packages"),
    ("present", "present"),
    ("not found", "not found"),
    ("Required", "Required"),
    ("Optional", "Optional"),
    ("Missing", "Missing"),
    ("Distribution name", "Distribution name"),
    ("ID", "ID"),
    ("Version", "Version"),
    ("VERSION_ID", "VERSION_ID"),
    ("Pretty name", "Pretty name"),
    ("Homepage", "Homepage"),
    ("Logo name", "Logo name"),
    ("Hostname", "Hostname"),
    ("Locale", "Locale"),
    ("Timezone", "Timezone"),
    ("Keyboard layout", "Keyboard layout"),
    ("Keyboard variant", "Keyboard variant"),
    ("Keyboard model", "Keyboard model"),
    ("Live user", "Live user"),
    ("Live user full name", "Live user full name"),
    (
        "Passwordless sudo for the live user",
        "Passwordless sudo for the live user",
    ),
    ("Add repository", "Add repository"),
    ("The package catalog comes from the local PAG cache; a new repository is fetched during the build.", "The package catalog comes from the local PAG cache; a new repository is fetched during the build."),
    ("Repository URL", "Repository URL"),
    ("Repository name", "Repository name"),
    ("Add", "Add"),
    ("Remove", "Remove"),
    ("Built in", "Built in"),
    ("Use in the installed system", "Use in the installed system"),
    ("Search packages…", "Search packages…"),
    ("Selected", "Selected"),
    ("installed", "installed"),
    ("system", "system"),
    (
        "Clone the current Luna style",
        "Clone the current Luna style",
    ),
    ("Theme", "Theme"),
    ("Next theme", "Next theme"),
    ("Wallpaper", "Wallpaper"),
    ("Detect", "Detect"),
    ("Logo file", "Logo file"),
    ("Accent", "Accent"),
    ("Output ISO", "Output ISO"),
    ("Volume label", "Volume label"),
    ("Work directory", "Work directory"),
    ("Compression", "Compression"),
    ("Change", "Change"),
    (
        "Run package hooks in the chroot (advanced)",
        "Run package hooks in the chroot (advanced)",
    ),
    ("Keep the work directory", "Keep the work directory"),
    (
        "Allow unsigned repositories (not recommended)",
        "Allow unsigned repositories (not recommended)",
    ),
    (
        "Keep existing users and password hashes",
        "Keep existing users and password hashes",
    ),
    ("Summary", "Summary"),
    ("Blocking problems", "Blocking problems"),
    ("Warnings", "Warnings"),
    ("Ready to build.", "Ready to build."),
    ("The ISO is being built…", "The ISO is being built…"),
    ("ISO created", "ISO created"),
    ("ISO build failed", "ISO build failed"),
    ("Log", "Log"),
    (
        "No package matches the search.",
        "No package matches the search.",
    ),
    ("Repository added.", "Repository added."),
    ("Invalid repository URL.", "Invalid repository URL."),
    (
        "This repository already exists.",
        "This repository already exists.",
    ),
    (
        "Built-in repositories cannot be removed.",
        "Built-in repositories cannot be removed.",
    ),
    (
        "Add at least one package repository.",
        "Add at least one package repository.",
    ),
    (
        "Distribution name is required.",
        "Distribution name is required.",
    ),
    (
        "ID must be lowercase letters/digits/hyphens (e.g. luna).",
        "ID must be lowercase letters/digits/hyphens (e.g. luna).",
    ),
    ("Version is required.", "Version is required."),
    ("VERSION_ID is required.", "VERSION_ID is required."),
    (
        "Hostname may contain letters, digits and hyphens.",
        "Hostname may contain letters, digits and hyphens.",
    ),
    (
        "Locale must look like pl_PL.UTF-8.",
        "Locale must look like pl_PL.UTF-8.",
    ),
    ("Invalid timezone.", "Invalid timezone."),
    ("Invalid keyboard layout.", "Invalid keyboard layout."),
    ("Invalid keyboard variant.", "Invalid keyboard variant."),
    ("Invalid keyboard model.", "Invalid keyboard model."),
    (
        "Live user must be a valid lowercase login name.",
        "Live user must be a valid lowercase login name.",
    ),
    (
        "Homepage must be an https:// URL.",
        "Homepage must be an https:// URL.",
    ),
    (
        "Repository name is required.",
        "Repository name is required.",
    ),
    (
        "Output file must end with .iso.",
        "Output file must end with .iso.",
    ),
    (
        "Output path must be absolute.",
        "Output path must be absolute.",
    ),
    (
        "Volume label: 1–32 characters, A–Z, 0–9, _ or -.",
        "Volume label: 1–32 characters, A–Z, 0–9, _ or -.",
    ),
    (
        "Work directory must be absolute.",
        "Work directory must be absolute.",
    ),
    (
        "Wallpaper path must be absolute.",
        "Wallpaper path must be absolute.",
    ),
    ("Logo path must be absolute.", "Logo path must be absolute."),
    (
        "Accent must be one of: blue, teal, green, yellow, orange, red, pink, purple, slate.",
        "Accent must be one of: blue, teal, green, yellow, orange, red, pink, purple, slate.",
    ),
    (
        "Unsupported ISO compression.",
        "Unsupported ISO compression.",
    ),
    (
        "ISO backend not found (luna-iso-backend). Install it or run from the repository.",
        "ISO backend not found (luna-iso-backend). Install it or run from the repository.",
    ),
    (
        "pkexec was not found — creating an ISO needs administrator rights.",
        "pkexec was not found — creating an ISO needs administrator rights.",
    ),
    (
        "Could not start the ISO backend: {error}",
        "Could not start the ISO backend: {error}",
    ),
    (
        "ISO build failed (exit code {code}).",
        "ISO build failed (exit code {code}).",
    ),
    (
        "Lost contact with the ISO backend: {error}",
        "Lost contact with the ISO backend: {error}",
    ),
    ("Create a {system} ISO", "Create a {system} ISO"),
    ("Summary", "Summary"),
    (
        "Locale, timezone, keyboard and the live user were detected from this computer. You can change any of them.",
        "Locale, timezone, keyboard and the live user were detected from this computer. You can change any of them.",
    ),
    ("Packages from the current system", "Packages from the current system"),
    (
        "Uncheck packages you do not want in the image. Packages marked as required cannot be removed.",
        "Uncheck packages you do not want in the image. Packages marked as required cannot be removed.",
    ),
    ("Desktop environment", "Desktop environment"),
    ("Detected on this computer", "Detected on this computer"),
    ("Selected for the image", "Selected for the image"),
    ("Additional packages from repositories", "Additional packages from repositories"),
    (
        "The search field filters both lists. Selected packages are downloaded during the build.",
        "The search field filters both lists. Selected packages are downloaded during the build.",
    ),
    ("Clone the current desktop style", "Clone the current desktop style"),
    ("Detected desktop", "Detected desktop"),
    ("Target", "Target"),
    ("Will clone configuration of", "Will clone configuration of"),
    ("Detected", "Detected"),
    (
        "The next screen lists everything that will be downloaded, installed and removed.",
        "The next screen lists everything that will be downloaded, installed and removed.",
    ),
    ("Distribution", "Distribution"),
    ("Keyboard", "Keyboard"),
    ("Base and desktop", "Base and desktop"),
    ("Base system", "Base system"),
    ("Will be installed", "Will be installed"),
    ("packages below", "packages below"),
    ("No extra packages selected.", "No extra packages selected."),
    ("packages", "packages"),
    ("at least", "at least"),
    ("more", "more"),
    ("Will be removed from the base", "Will be removed from the base"),
    ("Nothing — the whole base system is kept.", "Nothing — the whole base system is kept."),
    ("frees about", "frees about"),
    ("Clone current style", "Clone current style"),
    ("yes", "yes"),
    ("no", "no"),
    ("Output", "Output"),
    ("System packages", "System packages"),
    ("excluded", "excluded"),
    ("required", "required"),
    ("Grant administrator rights", "Grant administrator rights"),
    ("Administrator rights: not requested", "Administrator rights: not requested"),
    ("Waiting for the administrator password…", "Waiting for the administrator password…"),
    ("Administrator rights: granted", "Administrator rights: granted"),
    ("Administrator rights denied", "Administrator rights denied"),
    ("Waiting for administrator rights…", "Waiting for administrator rights…"),
    (
        "The privileged ISO backend is no longer available.",
        "The privileged ISO backend is no longer available.",
    ),
    ("Could not send the build plan: {error}", "Could not send the build plan: {error}"),
    (
        "The ISO backend stopped before the build started.",
        "The ISO backend stopped before the build started.",
    ),
    (
        "Administrator rights were not granted (exit code {code}).",
        "Administrator rights were not granted (exit code {code}).",
    ),
    ("the kernel is required to boot", "the kernel is required to boot"),
    ("PID 1 — the system cannot start without it", "PID 1 — the system cannot start without it"),
    (
        "the base C library used by every program",
        "the base C library used by every program",
    ),
    (
        "the package manager used to repair and update the system",
        "the package manager used to repair and update the system",
    ),
    ("builds the live initramfs", "builds the live initramfs"),
    (
        "PaganOS identity and release metadata",
        "PaganOS identity and release metadata",
    ),
    ("the Luna desktop environment", "the Luna desktop environment"),
    (
        "Luna branding and default configuration",
        "Luna branding and default configuration",
    ),
    ("the Luna desktop surface", "the Luna desktop surface"),
    ("the login screen", "the login screen"),
    ("the login manager", "the login manager"),
    ("the display server", "the display server"),
    (
        "Write the ISO to a USB drive (for example with dd) and boot the computer from it. The live session starts the Luna installer.",
        "Write the ISO to a USB drive (for example with dd) and boot the computer from it. The live session starts the Luna installer.",
    ),
];

const PL: &[(&str, &str)] = &[
    ("Base system", "System bazowy"),
    ("Identity", "Tożsamość"),
    ("Repositories", "Repozytoria"),
    ("Packages", "Pakiety"),
    ("Style", "Styl"),
    ("Build ISO", "Buduj ISO"),
    ("Progress", "Postęp"),
    ("Done", "Gotowe"),
    ("Back", "Wstecz"),
    ("Next", "Dalej"),
    ("Create ISO", "Utwórz ISO"),
    ("Cancel", "Anuluj"),
    ("Close", "Zamknij"),
    ("Retry", "Ponów"),
    ("Open folder", "Otwórz katalog"),
    ("Base system source", "Źródło systemu bazowego"),
    (
        "The ISO is assembled from the current system.",
        "ISO jest składane z bieżącego systemu.",
    ),
    (
        "Live session detected — its root filesystem is used as the base.",
        "Wykryto sesję live — jej system plików jest bazą ISO.",
    ),
    ("Installed packages", "Zainstalowane pakiety"),
    ("Packages in the catalog", "Pakiety w katalogu"),
    ("Required tools", "Wymagane narzędzia"),
    ("Required packages", "Wymagane pakiety"),
    ("present", "obecny"),
    ("not found", "nie znaleziono"),
    ("Required", "Wymagane"),
    ("Optional", "Opcjonalne"),
    ("Missing", "Brak"),
    ("Distribution name", "Nazwa dystrybucji"),
    ("ID", "ID"),
    ("Version", "Wersja"),
    ("VERSION_ID", "VERSION_ID"),
    ("Pretty name", "Pełna nazwa"),
    ("Homepage", "Strona domowa"),
    ("Logo name", "Nazwa logo"),
    ("Hostname", "Nazwa hosta"),
    ("Locale", "Język/locale"),
    ("Timezone", "Strefa czasowa"),
    ("Keyboard layout", "Układ klawiatury"),
    ("Keyboard variant", "Wariant klawiatury"),
    ("Keyboard model", "Model klawiatury"),
    ("Live user", "Użytkownik live"),
    ("Live user full name", "Pełna nazwa użytkownika live"),
    (
        "Passwordless sudo for the live user",
        "sudo bez hasła dla użytkownika live",
    ),
    ("Add repository", "Dodaj repozytorium"),
    ("The package catalog comes from the local PAG cache; a new repository is fetched during the build.", "Katalog pakietów pochodzi z lokalnego cache PAG; nowe repozytorium zostanie pobrane podczas budowy."),
    ("Repository URL", "URL repozytorium"),
    ("Repository name", "Nazwa repozytorium"),
    ("Add", "Dodaj"),
    ("Remove", "Usuń"),
    ("Built in", "Wbudowane"),
    (
        "Use in the installed system",
        "Użyj w instalowanym systemie",
    ),
    ("Search packages…", "Szukaj pakietów…"),
    ("Selected", "Wybrane"),
    ("installed", "zainstalowany"),
    ("system", "systemowy"),
    ("Clone the current Luna style", "Sklonuj obecny styl Luny"),
    ("Theme", "Motyw"),
    ("Next theme", "Następny motyw"),
    ("Wallpaper", "Tapeta"),
    ("Detect", "Wykryj"),
    ("Logo file", "Plik logo"),
    ("Accent", "Akcent"),
    ("Output ISO", "Plik ISO"),
    ("Volume label", "Etykieta nośnika"),
    ("Work directory", "Katalog roboczy"),
    ("Compression", "Kompresja"),
    ("Change", "Zmień"),
    (
        "Run package hooks in the chroot (advanced)",
        "Uruchom hooki pakietów w chroot (zaawansowane)",
    ),
    ("Keep the work directory", "Zachowaj katalog roboczy"),
    (
        "Allow unsigned repositories (not recommended)",
        "Pozwól na niepodpisane repozytoria (niezalecane)",
    ),
    (
        "Keep existing users and password hashes",
        "Zachowaj istniejących użytkowników i hasła",
    ),
    ("Summary", "Podsumowanie"),
    ("Blocking problems", "Błędy blokujące"),
    ("Warnings", "Ostrzeżenia"),
    ("Ready to build.", "Gotowe do budowy."),
    ("The ISO is being built…", "Trwa budowa ISO…"),
    ("ISO created", "ISO utworzone"),
    ("ISO build failed", "Budowa ISO nie powiodła się"),
    ("Log", "Dziennik"),
    (
        "No package matches the search.",
        "Żaden pakiet nie pasuje do wyszukiwania.",
    ),
    ("Repository added.", "Dodano repozytorium."),
    ("Invalid repository URL.", "Nieprawidłowy URL repozytorium."),
    (
        "This repository already exists.",
        "To repozytorium już istnieje.",
    ),
    (
        "Built-in repositories cannot be removed.",
        "Nie można usunąć wbudowanego repozytorium.",
    ),
    (
        "Add at least one package repository.",
        "Dodaj co najmniej jedno repozytorium pakietów.",
    ),
    (
        "Distribution name is required.",
        "Nazwa dystrybucji jest wymagana.",
    ),
    (
        "ID must be lowercase letters/digits/hyphens (e.g. luna).",
        "ID: małe litery, cyfry i myślniki (np. luna).",
    ),
    ("Version is required.", "Wersja jest wymagana."),
    ("VERSION_ID is required.", "VERSION_ID jest wymagane."),
    (
        "Hostname may contain letters, digits and hyphens.",
        "Nazwa hosta może zawierać litery, cyfry i myślniki.",
    ),
    (
        "Locale must look like pl_PL.UTF-8.",
        "Locale musi wyglądać jak pl_PL.UTF-8.",
    ),
    ("Invalid timezone.", "Nieprawidłowa strefa czasowa."),
    (
        "Invalid keyboard layout.",
        "Nieprawidłowy układ klawiatury.",
    ),
    (
        "Invalid keyboard variant.",
        "Nieprawidłowy wariant klawiatury.",
    ),
    ("Invalid keyboard model.", "Nieprawidłowy model klawiatury."),
    (
        "Live user must be a valid lowercase login name.",
        "Użytkownik live musi być poprawną małą nazwą logowania.",
    ),
    (
        "Homepage must be an https:// URL.",
        "Strona domowa musi być adresem https://.",
    ),
    (
        "Repository name is required.",
        "Nazwa repozytorium jest wymagana.",
    ),
    (
        "Output file must end with .iso.",
        "Plik wyjściowy musi kończyć się na .iso.",
    ),
    (
        "Output path must be absolute.",
        "Ścieżka wyjściowa musi być bezwzględna.",
    ),
    (
        "Volume label: 1–32 characters, A–Z, 0–9, _ or -.",
        "Etykieta: 1–32 znaki, A–Z, 0–9, _ lub -.",
    ),
    (
        "Work directory must be absolute.",
        "Katalog roboczy musi być bezwzględny.",
    ),
    (
        "Wallpaper path must be absolute.",
        "Ścieżka tapety musi być bezwzględna.",
    ),
    (
        "Logo path must be absolute.",
        "Ścieżka logo musi być bezwzględna.",
    ),
    (
        "Accent must be one of: blue, teal, green, yellow, orange, red, pink, purple, slate.",
        "Akcent: blue, teal, green, yellow, orange, red, pink, purple lub slate.",
    ),
    (
        "Unsupported ISO compression.",
        "Nieobsługiwana kompresja ISO.",
    ),
    (
        "ISO backend not found (luna-iso-backend). Install it or run from the repository.",
        "Nie znaleziono backendu ISO (luna-iso-backend). Zainstaluj go lub uruchom z repozytorium.",
    ),
    (
        "pkexec was not found — creating an ISO needs administrator rights.",
        "Nie znaleziono pkexec — utworzenie ISO wymaga uprawnień administratora.",
    ),
    (
        "Could not start the ISO backend: {error}",
        "Nie można uruchomić backendu ISO: {error}",
    ),
    (
        "ISO build failed (exit code {code}).",
        "Budowa ISO nie powiodła się (kod {code}).",
    ),
    (
        "Lost contact with the ISO backend: {error}",
        "Utracono kontakt z backendem ISO: {error}",
    ),
    ("Create a {system} ISO", "Utwórz ISO systemu {system}"),
    ("Summary", "Podsumowanie"),
    (
        "Locale, timezone, keyboard and the live user were detected from this computer. You can change any of them.",
        "Język, strefa czasowa, klawiatura i użytkownik live zostały wykryte z tego komputera. Możesz je zmienić.",
    ),
    ("Packages from the current system", "Pakiety z obecnego systemu"),
    (
        "Uncheck packages you do not want in the image. Packages marked as required cannot be removed.",
        "Odznacz pakiety, których nie chcesz w obrazie. Pakietów oznaczonych jako wymagane nie można usunąć.",
    ),
    ("Desktop environment", "Środowisko graficzne"),
    ("Detected on this computer", "Wykryto na tym komputerze"),
    ("Selected for the image", "Wybrane do obrazu"),
    ("Additional packages from repositories", "Dodatkowe pakiety z repozytoriów"),
    (
        "The search field filters both lists. Selected packages are downloaded during the build.",
        "Pole wyszukiwania filtruje obie listy. Wybrane pakiety są pobierane podczas budowy.",
    ),
    ("Clone the current desktop style", "Sklonuj styl obecnego pulpitu"),
    ("Detected desktop", "Wykryty pulpit"),
    ("Target", "Cel"),
    ("Will clone configuration of", "Zostanie sklonowana konfiguracja"),
    ("Detected", "Wykryto"),
    (
        "The next screen lists everything that will be downloaded, installed and removed.",
        "Następny ekran pokazuje wszystko, co zostanie pobrane, zainstalowane i usunięte.",
    ),
    ("Distribution", "Dystrybucja"),
    ("Keyboard", "Klawiatura"),
    ("Base and desktop", "System i pulpit"),
    ("Base system", "System bazowy"),
    ("Will be installed", "Zostanie zainstalowane"),
    ("packages below", "pakietów poniżej"),
    ("No extra packages selected.", "Nie wybrano dodatkowych pakietów."),
    ("packages", "pakietów"),
    ("at least", "co najmniej"),
    ("more", "więcej"),
    ("Will be removed from the base", "Zostanie usunięte z systemu bazowego"),
    (
        "Nothing — the whole base system is kept.",
        "Nic — cały system bazowy zostaje zachowany.",
    ),
    ("frees about", "uwalnia około"),
    ("Clone current style", "Klonuj obecny styl"),
    ("yes", "tak"),
    ("no", "nie"),
    ("Output", "Wynik"),
    ("System packages", "Pakiety systemowe"),
    ("excluded", "wykluczone"),
    ("required", "wymagany"),
    ("Grant administrator rights", "Przyznaj uprawnienia administratora"),
    (
        "Administrator rights: not requested",
        "Uprawnienia administratora: nie zażądano",
    ),
    (
        "Waiting for the administrator password…",
        "Czekam na hasło administratora…",
    ),
    (
        "Administrator rights: granted",
        "Uprawnienia administratora: przyznane",
    ),
    ("Administrator rights denied", "Odmowa uprawnień administratora"),
    (
        "Waiting for administrator rights…",
        "Czekam na uprawnienia administratora…",
    ),
    (
        "The privileged ISO backend is no longer available.",
        "Uprzywilejowany backend ISO nie jest już dostępny.",
    ),
    (
        "Could not send the build plan: {error}",
        "Nie można wysłać planu budowy: {error}",
    ),
    (
        "The ISO backend stopped before the build started.",
        "Backend ISO zatrzymał się przed rozpoczęciem budowy.",
    ),
    (
        "Administrator rights were not granted (exit code {code}).",
        "Nie przyznano uprawnień administratora (kod {code}).",
    ),
    ("the kernel is required to boot", "jądro jest wymagane do uruchomienia"),
    (
        "PID 1 — the system cannot start without it",
        "PID 1 — system nie wystartuje bez niego",
    ),
    (
        "the base C library used by every program",
        "podstawowa biblioteka C używana przez każdy program",
    ),
    (
        "the package manager used to repair and update the system",
        "menedżer pakietów do naprawy i aktualizacji systemu",
    ),
    ("builds the live initramfs", "buduje initramfs live"),
    (
        "PaganOS identity and release metadata",
        "tożsamość i metadane wydania PaganOS",
    ),
    ("the Luna desktop environment", "środowisko graficzne Luna"),
    (
        "Luna branding and default configuration",
        "branding i domyślna konfiguracja Luna",
    ),
    ("the Luna desktop surface", "pulpit Luna"),
    ("the login screen", "ekran logowania"),
    ("the login manager", "menedżer logowania"),
    ("the display server", "serwer wyświetlania"),
    (
        "Write the ISO to a USB drive (for example with dd) and boot the computer from it. The live session starts the Luna installer.",
        "Zapisz ISO na pendrive (np. przez dd) i uruchom komputer z niego. Sesja live uruchomi instalator Luna.",
    ),
];

fn map(language: &str) -> &'static HashMap<&'static str, &'static str> {
    static EN_MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    static PL_MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    if language == "pl" {
        PL_MAP.get_or_init(|| PL.iter().copied().collect())
    } else {
        EN_MAP.get_or_init(|| EN.iter().copied().collect())
    }
}

/// Tłumaczenie klucza (PL/EN, z fallbackiem do libLuny).
pub fn t(key: &str) -> String {
    let language = libluna_i18n::locale().language().to_owned();
    map(&language)
        .get(key)
        .or_else(|| map("en").get(key))
        .map(|value| (*value).to_owned())
        .unwrap_or_else(|| libluna_i18n::tr(key))
}

/// Tłumaczenie z podstawieniem `{arg}`.
pub fn t_args(key: &str, args: &[(&str, &str)]) -> String {
    let mut text = t(key);
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

/// Zgodność z miejscem wywołania w `run()`; katalogi PL/EN są wbudowane.
pub fn install() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_fallback_is_available_without_global_catalog() {
        libluna_i18n::set_locale("en");
        assert_eq!(t("Identity"), "Identity");
        assert!(t("Create ISO").contains("ISO"));
    }

    #[test]
    fn args_are_substituted() {
        let text = t_args("Create a {system} ISO", &[("system", "PaganOS")]);
        assert!(text.contains("PaganOS"));
        assert!(!text.contains("{system}"));
    }
}
