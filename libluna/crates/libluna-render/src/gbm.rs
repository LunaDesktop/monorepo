//! Detection of GBM required for zero-copy on NVIDIA.
//!
//! `nvidia-drm` rejects a buffer modifier exported from EGL (`EINVAL`), so
//! zero-copy can only be created in NVIDIA's allocator — through GBM. The following are needed:
//!
//! - `libgbm.so.1` (Mesa, part of the system),
//! - `/usr/lib/gbm/nvidia-drm_gbm.so` (NVIDIA allocator backend),
//! - `libnvidia-egl-gbm.so.*` (EGL platform for GBM buffers).
//!
//! This module **only checks availability** and does not change the rendering path.
//! The actual allocation `gbm_bo` → `EGL_LINUX_DMA_BUF_EXT` → `AddFB2WithModifiers`
//! is a separate stage (see `docs/gpu.md`, STAGE 4.3).

use std::path::{Path, PathBuf};

/// Directories where distributions place libraries.
const LIB_DIRS: &[&str] = &[
    "/usr/lib",
    "/usr/lib64",
    "/usr/local/lib",
    "/usr/lib/x86_64-linux-gnu",
    "/usr/lib/aarch64-linux-gnu",
];

/// First existing file `{dir}/{name}` or `{dir}/{name}.*` (soname).
fn find_lib(dir: &str, name: &str) -> Option<PathBuf> {
    let direct = Path::new(dir).join(name);
    if direct.is_file() {
        return Some(direct);
    }
    let prefix = format!("{name}.");
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix))
                && p.is_file()
        })
}

/// Path to `libgbm.so.1` (soname or versioned).
pub fn libgbm_path() -> Option<PathBuf> {
    LIB_DIRS.iter().find_map(|d| find_lib(d, "libgbm.so"))
}

/// Path to `libnvidia-egl-gbm.so.*`.
pub fn egl_platform_path() -> Option<PathBuf> {
    LIB_DIRS
        .iter()
        .find_map(|d| find_lib(d, "libnvidia-egl-gbm.so"))
}

/// Path to the NVIDIA allocator GBM backend (`gbm/nvidia-drm_gbm.so`).
pub fn backend_path() -> Option<PathBuf> {
    LIB_DIRS.iter().find_map(|d| {
        let p = Path::new(d).join("gbm").join("nvidia-drm_gbm.so");
        p.is_file().then_some(p)
    })
}

/// Are all three components available?
pub fn available() -> bool {
    libgbm_path().is_some() && egl_platform_path().is_some() && backend_path().is_some()
}

/// Short description for logs — says **what** is missing instead of just "no".
pub fn describe() -> String {
    let gbm = libgbm_path();
    let egl = egl_platform_path();
    let backend = backend_path();
    if gbm.is_some() && egl.is_some() && backend.is_some() {
        return format!(
            "tak ({} + {} + {})",
            gbm.as_ref().map_or("-", |p| p.to_str().unwrap_or("?")),
            egl.as_ref().map_or("-", |p| p.to_str().unwrap_or("?")),
            backend.as_ref().map_or("-", |p| p.to_str().unwrap_or("?")),
        );
    }
    let mut missing = Vec::new();
    if gbm.is_none() {
        missing.push("libgbm.so.1");
    }
    if egl.is_none() {
        missing.push("libnvidia-egl-gbm.so");
    }
    if backend.is_none() {
        missing.push("gbm/nvidia-drm_gbm.so");
    }
    format!("nie (brak: {})", missing.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Detection must not panic or require a GPU (CI has nothing).
    #[test]
    fn describe_is_total() {
        let s = describe();
        assert!(!s.is_empty());
        assert_eq!(
            available(),
            libgbm_path().is_some() && egl_platform_path().is_some() && backend_path().is_some()
        );
    }
}
