//! Rejestr paczek zainstalowanych w `~/.local/share/luna-package`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::bail;
use crate::error::Result;
use crate::extract;
use crate::format::Format;
use crate::metadata::PackageMeta;
use crate::run::{self, RunContext, RunOptions};
use crate::util::{data_home, home_dir, package_data_dir, sanitize_name};

#[derive(Debug, Clone)]
pub struct PackageInfo {
    pub name: String,
    pub version: String,
    pub format: String,
    pub source: String,
    pub executable: String,
    pub wrapper: String,
    pub root: String,
    /// Prefix Wine (dla `.exe`/`.msi`); pusty dla paczek linuksowych.
    pub wine_prefix: String,
    /// Wpis `.desktop` w menu aplikacji; pusty, gdy nie dodano do menu.
    pub menu: String,
}

#[derive(Debug, Clone)]
pub struct InstalledPackage {
    pub id: String,
    pub dir: PathBuf,
    pub root: PathBuf,
    pub home: PathBuf,
    pub info: PackageInfo,
}

impl InstalledPackage {
    pub fn run(&self, args: &[String], opts: &RunOptions) -> Result<i32> {
        if !self.info.wine_prefix.is_empty() {
            let format = if self.info.format == "msi" {
                Format::Msi
            } else {
                Format::Exe
            };
            return run::run_wine(
                Path::new(&self.info.executable),
                Path::new(&self.info.wine_prefix),
                format,
                args,
            );
        }
        let context = RunContext {
            root: &self.root,
            exec: &self.info.executable,
            home: &self.home,
            rootfs: false,
            opts,
        };
        run::run_in_context(&context, args)
    }
}

/// Instaluje paczkę w rejestrze i tworzy launcher w `~/.local/bin`.
pub fn install(
    source: &Path,
    format: Format,
    meta: &PackageMeta,
    force: bool,
    requested_name: Option<&str>,
    exec: Option<&str>,
    add_to_menu: bool,
) -> Result<InstalledPackage> {
    if !format.is_supported() {
        bail!("unsupported package format");
    }
    let base = package_data_dir();
    fs::create_dir_all(&base)?;

    let name = requested_name
        .map(str::to_owned)
        .unwrap_or_else(|| meta.name.clone());
    let base_id = {
        let id = meta.id();
        if id.is_empty() {
            sanitize_name(&name)
        } else if requested_name.is_some() {
            format!(
                "{}-{}",
                sanitize_name(&name),
                if meta.version.is_empty() {
                    String::new()
                } else {
                    meta.version.clone()
                }
            )
            .trim_end_matches('-')
            .to_owned()
        } else {
            id
        }
    };
    let mut id = base_id.clone();
    let mut counter = 2;
    while base.join(&id).exists() {
        if force && counter == 2 {
            fs::remove_dir_all(base.join(&id))?;
            break;
        }
        id = format!("{base_id}-{counter}");
        counter += 1;
    }

    let dir = base.join(&id);
    let home = dir.join("home");

    // Windows PE/MSI nie mają rootfs do rozpakowania — trzymamy plik i prywatny
    // prefix Wine, a launcher woła CLI, które uruchomi Wine.
    if matches!(format, Format::Exe | Format::Msi) {
        fs::create_dir_all(&dir)?;
        fs::create_dir_all(&home)?;
        let file_name = source
            .file_name()
            .map(|name| name.to_os_string())
            .unwrap_or_else(|| std::ffi::OsString::from("program.exe"));
        let program = dir.join(file_name);
        fs::copy(source, &program)?;
        let prefix = dir.join("wineprefix");
        fs::create_dir_all(&prefix)?;
        let executable = program.display().to_string();
        let wrapper = match create_wrapper(&id, &name) {
            Ok(wrapper) => wrapper,
            Err(err) => {
                let _ = fs::remove_dir_all(&dir);
                return Err(err);
            }
        };
        let menu = match if add_to_menu {
            create_menu_entry(&id, &name, &wrapper, format)
        } else {
            remove_menu_entry(&id).map(|()| PathBuf::new())
        } {
            Ok(menu) => menu,
            Err(err) => {
                let _ = fs::remove_dir_all(&dir);
                let _ = fs::remove_file(&wrapper);
                return Err(err);
            }
        };
        let info = PackageInfo {
            name: name.clone(),
            version: meta.version.clone(),
            format: format.name().to_owned(),
            source: source.display().to_string(),
            executable,
            wrapper: wrapper.display().to_string(),
            root: dir.display().to_string(),
            wine_prefix: prefix.display().to_string(),
            menu: menu.display().to_string(),
        };
        write_info(&dir, &info)?;
        return Ok(InstalledPackage {
            id,
            dir: dir.clone(),
            root: dir,
            home,
            info,
        });
    }

    let root = dir.join("root");
    fs::create_dir_all(&root)?;
    fs::create_dir_all(&home)?;

    let prepared = (|| -> Result<String> {
        extract::extract_to(source, format, &root)?;
        if format == Format::AppImage {
            run::find_appimage_executable(&root, exec, &name)
        } else {
            run::find_executable(&root, exec, &name)
        }
    })();
    let executable = match prepared {
        Ok(executable) => executable,
        Err(err) => {
            // Niepotrzebna ekstrakcja (np. brak wybranego programu) nie może
            // zostawiać połowicznego wpisu, który blokuje kolejne instalacje.
            let _ = fs::remove_dir_all(&dir);
            return Err(err);
        }
    };
    let wrapper = match create_wrapper(&id, &name) {
        Ok(wrapper) => wrapper,
        Err(err) => {
            let _ = fs::remove_dir_all(&dir);
            return Err(err);
        }
    };
    let menu = match if add_to_menu {
        create_menu_entry(&id, &name, &wrapper, format)
    } else {
        remove_menu_entry(&id).map(|()| PathBuf::new())
    } {
        Ok(menu) => menu,
        Err(err) => {
            let _ = fs::remove_dir_all(&dir);
            let _ = fs::remove_file(&wrapper);
            return Err(err);
        }
    };

    let info = PackageInfo {
        name: name.clone(),
        version: meta.version.clone(),
        format: format.name().to_owned(),
        source: source.display().to_string(),
        executable,
        wrapper: wrapper.display().to_string(),
        root: root.display().to_string(),
        wine_prefix: String::new(),
        menu: menu.display().to_string(),
    };
    write_info(&dir, &info)?;

    Ok(InstalledPackage {
        id,
        dir,
        root,
        home,
        info,
    })
}

fn info_path(dir: &Path) -> PathBuf {
    dir.join("package.info")
}

fn write_info(dir: &Path, info: &PackageInfo) -> Result<()> {
    let text = format!(
        "name={}\nversion={}\nformat={}\nsource={}\nexecutable={}\nwrapper={}\nroot={}\nwine_prefix={}\nmenu={}\n",
        clean(&info.name),
        clean(&info.version),
        clean(&info.format),
        clean(&info.source),
        clean(&info.executable),
        clean(&info.wrapper),
        clean(&info.root),
        clean(&info.wine_prefix),
        clean(&info.menu),
    );
    fs::write(info_path(dir), text)?;
    Ok(())
}

fn clean(value: &str) -> String {
    value.replace(['\n', '\r'], " ")
}

fn read_info(dir: &Path) -> Option<PackageInfo> {
    let text = fs::read_to_string(info_path(dir)).ok()?;
    let mut name = String::new();
    let mut version = String::new();
    let mut format = String::new();
    let mut source = String::new();
    let mut executable = String::new();
    let mut wrapper = String::new();
    let mut root = String::new();
    let mut wine_prefix = String::new();
    let mut menu = String::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "name" => name = value.to_owned(),
            "version" => version = value.to_owned(),
            "format" => format = value.to_owned(),
            "source" => source = value.to_owned(),
            "executable" => executable = value.to_owned(),
            "wrapper" => wrapper = value.to_owned(),
            "root" => root = value.to_owned(),
            "wine_prefix" => wine_prefix = value.to_owned(),
            "menu" => menu = value.to_owned(),
            _ => {}
        }
    }
    Some(PackageInfo {
        name,
        version,
        format,
        source,
        executable,
        wrapper,
        root,
        wine_prefix,
        menu,
    })
}

/// Lista zainstalowanych paczek.
pub fn list() -> Result<Vec<InstalledPackage>> {
    let base = package_data_dir();
    let mut packages = Vec::new();
    let entries = match fs::read_dir(&base) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(packages),
        Err(err) => {
            return Err(crate::err!(
                "{path}: {err}",
                path = base.display(),
                err = err
            ))
        }
    };
    for entry in entries.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        let Some(info) = read_info(&entry.path()) else {
            continue;
        };
        let root = if info.root.is_empty() {
            entry.path().join("root")
        } else {
            PathBuf::from(&info.root)
        };
        packages.push(InstalledPackage {
            id: entry.file_name().to_string_lossy().into_owned(),
            home: entry.path().join("home"),
            root,
            dir: entry.path(),
            info,
        });
    }
    packages.sort_by_key(|package| package.info.name.to_lowercase());
    Ok(packages)
}

/// Znajduje paczkę po ID albo nazwie.
pub fn find(query: &str) -> Result<InstalledPackage> {
    let packages = list()?;
    let exact: Vec<&InstalledPackage> = packages
        .iter()
        .filter(|package| package.id == query)
        .collect();
    if let Some(package) = exact.first() {
        return Ok((*package).clone());
    }
    let by_name: Vec<&InstalledPackage> = packages
        .iter()
        .filter(|package| package.info.name == query)
        .collect();
    match by_name.len() {
        1 => Ok(by_name[0].clone()),
        0 => bail!("package `{query}` not found in registry", query = query),
        _ => {
            let ids = by_name
                .iter()
                .map(|package| package.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            bail!(
                "name `{query}` is ambiguous — use an ID ({ids})",
                query = query,
                ids = ids
            )
        }
    }
}

/// Usuwa paczkę i jej launcher.
pub fn remove(query: &str) -> Result<InstalledPackage> {
    let package = find(query)?;
    fs::remove_dir_all(&package.dir)?;
    let _ = remove_menu_entry(&package.id);
    if !package.info.wrapper.is_empty() {
        let wrapper = PathBuf::from(&package.info.wrapper);
        // Usuwamy tylko launcher, który sami utworzyliśmy.
        if let Ok(text) = fs::read_to_string(&wrapper) {
            if text.contains(&format!("luna-package: {}", package.id)) {
                let _ = fs::remove_file(wrapper);
            }
        }
    }
    Ok(package)
}

fn create_menu_entry(id: &str, name: &str, wrapper: &Path, format: Format) -> Result<PathBuf> {
    let dir = data_home().join("applications");
    fs::create_dir_all(&dir)?;
    let file = dir.join(format!("luna-package-{}.desktop", sanitize_name(id)));
    let icon = if matches!(format, Format::Exe | Format::Msi) {
        "application-x-executable"
    } else {
        "package-x-generic"
    };
    let text = format!(
        "[Desktop Entry]\nType=Application\nName={}\nComment=Uruchom przez luna-package ({})\nExec={}\nIcon={}\nTerminal=false\nCategories=Utility;\nX-Luna-Package-Id={}\n",
        clean(name),
        format.name(),
        desktop_quote(&wrapper.display().to_string()),
        icon,
        id,
    );
    fs::write(&file, text)?;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644))?;
    Ok(file)
}

fn remove_menu_entry(id: &str) -> Result<()> {
    let file = data_home()
        .join("applications")
        .join(format!("luna-package-{}.desktop", sanitize_name(id)));
    if let Ok(text) = fs::read_to_string(&file) {
        // Usuwamy tylko wpis, który sami utworzyliśmy.
        if text.contains(&format!("X-Luna-Package-Id={id}")) {
            let _ = fs::remove_file(file);
        }
    }
    Ok(())
}

fn desktop_quote(value: &str) -> String {
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

fn create_wrapper(id: &str, name: &str) -> Result<PathBuf> {
    let bin_dir = home_dir()
        .map(|home| home.join(".local/bin"))
        .ok_or_else(|| crate::err!("no $HOME — cannot create launcher"))?;
    fs::create_dir_all(&bin_dir)?;

    let current = crate::util::cli_executable()
        .ok_or_else(|| crate::err!("`luna-package` binary not found (set LUNA_PACKAGE_BIN)"))?;
    let preferred = bin_dir.join(sanitize_name(name));
    let wrapper = if !preferred.exists()
        || fs::read_to_string(&preferred)
            .map(|text| text.contains("run --installed"))
            .unwrap_or(false)
    {
        preferred
    } else {
        bin_dir.join(format!("{}-luna", sanitize_name(name)))
    };

    let script = format!(
        "#!/bin/sh\n# luna-package: {id}\nexec {} run --installed {} -- \"$@\"\n",
        shell_quote(&current.display().to_string()),
        shell_quote(id),
    );
    fs::write(&wrapper, script)?;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755))?;
    Ok(wrapper)
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_quote_handles_spaces_and_quotes() {
        assert_eq!(shell_quote("/tmp/a b"), "'/tmp/a b'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn info_roundtrip() {
        let base = std::env::temp_dir().join(format!("luna-package-info-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let info = PackageInfo {
            name: "hello".to_owned(),
            version: "1.0".to_owned(),
            format: "deb".to_owned(),
            source: "/tmp/hello.deb".to_owned(),
            executable: "/usr/bin/hello".to_owned(),
            wrapper: "/tmp/hello".to_owned(),
            root: "/tmp/root".to_owned(),
            wine_prefix: String::new(),
            menu: "/tmp/luna-package-hello.desktop".to_owned(),
        };
        write_info(&base, &info).unwrap();
        let read = read_info(&base).unwrap();
        assert_eq!(read.name, "hello");
        assert_eq!(read.executable, "/usr/bin/hello");
        assert_eq!(read.menu, "/tmp/luna-package-hello.desktop");
        let _ = fs::remove_dir_all(&base);
    }
}
