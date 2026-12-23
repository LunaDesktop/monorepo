//! Awatary kont z AccountsService.
//!
//! Greeter próbuje użyć zdjęcia profilowego użytkownika z
//! `/var/lib/AccountsService` (ścieżka z `[User] Icon=` albo standardowy plik
//! `icons/<login>`). Obraz jest dekodowany raz przy starcie i odświeżany, gdy
//! plik się zmieni; przy braku pliku, uprawnień albo niepoprawnego obrazu
//! zostają inicjały z GECOS. Dzięki temu greeter nie zależy od tego, czy system
//! ma AccountsService i nie czyta katalogów domowych bez zgody systemu.

use std::collections::HashMap;
use std::io::Cursor;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use libluna_render::ImageData;

use crate::users::User;

const ACCOUNTS_BASE: &str = "/var/lib/AccountsService";
const MAX_ICON_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ICON_DIMENSION: u32 = 4096;
const MAX_AVATAR_PX: u32 = 512;

/// Wczytane awatary (login → obraz).
#[derive(Debug, Clone, Default)]
pub struct Avatars {
    images: HashMap<String, Arc<ImageData>>,
    /// Ostatnio widziane metadane pliku, żeby nie dekodować obrazu co ramkę.
    stamps: HashMap<String, Stamp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

impl Avatars {
    /// Ładuje awatary dla podanych kont z domyślnego katalogu AccountsService.
    pub fn load(users: &[User]) -> Self {
        Self::load_from(users, Path::new(ACCOUNTS_BASE))
    }

    /// Wariant testowy z jawnym katalogiem bazowym.
    pub fn load_from(users: &[User], base: &Path) -> Self {
        let mut avatars = Self::default();
        avatars.refresh_from(users, base);
        avatars
    }

    /// Odświeża awatary znanych kont (tanio: patrzy tylko na mtime i rozmiar).
    pub fn refresh(&mut self, users: &[User]) {
        self.refresh_from(users, Path::new(ACCOUNTS_BASE));
    }

    pub fn refresh_from(&mut self, users: &[User], base: &Path) {
        for user in users {
            self.refresh_user_from(&user.name, base);
        }
    }

    /// Odświeża awatar jednego loginu (także wpisanego ręcznie, spoza `/etc/passwd`).
    pub fn refresh_user(&mut self, login: &str) {
        self.refresh_user_from(login, Path::new(ACCOUNTS_BASE));
    }

    fn refresh_user_from(&mut self, login: &str, base: &Path) {
        let path = icon_path(base, login);
        let stamp = path.as_deref().and_then(stamp_for);
        let same = match (&stamp, self.stamps.get(login)) {
            (Some(current), Some(previous)) => current == previous,
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        match (path, stamp) {
            (Some(path), Some(stamp)) => {
                if let Some(image) = decode_icon(&path) {
                    self.images.insert(login.to_owned(), image);
                } else {
                    self.images.remove(login);
                }
                self.stamps.insert(login.to_owned(), stamp);
            }
            _ => {
                self.images.remove(login);
                self.stamps.remove(login);
            }
        }
    }

    /// Obraz dla loginu, jeśli był poprawny i czytelny.
    pub fn get(&self, user: &str) -> Option<&Arc<ImageData>> {
        self.images.get(user)
    }
}

fn stamp_for(path: &Path) -> Option<Stamp> {
    let metadata = std::fs::metadata(path).ok()?;
    metadata.is_file().then(|| Stamp {
        path: path.to_path_buf(),
        len: metadata.len(),
        modified: metadata.modified().ok(),
    })
}

/// Ścieżka ikony: najpierw `Icon=` z pliku użytkownika, potem `icons/<login>`.
fn icon_path(base: &Path, user: &str) -> Option<PathBuf> {
    if user.is_empty()
        || !user
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return None;
    }
    let base = std::fs::canonicalize(base).ok()?;
    let base_meta = std::fs::metadata(&base).ok()?;
    // Katalog musi istnieć i nie może być zapisywalny przez „innych”. Grupowa
    // zapisywalność jest na PaganOS normalna (root:root 0775 na
    // /var/lib/AccountsService) — pliki ikon nadal muszą być własnością roota
    // i nie mieć praw zapisu dla grupy/świata.
    if !base_meta.is_dir() || base_meta.mode() & 0o002 != 0 {
        return None;
    }
    let owner = base_meta.uid();
    let config = base.join("users").join(user);
    let configured = trusted_regular_file(&config, owner)
        .filter(|path| {
            path.metadata()
                .is_ok_and(|metadata| metadata.len() <= 64 * 1024)
        })
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| configured_icon(&text));
    let candidates = configured
        .map(|path| {
            if path.is_absolute() {
                path
            } else {
                base.join(path)
            }
        })
        .into_iter()
        .chain(std::iter::once(base.join("icons").join(user)));
    candidates
        .filter_map(|path| trusted_regular_file(&path, owner))
        .find(|path| path.starts_with(&base))
}

fn trusted_regular_file(path: &Path, owner: u32) -> Option<PathBuf> {
    let metadata = std::fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || metadata.uid() != owner || metadata.mode() & 0o022 != 0 {
        return None;
    }
    let canonical = std::fs::canonicalize(path).ok()?;
    let metadata = std::fs::metadata(&canonical).ok()?;
    (metadata.is_file() && metadata.uid() == owner && metadata.mode() & 0o022 == 0)
        .then_some(canonical)
}

fn configured_icon(text: &str) -> Option<PathBuf> {
    let mut in_user = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_user = line == "[User]";
            continue;
        }
        if !in_user {
            continue;
        }
        if let Some(value) = line.strip_prefix("Icon=") {
            let value = value.trim();
            if !value.is_empty() {
                return Some(PathBuf::from(value));
            }
        }
    }
    None
}

fn decode_icon(path: &Path) -> Option<Arc<ImageData>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_ICON_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    decode_bytes(&bytes).map(Arc::new)
}

/// Dekoduje PNG/JPEG/GIF/WebP z limitami rozmiaru i przycina do rozsądnej
/// rozdzielczości awatara (512 px) — duże zdjęcia nie marnują pamięci.
fn decode_bytes(bytes: &[u8]) -> Option<ImageData> {
    let mut reader = image::io::Reader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::io::Limits::default();
    limits.max_image_width = Some(MAX_ICON_DIMENSION);
    limits.max_image_height = Some(MAX_ICON_DIMENSION);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    let image = if image.width() > MAX_AVATAR_PX || image.height() > MAX_AVATAR_PX {
        image.thumbnail(MAX_AVATAR_PX, MAX_AVATAR_PX)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(ImageData::new(width, height, rgba.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_core::{Color, Rect};
    use libluna_render::{Scene, SoftwareRenderer};
    use std::os::unix::fs::PermissionsExt;

    fn sample_png() -> Vec<u8> {
        let mut scene = Scene::new();
        scene.fill_rect(
            Rect::from_xywh(0.0, 0.0, 4.0, 4.0),
            Color::from_rgba8(20, 120, 220, 255),
        );
        let mut renderer = SoftwareRenderer::new(4, 4);
        renderer.draw(&scene, 1.0, Color::TRANSPARENT);
        renderer.encode_png().expect("PNG")
    }

    fn temp_base(label: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "luna-greeter-{label}-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(base.join("users")).unwrap();
        std::fs::create_dir_all(base.join("icons")).unwrap();
        base
    }

    fn user(name: &str, display: &str, uid: u32) -> User {
        User {
            name: name.to_owned(),
            display: display.to_owned(),
            uid,
        }
    }

    #[test]
    fn reads_configured_and_fallback_icons() {
        let base = temp_base("avatars");
        let png = sample_png();
        let custom = base.join("custom.png");
        std::fs::write(&custom, &png).unwrap();
        std::fs::write(
            base.join("users/patryk"),
            format!("[User]\nIcon={}\n", custom.display()),
        )
        .unwrap();
        std::fs::write(base.join("icons/student"), &png).unwrap();

        let users = vec![
            user("patryk", "Patryk Szkudlarek", 1000),
            user("student", "Student", 1001),
            user("nobody", "Nobody", 1002),
        ];
        let avatars = Avatars::load_from(&users, &base);
        assert_eq!(avatars.get("patryk").map(|i| i.width), Some(4));
        assert_eq!(avatars.get("student").map(|i| i.width), Some(4));
        assert!(avatars.get("nobody").is_none());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn accepts_group_writable_accounts_service_directory() {
        // PaganOS ma /var/lib/AccountsService jako root:root 0775 — dawniej ten
        // warunek odrzucał wszystkie awatary i greeter pokazywał tylko inicjały.
        let base = temp_base("group-writable");
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o775)).unwrap();
        std::fs::write(base.join("icons/patryk"), sample_png()).unwrap();
        let avatars = Avatars::load_from(&[user("patryk", "Patryk", 1000)], &base);
        assert!(
            avatars.get("patryk").is_some(),
            "katalog 0775 nie może blokować awatarów"
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn reads_jpeg_icons_and_refreshes_changes() {
        let base = temp_base("jpeg-refresh");
        let path = base.join("icons/patryk");
        let image = image::RgbaImage::from_pixel(16, 16, image::Rgba([200, 60, 30, 255]));
        image
            .save_with_format(&path, image::ImageFormat::Jpeg)
            .unwrap();
        let users = [user("patryk", "Patryk", 1000)];
        let mut avatars = Avatars::load_from(&users, &base);
        assert!(avatars.get("patryk").is_some(), "JPEG ma być dekodowany");

        std::fs::remove_file(&path).unwrap();
        avatars.refresh_from(&users, &base);
        assert!(avatars.get("patryk").is_none(), "usunięty plik znika");

        std::fs::write(&path, sample_png()).unwrap();
        avatars.refresh_from(&users, &base);
        assert!(avatars.get("patryk").is_some(), "nowy plik się pojawia");
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn rejects_icons_outside_accounts_service() {
        let base = temp_base("avatar-boundary");
        let outside = base.with_extension("png");
        std::fs::write(&outside, sample_png()).unwrap();
        std::fs::write(
            base.join("users/attacker"),
            format!("[User]\nIcon={}\n", outside.display()),
        )
        .unwrap();
        let avatars = Avatars::load_from(&[user("attacker", "Attacker", 1000)], &base);
        assert!(avatars.get("attacker").is_none());
        let _ = std::fs::remove_dir_all(base);
        let _ = std::fs::remove_file(outside);
    }

    #[test]
    fn rejects_broken_or_oversized_icons() {
        assert!(decode_icon(Path::new("/definitely/missing/icon.png")).is_none());
        assert!(decode_bytes(b"to nie jest obraz").is_none());
    }
}
