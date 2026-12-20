//! Model danych pakietów, kategoryzacji i analizy zależności.

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageRecord {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub release: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub arch: Option<String>,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub repository: Option<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub provides: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub license: Vec<String>,
    #[serde(default)]
    pub installed_at: Option<String>,
}

impl PackageRecord {
    pub fn version_full(&self) -> String {
        match &self.release {
            Some(release) if !release.is_empty() => format!("{}-{}", self.version, release),
            _ => self.version.clone(),
        }
    }

    pub fn provider_names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.name.as_str()).chain(self.provides.iter().map(String::as_str))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageCategory {
    SystemCritical,
    SystemImportant,
    DesktopEnvironment,
    Network,
    Audio,
    Graphics,
    Development,
    Multimedia,
    UserApplication,
    Optional,
    Unknown,
}

impl PackageCategory {
    pub fn all() -> &'static [PackageCategory] {
        &[
            Self::SystemCritical,
            Self::SystemImportant,
            Self::DesktopEnvironment,
            Self::Network,
            Self::Audio,
            Self::Graphics,
            Self::Development,
            Self::Multimedia,
            Self::UserApplication,
            Self::Optional,
            Self::Unknown,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::SystemCritical => "SYSTEM CRITICAL",
            Self::SystemImportant => "SYSTEM IMPORTANT",
            Self::DesktopEnvironment => "DESKTOP ENVIRONMENT",
            Self::Network => "NETWORK",
            Self::Audio => "AUDIO",
            Self::Graphics => "GRAPHICS",
            Self::Development => "DEVELOPMENT",
            Self::Multimedia => "MULTIMEDIA",
            Self::UserApplication => "USER APPLICATION",
            Self::Optional => "OPTIONAL",
            Self::Unknown => "UNKNOWN",
        }
    }
}

impl fmt::Display for PackageCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyzedPackage {
    pub record: PackageRecord,
    pub category: PackageCategory,
    pub critical: bool,
    pub critical_reason: Option<String>,
    pub required_by: Vec<String>,
    pub selected: bool,
}

impl AnalyzedPackage {
    pub fn name(&self) -> &str {
        &self.record.name
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageGroup {
    pub name: String,
    pub packages: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BackendCapabilities {
    pub list_installed: bool,
    pub list_available: bool,
    pub search: bool,
    pub metadata: bool,
    pub dependencies: bool,
    pub reverse_dependencies: bool,
    pub orphans: bool,
    pub groups: bool,
    pub download: bool,
    pub install_to_rootfs: bool,
    pub signature_verification: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageCatalog {
    pub backend_id: String,
    pub backend_name: String,
    pub capabilities: BackendCapabilities,
    pub records: Vec<PackageRecord>,
    pub analyzed: Vec<AnalyzedPackage>,
    pub orphan_packages: Vec<String>,
    pub groups: Vec<PackageGroup>,
    pub world: Vec<String>,
}

impl PackageCatalog {
    pub fn find(&self, name: &str) -> Option<&AnalyzedPackage> {
        self.analyzed.iter().find(|a| a.record.name == name)
    }

    pub fn find_record(&self, name: &str) -> Option<&PackageRecord> {
        self.records.iter().find(|r| r.name == name)
    }

    pub fn installed_names(&self) -> Vec<String> {
        self.records
            .iter()
            .filter(|r| r.installed)
            .map(|r| r.name.clone())
            .collect()
    }

    pub fn available_names(&self) -> Vec<String> {
        self.records
            .iter()
            .filter(|r| r.available)
            .map(|r| r.name.clone())
            .collect()
    }

    pub fn installed_count(&self) -> usize {
        self.records.iter().filter(|r| r.installed).count()
    }

    pub fn available_count(&self) -> usize {
        self.records.iter().filter(|r| r.available).count()
    }

    pub fn critical_names(&self) -> Vec<String> {
        self.analyzed
            .iter()
            .filter(|a| a.critical)
            .map(|a| a.record.name.clone())
            .collect()
    }
}
