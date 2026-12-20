//! Wykrywanie systemu: dystrybucja, sprzęt, filesystemy, narzędzia.

pub mod detector;
pub mod filesystem;
pub mod hardware;

pub use detector::{
    DesktopSession, DetectionRegistry, DetectorRegistry, DistroDetector, KernelInfo,
    PackageManagerInfo, RepositoryInfo, SystemFacts, detect_system,
};
pub use filesystem::{DiskUsage, ToolStatus, detect_tools, disk_usage, mounted_filesystems};
pub use hardware::{HardwareInfo, detect_hardware};
