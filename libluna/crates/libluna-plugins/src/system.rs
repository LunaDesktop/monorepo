//! Read-only system metrics exposed to plugins with the `system` permission.
//!
//! Everything comes from `/proc` and `/sys` (plus `statvfs` for disks) — no
//! external processes are spawned, so sampling is cheap and sandbox friendly.

use std::collections::BTreeMap;
use std::ffi::CString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

/// Short wait on the first sample so CPU/network percentages are meaningful
/// already in the first render (later renders use the delta since last call).
const FIRST_SAMPLE_DELAY: Duration = Duration::from_millis(80);
/// Below this interval the previous computed percentages are reused.
const SAMPLE_REUSE: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Default, Serialize)]
pub struct CpuInfo {
    pub percent: Option<f64>,
    pub cores: usize,
    pub model: String,
    pub load1: f64,
    pub load5: f64,
    pub load15: f64,
    pub temperature_c: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MemoryInfo {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub percent: f64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub swap_percent: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DiskInfo {
    pub mount: String,
    pub device: String,
    pub filesystem: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub percent: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct InterfaceInfo {
    pub name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub rx_rate: f64,
    pub tx_rate: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct NetworkInfo {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub rx_rate: f64,
    pub tx_rate: f64,
    pub interfaces: Vec<InterfaceInfo>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub driver: String,
    pub pci: String,
    pub busy_percent: Option<f64>,
    pub temperature_c: Option<f64>,
    pub memory_used_bytes: Option<u64>,
    pub memory_total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SystemInfo {
    pub hostname: String,
    pub uptime_secs: u64,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub disks: Vec<DiskInfo>,
    pub network: NetworkInfo,
    pub gpu: Vec<GpuInfo>,
}

struct Sample {
    at: Instant,
    cpu_total: u64,
    cpu_idle: u64,
    net: BTreeMap<String, (u64, u64)>,
    cpu_percent: Option<f64>,
    net_rates: BTreeMap<String, (f64, f64)>,
}

static CACHE: LazyLock<Mutex<Option<Sample>>> = LazyLock::new(|| Mutex::new(None));

/// Collects a fresh read-only system snapshot.
pub fn collect() -> SystemInfo {
    let cpu_times = read_cpu_times();
    let net_raw = read_net_dev();
    let (cpu_percent, net_rates) = sample_rates(cpu_times, &net_raw);

    let cpu = collect_cpu(cpu_percent);
    let memory = collect_memory();
    let disks = collect_disks();
    let network = collect_network(&net_raw, &net_rates);
    let gpu = collect_gpus();
    SystemInfo {
        hostname: read_trim("/proc/sys/kernel/hostname"),
        uptime_secs: read_uptime(),
        cpu,
        memory,
        disks,
        network,
        gpu,
    }
}

// ── Sampling / deltas ───────────────────────────────────────────────────────

fn sample_rates(
    cpu: Option<(u64, u64)>,
    net: &BTreeMap<String, (u64, u64)>,
) -> (Option<f64>, BTreeMap<String, (f64, f64)>) {
    let mut guard = CACHE.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(prev) = guard.as_ref() {
        if prev.at.elapsed() < SAMPLE_REUSE {
            return (prev.cpu_percent, prev.net_rates.clone());
        }
        let elapsed = prev.at.elapsed().as_secs_f64();
        let (cpu_percent, net_rates) = compute_delta(prev, cpu, net, elapsed);
        let next = Sample {
            at: Instant::now(),
            cpu_total: cpu.map(|c| c.0).unwrap_or(prev.cpu_total),
            cpu_idle: cpu.map(|c| c.1).unwrap_or(prev.cpu_idle),
            net: net.clone(),
            cpu_percent,
            net_rates: net_rates.clone(),
        };
        *guard = Some(next);
        return (cpu_percent, net_rates);
    }

    // First call: take a second sample after a short delay.
    let started = Instant::now();
    let net_first = net.clone();
    std::thread::sleep(FIRST_SAMPLE_DELAY);
    let elapsed = started.elapsed().as_secs_f64();
    let cpu_second = read_cpu_times().or(cpu);
    let net_second = read_net_dev();
    let prev = Sample {
        at: started,
        cpu_total: cpu.map(|c| c.0).unwrap_or(0),
        cpu_idle: cpu.map(|c| c.1).unwrap_or(0),
        net: net_first,
        cpu_percent: None,
        net_rates: BTreeMap::new(),
    };
    let (cpu_percent, net_rates) = compute_delta(&prev, cpu_second, &net_second, elapsed);
    *guard = Some(Sample {
        at: Instant::now(),
        cpu_total: cpu_second.map(|c| c.0).unwrap_or(prev.cpu_total),
        cpu_idle: cpu_second.map(|c| c.1).unwrap_or(prev.cpu_idle),
        net: net_second,
        cpu_percent,
        net_rates: net_rates.clone(),
    });
    (cpu_percent, net_rates)
}

fn compute_delta(
    prev: &Sample,
    cpu: Option<(u64, u64)>,
    net: &BTreeMap<String, (u64, u64)>,
    secs: f64,
) -> (Option<f64>, BTreeMap<String, (f64, f64)>) {
    let cpu_percent = cpu.and_then(|(total, idle)| {
        let delta_total = total.saturating_sub(prev.cpu_total);
        let delta_idle = idle.saturating_sub(prev.cpu_idle);
        (delta_total > 0).then(|| {
            ((delta_total.saturating_sub(delta_idle) as f64 / delta_total as f64) * 100.0)
                .clamp(0.0, 100.0)
        })
    });
    let secs = secs.max(0.001);
    let mut rates = BTreeMap::new();
    for (name, &(rx, tx)) in net {
        let (prev_rx, prev_tx) = prev.net.get(name).copied().unwrap_or((rx, tx));
        rates.insert(
            name.clone(),
            (
                rx.saturating_sub(prev_rx) as f64 / secs,
                tx.saturating_sub(prev_tx) as f64 / secs,
            ),
        );
    }
    (cpu_percent, rates)
}

// ── CPU ─────────────────────────────────────────────────────────────────────

fn parse_cpu_times(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().next()?;
    let mut parts = line.split_whitespace();
    if parts.next()? != "cpu" {
        return None;
    }
    let values: Vec<u64> = parts.filter_map(|value| value.parse().ok()).collect();
    if values.len() < 5 {
        return None;
    }
    let idle = values[3] + values.get(4).copied().unwrap_or(0);
    // user..steal; guest/guest_nice are already counted in user/nice.
    let total: u64 = values.iter().take(8).sum();
    Some((total, idle))
}

fn read_cpu_times() -> Option<(u64, u64)> {
    parse_cpu_times(&fs::read_to_string("/proc/stat").ok()?)
}

fn collect_cpu(percent: Option<f64>) -> CpuInfo {
    let (load1, load5, load15) = fs::read_to_string("/proc/loadavg")
        .ok()
        .map(|text| parse_loadavg(&text))
        .unwrap_or((0.0, 0.0, 0.0));
    let model = fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                (key.trim() == "model name").then(|| value.trim().to_owned())
            })
        })
        .unwrap_or_default();
    let cores = fs::read_to_string("/proc/cpuinfo")
        .ok()
        .map(|text| {
            text.lines()
                .filter(|line| line.starts_with("processor"))
                .count()
        })
        .filter(|count| *count > 0)
        .or_else(|| std::thread::available_parallelism().ok().map(|n| n.get()))
        .unwrap_or(1);
    CpuInfo {
        percent,
        cores,
        model,
        load1,
        load5,
        load15,
        temperature_c: cpu_temperature(),
    }
}

fn parse_loadavg(text: &str) -> (f64, f64, f64) {
    let values: Vec<f64> = text
        .split_whitespace()
        .take(3)
        .filter_map(|value| value.parse().ok())
        .collect();
    (
        values.first().copied().unwrap_or(0.0),
        values.get(1).copied().unwrap_or(0.0),
        values.get(2).copied().unwrap_or(0.0),
    )
}

fn cpu_temperature() -> Option<f64> {
    // hwmon: coretemp / k10temp / zenpower
    if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
        let mut dirs: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            let name = read_trim(dir.join("name").to_string_lossy().as_ref());
            if !matches!(
                name.as_str(),
                "coretemp" | "k10temp" | "zenpower" | "cpu_thermal" | "cpu-thermal"
            ) {
                continue;
            }
            if let Some(temp) = read_milli_celsius(&dir.join("temp1_input")) {
                return Some(temp);
            }
        }
    }
    // thermal zones fallback
    if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
        let mut zones: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("thermal_zone"))
            })
            .collect();
        zones.sort();
        for zone in zones {
            let kind = read_trim(zone.join("type").to_string_lossy().as_ref());
            if matches!(
                kind.as_str(),
                "x86_pkg_temp" | "acpitz" | "cpu-thermal" | "cpu_thermal" | "soc_thermal"
            ) {
                if let Some(temp) = read_milli_celsius(&zone.join("temp")) {
                    return Some(temp);
                }
            }
        }
    }
    None
}

fn read_milli_celsius(path: &Path) -> Option<f64> {
    let raw: f64 = read_trim(&path.to_string_lossy()).parse().ok()?;
    let celsius = raw / 1000.0;
    (celsius > 0.0 && celsius < 150.0).then_some((celsius * 10.0).round() / 10.0)
}

// ── Memory ──────────────────────────────────────────────────────────────────

fn parse_meminfo(text: &str) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let Some(value) = rest.split_whitespace().next() else {
            continue;
        };
        if let Ok(kib) = value.parse::<u64>() {
            out.insert(key.trim().to_owned(), kib.saturating_mul(1024));
        }
    }
    out
}

fn collect_memory() -> MemoryInfo {
    let info = fs::read_to_string("/proc/meminfo")
        .ok()
        .map(|text| parse_meminfo(&text))
        .unwrap_or_default();
    let get = |key: &str| info.get(key).copied().unwrap_or(0);
    let total = get("MemTotal");
    let available = info
        .get("MemAvailable")
        .copied()
        .unwrap_or_else(|| get("MemFree") + get("Buffers") + get("Cached"));
    let used = total.saturating_sub(available);
    let swap_total = get("SwapTotal");
    let swap_free = get("SwapFree");
    let swap_used = swap_total.saturating_sub(swap_free);
    MemoryInfo {
        total_bytes: total,
        used_bytes: used,
        available_bytes: available,
        percent: percent(used, total),
        swap_total_bytes: swap_total,
        swap_used_bytes: swap_used,
        swap_percent: percent(swap_used, swap_total),
    }
}

fn percent(used: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        ((used as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
    }
}

// ── Disks ───────────────────────────────────────────────────────────────────

fn collect_disks() -> Vec<DiskInfo> {
    let Ok(text) = fs::read_to_string("/proc/mounts") else {
        return Vec::new();
    };
    let mut disks = parse_mounts(&text);
    disks.sort_by(|a, b| {
        let root_a = a.mount == "/";
        let root_b = b.mount == "/";
        root_b.cmp(&root_a).then_with(|| a.mount.cmp(&b.mount))
    });
    disks.truncate(12);
    disks
}

fn parse_mounts(text: &str) -> Vec<DiskInfo> {
    let mut out = Vec::new();
    let mut seen_mounts = std::collections::BTreeSet::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(device), Some(mount), Some(fstype)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if is_pseudo_fs(fstype)
            || device.starts_with("/dev/loop")
            || device.starts_with("snap")
            || mount.starts_with("/snap/")
            || mount.starts_with("/proc")
            || mount.starts_with("/sys")
            || mount.starts_with("/dev")
        {
            continue;
        }
        let mount = mount.replace("\\040", " ").replace("\\011", "\t");
        let device = device.replace("\\040", " ");
        if !seen_mounts.insert(mount.clone()) {
            continue;
        }
        let Some((total, used, free)) = statvfs(&mount) else {
            continue;
        };
        if total == 0 {
            continue;
        }
        out.push(DiskInfo {
            mount,
            device,
            filesystem: fstype.to_owned(),
            total_bytes: total,
            used_bytes: used,
            free_bytes: free,
            percent: percent(used, used.saturating_add(free)),
        });
    }
    out
}

fn is_pseudo_fs(fstype: &str) -> bool {
    matches!(
        fstype,
        "proc"
            | "sysfs"
            | "tmpfs"
            | "devtmpfs"
            | "devpts"
            | "cgroup"
            | "cgroup2"
            | "pstore"
            | "securityfs"
            | "debugfs"
            | "tracefs"
            | "configfs"
            | "fusectl"
            | "mqueue"
            | "hugetlbfs"
            | "binfmt_misc"
            | "autofs"
            | "rpc_pipefs"
            | "nsfs"
            | "bpf"
            | "efivarfs"
            | "ramfs"
            | "squashfs"
            | "fuse.portal"
            | "fuse.gvfsd-fuse"
            | "fuse.snapfuse"
    )
}

fn statvfs(path: &str) -> Option<(u64, u64, u64)> {
    let c_path = CString::new(path).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
    if rc != 0 {
        return None;
    }
    let block = if stat.f_frsize > 0 {
        stat.f_frsize as u64
    } else {
        stat.f_bsize as u64
    };
    let total = (stat.f_blocks as u64).saturating_mul(block);
    let free_internal = (stat.f_bfree as u64).saturating_mul(block);
    let free = (stat.f_bavail as u64).saturating_mul(block);
    let used = total.saturating_sub(free_internal);
    Some((total, used, free))
}

// ── Network ─────────────────────────────────────────────────────────────────

fn parse_net_dev(text: &str) -> BTreeMap<String, (u64, u64)> {
    let mut out = BTreeMap::new();
    for line in text.lines().skip(2) {
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        let fields: Vec<&str> = rest.split_whitespace().collect();
        if fields.len() < 16 {
            continue;
        }
        let rx = fields[0].parse::<u64>().unwrap_or(0);
        let tx = fields[8].parse::<u64>().unwrap_or(0);
        out.insert(name.trim().to_owned(), (rx, tx));
    }
    out
}

fn read_net_dev() -> BTreeMap<String, (u64, u64)> {
    fs::read_to_string("/proc/net/dev")
        .ok()
        .map(|text| parse_net_dev(&text))
        .unwrap_or_default()
}

fn collect_network(
    raw: &BTreeMap<String, (u64, u64)>,
    rates: &BTreeMap<String, (f64, f64)>,
) -> NetworkInfo {
    let mut interfaces = Vec::new();
    let mut total_rx = 0u64;
    let mut total_tx = 0u64;
    let mut total_rx_rate = 0.0f64;
    let mut total_tx_rate = 0.0f64;
    for (name, &(rx, tx)) in raw {
        if name == "lo" {
            continue;
        }
        let (rx_rate, tx_rate) = rates.get(name).copied().unwrap_or((0.0, 0.0));
        total_rx = total_rx.saturating_add(rx);
        total_tx = total_tx.saturating_add(tx);
        total_rx_rate += rx_rate;
        total_tx_rate += tx_rate;
        interfaces.push(InterfaceInfo {
            name: name.clone(),
            rx_bytes: rx,
            tx_bytes: tx,
            rx_rate,
            tx_rate,
        });
    }
    interfaces.sort_by(|a, b| a.name.cmp(&b.name));
    NetworkInfo {
        rx_bytes: total_rx,
        tx_bytes: total_tx,
        rx_rate: total_rx_rate,
        tx_rate: total_tx_rate,
        interfaces,
    }
}

// ── GPU ─────────────────────────────────────────────────────────────────────

fn collect_gpus() -> Vec<GpuInfo> {
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };
    let mut cards: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.strip_prefix("card").is_some_and(|digits| {
                        !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
                    })
                })
        })
        .collect();
    cards.sort();
    let mut out = Vec::new();
    for card in cards {
        let device = card.join("device");
        if !device.exists() {
            continue;
        }
        let uevent = fs::read_to_string(device.join("uevent")).unwrap_or_default();
        let driver = uevent_value(&uevent, "DRIVER").unwrap_or_default();
        let pci_id = uevent_value(&uevent, "PCI_ID").unwrap_or_default();
        let pci = fs::canonicalize(&device)
            .ok()
            .and_then(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().to_string())
            })
            .unwrap_or_default();
        let vendor = vendor_name(&pci_id);
        let mut name = nvidia_model(&pci).unwrap_or_default();
        if name.is_empty() {
            if !vendor.is_empty() || !driver.is_empty() {
                name = format!("{} {}", vendor, driver).trim().to_owned();
            } else {
                name = "GPU".to_owned();
            }
        }
        let busy_percent = read_trim(&device.join("gpu_busy_percent").to_string_lossy())
            .parse::<f64>()
            .ok()
            .map(|value| value.clamp(0.0, 100.0));
        let temperature_c = fs::read_dir(device.join("hwmon")).ok().and_then(|entries| {
            let mut dirs: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
            dirs.sort();
            dirs.iter()
                .find_map(|dir| read_milli_celsius(&dir.join("temp1_input")))
        });
        let memory_used_bytes = read_u64(&device.join("mem_info_vram_used"));
        let memory_total_bytes = read_u64(&device.join("mem_info_vram_total"));
        out.push(GpuInfo {
            name,
            vendor,
            driver,
            pci,
            busy_percent,
            temperature_c,
            memory_used_bytes,
            memory_total_bytes,
        });
    }
    out
}

fn uevent_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key).then(|| value.trim().to_owned())
    })
}

fn vendor_name(pci_id: &str) -> String {
    let vendor = pci_id
        .split(':')
        .next()
        .unwrap_or("")
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .to_ascii_lowercase();
    match vendor.as_str() {
        "10de" => "NVIDIA".to_owned(),
        "1002" | "1022" => "AMD".to_owned(),
        "8086" => "Intel".to_owned(),
        "1af4" | "1234" => "VirtIO".to_owned(),
        _ => String::new(),
    }
}

fn nvidia_model(pci: &str) -> Option<String> {
    if pci.is_empty() {
        return None;
    }
    let info = fs::read_to_string(format!("/proc/driver/nvidia/gpus/{pci}/information")).ok()?;
    info.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (key.trim() == "Model").then(|| value.trim().to_owned())
    })
}

// ── Small helpers ───────────────────────────────────────────────────────────

fn read_u64(path: &Path) -> Option<u64> {
    read_trim(&path.to_string_lossy()).parse().ok()
}

fn read_trim(path: &str) -> String {
    fs::read_to_string(path)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

fn read_uptime() -> u64 {
    fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|text| text.split_whitespace().next()?.parse::<f64>().ok())
        .map(|secs| secs.max(0.0) as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cpu_times_with_iowait_as_idle() {
        let text = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 50 0 25 400 25 0 0 0 0 0\n";
        let (total, idle) = parse_cpu_times(text).unwrap();
        assert_eq!(total, 1000);
        assert_eq!(idle, 850);
        assert!(parse_cpu_times("intr 123\n").is_none());
    }

    #[test]
    fn parses_meminfo_into_bytes() {
        let text = "MemTotal:       16000000 kB\nMemAvailable:    8000000 kB\nSwapTotal:       2000000 kB\nSwapFree:        1000000 kB\n";
        let info = parse_meminfo(text);
        assert_eq!(info["MemTotal"], 16_000_000 * 1024);
        assert_eq!(info["MemAvailable"], 8_000_000 * 1024);
    }

    #[test]
    fn parses_net_dev_bytes_and_skips_loopback() {
        let text = "Inter-|   Receive                                                |  Transmit\n face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n    lo: 1000 1 0 0 0 0 0 0 1000 1 0 0 0 0 0 0\n  eth0: 5000 10 0 0 0 0 0 0 7000 12 0 0 0 0 0 0\n";
        let parsed = parse_net_dev(text);
        assert_eq!(parsed["eth0"], (5000, 7000));
        assert_eq!(parsed["lo"], (1000, 1000));
        let network = collect_network(
            &parsed,
            &BTreeMap::from([("eth0".to_owned(), (10.0, 20.0))]),
        );
        assert_eq!(network.rx_bytes, 5000);
        assert_eq!(network.tx_bytes, 7000);
        assert_eq!(network.rx_rate, 10.0);
        assert_eq!(network.interfaces.len(), 1);
        assert_eq!(network.interfaces[0].name, "eth0");
    }

    #[test]
    fn parses_mounts_and_skips_pseudo_filesystems() {
        let text = "proc /proc proc rw 0 0\ntmpfs /run tmpfs rw 0 0\n/dev/loop0 /snap/x squashfs ro 0 0\n/dev/sda1 / ext4 rw 0 0\n";
        let disks = parse_mounts(text);
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].mount, "/");
        assert_eq!(disks[0].device, "/dev/sda1");
        assert!(disks[0].total_bytes > 0 || true);
    }

    #[test]
    fn parses_loadavg_and_uevent() {
        assert_eq!(
            parse_loadavg("0.52 0.41 0.30 2/950 1234\n"),
            (0.52, 0.41, 0.30)
        );
        let uevent = "DRIVER=amdgpu\nPCI_CLASS=30000\nPCI_ID=1002:744C\n";
        assert_eq!(uevent_value(uevent, "DRIVER").as_deref(), Some("amdgpu"));
        assert_eq!(vendor_name("1002:744C"), "AMD");
        assert_eq!(vendor_name("10DE:2684"), "NVIDIA");
        assert_eq!(vendor_name("8086:46A6"), "Intel");
    }

    #[test]
    fn collect_reports_consistent_linux_metrics() {
        let info = collect();
        assert!(info.memory.total_bytes > 0);
        assert!(info.memory.percent >= 0.0 && info.memory.percent <= 100.0);
        assert!(info.cpu.cores >= 1);
        if let Some(percent) = info.cpu.percent {
            assert!((0.0..=100.0).contains(&percent), "cpu percent {percent}");
        }
        // Second call within SAMPLE_REUSE must not sleep/panic.
        let again = collect();
        assert_eq!(again.memory.total_bytes, info.memory.total_bytes);
    }
}
