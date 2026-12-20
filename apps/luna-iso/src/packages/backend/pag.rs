//! Backend PAG (Pagan Linux Package Manager).
//!
//! Czyta rzeczywiste dane PAG: `/var/lib/pag/installed.json`, `/var/lib/pag/world`,
//! `/etc/pag/repos.conf`, `/etc/pag/trusted.json` oraz indeksy repozytoriów w
//! `/var/cache/pag/repos/*.json`. Paczki `.pag` to archiwa tar z `metadata.json`
//! i `data.tar.xz`.
//!
//! PAG w tej wersji nie oferuje grup pakietów — `capabilities().groups` jest
//! `false`, a `groups()` zwraca pustą listę (bez udawania funkcji).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Deserializer};

fn de_string<'de, D>(deserializer: D) -> std::result::Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::String(s) => s,
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    })
}

fn de_opt_string<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| match value {
        serde_json::Value::String(s) => Some(s),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(b.to_string()),
        serde_json::Value::Null => None,
        other => Some(other.to_string()),
    }))
}

use crate::core::{LunaError, Result, Runner, find_trusted, run_capture};
use crate::packages::backend::{
    PackageManagerBackend, clean_dependency_name, validate_package_for_download,
};
use crate::packages::model::{BackendCapabilities, PackageRecord};
use crate::utils::{safe_join, sha256_file, validate_relative_path};

#[derive(Debug, Clone, Deserialize, Default)]
struct InstalledEntry {
    #[serde(default, deserialize_with = "de_string")]
    version: String,
    #[serde(default, deserialize_with = "de_opt_string")]
    release: Option<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    dependencies: Vec<String>,
    #[serde(default)]
    size_bytes: u64,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    installed_at: Option<String>,
    #[serde(default)]
    repo: Option<String>,
    #[serde(default)]
    provides: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct RepoIndex {
    #[serde(default)]
    packages: Vec<RepoPackage>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct RepoPackage {
    #[serde(default, deserialize_with = "de_string")]
    name: String,
    #[serde(default, deserialize_with = "de_string")]
    version: String,
    #[serde(default, deserialize_with = "de_opt_string")]
    release: Option<String>,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    arch: Option<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    depends: Vec<String>,
    #[serde(default)]
    provides: Vec<String>,
    #[serde(default)]
    conflicts: Vec<String>,
    #[serde(default)]
    license: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PagBackend {
    root: PathBuf,
    verify_signatures: bool,
}

impl PagBackend {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            verify_signatures: false,
        }
    }

    pub fn with_signature_verification(mut self, verify: bool) -> Self {
        self.verify_signatures = verify;
        self
    }

    pub fn installed_path(&self) -> PathBuf {
        self.root.join("var/lib/pag/installed.json")
    }

    pub fn world_path(&self) -> PathBuf {
        self.root.join("var/lib/pag/world")
    }

    pub fn repo_cache_dir(&self) -> PathBuf {
        self.root.join("var/cache/pag/repos")
    }

    pub fn package_cache_dir(&self) -> PathBuf {
        self.root.join("var/cache/pag")
    }

    fn repos_conf_path(&self) -> PathBuf {
        self.root.join("etc/pag/repos.conf")
    }

    pub fn pag_binary(&self) -> Option<PathBuf> {
        let local = self.root.join("usr/bin/pag");
        if local.exists() {
            return Some(local);
        }
        if self.root == Path::new("/") {
            find_trusted("pag")
        } else {
            None
        }
    }

    fn read_installed(&self) -> Result<BTreeMap<String, InstalledEntry>> {
        let path = self.installed_path();
        let content = match std::fs::read_to_string(&path) {
            Ok(content) => content,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(BTreeMap::new());
            }
            Err(error) => return Err(error.into()),
        };
        if content.trim().is_empty() {
            return Ok(BTreeMap::new());
        }
        let parsed: BTreeMap<String, InstalledEntry> = serde_json::from_str(&content)
            .map_err(|e| LunaError::Validation(format!("installed.json PAG: {e}")))?;
        Ok(parsed)
    }

    pub fn repo_urls(&self) -> Vec<String> {
        let mut urls = Vec::new();
        if let Ok(content) = std::fs::read_to_string(self.repos_conf_path()) {
            for line in content.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if !urls.contains(&line.to_owned()) {
                    urls.push(line.to_owned());
                }
            }
        }
        // Drop-iny /etc/pag/repos/* (PAG repo-add).
        if let Ok(entries) = std::fs::read_dir(self.root.join("etc/pag/repos")) {
            let mut files: Vec<PathBuf> = entries
                .filter_map(std::result::Result::ok)
                .map(|e| e.path())
                .collect();
            files.sort();
            for file in files {
                if let Ok(content) = std::fs::read_to_string(&file) {
                    for line in content.lines() {
                        let line = line.trim();
                        if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
                            continue;
                        }
                        let value = line
                            .split_once('=')
                            .map(|(_, v)| v.trim())
                            .unwrap_or(line)
                            .trim_matches('"')
                            .trim_matches('\'');
                        if (value.starts_with("https://")
                            || value.starts_with("http://")
                            || value.starts_with("file://"))
                            && !urls.contains(&value.to_owned())
                        {
                            urls.push(value.to_owned());
                        }
                    }
                }
            }
        }
        urls
    }

    /// PAG nazywa plik indeksu repo zamieniając znaki niealfanumeryczne na `_`.
    pub fn repo_cache_filename(url: &str) -> String {
        let mut out = String::new();
        let mut last_underscore = false;
        for ch in url.chars() {
            if ch.is_ascii_alphanumeric() {
                out.push(ch);
                last_underscore = false;
            } else if !last_underscore {
                out.push('_');
                last_underscore = true;
            }
        }
        let trimmed = out.trim_matches('_').to_owned();
        format!("{trimmed}.json")
    }

    fn read_repo_indices(&self) -> Vec<(String, RepoIndex)> {
        let cache_dir = self.repo_cache_dir();
        let urls = self.repo_urls();
        let mut result = Vec::new();
        let mut used_files: HashSet<PathBuf> = HashSet::new();

        for url in &urls {
            let path = cache_dir.join(Self::repo_cache_filename(url));
            if let Some(index) = read_repo_index(&path) {
                used_files.insert(path);
                result.push((url.clone(), index));
            }
        }
        // Fallback: wszystkie *.json w cache, nawet jeśli repo nie ma w repos.conf.
        if let Ok(entries) = std::fs::read_dir(&cache_dir) {
            let mut files: Vec<PathBuf> = entries
                .filter_map(std::result::Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().map(|e| e == "json").unwrap_or(false))
                .filter(|p| !used_files.contains(p))
                .collect();
            files.sort();
            for file in files {
                if let Some(index) = read_repo_index(&file) {
                    let url = infer_repo_url(&file, &urls);
                    result.push((url, index));
                }
            }
        }
        result
    }

    fn world(&self) -> Vec<String> {
        std::fs::read_to_string(self.world_path())
            .map(|content| {
                content
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty() && !l.starts_with('#'))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn fallback_list_from_cli(&self, installed_only: bool) -> Result<Vec<PackageRecord>> {
        let Some(binary) = self.pag_binary() else {
            return Ok(Vec::new());
        };
        let result = run_capture(
            binary.to_string_lossy().as_ref(),
            &["list", "--installed"],
            Duration::from_secs(10),
        )?;
        let _ = installed_only;
        if !result.success {
            return Ok(Vec::new());
        }
        parse_pag_list_output(&result.stdout, true)
    }

    fn verify_gpg_signature(&self, archive: &Path, runner: &Runner) -> Result<()> {
        if !self.verify_signatures {
            return Ok(());
        }
        let Some(gpg) = find_trusted("gpg") else {
            return Err(LunaError::MissingTool(
                "gpg (wymagany przy włączonej weryfikacji podpisów)".into(),
            ));
        };
        let signature = archive.with_extension(format!(
            "{}.asc",
            archive
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("pag")
        ));
        // PAG używa <plik>.pag.asc
        let signature = if signature.exists() {
            signature
        } else {
            PathBuf::from(format!("{}.asc", archive.display()))
        };
        if !signature.exists() {
            return Err(LunaError::Validation(format!(
                "brak podpisu {} dla paczki {}",
                signature.display(),
                archive.display()
            )));
        }
        let homedir = self.root.join("etc/pag/gpg");
        let mut spec = crate::core::ProcessSpec::new(gpg.to_string_lossy().as_ref())
            .arg("--homedir")
            .arg(&homedir)
            .arg("--batch")
            .arg("--verify")
            .arg(&signature)
            .arg(archive);
        spec.timeout = Some(Duration::from_secs(60));
        runner.run(&spec)?;
        Ok(())
    }
}

fn read_repo_index(path: &Path) -> Option<RepoIndex> {
    let content = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<RepoIndex>(&content).ok()
}

fn infer_repo_url(index_path: &Path, configured: &[String]) -> String {
    let stem = index_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    for url in configured {
        if PagBackend::repo_cache_filename(url).trim_end_matches(".json") == stem {
            return url.clone();
        }
    }
    format!("(cache) {stem}")
}

pub fn parse_pag_list_output(output: &str, installed_only: bool) -> Result<Vec<PackageRecord>> {
    let mut records = Vec::new();
    for raw in output.lines() {
        let line = raw.trim_end();
        let Some(rest) = line.strip_prefix("  [") else {
            continue;
        };
        let Some(close) = rest.find(']') else {
            continue;
        };
        let marker = &rest[..close];
        let installed_in_cli = marker.contains('✓');
        if installed_only && !installed_in_cli {
            continue;
        }
        let body = rest[close + 1..].trim_start();
        let (package_part, description) = match body.split_once("  – ") {
            Some((a, b)) => (a.trim(), b.trim()),
            None => (body.trim(), ""),
        };
        let package_part = package_part
            .split("  [zainstalowany:")
            .next()
            .unwrap_or(package_part)
            .trim();
        let description = description
            .split("  [zainstalowany:")
            .next()
            .unwrap_or(description)
            .trim();
        let Some((name, version)) = package_part.rsplit_once('-') else {
            continue;
        };
        if name.is_empty() || version.is_empty() {
            continue;
        }
        records.push(PackageRecord {
            name: name.to_owned(),
            version: version.to_owned(),
            description: description.to_owned(),
            installed: installed_in_cli,
            available: true,
            ..Default::default()
        });
    }
    Ok(records)
}

impl PackageManagerBackend for PagBackend {
    fn id(&self) -> &'static str {
        "pag"
    }

    fn display_name(&self) -> &'static str {
        "PAG (Pagan Linux Package Manager)"
    }

    fn root(&self) -> &Path {
        &self.root
    }

    fn is_available(&self) -> bool {
        self.pag_binary().is_some() || self.installed_path().exists()
    }

    fn capabilities(&self) -> BackendCapabilities {
        let has_curl = find_trusted("curl").is_some();
        let has_tar = find_trusted("tar").is_some();
        let has_index = !self.read_repo_indices().is_empty();
        BackendCapabilities {
            list_installed: self.installed_path().exists() || self.pag_binary().is_some(),
            list_available: has_index || self.pag_binary().is_some(),
            search: true,
            metadata: has_index,
            dependencies: true,
            reverse_dependencies: true,
            orphans: self.world_path().exists(),
            groups: false,
            download: has_curl && has_index,
            install_to_rootfs: has_tar,
            signature_verification: find_trusted("gpg").is_some(),
        }
    }

    fn list_installed(&self) -> Result<Vec<PackageRecord>> {
        let installed = self.read_installed()?;
        if installed.is_empty() {
            return self.fallback_list_from_cli(true);
        }
        Ok(installed
            .into_iter()
            .map(|(name, entry)| PackageRecord {
                name,
                version: entry.version,
                release: entry.release,
                description: entry.description,
                size_bytes: entry.size_bytes,
                installed: true,
                available: false,
                repository: entry.repo,
                dependencies: entry.dependencies,
                provides: entry.provides,
                sha256: entry.sha256,
                installed_at: entry.installed_at,
                ..Default::default()
            })
            .collect())
    }

    fn list_available(&self) -> Result<Vec<PackageRecord>> {
        let indices = self.read_repo_indices();
        if indices.is_empty() {
            return self.fallback_list_from_cli(false);
        }
        let mut records: Vec<PackageRecord> = Vec::new();
        for (url, index) in indices {
            for pkg in index.packages {
                let record = PackageRecord {
                    name: pkg.name,
                    version: pkg.version,
                    release: pkg.release,
                    description: pkg.description,
                    arch: pkg.arch,
                    size_bytes: pkg.size,
                    installed: false,
                    available: true,
                    repository: Some(url.clone()),
                    dependencies: pkg.depends,
                    provides: pkg.provides,
                    conflicts: pkg.conflicts,
                    filename: pkg.filename,
                    sha256: pkg.sha256,
                    license: pkg.license,
                    installed_at: None,
                };
                if let Some(existing) = records.iter_mut().find(|r| r.name == record.name) {
                    if existing.version < record.version {
                        *existing = record;
                    }
                } else {
                    records.push(record);
                }
            }
        }
        Ok(records)
    }

    fn orphan_packages(&self) -> Result<Vec<String>> {
        let world = self.world();
        if world.is_empty() {
            return Ok(Vec::new());
        }
        let installed = self.read_installed()?;
        // Mapa nazwa -> provides dla zainstalowanych.
        let mut providers: HashMap<String, Vec<String>> = HashMap::new();
        for (name, entry) in &installed {
            providers
                .entry(name.clone())
                .or_default()
                .push(name.clone());
            for provide in &entry.provides {
                providers
                    .entry(provide.clone())
                    .or_default()
                    .push(name.clone());
            }
        }
        let mut reachable: HashSet<String> = HashSet::new();
        let mut queue: VecDeque<String> = VecDeque::new();
        for root in &world {
            if installed.contains_key(root) && reachable.insert(root.clone()) {
                queue.push_back(root.clone());
            }
        }
        while let Some(name) = queue.pop_front() {
            if let Some(entry) = installed.get(&name) {
                for dep in &entry.dependencies {
                    let dep_name = clean_dependency_name(dep);
                    let targets = providers
                        .get(dep_name)
                        .cloned()
                        .unwrap_or_else(|| vec![dep_name.to_owned()]);
                    for target in targets {
                        if installed.contains_key(&target) && reachable.insert(target.clone()) {
                            queue.push_back(target);
                        }
                    }
                }
            }
        }
        let mut orphans: Vec<String> = installed
            .keys()
            .filter(|name| !reachable.contains(*name))
            .cloned()
            .collect();
        orphans.sort();
        Ok(orphans)
    }

    fn groups(&self) -> Result<Vec<crate::packages::model::PackageGroup>> {
        // PAG nie ma grup pakietów; zwracamy pustą listę zamiast fikcji.
        Ok(Vec::new())
    }

    fn explicit_packages(&self) -> Result<Vec<String>> {
        Ok(self.world())
    }

    fn package_files(&self, name: &str) -> Result<Vec<String>> {
        let Some(binary) = self.pag_binary() else {
            return Err(LunaError::MissingTool("pag".into()));
        };
        let result = run_capture(
            binary.to_string_lossy().as_ref(),
            &["files", name],
            Duration::from_secs(15),
        )?;
        if !result.success {
            return Err(LunaError::Command(format!(
                "pag files {name}: {}",
                result.last_error_line().unwrap_or("błąd")
            )));
        }
        let files = result
            .stdout
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with('/'))
            .map(str::to_owned)
            .collect();
        Ok(files)
    }

    fn download_to(
        &self,
        package: &PackageRecord,
        dest_dir: &Path,
        runner: &Runner,
    ) -> Result<PathBuf> {
        validate_package_for_download(package)?;
        let filename = package.filename.clone().unwrap_or_else(|| {
            format!(
                "{}-{}-{}.pag",
                package.name,
                package.version,
                package.release.clone().unwrap_or_else(|| "1".into())
            )
        });
        let dest = dest_dir.join(&filename);
        if runner.dry_run() {
            let url = package
                .repository
                .as_deref()
                .map(|repo| format!("{repo}/{filename}"))
                .unwrap_or_else(|| format!("(repo)/{filename}"));
            runner.log(
                crate::core::LogLevel::Info,
                format!("[dry-run] pobranie {url} -> {}", dest.display()),
            );
            return Ok(dest);
        }
        std::fs::create_dir_all(dest_dir)?;

        // 1. Użyj lokalnego cache PAG, jeśli paczka tam jest i zgadza się SHA-256.
        let cached = self.package_cache_dir().join(&filename);
        if cached.is_file() {
            if package.sha256.is_none()
                || sha256_file(&cached)
                    .map(|actual| {
                        package
                            .sha256
                            .as_deref()
                            .map(|expected| actual.eq_ignore_ascii_case(expected))
                            .unwrap_or(true)
                    })
                    .unwrap_or(false)
            {
                std::fs::copy(&cached, &dest)?;
                self.verify_archive(&dest, package.sha256.as_deref())?;
                return Ok(dest);
            }
        }

        // 2. Pobierz z repozytorium przez curl (osobne argumenty, tylko HTTPS).
        let repo = package.repository.as_deref().unwrap_or_default();
        if repo.is_empty() || repo.starts_with("(cache)") {
            return Err(LunaError::Validation(format!(
                "pakiet {} nie ma repozytorium do pobrania",
                package.name
            )));
        }
        if !repo.starts_with("https://") {
            return Err(LunaError::Security(format!(
                "odmowa pobierania z nie-HTTPS repozytorium: {repo}"
            )));
        }
        let url = format!("{repo}/{filename}");
        let curl = find_trusted("curl").ok_or_else(|| LunaError::MissingTool("curl".into()))?;
        let spec = crate::core::ProcessSpec::new(curl.to_string_lossy().as_ref())
            .arg("--fail")
            .arg("--location")
            .arg("--silent")
            .arg("--show-error")
            .arg("--proto")
            .arg("=https")
            .arg("--retry")
            .arg("3")
            .arg("--output")
            .arg(&dest)
            .arg(&url)
            .timeout(Duration::from_secs(900));
        runner.run(&spec)?;
        self.verify_archive(&dest, package.sha256.as_deref())?;

        if self.verify_signatures && package.sha256.is_some() {
            let sig_dest = PathBuf::from(format!("{}.asc", dest.display()));
            let sig_spec = crate::core::ProcessSpec::new(curl.to_string_lossy().as_ref())
                .arg("--fail")
                .arg("--location")
                .arg("--silent")
                .arg("--show-error")
                .arg("--proto")
                .arg("=https")
                .arg("--output")
                .arg(&sig_dest)
                .arg(format!("{url}.asc"))
                .timeout(Duration::from_secs(60));
            if runner.run(&sig_spec).is_ok() {
                self.verify_gpg_signature(&dest, runner)?;
            } else {
                return Err(LunaError::Validation(format!(
                    "brak podpisu GPG dla {} w repozytorium",
                    package.name
                )));
            }
        }
        Ok(dest)
    }

    fn extract_to_rootfs(&self, archive: &Path, rootfs: &Path, runner: &Runner) -> Result<()> {
        if runner.dry_run() {
            runner.log(
                crate::core::LogLevel::Info,
                format!(
                    "[dry-run] rozpakowanie {} -> {}",
                    archive.display(),
                    rootfs.display()
                ),
            );
            return Ok(());
        }
        let tar = find_trusted("tar").ok_or_else(|| LunaError::MissingTool("tar".into()))?;
        let tar_prog = tar.to_string_lossy().into_owned();
        let temp = tempfile::Builder::new()
            .prefix("luna-iso-pkg-")
            .tempdir_in("/var/tmp")
            .or_else(|_| tempfile::tempdir())?;

        // 1. Wyciągnij metadata.json i data.tar.xz z archiwum .pag.
        let extract_outer = crate::core::ProcessSpec::new(tar_prog.clone())
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(temp.path())
            .arg("metadata.json")
            .arg("data.tar.xz")
            .timeout(Duration::from_secs(60));
        // Nagłówek archiwum .pag nie zawsze ma oba pliki jako osobne wpisy
        // (starsze paczki mogą mieć tylko data.tar.xz), więc drugie podejście
        // jest bezwarunkowe.
        let _ = runner.run_allow_fail(&extract_outer);

        let data_tar = temp.path().join("data.tar.xz");
        if !data_tar.exists() {
            // Fallback: archiwum mogło być zwykłym tar.gz/xz albo mieć inne nazwy.
            let list = runner.run_allow_fail(
                &crate::core::ProcessSpec::new(tar_prog.clone())
                    .arg("-tf")
                    .arg(archive)
                    .timeout(Duration::from_secs(60)),
            )?;
            let inner_name = list
                .stdout
                .lines()
                .map(str::trim)
                .find(|line| line == &"data.tar.xz")
                .map(str::to_owned);
            if let Some(inner) = inner_name {
                let spec = crate::core::ProcessSpec::new(tar_prog.clone())
                    .arg("-xf")
                    .arg(archive)
                    .arg("-C")
                    .arg(temp.path())
                    .arg(&inner)
                    .timeout(Duration::from_secs(60));
                runner.run(&spec)?;
            }
        }
        if !data_tar.exists() {
            return Err(LunaError::Validation(format!(
                "paczka {} nie zawiera data.tar.xz",
                archive.display()
            )));
        }

        // 2. Walidacja ścieżek wewnątrz data.tar.xz (ochrona przed path traversal).
        let list_spec = crate::core::ProcessSpec::new(tar_prog.clone())
            .arg("-tJf")
            .arg(&data_tar)
            .timeout(Duration::from_secs(120));
        let listing = runner.run(&list_spec)?;
        for line in listing.stdout.lines() {
            let entry = line.trim();
            if entry.is_empty() {
                continue;
            }
            let trimmed = entry.trim_start_matches("./");
            let candidate = Path::new(trimmed);
            if candidate.is_absolute() {
                return Err(LunaError::Security(format!(
                    "paczka zawiera ścieżkę absolutną: {entry}"
                )));
            }
            validate_relative_path(candidate).map_err(|_| {
                LunaError::Security(format!("paczka zawiera niebezpieczną ścieżkę: {entry}"))
            })?;
            // Sprawdź, że nic nie wskazuje poza rootfs po dołączeniu.
            let _ = safe_join(rootfs, candidate)?;
        }

        // 3. Rozpakuj do rootfs.
        std::fs::create_dir_all(rootfs)?;
        let spec = crate::core::ProcessSpec::new(tar_prog)
            .arg("-xJpf")
            .arg(&data_tar)
            .arg("-C")
            .arg(rootfs)
            .arg("--no-same-owner");
        runner.run(&spec)?;
        Ok(())
    }
}

// Metoda pomocnicza tylko dla testów (nie część trait).
#[cfg(test)]
impl PagBackend {
    fn list_all_merged(&self) -> Result<Vec<PackageRecord>> {
        Ok(crate::packages::backend::merge_records(
            self.list_installed()?,
            self.list_available()?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_fixture(root: &Path) {
        std::fs::create_dir_all(root.join("var/lib/pag")).unwrap();
        std::fs::create_dir_all(root.join("var/cache/pag/repos")).unwrap();
        std::fs::create_dir_all(root.join("etc/pag")).unwrap();
        std::fs::write(
            root.join("etc/pag/repos.conf"),
            "https://repo.example.invalid/stable\n",
        )
        .unwrap();
        let installed = serde_json::json!({
            "base": {
                "version": "1.0",
                "release": "1",
                "description": "base",
                "dependencies": [],
                "size_bytes": 100,
                "provides": ["virtual-base"]
            },
            "app": {
                "version": "2.0",
                "release": "1",
                "description": "app",
                "dependencies": ["base"],
                "size_bytes": 200
            },
            "orphan": {
                "version": "1.0",
                "release": "1",
                "description": "orphan",
                "dependencies": [],
                "size_bytes": 50
            }
        });
        std::fs::write(
            root.join("var/lib/pag/installed.json"),
            serde_json::to_string_pretty(&installed).unwrap(),
        )
        .unwrap();
        std::fs::write(root.join("var/lib/pag/world"), "app\n").unwrap();
        let index = serde_json::json!({
            "packages": [
                {
                    "name": "base",
                    "version": "1.0",
                    "release": "1",
                    "filename": "base-1.0-1.pag",
                    "size": 100,
                    "sha256": "aa",
                    "arch": "x86_64",
                    "description": "base package",
                    "depends": [],
                    "provides": ["virtual-base"]
                },
                {
                    "name": "extra",
                    "version": "3.0",
                    "release": "1",
                    "filename": "extra-3.0-1.pag",
                    "size": 300,
                    "sha256": "bb",
                    "arch": "x86_64",
                    "description": "extra package",
                    "depends": ["base"],
                    "provides": []
                }
            ]
        });
        let index_name = PagBackend::repo_cache_filename("https://repo.example.invalid/stable");
        std::fs::write(
            root.join("var/cache/pag/repos").join(index_name),
            serde_json::to_string_pretty(&index).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn repo_cache_name_matches_pag() {
        assert_eq!(
            PagBackend::repo_cache_filename("https://repo.paganlinux.eu/stable"),
            "https_repo_paganlinux_eu_stable.json"
        );
    }

    #[test]
    fn detects_backend_from_fixture() {
        let dir = tempfile::tempdir().unwrap();
        write_fixture(dir.path());
        let backend = PagBackend::new(dir.path());
        assert!(backend.is_available());
        let caps = backend.capabilities();
        assert!(caps.list_installed);
        assert!(caps.list_available);
        assert!(!caps.groups);
    }

    #[test]
    fn lists_installed_and_available() {
        let dir = tempfile::tempdir().unwrap();
        write_fixture(dir.path());
        let backend = PagBackend::new(dir.path());
        let installed = backend.list_installed().unwrap();
        assert_eq!(installed.len(), 3);
        let available = backend.list_available().unwrap();
        assert_eq!(available.len(), 2);
        let extra = available.iter().find(|r| r.name == "extra").unwrap();
        assert_eq!(
            extra.repository.as_deref(),
            Some("https://repo.example.invalid/stable")
        );
        assert_eq!(extra.dependencies, vec!["base".to_string()]);
        let merged = backend.list_all_merged().unwrap();
        assert_eq!(merged.len(), 4);
        let base = merged.iter().find(|r| r.name == "base").unwrap();
        assert!(base.installed && base.available);
    }

    #[test]
    fn detects_orphans_against_world() {
        let dir = tempfile::tempdir().unwrap();
        write_fixture(dir.path());
        let backend = PagBackend::new(dir.path());
        let orphans = backend.orphan_packages().unwrap();
        assert_eq!(orphans, vec!["orphan".to_string()]);
    }

    #[test]
    fn parses_pag_list_output() {
        let output = "Dostępne (2):\n  [✓] foo-bar-1.2.3  – description one  [zainstalowany: 1.2.3]\n  [ ] baz-0.9  – description two\n";
        let records = parse_pag_list_output(output, false).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].name, "foo-bar");
        assert_eq!(records[0].version, "1.2.3");
        assert!(records[0].installed);
        assert!(!records[1].installed);
    }
}
