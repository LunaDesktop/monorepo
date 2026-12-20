//! Informacje sprzętowe i jądra (bez wywoływania powłoki).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HardwareInfo {
    pub arch: String,
    pub kernel: String,
    pub hostname: String,
    pub cpu_model: Option<String>,
    pub cpu_cores: Option<u32>,
    pub memory_total_bytes: u64,
}

pub fn detect_hardware() -> HardwareInfo {
    let (arch, kernel, hostname) = uname_info();
    HardwareInfo {
        arch,
        kernel,
        hostname,
        cpu_model: cpu_model(),
        cpu_cores: std::thread::available_parallelism()
            .ok()
            .map(|n| n.get() as u32),
        memory_total_bytes: memory_total(),
    }
}

fn uname_info() -> (String, String, String) {
    let mut uts: libc::utsname = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::uname(&mut uts) } == 0;
    if !ok {
        return (
            std::env::consts::ARCH.to_owned(),
            String::new(),
            String::new(),
        );
    }
    let cstr = |field: &[libc::c_char]| -> String {
        let ptr = field.as_ptr();
        unsafe { std::ffi::CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    };
    (cstr(&uts.machine), cstr(&uts.release), cstr(&uts.nodename))
}

fn cpu_model() -> Option<String> {
    let content = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    for line in content.lines() {
        let (key, value) = line.split_once(':')?;
        if key.trim() == "model name" {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
    }
    None
}

fn memory_total() -> u64 {
    let Ok(content) = std::fs::read_to_string("/proc/meminfo") else {
        return 0;
    };
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb: u64 = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            return kb * 1024;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_basic_hardware() {
        let hw = detect_hardware();
        assert!(!hw.arch.is_empty());
        assert!(!hw.kernel.is_empty());
        assert!(hw.memory_total_bytes > 0);
    }
}
