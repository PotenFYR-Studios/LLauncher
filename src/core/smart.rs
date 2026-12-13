//! Smart hardware detection and settings selection.
//!
//! 1. Every GPU is classified by model: architecture, feature set (DLSS, DLSS
//!    frame generation, native multi-frame generation, FSR 4, Anti-Lag 2,
//!    Reflex) and a relative performance score (RX 9070 XT = 100).
//! 2. The render GPU is the one with the highest score (not the most VRAM), so a
//!    mixed AMD + NVIDIA machine renders on the faster card.
//! 3. The tuner searches the whole space of output size × render scale × frame
//!    cap × generation multiplier and keeps the combination with the best score
//!    for the chosen goal, under three constraints measured on real runs:
//!    the base rate must reach the goal's floor, the generated pixels must fit
//!    the card's generator budget, and the shown rate never exceeds the display's
//!    refresh (frames above it are wasted work and add latency).

use crate::hardware::{Gpu, Hardware};
use crate::platform::Os;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arch {
    Blackwell,
    Ada,
    Ampere,
    Turing,
    NvidiaOld,
    Rdna4,
    Rdna35,
    Rdna3,
    Rdna2,
    Rdna1,
    AmdOld,
    Battlemage,
    Alchemist,
    IntelIgpu,
    Unknown,
}

impl Arch {
    pub fn label(self) -> &'static str {
        match self {
            Arch::Blackwell => "Blackwell (RTX 50)",
            Arch::Ada => "Ada Lovelace (RTX 40)",
            Arch::Ampere => "Ampere (RTX 30)",
            Arch::Turing => "Turing (RTX 20 / GTX 16)",
            Arch::NvidiaOld => "Pascal or older",
            Arch::Rdna4 => "RDNA 4 (RX 9000)",
            Arch::Rdna35 => "RDNA 3.5 (Ryzen AI iGPU)",
            Arch::Rdna3 => "RDNA 3 (RX 7000)",
            Arch::Rdna2 => "RDNA 2 (RX 6000)",
            Arch::Rdna1 => "RDNA 1 (RX 5000)",
            Arch::AmdOld => "Vega / GCN (older Radeon)",
            Arch::Battlemage => "Xe2 Battlemage (Arc B)",
            Arch::Alchemist => "Xe Alchemist (Arc A)",
            Arch::IntelIgpu => "Intel integrated",
            Arch::Unknown => "Unknown",
        }
    }
}

#[derive(Clone, Debug)]
pub struct GpuProfile {
    pub index: usize,
    pub name: String,
    pub short: String,
    pub vendor: String,
    pub arch: Arch,
    pub score: f32,
    pub vram_mb: u64,
    pub discrete: bool,
    pub laptop: bool,
    pub dlss: bool,
    pub dlss_fg: bool,
    pub native_mfg: bool,
    pub builtin_mfg_unlock: bool,
    pub fsr4: bool,
    pub antilag2: bool,
    pub reflex: bool,
}

impl GpuProfile {
    /// Architecture label for the UI. An APU is named for what it is: calling
    /// it an "RX 6000" card is wrong, and nobody reads "the CPU" as a GPU.
    pub fn arch_label(&self) -> String {
        if self.discrete {
            return self.arch.label().to_string();
        }
        match self.arch {
            Arch::Rdna35 => "RDNA 3.5 iGPU".into(),
            Arch::Rdna3 => "RDNA 3 iGPU".into(),
            Arch::Rdna2 => "RDNA 2 iGPU".into(),
            Arch::Rdna1 => "RDNA 1 iGPU".into(),
            _ => self.arch.label().to_string(),
        }
    }

    pub fn features(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.dlss {
            out.push("DLSS");
        }
        if self.dlss_fg {
            out.push("DLSS FG");
        }
        if self.native_mfg {
            out.push("Native MFG 4x");
        } else if self.builtin_mfg_unlock {
            out.push("MFG via unlocker");
        }
        if self.fsr4 {
            out.push("FSR 4");
        } else {
            out.push("FSR 3.1");
        }
        if self.antilag2 {
            out.push("Anti-Lag 2");
        }
        if self.reflex {
            out.push("Reflex");
        }
        out.push("MVFG 6x");
        out
    }
}

/// Model table: (pattern, score). Longer / more specific patterns first.
const NVIDIA: &[(&str, f32)] = &[
    ("5090", 190.0), ("5080", 135.0), ("5070 ti", 115.0), ("5070", 90.0), ("5060 ti", 65.0), ("5060", 55.0), ("5050", 42.0),
    ("4090", 160.0), ("4080 super", 128.0), ("4080", 125.0), ("4070 ti super", 110.0), ("4070 ti", 102.0),
    ("4070 super", 92.0), ("4070", 80.0), ("4060 ti", 60.0), ("4060", 50.0), ("4050", 35.0),
    ("3090 ti", 95.0), ("3090", 88.0), ("3080 ti", 85.0), ("3080", 80.0), ("3070 ti", 66.0), ("3070", 62.0),
    ("3060 ti", 56.0), ("3060", 44.0), ("3050", 28.0),
    ("2080 ti", 62.0), ("2080 super", 54.0), ("2080", 52.0), ("2070 super", 48.0), ("2070", 43.0),
    ("2060 super", 40.0), ("2060", 34.0), ("1660 ti", 26.0), ("1660 super", 26.0), ("1660", 24.0), ("1650", 17.0),
    ("1080 ti", 34.0), ("1080", 28.0), ("1070", 23.0), ("1060", 16.0),
];

const AMD: &[(&str, f32)] = &[
    ("9070 xt", 100.0), ("9070 gre", 82.0), ("9070", 90.0), ("9060 xt", 60.0), ("9060", 50.0),
    ("7900 xtx", 115.0), ("7900 xt", 100.0), ("7900 gre", 82.0), ("7800 xt", 78.0), ("7700 xt", 64.0),
    ("7700", 58.0), ("7600 xt", 45.0), ("7600", 42.0),
    ("6950 xt", 80.0), ("6900 xt", 76.0), ("6800 xt", 72.0), ("6800", 64.0), ("6750 xt", 54.0), ("6700 xt", 50.0),
    ("6750 gre", 48.0), ("6700", 45.0), ("6650 xt", 40.0), ("6600 xt", 38.0), ("6600", 34.0), ("6500 xt", 18.0),
    ("5700 xt", 35.0), ("5700", 31.0), ("5600 xt", 27.0), ("5500 xt", 18.0),
    ("890m", 16.0), ("880m", 14.0), ("8060s", 40.0), ("8050s", 32.0), ("780m", 13.0), ("760m", 11.0), ("680m", 10.0),
];

const INTEL: &[(&str, f32)] = &[
    ("b580", 48.0), ("b570", 42.0), ("a770", 42.0), ("a750", 38.0), ("a580", 32.0), ("a380", 15.0), ("a310", 10.0),
    ("140v", 14.0), ("arc graphics", 10.0),
];

fn normalize(name: &str) -> String {
    let lower = name.to_lowercase();
    let lower = lower.split(" (").next().unwrap_or(&lower).to_string();
    lower
        .replace("nvidia", " ")
        .replace("geforce", " ")
        .replace("amd", " ")
        .replace("radeon", " ")
        .replace("intel(r)", " ")
        .replace("intel", " ")
        .replace("(tm)", " ")
        .replace("(r)", " ")
        .replace("corporation", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn has_model(name: &str, pattern: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = name[start..].find(pattern) {
        let at = start + pos;
        let end = at + pattern.len();
        let before_ok = at == 0 || !name.as_bytes()[at - 1].is_ascii_alphanumeric();
        let after_ok = end == name.len() || !name.as_bytes()[end].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
        start = at + 1;
    }
    false
}

fn lookup(table: &[(&'static str, f32)], name: &str) -> Option<(&'static str, f32)> {
    // Longest matching pattern wins ("9070 xt" over "9070").
    table
        .iter()
        .filter(|(p, _)| has_model(name, p))
        .max_by_key(|(p, _)| p.len())
        .map(|(p, s)| (*p, *s))
}

/// The architecture of an AMD APU whose iGPU name the driver did not resolve
/// (the card comes back named after the CPU, e.g. "AMD Ryzen 5 9600X").
///
/// shortcut: every such Ryzen is treated as RDNA 2, which is what the desktop
/// 7000/9000 chips and Rembrandt carry; Phoenix, Hawk Point and Strix Point are
/// RDNA 3 or 3.5 and get the better label when the name says so. Upgrade to the
/// gfx target id when the driver exposes it.
fn apu_arch(name: &str) -> Option<Arch> {
    if !(name.contains("ryzen") || name.contains("radeon graphics") || name.contains("vega") || name.contains("apu")) {
        return None;
    }
    if name.contains("vega") {
        return Some(Arch::AmdOld);
    }
    let mobile = name.split_whitespace().any(|w| w.ends_with('h') || w.ends_with("hs") || w.ends_with('u'));
    let strix = name.contains("ai ") || name.contains("strix");
    Some(if strix {
        Arch::Rdna35
    } else if mobile && (name.contains(" 7") || name.contains(" 8") || name.contains(" 9")) {
        Arch::Rdna3
    } else {
        Arch::Rdna2
    })
}

pub fn classify(index: usize, gpu: &Gpu) -> GpuProfile {
    let n = normalize(&gpu.name);
    let vendor = gpu.vendor.clone();
    let laptop = n.contains("laptop") || n.contains("mobile") || n.contains("max-q");
    let mut arch = Arch::Unknown;
    let mut score = None;

    match vendor.as_str() {
        "nvidia" => {
            if let Some((model, s)) = lookup(NVIDIA, &n) {
                score = Some(s);
                arch = if model.starts_with('5') {
                    Arch::Blackwell
                } else if model.starts_with('4') {
                    Arch::Ada
                } else if model.starts_with('3') {
                    Arch::Ampere
                } else if model.starts_with('2') || model.starts_with("16") {
                    Arch::Turing
                } else {
                    Arch::NvidiaOld
                };
            } else if n.contains("rtx") {
                arch = Arch::Turing;
            } else {
                arch = Arch::NvidiaOld;
            }
        }
        "amd" => {
            if let Some((model, s)) = lookup(AMD, &n) {
                score = Some(s);
                arch = if model.ends_with('m') || model.ends_with('s') {
                    if model.starts_with("68") { Arch::Rdna2 } else { Arch::Rdna3 }
                } else if model.starts_with('9') {
                    Arch::Rdna4
                } else if model.starts_with('7') {
                    Arch::Rdna3
                } else if model.starts_with('6') {
                    Arch::Rdna2
                } else if model.starts_with('5') {
                    Arch::Rdna1
                } else {
                    Arch::AmdOld
                };
            } else if gpu.name.to_lowercase().contains("gfx12") {
                arch = Arch::Rdna4;
            } else if gpu.name.to_lowercase().contains("gfx11") {
                arch = Arch::Rdna3;
            } else if gpu.name.to_lowercase().contains("gfx103") {
                arch = Arch::Rdna2;
            } else {
                arch = Arch::AmdOld;
            }
            // A CPU name in the GPU slot means the iGPU was never resolved, so
            // the model table above matched nothing useful: classify the APU.
            if n.contains("ryzen")
                && let Some(apu) = apu_arch(&n) {
                    arch = apu;
                }
        }
        "intel" => {
            if let Some((model, s)) = lookup(INTEL, &n) {
                score = Some(s);
                // "Arc Graphics" with no model number is the integrated Arc.
                arch = if model.starts_with('b') {
                    Arch::Battlemage
                } else if model.starts_with('a') && model != "arc graphics" {
                    Arch::Alchemist
                } else {
                    Arch::IntelIgpu
                };
            } else {
                arch = Arch::IntelIgpu;
            }
        }
        _ => {}
    }

    let vram_gb = gpu.vram_mb as f32 / 1024.0;
    let mut score = score.unwrap_or_else(|| {
        // Unknown model: VRAM is a weak but monotonic proxy; integrated parts are slow.
        if gpu.is_discrete { (vram_gb * 5.0).clamp(10.0, 80.0) } else { 8.0 }
    });
    if laptop {
        score *= 0.72;
    }
    if !gpu.is_discrete && gpu.vram_mb <= 1024 && !matches!(arch, Arch::Rdna3 | Arch::Rdna2) {
        score = score.min(16.0);
    }

    // The driver reports the CPU's name for an unresolved iGPU; show what it is.
    let short = if n.contains("ryzen") && !gpu.is_discrete { "Ryzen iGPU".to_string() } else { gpu.short_name() };
    let rtx = vendor == "nvidia" && matches!(arch, Arch::Blackwell | Arch::Ada | Arch::Ampere | Arch::Turing) && !n.contains("gtx");
    GpuProfile {
        index,
        name: gpu.name.clone(),
        short,
        vendor: vendor.clone(),
        arch,
        score,
        vram_mb: gpu.vram_mb,
        discrete: gpu.is_discrete,
        laptop,
        dlss: rtx,
        dlss_fg: matches!(arch, Arch::Blackwell | Arch::Ada),
        native_mfg: arch == Arch::Blackwell,
        builtin_mfg_unlock: arch == Arch::Ada,
        fsr4: arch == Arch::Rdna4,
        antilag2: vendor == "amd" && matches!(arch, Arch::Rdna4 | Arch::Rdna3 | Arch::Rdna2 | Arch::Rdna1),
        reflex: vendor == "nvidia",
    }
}

pub fn profiles(hw: &Hardware) -> Vec<GpuProfile> {
    hw.gpus.iter().enumerate().map(|(i, g)| classify(i, g)).collect()
}

/// The render GPU: a user pin (by name) if it still exists, else the best score.
pub fn render_gpu(hw: &Hardware, pinned: &str) -> Option<GpuProfile> {
    let all = profiles(hw);
    if !pinned.trim().is_empty()
        && let Some(p) = all.iter().find(|p| p.name == pinned) {
            return Some(p.clone());
        }
    all.into_iter().max_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal))
}

// ---------------------------------------------------------------------------
// Tuner
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Goal {
    Fidelity,
    Balanced,
    Smoothness,
    Latency,
}

impl Goal {
    pub fn all() -> [Goal; 4] {
        [Goal::Fidelity, Goal::Balanced, Goal::Smoothness, Goal::Latency]
    }
    pub fn id(self) -> &'static str {
        match self {
            Goal::Fidelity => "fidelity",
            Goal::Balanced => "balanced",
            Goal::Smoothness => "smoothness",
            Goal::Latency => "latency",
        }
    }
    pub fn from_id(id: &str) -> Goal {
        Goal::all().into_iter().find(|g| g.id() == id).unwrap_or(Goal::Balanced)
    }
    pub fn label(self) -> &'static str {
        match self {
            Goal::Fidelity => "Fidelity",
            Goal::Balanced => "Balanced",
            Goal::Smoothness => "Smoothness",
            Goal::Latency => "Low latency",
        }
    }
    pub fn blurb(self) -> &'static str {
        match self {
            Goal::Fidelity => "Sharpest picture the card can hold; a lower base rate is accepted.",
            Goal::Balanced => "Known-good mix of sharpness and motion. The default.",
            Goal::Smoothness => "Fill the display's refresh with generated frames.",
            Goal::Latency => "Highest real frame rate, at most 2x generation.",
        }
    }
    /// (minimum base fps, weight on sharpness, weight on shown smoothness, max multiplier)
    fn params(self) -> (f64, f64, f64, u32) {
        match self {
            Goal::Fidelity => (40.0, 2.2, 0.6, 4),
            Goal::Balanced => (48.0, 1.4, 1.0, 6),
            Goal::Smoothness => (45.0, 0.9, 1.6, 6),
            Goal::Latency => (75.0, 0.8, 0.5, 2),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Env,
    Setting,
}

#[derive(Clone, Debug)]
pub struct Rec {
    pub group: &'static str,
    pub label: String,
    pub target: Target,
    pub key: String,
    /// None = remove the key (let the layer decide).
    pub value: Option<String>,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub gpu: Option<GpuProfile>,
    pub display: String,
    pub refresh: f64,
    pub output: String,
    pub render: String,
    pub scale: String,
    pub cap: u32,
    pub multiplier: u32,
    pub upscaler: String,
    pub generator: String,
    pub base_fps: f64,
    pub shown_fps: f64,
    pub generated_mpx: f64,
    pub budget_mpx: f64,
    pub recs: Vec<Rec>,
    pub notes: Vec<String>,
    pub candidates_tried: usize,
    /// Likely base-rate range from this PC's own sessions (None = table estimate only).
    pub base_range: Option<(f64, f64)>,
    /// Sessions the estimate learned from.
    pub learned_sessions: usize,
    /// A setup worth one benchmark run, because the model is least sure of it
    /// among the setups that would be nearly as good.
    pub bench_hint: Option<String>,
}

pub struct Inputs<'a> {
    pub hw: &'a Hardware,
    pub os: Os,
    pub goal: Goal,
    pub pinned_gpu: &'a str,
    pub has_dlss: bool,
    pub has_dlssg: bool,
    pub has_fsr: bool,
    pub has_ditto: bool,
    /// Resolutions the installed layer accepts (from settings.ini), if known.
    pub resolutions: Vec<String>,
    pub has_setting: &'a dyn Fn(&str) -> bool,
    /// What this PC's past sessions taught (fps model and measured setups).
    pub learned: Option<&'a crate::core::learn::Learned>,
    /// The build being tuned, for its own speed offset.
    pub build_id: Option<&'a str>,
}

const SCALES: &[(&str, f64)] = &[
    ("native", 1.0),
    ("ultra quality", 0.77),
    ("quality", 0.667),
    ("balanced", 0.58),
    ("performance", 0.5),
    ("ultra performance", 0.333),
];
const CAPS: &[u32] = &[30, 40, 60, 120, 240];
const DEFAULT_RES: &[&str] = &["3840x2160", "5120x1440", "3440x1440", "2560x1440", "1920x1080", "1664x936", "1280x720"];

fn dims(res: &str) -> (f64, f64) {
    crate::presets::resolution_dims(res)
}

fn render_size(w: f64, h: f64, scale: f64) -> (f64, f64) {
    (((w * scale) / 16.0).round().max(16.0) * 16.0, ((h * scale) / 16.0).round().max(16.0) * 16.0)
}

pub fn plan(input: &Inputs) -> Plan {
    let gpu = render_gpu(input.hw, input.pinned_gpu);
    let score = gpu.as_ref().map(|g| g.score).unwrap_or(40.0) as f64;
    let (min_base, w_sharp, w_smooth, goal_max_mult) = input.goal.params();

    let display = input.hw.primary_display().cloned();
    let (dw, dh, hz) = display
        .as_ref()
        .map(|d| (d.width as f64, d.height as f64, if d.refresh_hz > 1.0 { d.refresh_hz as f64 } else { 60.0 }))
        .unwrap_or((2560.0, 1440.0, 60.0));
    let display_label = display
        .as_ref()
        .map(|d| format!("{} · {}x{} @ {:.0} Hz", d.name, d.width, d.height, hz))
        .unwrap_or_else(|| "no display detected (2560x1440 @ 60 Hz assumed)".into());

    // Calibrated against this project's own runs: a score-100 card (RX 9070 XT)
    // holds 60 fps at 1440p FSR Ultra Quality, i.e. ~1.4e8 shaded pixels a
    // second, and its generator handles ~14 Mpx per title frame.
    let throughput = 1.4e8 * (score / 100.0);
    let budget_mpx = (14.0 * score / 100.0).max(2.5);

    // Upscaler choice by what the card and the installed files can do.
    let nvidia_dlss = gpu.as_ref().map(|g| g.dlss).unwrap_or(false) && input.has_dlss;
    let upscaler = if nvidia_dlss {
        "dlss"
    } else if input.has_fsr {
        "fsr"
    } else if input.has_ditto {
        "dittosr"
    } else {
        "off"
    };

    // Candidate output sizes: those the layer knows, not above the display, same aspect first.
    let resolutions: Vec<String> = if input.resolutions.is_empty() {
        DEFAULT_RES.iter().map(|s| s.to_string()).collect()
    } else {
        input.resolutions.iter().filter(|r| r.contains('x')).cloned().collect()
    };
    let display_aspect = dw / dh.max(1.0);
    let mut outputs: Vec<(String, f64, f64)> = resolutions
        .iter()
        .map(|r| {
            let (w, h) = dims(r);
            (r.clone(), w, h)
        })
        .filter(|(_, w, h)| *w <= dw + 1.0 && *h <= dh + 1.0)
        .collect();
    if outputs.is_empty() {
        outputs.push(("1920x1080".into(), 1920.0, 1080.0));
    }

    let mut best: Option<(f64, String, f64, f64, &str, f64, u32, u32, f64)> = None;
    let mut best_range: Option<(f64, f64)> = None;
    // (value, label, model uncertainty) of every allowed candidate, for the benchmark hint.
    let mut scored: Vec<(f64, String, f64)> = Vec::new();
    let mut tried = 0;
    for (res, w, h) in &outputs {
        let aspect_penalty = ((w / h) - display_aspect).abs() * 4.0;
        let native_fit = (w * h) / (dw * dh); // 1.0 = native panel resolution
        for (scale_name, scale) in SCALES {
            if upscaler == "off" && *scale_name != "native" {
                continue;
            }
            let (rw, rh) = render_size(*w, *h, if upscaler == "off" { 2.0 / 3.0 } else { *scale });
            let table_base = (throughput / (rw * rh)).min(240.0);
            // Learned estimate: the conservative end of the model's range,
            // pulled toward real measurements of this exact setup.
            let mut range = None;
            let mut uncertainty = 0.0;
            let base = match input.learned {
                Some(l) => {
                    let mpx = rw * rh / 1e6;
                    let p = l.model.predict(mpx, 1, input.build_id);
                    uncertainty = l.model.uncertainty(mpx, 1);
                    let mut b = p.safe;
                    let mut r = (p.safe, p.high);
                    if let Some((fps, n)) = l.measured_base(res, upscaler, scale_name, input.build_id) {
                        let n = n as f64;
                        b = (n * fps + 2.0 * p.safe) / (n + 2.0);
                        r = (r.0.min(fps * 0.95), r.1.max(fps * 1.05));
                        uncertainty *= 2.0 / (n + 2.0);
                    }
                    range = Some((r.0.min(240.0), r.1.min(240.0)));
                    b.min(240.0)
                }
                None => table_base,
            };
            for &cap in CAPS {
                if (cap as f64) > base * 1.12 {
                    continue; // the card would not hold this cap
                }
                let effective_base = (cap as f64).min(base);
                if effective_base < min_base.min(base) {
                    continue;
                }
                for mult in 1..=6u32 {
                    tried += 1;
                    if mult > goal_max_mult || (mult > 1 && upscaler == "off") {
                        continue;
                    }
                    let shown = cap as f64 * mult as f64;
                    if shown > hz * 1.02 && !(mult == 1 && cap == CAPS[0]) {
                        continue; // above refresh: wasted frames, more latency
                    }
                    let generated = w * h * (mult as f64 - 1.0) / 1e6;
                    if generated > budget_mpx {
                        continue;
                    }
                    // Objective: sharpness (render pixels relative to the panel, with a
                    // diminishing return), smoothness (shown rate relative to refresh),
                    // real responsiveness (base rate), minus penalties.
                    let sharp = ((rw * rh) / (dw * dh)).sqrt().min(1.0) * native_fit.sqrt();
                    let smooth = (shown / hz).min(1.0);
                    // Generation feels right from a 60 fps base; beyond that, real
                    // frames add little next to sharpness (the Latency goal enforces more).
                    let responsive = (effective_base / 60.0).min(1.0);
                    let headroom = ((base - cap as f64) / base.max(1.0)).clamp(0.0, 0.5);
                    let gen_load = generated / budget_mpx;
                    let value = w_sharp * sharp + w_smooth * smooth + 0.8 * responsive + 0.3 * headroom
                        - 0.25 * gen_load
                        - aspect_penalty
                        - if mult > 4 { 0.08 * (mult - 4) as f64 } else { 0.0 };
                    if input.learned.is_some() {
                        scored.push((value, format!("{res} at {scale_name}, cap {cap}, {mult}x"), uncertainty));
                    }
                    if best.as_ref().map(|b| value > b.0).unwrap_or(true) {
                        best = Some((value, res.clone(), rw, rh, scale_name, base, cap, mult, generated));
                        best_range = range;
                    }
                }
            }
        }
    }

    let (_, output, rw, rh, scale, base, cap, mult, generated) = best.unwrap_or((
        0.0,
        "1920x1080".into(),
        1280.0,
        720.0,
        "balanced",
        30.0,
        30,
        1,
        0.0,
    ));

    let g = gpu.clone();
    let vendor = g.as_ref().map(|g| g.vendor.clone()).unwrap_or_default();
    let generator = if mult <= 1 {
        "off"
    } else if mult == 2 && g.as_ref().map(|g| g.dlss_fg).unwrap_or(false) && input.has_dlssg && upscaler == "dlss" {
        "dlss"
    } else {
        "mvfg"
    };

    let mut recs: Vec<Rec> = Vec::new();
    let mut env = |group: &'static str, label: &str, key: &str, value: Option<&str>, reason: String| {
        recs.push(Rec {
            group,
            label: label.into(),
            target: Target::Env,
            key: key.into(),
            value: value.map(str::to_string),
            reason,
        });
    };

    // GPU routing (Linux): only matters with more than one capable device.
    let multi = input.hw.gpus.iter().filter(|g| g.vendor != "unknown").count() > 1;
    if input.os == Os::Linux
        && let Some(gp) = &g
            && multi {
                if gp.vendor == "amd" || gp.vendor == "nvidia" {
                    env(
                        "GPU",
                        "Render GPU vendor",
                        "LARP_LINUX_GPU",
                        Some(gp.vendor.as_str()),
                        format!("{} is the fastest device (score {:.0}); run.sh picks NVIDIA on mixed systems unless told.", gp.short, gp.score),
                    );
                }
                let filter = gp.name.split(" (").next().unwrap_or(&gp.name).trim().to_string();
                env("GPU", "D3D12 device filter", "VKD3D_FILTER_DEVICE_NAME", Some(&filter), "Pins vkd3d-proton to the render GPU, not the iGPU or the other card.".into());
                env("GPU", "DXGI device filter", "DXVK_FILTER_DEVICE_NAME", Some(&filter), "Keeps DXGI's adapter list on the same GPU.".into());
            }

    env(
        "Picture",
        "Upscaler",
        "LARP_UPSCALER",
        Some(upscaler),
        match upscaler {
            "dlss" => "RTX card with nvngx_dlss.dll installed: DLSS gives the best image per pixel.".into(),
            "fsr" if g.as_ref().map(|g| g.fsr4).unwrap_or(false) => "RDNA 4: FSR 4's ML upscaler runs natively on this card.".into(),
            "fsr" => "FSR 3.1 works on every card and is installed.".into(),
            "dittosr" => "DittoSR is the only upscaler installed.".into(),
            _ => "No upscaler installed; install FSR from Components.".into(),
        },
    );
    env(
        "Picture",
        "Render scale",
        "LARP_UPSCALER_SCALE",
        Some(scale),
        format!("Renders {rw:.0}x{rh:.0} → about {base:.0} fps base on this card."),
    );
    env(
        "Motion",
        "Frame-rate cap",
        "LARP_FRAME_RATE",
        Some(&cap.to_string()),
        format!("Highest cap the card holds at this render size (est. {base:.0} fps)."),
    );
    env(
        "Motion",
        "Frame generation",
        "LARP_FRAME_GENERATION",
        Some(if mult <= 1 { "off" } else { ["", "", "2x", "3x", "4x", "5x", "6x"][mult as usize] }),
        if mult <= 1 {
            "Generation would exceed the refresh or the card's generator budget.".into()
        } else {
            format!(
                "{cap} × {mult} = {} fps on a {hz:.0} Hz panel; {generated:.1} of {budget_mpx:.1} Mpx generator budget.",
                cap * mult
            )
        },
    );
    if mult > 1 {
        env(
            "Motion",
            "Frame generator",
            "LARP_FRAME_GENERATOR",
            Some(generator),
            if generator == "dlss" {
                "Ada/Blackwell with DLSS-G present: hardware optical flow at 2x.".into()
            } else {
                "MVFG is the layer's own generator: any card, up to 6x.".into()
            },
        );
        env("Motion", "Even frame pacing", "LARP_EVEN_PACING", Some("1"), "Generated frames never start early to catch up: steady frame times.".into());
    }
    match vendor.as_str() {
        "amd" => {
            env("Latency", "AMD Anti-Lag 2", "LARP_ANTILAG2", Some("on"), "Radeon low-latency path (steps aside during generation).".into());
            env("Latency", "NVIDIA Reflex", "LARP_REFLEX", None, "Not an NVIDIA render GPU.".into());
        }
        "nvidia" => {
            env("Latency", "NVIDIA Reflex", "LARP_REFLEX", Some("boost"), "Starts the game tick as late as possible and holds boost clocks.".into());
            env("Latency", "AMD Anti-Lag 2", "LARP_ANTILAG2", None, "Not an AMD render GPU.".into());
        }
        _ => {}
    }
    if input.os == Os::Linux
        && let Some(gp) = &g
            && matches!(gp.arch, Arch::Rdna3 | Arch::Rdna4) {
                env("System", "RADV transfer queue", "LARP_RADV_TRANSFER_QUEUE", Some("1"), "Lower frame times on RDNA 3/4 under RADV.".into());
            }
    env("System", "Display mode", "LARP_DISPLAY_MODE", Some("borderless"), "Instant alt-tab and the compositor's own pacing; no mode switch.".into());

    let has_setting = input.has_setting;
    let mut setting = |group: &'static str, label: &str, key: &str, value: &str, reason: String| {
        if has_setting(key) {
            recs.push(Rec { group, label: label.into(), target: Target::Setting, key: key.into(), value: Some(value.into()), reason });
        }
    };
    setting("Picture", "Output resolution", "resolution", &output, format!("Largest size the layer offers that fits {}x{} at the panel's aspect.", dw, dh));
    let vram = g.as_ref().map(|g| g.vram_mb).unwrap_or(8192);
    let tex = if vram >= 15_000 {
        "ultra"
    } else if vram >= 11_000 {
        "high"
    } else if vram >= 7_500 {
        "medium"
    } else {
        "low"
    };
    setting("Picture", "Texture streaming", "texture_streaming_quality", tex, format!("{:.0} GB of VRAM.", vram as f64 / 1024.0));
    if score >= 85.0 {
        setting("Picture", "Global illumination", "global_illumination_quality", "high", "The card has headroom for high GI.".into());
    } else if score < 45.0 {
        setting("Picture", "Global illumination", "global_illumination_quality", "medium", "GI is the most expensive pass; medium keeps the base rate up.".into());
    }
    setting("System", "Async compute", "async_compute_enabled", "on", "Overlaps compute with graphics on every modern GPU.".into());
    setting("System", "Transfer queues", "transfer_queues_enabled", "on", "Streams textures without stalling the graphics queue.".into());

    let mut notes = Vec::new();
    let learned_sessions = input.learned.map(|l| l.model.sessions).unwrap_or(0);
    let mut bench_hint = None;
    if let Some(l) = input.learned {
        let mpx = rw * rh / 1e6;
        let table = throughput / (rw * rh);
        let learned = l.model.predict(mpx, 1, input.build_id).fps;
        notes.push(format!(
            "Learned from {learned_sessions} session{} on this PC: it runs this setup at about {:.0}% of the model-table estimate.",
            if learned_sessions == 1 { "" } else { "s" },
            100.0 * learned / table.max(1.0)
        ));
        // Active learning: among setups within 4% of the best, the one the
        // model knows least about is the most useful one to benchmark.
        let top = scored.iter().map(|c| c.0).fold(f64::MIN, f64::max);
        if let Some(c) = scored
            .iter()
            .filter(|c| c.0 >= top - 0.04 * top.abs().max(1.0) && c.2 > 0.12)
            .max_by(|a, b| a.2.total_cmp(&b.2))
        {
            bench_hint = Some(format!("Benchmark {} once: the estimate there is the least certain, and it is nearly as good as the pick.", c.1));
        }
    } else {
        notes.push("Estimates come from the GPU model table. Play or benchmark a few sessions and Smart Tune learns this PC's real frame rate.".into());
    }
    if input.hw.ram_gb > 0.0 && input.hw.ram_gb < 15.5 {
        notes.push(format!("{:.0} GB of RAM: close other programs; the layer limits its own workers on 16 GB systems.", input.hw.ram_gb));
    }
    if let Some(gp) = &g {
        if gp.vendor == "nvidia" && gp.dlss && !input.has_dlss {
            notes.push("This RTX card can use DLSS: install it from Components for a sharper picture.".into());
        }
        if gp.fsr4 && input.os == Os::Linux {
            notes.push("FSR 4 on Linux needs GE-Proton 11+ or proton-cachyos; the scripts choose one when present.".into());
        }
        if gp.vram_mb > 0 && gp.vram_mb < 7_500 {
            notes.push("Under 8 GB of VRAM: keep textures at medium or below to avoid stutter.".into());
        }
    }

    Plan {
        gpu,
        display: display_label,
        refresh: hz,
        output,
        render: format!("{rw:.0}x{rh:.0}"),
        scale: scale.to_string(),
        cap,
        multiplier: mult,
        upscaler: upscaler.into(),
        generator: generator.into(),
        base_fps: base,
        shown_fps: cap as f64 * mult as f64,
        generated_mpx: generated,
        budget_mpx,
        recs,
        notes,
        candidates_tried: tried,
        base_range: best_range,
        learned_sessions,
        bench_hint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::Display;

    fn gpu(name: &str, vendor: &str, vram: u64, discrete: bool) -> Gpu {
        Gpu { name: name.into(), vendor: vendor.into(), driver: String::new(), vram_mb: vram, is_discrete: discrete }
    }

    #[test]
    fn an_unresolved_ryzen_igpu_is_not_gcn() {
        // This is what the driver reports on a 9600X: the CPU name, no iGPU name.
        let p = classify(1, &gpu("AMD Ryzen 5 9600X 6-Core Processor", "amd", 0, false));
        assert_eq!(p.arch, Arch::Rdna2, "{}", p.arch.label());
        assert!(p.score <= 16.0);
        assert!(!p.fsr4 && !p.dlss);
        let p = classify(1, &gpu("AMD Ryzen AI 9 365 w/ Radeon 890M", "amd", 512, false));
        assert_eq!(p.arch, Arch::Rdna35);
        let p = classify(1, &gpu("AMD Ryzen 7 7840HS w/ Radeon 780M", "amd", 512, false));
        assert_eq!(p.arch, Arch::Rdna3);
        let p = classify(1, &gpu("AMD Radeon Vega 8", "amd", 512, false));
        assert_eq!(p.arch, Arch::AmdOld);
    }

    #[test]
    fn intel_names_with_tm_still_match() {
        let p = classify(0, &gpu("Intel(R) Arc(TM) Graphics", "intel", 0, false));
        assert_eq!(p.arch, Arch::IntelIgpu);
        let p = classify(0, &gpu("Intel(R) Arc(TM) B580 Graphics", "intel", 12288, true));
        assert_eq!(p.arch, Arch::Battlemage);
        assert_eq!(p.score, 48.0);
    }

    #[test]
    fn classifies_models() {
        let p = classify(0, &gpu("AMD Radeon RX 9070 XT (RADV GFX1201)", "amd", 16304, true));
        assert_eq!(p.arch, Arch::Rdna4);
        assert_eq!(p.score, 100.0);
        assert!(p.fsr4);
        let p = classify(0, &gpu("NVIDIA GeForce RTX 4060 Ti", "nvidia", 8188, true));
        assert_eq!(p.arch, Arch::Ada);
        assert_eq!(p.score, 60.0);
        assert!(p.dlss && p.dlss_fg && p.builtin_mfg_unlock);
        let p = classify(0, &gpu("NVIDIA GeForce RTX 4070 Ti SUPER", "nvidia", 16000, true));
        assert_eq!(p.score, 110.0);
        let p = classify(0, &gpu("AMD Radeon RX 7900 XTX", "amd", 24000, true));
        assert_eq!(p.score, 115.0);
    }

    #[test]
    fn picks_the_fastest_gpu_not_the_most_vram() {
        let hw = Hardware {
            gpus: vec![
                gpu("NVIDIA GeForce RTX 4060 Ti", "nvidia", 16384, true),
                gpu("AMD Radeon RX 9070 XT (RADV GFX1201)", "amd", 16304, true),
            ],
            ..Default::default()
        };
        assert_eq!(render_gpu(&hw, "").unwrap().vendor, "amd");
    }

    #[test]
    fn tunes_1440p_high_refresh_like_the_known_good_profile() {
        let hw = Hardware {
            gpus: vec![gpu("AMD Radeon RX 9070 XT (RADV GFX1201)", "amd", 16304, true)],
            displays: vec![Display { name: "DP-1".into(), width: 2560, height: 1440, refresh_hz: 300.0, primary: true }],
            ..Default::default()
        };
        let has = |_: &str| true;
        let p = plan(&Inputs {
            hw: &hw,
            os: Os::Linux,
            goal: Goal::Balanced,
            pinned_gpu: "",
            has_dlss: false,
            has_dlssg: false,
            has_fsr: true,
            has_ditto: false,
            resolutions: vec![],
            has_setting: &has,
            learned: None,
            build_id: None,
        });
        assert_eq!(p.output, "2560x1440");
        assert_eq!(p.upscaler, "fsr");
        assert_eq!((p.scale.as_str(), p.cap, p.multiplier), ("ultra quality", 60, 4), "{} cap {} x{}", p.scale, p.cap, p.multiplier);
        assert!(p.shown_fps <= 300.0);
        assert!(p.generated_mpx <= p.budget_mpx);
    }

    #[test]
    fn sixty_hz_panel_gets_no_generation() {
        let hw = Hardware {
            gpus: vec![gpu("NVIDIA GeForce RTX 4090", "nvidia", 24564, true)],
            displays: vec![Display { name: "HDMI".into(), width: 3840, height: 2160, refresh_hz: 60.0, primary: true }],
            ..Default::default()
        };
        let has = |_: &str| true;
        let p = plan(&Inputs {
            hw: &hw,
            os: Os::Windows,
            goal: Goal::Balanced,
            pinned_gpu: "",
            has_dlss: true,
            has_dlssg: true,
            has_fsr: true,
            has_ditto: false,
            resolutions: vec![],
            has_setting: &has,
            learned: None,
            build_id: None,
        });
        assert_eq!(p.upscaler, "dlss");
        assert!(p.shown_fps <= 61.2);
    }

    #[test]
    fn learned_history_on_a_slow_machine_lowers_the_plan() {
        let hw = Hardware {
            gpus: vec![gpu("AMD Radeon RX 9070 XT (RADV GFX1201)", "amd", 16304, true)],
            displays: vec![Display { name: "DP-1".into(), width: 2560, height: 1440, refresh_hz: 300.0, primary: true }],
            ..Default::default()
        };
        let has = |_: &str| true;
        let inputs = |learned| Inputs {
            hw: &hw,
            os: Os::Linux,
            goal: Goal::Balanced,
            pinned_gpu: "",
            has_dlss: false,
            has_dlssg: false,
            has_fsr: true,
            has_ditto: false,
            resolutions: vec![],
            has_setting: &has,
            learned,
            build_id: Some("b"),
        };
        let table = plan(&inputs(None));
        assert!(table.base_range.is_none() && table.learned_sessions == 0);
        // This PC measures at half the table estimate, several times.
        let now = 1_800_000_000;
        let mut sessions = Vec::new();
        for (k, scale) in ["ultra quality", "quality", "balanced", "performance"].iter().enumerate() {
            let settings = format!("2560x1440 · fsr {scale} · off off · cap 240");
            let c = crate::core::learn::parse_settings(&settings).unwrap();
            let fps = 0.5 * 140.0 / c.render_mpx().unwrap();
            for j in 0..3 {
                sessions.push(crate::core::perf::Session {
                    build_id: "b".into(),
                    at: now - (k * 3 + j) as u64 * 3600,
                    secs: 900,
                    avg: fps as f32,
                    low: fps as f32 * 0.8,
                    samples: 100,
                    settings: settings.clone(),
                    exit: "ok".into(),
                    ..Default::default()
                });
            }
        }
        let l = crate::core::learn::Learned::from_sessions(&sessions, 100.0, now).unwrap();
        let p = plan(&inputs(Some(&l)));
        assert_eq!(p.learned_sessions, 12);
        let (lo, hi) = p.base_range.unwrap();
        assert!(lo <= p.base_fps + 1.0 && hi >= lo);
        // Half the speed: the planner renders fewer pixels than the table plan.
        let px = |r: &str| crate::core::presets::resolution_dims(r).0 * crate::core::presets::resolution_dims(r).1;
        assert!(px(&p.render) < px(&table.render), "{} vs {}", p.render, table.render);
    }
}
