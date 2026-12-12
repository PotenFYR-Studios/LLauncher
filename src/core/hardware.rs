//! Hardware and display probing. Read-only; every call is best-effort and never
//! fails the app, because these are hints for the settings advisor.

use std::path::Path;
use std::process::Command;


#[derive(Clone, Debug, Default)]
pub struct Gpu {
    pub name: String,
    pub vendor: String,
    pub driver: String,
    pub vram_mb: u64,
    pub is_discrete: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Display {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: f32,
    pub primary: bool,
}

impl Gpu {
    /// A compact label for chips and badges.
    pub fn short_name(&self) -> String {
        let base = self.name.split(" (").next().unwrap_or(&self.name).trim();
        base.replace("AMD Radeon ", "")
            .replace("NVIDIA GeForce ", "")
            .replace("Intel(R) ", "")
            .replace("Intel ", "")
    }
}

#[derive(Clone, Debug, Default)]
pub struct Hardware {
    pub gpus: Vec<Gpu>,
    pub cpu: String,
    pub threads: u32,
    pub ram_gb: f32,
    pub displays: Vec<Display>,
    pub vulkan_ok: bool,
    pub notes: Vec<String>,
}

impl Hardware {
    pub fn probe() -> Self {
        let mut hw = Hardware::default();
        hw.threads = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(8);
        hw.cpu = cpu_model();
        hw.ram_gb = total_ram_gb();
        hw.gpus = probe_gpus();
        hw.displays = probe_displays();
        hw.vulkan_ok = !hw.gpus.is_empty();
        if hw.gpus.len() > 1 {
            hw.notes.push(format!(
                "{} graphics devices found; the launcher pins the fastest one.",
                hw.gpus.len()
            ));
        }
        if let Some(best) = hw.primary_gpu()
            && best.vram_mb > 0 && hw.ram_gb > 0.0 && best.vram_mb as f32 / 1024.0 > hw.ram_gb {
                hw.notes.push("VRAM reporting looks like shared memory on this device.".into());
            }
        hw
    }

    /// The card the game should use: the fastest by model score (see smart.rs),
    /// so a mixed AMD + NVIDIA machine picks the stronger card, not the one with
    /// more memory.
    pub fn primary_gpu(&self) -> Option<&Gpu> {
        self.gpus
            .iter()
            .enumerate()
            .max_by(|(ia, a), (ib, b)| {
                let sa = crate::smart::classify(*ia, a).score;
                let sb = crate::smart::classify(*ib, b).score;
                sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(_, g)| g)
    }

    pub fn vendor(&self) -> &str {
        self.primary_gpu().map(|g| g.vendor.as_str()).unwrap_or("unknown")
    }

    pub fn primary_display(&self) -> Option<&Display> {
        self.displays.iter().find(|d| d.primary).or_else(|| self.displays.first())
    }
}

pub fn cpu_model() -> String {
    if let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") {
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("model name")
                && let Some((_, value)) = rest.split_once(':') {
                    return value.trim().to_string();
                }
        }
    }
    if cfg!(windows)
        && let Some(out) = run("wmic", &["cpu", "get", "name"]) {
            let line = out.lines().nth(1).unwrap_or("").trim().to_string();
            if !line.is_empty() {
                return line;
            }
        }
    "unknown CPU".into()
}

pub fn total_ram_gb() -> f32 {
    if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                let kb: f32 = rest
                    .trim()
                    .trim_end_matches("kB")
                    .trim()
                    .parse()
                    .unwrap_or(0.0);
                return (kb / 1024.0 / 1024.0 * 10.0).round() / 10.0;
            }
        }
    }
    0.0
}

fn vendor_from_id(id: &str) -> &'static str {
    let id = id.to_ascii_lowercase();
    match id.as_str() {
        "0x1002" | "1002" => "amd",
        "0x10de" | "10de" => "nvidia",
        "0x8086" | "8086" => "intel",
        _ => "unknown",
    }
}

fn normalize_id(id: &str) -> String {
    id.trim().trim_start_matches("0x").to_ascii_lowercase()
}

#[derive(Default)]
struct SysCard {
    vendor: String,
    device: String,
    vram_mb: u64,
    label: Option<String>,
}

fn sysfs_cards() -> Vec<SysCard> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let device = entry.path().join("device");
        let vendor = std::fs::read_to_string(device.join("vendor"))
            .map(|v| vendor_from_id(v.trim()).to_string())
            .unwrap_or_default();
        let dev = std::fs::read_to_string(device.join("device"))
            .map(|v| normalize_id(&v))
            .unwrap_or_default();
        if vendor == "unknown" || dev.is_empty() {
            continue;
        }
        let vram_mb = std::fs::read_to_string(device.join("mem_info_vram_total"))
            .ok()
            .and_then(|t| t.trim().parse::<u64>().ok())
            .map(|b| b / 1024 / 1024)
            .unwrap_or(0);
        out.push(SysCard {
            vendor,
            device: dev,
            vram_mb,
            label: read_pci_label(&device),
        });
    }
    out
}

fn probe_gpus() -> Vec<Gpu> {
    let sys = sysfs_cards();
    let mut out: Vec<Gpu> = Vec::new();

    // The Vulkan loader is what Proton will use, so its names and types win.
    if let Some(info) = run("vulkaninfo", &["--summary"]) {
        let mut current: Option<Gpu> = None;
        let mut device_id = String::new();
        let flush = |gpu: Option<Gpu>, device_id: &mut String, out: &mut Vec<Gpu>| {
            if let Some(gpu) = gpu {
                let id = normalize_id(device_id);
                let matched = sys
                    .iter()
                    .find(|c| !id.is_empty() && c.device == id && c.vendor == gpu.vendor);
                let gpu = match matched {
                    Some(card) => {
                        let mut gpu = gpu;
                        gpu.vram_mb = card.vram_mb.max(gpu.vram_mb);
                        if gpu.name.trim().is_empty()
                            && let Some(label) = &card.label {
                                gpu.name = label.clone();
                            }
                        gpu
                    }
                    None => gpu,
                };
                out.push(gpu);
            }
            device_id.clear();
        };

        for line in info.lines() {
            let line = line.trim();
            if line.starts_with("GPU") && line.ends_with(':') {
                flush(current.take(), &mut device_id, &mut out);
                current = Some(Gpu { is_discrete: false, ..Default::default() });
                continue;
            }
            let Some(gpu) = current.as_mut() else { continue };
            let Some((key, value)) = line.split_once('=') else { continue };
            let key = key.trim();
            let value = value.trim();
            match key {
                "deviceName" => gpu.name = value.to_string(),
                "vendorID" => gpu.vendor = vendor_from_id(value).to_string(),
                "deviceID" => device_id = normalize_id(value),
                "driverVersion" => gpu.driver = value.to_string(),
                "deviceType" => {
                    gpu.is_discrete = value.contains("DISCRETE_GPU") && !value.contains("INTEGRATED");
                }
                _ => {}
            }
        }
        flush(current.take(), &mut device_id, &mut out);
    }

    // No Vulkan loader (or no devices): fall back to sysfs + lspci names.
    if out.is_empty() {
        for card in &sys {
            out.push(Gpu {
                name: card
                    .label
                    .clone()
                    .unwrap_or_else(|| format!("{} device {}", card.vendor, card.device)),
                vendor: card.vendor.clone(),
                driver: String::new(),
                vram_mb: card.vram_mb,
                is_discrete: card.vram_mb > 512,
            });
        }
    }

    // Windows / other platforms: PowerShell WMI.
    if cfg!(windows) && out.is_empty()
        && let Some(text) = run(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "Get-CimInstance Win32_VideoController | ForEach-Object { \"$($_.Name)|$($_.AdapterRAM)|$($_.DriverVersion)\" }",
            ],
        ) {
            for line in text.lines() {
                let mut parts = line.split('|');
                let name = parts.next().unwrap_or("").trim().to_string();
                if name.is_empty() {
                    continue;
                }
                let ram: u64 = parts.next().unwrap_or("0").trim().parse().unwrap_or(0);
                let driver = parts.next().unwrap_or("").trim().to_string();
                let lower = name.to_lowercase();
                let vendor = if lower.contains("nvidia") {
                    "nvidia"
                } else if lower.contains("amd") || lower.contains("radeon") {
                    "amd"
                } else if lower.contains("intel") {
                    "intel"
                } else {
                    "unknown"
                };
                out.push(Gpu {
                    name,
                    vendor: vendor.into(),
                    driver,
                    vram_mb: ram / 1024 / 1024,
                    is_discrete: ram > 512 * 1024 * 1024,
                });
            }
        }

    // NVIDIA on Linux has no sysfs VRAM figure; nvidia-smi knows it.
    if out.iter().any(|g| g.vendor == "nvidia" && g.vram_mb == 0)
        && let Some(text) = run("nvidia-smi", &["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"]) {
            let rows: Vec<(String, u64)> = text
                .lines()
                .filter_map(|line| {
                    let (name, mem) = line.split_once(',')?;
                    Some((name.trim().to_string(), mem.trim().parse().ok()?))
                })
                .collect();
            for gpu in out.iter_mut().filter(|g| g.vendor == "nvidia" && g.vram_mb == 0) {
                if let Some((_, mb)) = rows.iter().find(|(name, _)| {
                    name.to_lowercase().contains("rtx")
                        && gpu.name.to_lowercase().contains(&name.to_lowercase()[..name.len().min(8)])
                }) {
                    gpu.vram_mb = *mb;
                } else if let Some((_, mb)) = rows.first() {
                    gpu.vram_mb = *mb;
                }
            }
        }

    if out.is_empty() {
        out.push(Gpu {
            name: "No Vulkan device found".into(),
            vendor: "unknown".into(),
            is_discrete: false,
            ..Default::default()
        });
    }
    out
}

fn read_pci_label(device: &Path) -> Option<String> {
    // /sys/class/drm/card1/device → ../../../0000:03:00.0
    let path = std::fs::canonicalize(device).ok()?;
    let slot = path.file_name()?.to_string_lossy().to_string();
    let out = run("lspci", &["-s", &slot])?;
    let line = out.trim();
    let rest = line.split_once(": ")?.1;
    Some(rest.split(" (").next().unwrap_or(rest).trim().to_string())
}

pub fn probe_displays() -> Vec<Display> {
    let mut out = Vec::new();
    if let Some(text) = run("xrandr", &["--listmonitors"]) {
        for line in text.lines().skip(1) {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.len() < 4 {
                continue;
            }
            let primary = fields[1].contains('*');
            // "2560/597x1440/336+0+0" → 2560, 1440
            let geometry = fields[2].split('+').next().unwrap_or("");
            let (width, height) = parse_geometry(geometry);
            out.push(Display {
                name: fields[3].to_string(),
                width,
                height,
                refresh_hz: 0.0,
                primary,
            });
        }
        if let Some(query) = run("xrandr", &["--query"]) {
            let mut current: Option<usize> = None;
            for line in query.lines() {
                if !line.starts_with(' ') && !line.starts_with('\t') {
                    let name = line.split_whitespace().next().unwrap_or("");
                    current = out.iter().position(|d| d.name == name);
                    continue;
                }
                let Some(idx) = current else { continue };
                let fields: Vec<&str> = line.split_whitespace().collect();
                if fields.is_empty() {
                    continue;
                }
                for field in fields {
                    if field.ends_with('*') || field.ends_with('+') {
                        let value = field.trim_matches(|c| c == '*' || c == '+');
                        if let Ok(hz) = value.parse::<f32>()
                            && hz > out[idx].refresh_hz {
                                out[idx].refresh_hz = hz;
                            }
                    }
                }
            }
        }
    }
    out.retain(|d| d.width > 0 && d.height > 0);
    out
}

fn parse_geometry(text: &str) -> (u32, u32) {
    // "2560/597x1440/336"
    let Some((left, right)) = text.split_once('x') else {
        return (0, 0);
    };
    let width = left.split('/').next().unwrap_or("").parse().unwrap_or(0);
    let height = right.split('/').next().unwrap_or("").parse().unwrap_or(0);
    (width, height)
}

pub fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let mut command = Command::new(cmd);
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Rough tier used by the frame-generation budget estimate.
pub fn gpu_tier(gpu: &Gpu) -> u8 {
    let name = gpu.name.to_lowercase();
    let vram = gpu.vram_mb;
    if name.contains("9070") || name.contains("9080") || name.contains("7900") || name.contains("4080")
        || name.contains("4090") || name.contains("5080") || name.contains("5090")
    {
        return 3;
    }
    if vram >= 15000 {
        return 3;
    }
    if vram >= 11000 {
        return 2;
    }
    if vram >= 7500 {
        return 1;
    }
    0
}

