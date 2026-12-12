//! Graphics presets and the frame-budget estimate.

use crate::hardware::Hardware;
use crate::settings::Catalog;

pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub tagline: &'static str,
    pub output: &'static str,
    pub upscaler: &'static str,
    pub scale: &'static str,
    pub generation: &'static str,
    pub generator: &'static str,
    /// settings.ini overrides
    pub settings: &'static [(&'static str, &'static str)],
    /// linux.env overrides
    pub env: &'static [(&'static str, &'static str)],
}

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "2k-recommended",
        name: "2K Balanced (recommended)",
        tagline: "2560x1440, FSR ultra quality, 4x MVFG. The known-good profile on this card.",
        output: "2560x1440",
        upscaler: "fsr",
        scale: "ultra quality",
        generation: "4x",
        generator: "mvfg",
        settings: &[
            ("resolution", "2560x1440"),
            ("global_illumination_quality", "high"),
            ("async_compute_enabled", "on"),
            ("transfer_queues_enabled", "on"),
            ("vrs_enabled", "off"),
        ],
        env: &[
            ("LARP_UPSCALER", "fsr"),
            ("LARP_UPSCALER_SCALE", "ultra quality"),
            ("LARP_FRAME_GENERATION", "4x"),
            ("LARP_FRAME_GENERATOR", "mvfg"),
            ("LARP_ANTILAG2", "on"),
            ("LARP_EVEN_PACING", "1"),
            ("LARP_DISPLAY_MODE", "borderless"),
            ("LARP_RADV_TRANSFER_QUEUE", "1"),
            ("LARP_PROMPTS", "xbox"),
        ],
    },
    Preset {
        id: "2k-fidelity",
        name: "2K Max Fidelity",
        tagline: "2K native FSR (anti-aliasing at full resolution), 4x MVFG, ultra textures.",
        output: "2560x1440",
        upscaler: "fsr",
        scale: "native",
        generation: "4x",
        generator: "mvfg",
        settings: &[
            ("resolution", "2560x1440"),
            ("texture_quality", "ultra"),
            ("people_texture_limit", "ultra"),
            ("people_props_texture_limit", "ultra"),
            ("vehicle_texture_limit", "ultra"),
            ("weapon_texture_limit", "ultra"),
            ("texture_streaming_quality", "ultra"),
            ("decal_quality", "ultra"),
            ("global_illumination_quality", "high"),
            ("reflection_quality", "high"),
            ("shadow_soft_shadows", "high"),
            ("async_compute_enabled", "on"),
            ("transfer_queues_enabled", "on"),
        ],
        env: &[
            ("LARP_UPSCALER", "fsr"),
            ("LARP_UPSCALER_SCALE", "native"),
            ("LARP_FRAME_GENERATION", "4x"),
            ("LARP_FRAME_GENERATOR", "mvfg"),
            ("LARP_ANTILAG2", "on"),
            ("LARP_EVEN_PACING", "1"),
            ("LARP_DISPLAY_MODE", "borderless"),
            ("LARP_PROMPTS", "xbox"),
        ],
    },
    Preset {
        id: "2k-6x",
        name: "2K 6x (max smoothness)",
        tagline: "2K, FSR quality, 6x MVFG. Pushes 200-300 pictures/s; drops base rate in busy scenes.",
        output: "2560x1440",
        upscaler: "fsr",
        scale: "quality",
        generation: "6x",
        generator: "mvfg",
        settings: &[
            ("resolution", "2560x1440"),
            ("global_illumination_quality", "high"),
            ("async_compute_enabled", "on"),
            ("transfer_queues_enabled", "on"),
        ],
        env: &[
            ("LARP_UPSCALER", "fsr"),
            ("LARP_UPSCALER_SCALE", "quality"),
            ("LARP_FRAME_GENERATION", "6x"),
            ("LARP_FRAME_GENERATOR", "mvfg"),
            ("LARP_EVEN_PACING", "1"),
            ("LARP_DISPLAY_MODE", "borderless"),
            ("LARP_PROMPTS", "xbox"),
        ],
    },
    Preset {
        id: "4k-fidelity",
        name: "4K Fidelity",
        tagline: "3840x2160, FSR ultra quality, 4x MVFG. Heavy: expect a low base rate and soft frames.",
        output: "3840x2160",
        upscaler: "fsr",
        scale: "ultra quality",
        generation: "4x",
        generator: "mvfg",
        settings: &[
            ("resolution", "3840x2160"),
            ("global_illumination_quality", "high"),
            ("async_compute_enabled", "on"),
            ("transfer_queues_enabled", "on"),
        ],
        env: &[
            ("LARP_UPSCALER", "fsr"),
            ("LARP_UPSCALER_SCALE", "ultra quality"),
            ("LARP_FRAME_GENERATION", "4x"),
            ("LARP_FRAME_GENERATOR", "mvfg"),
            ("LARP_EVEN_PACING", "1"),
            ("LARP_DISPLAY_MODE", "borderless"),
            ("LARP_PROMPTS", "xbox"),
        ],
    },
    Preset {
        id: "1080p-performance",
        name: "1080p Performance",
        tagline: "1920x1080, FSR balanced, 6x MVFG. Highest base rate; useful on 8 GB cards.",
        output: "1920x1080",
        upscaler: "fsr",
        scale: "balanced",
        generation: "6x",
        generator: "mvfg",
        settings: &[
            ("resolution", "1920x1080"),
            ("texture_detail", "1 level down"),
            ("global_illumination_quality", "medium"),
            ("async_compute_enabled", "on"),
            ("transfer_queues_enabled", "on"),
        ],
        env: &[
            ("LARP_UPSCALER", "fsr"),
            ("LARP_UPSCALER_SCALE", "balanced"),
            ("LARP_FRAME_GENERATION", "6x"),
            ("LARP_FRAME_GENERATOR", "mvfg"),
            ("LARP_EVEN_PACING", "1"),
            ("LARP_DISPLAY_MODE", "borderless"),
            ("LARP_PROMPTS", "xbox"),
        ],
    },
    Preset {
        id: "competitive",
        name: "Low Latency",
        tagline: "2K, FSR performance, 2x MVFG, no tearing, motion blur off. For input response.",
        output: "2560x1440",
        upscaler: "fsr",
        scale: "performance",
        generation: "2x",
        generator: "mvfg",
        settings: &[
            ("resolution", "2560x1440"),
            ("motion_blur", "off"),
            ("vignette", "off"),
            ("film_grain", "off"),
            ("lens_flares", "off"),
            ("hud_placement", "centered"),
            ("async_compute_enabled", "on"),
            ("transfer_queues_enabled", "on"),
        ],
        env: &[
            ("LARP_UPSCALER", "fsr"),
            ("LARP_UPSCALER_SCALE", "performance"),
            ("LARP_FRAME_GENERATION", "2x"),
            ("LARP_FRAME_GENERATOR", "mvfg"),
            ("LARP_ANTILAG2", "on"),
            ("LARP_EVEN_PACING", "1"),
            ("LARP_NO_TEARING", "1"),
            ("LARP_DISPLAY_MODE", "borderless"),
            ("LARP_PROMPTS", "xbox"),
        ],
    },
];

pub fn find(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

pub fn resolution_pixels(resolution: &str) -> f64 {
    let text = resolution.trim();
    if let Some((w, h)) = text.split_once('x') {
        let w: f64 = w.trim().parse().unwrap_or(0.0);
        let h: f64 = h.trim().parse().unwrap_or(0.0);
        if w > 0.0 && h > 0.0 {
            return w * h;
        }
    }
    // 2560x1440 default
    2560.0 * 1440.0
}

pub fn scale_factor(scale: &str) -> f64 {
    match scale.to_lowercase().as_str() {
        "native" => 1.0,
        "ultra quality" => 0.77,
        "quality" => 0.667,
        "balanced" => 0.58,
        "performance" => 0.5,
        "ultra performance" => 0.333,
        _ => 0.77,
    }
}

/// Generators that make a single frame between the title's frames (2x only).
pub fn one_frame_generator(generator: &str) -> bool {
    matches!(generator.to_lowercase().as_str(), "fsr" | "ditto" | "dittosr")
}

fn multiplier(generation: &str) -> f64 {
    match generation.to_lowercase().as_str() {
        "off" => 1.0,
        "2x" => 2.0,
        "3x" => 3.0,
        "4x" => 4.0,
        "5x" => 5.0,
        "6x" => 6.0,
        _ => 1.0,
    }
}

#[derive(Clone, Debug)]
pub struct Budget {
    pub output: String,
    pub output_pixels: f64,
    pub render: String,
    pub render_pixels: f64,
    pub generation: String,
    pub multiplier: f64,
    pub estimated_base_fps: f64,
    pub estimated_shown_fps: f64,
    pub generated_pixels: f64,
    pub budget_million: f64,
    pub verdict: Verdict,
    pub advice: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Good,
    Caution,
    TooHeavy,
}

pub fn resolution_dims(resolution: &str) -> (f64, f64) {
    let text = resolution.trim();
    if let Some((w, h)) = text.split_once('x')
        && let (Ok(w), Ok(h)) = (w.trim().parse::<f64>(), h.trim().parse::<f64>())
            && w > 0.0 && h > 0.0 {
                return (w, h);
            }
    (2560.0, 1440.0)
}

/// The generator budget for what will actually run: a value in linux.env
/// (`env`) wins over settings.ini, exactly as at launch.
pub fn budget(catalog: &Catalog, hw: &Hardware, env: impl Fn(&str) -> Option<String>) -> Budget {
    let pick = |env_key: &str, key: &str| {
        env(env_key)
            .filter(|v| !v.trim().is_empty() && v != "default")
            .or_else(|| catalog.get(key).map(|o| o.value.clone()).filter(|v| v != "default"))
    };
    let output = pick("LARP_RESOLUTION", "resolution").unwrap_or_else(|| "2560x1440".into());
    let scale = pick("LARP_UPSCALER_SCALE", "upscaler_mode").unwrap_or_else(|| "ultra quality".into());
    let generation = pick("LARP_FRAME_GENERATION", "frame_generation").unwrap_or_else(|| "4x".into());
    let upscaler_on = pick("LARP_UPSCALER", "upscaler").map(|v| v != "off").unwrap_or(true);

    let (width, height) = resolution_dims(&output);
    let output_pixels = width * height;
    let factor = if upscaler_on { scale_factor(&scale) } else { 2.0 / 3.0 };
    let render_w = ((width * factor) / 16.0).round().max(16.0) * 16.0;
    let render_h = ((height * factor) / 16.0).round().max(16.0) * 16.0;
    let render_pixels = render_w * render_h;
    // FSR's and DittoSR's generators make one frame to each (2x) whatever is asked.
    let generator = pick("LARP_FRAME_GENERATOR", "frame_generator").unwrap_or_default();
    let mult = if one_frame_generator(&generator) { multiplier(&generation).min(2.0) } else { multiplier(&generation) };

    let tier = hw.primary_gpu().map(crate::hardware::gpu_tier).unwrap_or(1);
    // Pixels a second the title can shade before the generator, measured from
    // this machine's runs (1440p ultra quality sat at roughly 50 fps).
    let shade_budget = match tier {
        3 => 1.15e8,
        2 => 7.0e7,
        1 => 4.6e7,
        _ => 2.6e7,
    };
    let base = (shade_budget / render_pixels).clamp(8.0, 95.0);
    let generated_pixels = output_pixels * (mult - 1.0) / 1e6;

    // MVFG cost scales with output pixels × generated frames. Tuned against the
    // observed failure (4K + 6x) and success (1440p + 4x).
    let budget_million = match tier {
        3 => 14.0,
        2 => 8.0,
        1 => 5.0,
        _ => 3.0,
    };
    let (verdict, advice) = if generated_pixels > budget_million * 1.35 {
        (
            Verdict::TooHeavy,
            "Generated frames at this output are likely to arrive late; the picture stutters. Lower the multiplier or the output size."
                .to_string(),
        )
    } else if generated_pixels > budget_million {
        (
            Verdict::Caution,
            "Near the limit. Expect the generator to miss some frames in busy scenes; 2K is safer if you see hitching."
                .to_string(),
        )
    } else {
        (
            Verdict::Good,
            "Within the card's measured budget for generated frames.".to_string(),
        )
    };

    Budget {
        output,
        output_pixels,
        render: format!("{render_w:.0}x{render_h:.0}"),
        render_pixels,
        generation,
        multiplier: mult,
        estimated_base_fps: base,
        estimated_shown_fps: base * mult,
        generated_pixels,
        budget_million,
        verdict,
        advice,
    }
}

pub fn budget_bar(budget: &Budget) -> f32 {
    let tier_budget = 14.0;
    ((budget.generated_pixels / tier_budget) as f32).clamp(0.0, 1.0)
}

pub fn fps_text(value: f64) -> String {
    format!("{value:.0}")
}

pub fn preset_summary(preset: &Preset) -> String {
    format!(
        "{} · {} · {} via {} · {}",
        preset.output,
        preset.scale,
        preset.generation,
        preset.generator.to_uppercase(),
        preset.upscaler.to_uppercase()
    )
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_factors_match_the_layer() {
        assert_eq!(scale_factor("native"), 1.0);
        assert!((scale_factor("ultra quality") - 0.77).abs() < 1e-9);
        assert!((scale_factor("performance") - 0.5).abs() < 1e-9);
    }

    #[test]
    fn one_frame_generators_cap_the_budget_at_2x() {
        let catalog = Catalog::default();
        let hw = crate::hardware::Hardware::default();
        let with = |generator: &'static str| {
            move |k: &str| match k {
                "LARP_FRAME_GENERATION" => Some("4x".to_string()),
                "LARP_FRAME_GENERATOR" => Some(generator.to_string()),
                _ => None,
            }
        };
        assert_eq!(budget(&catalog, &hw, with("fsr")).multiplier, 2.0);
        assert_eq!(budget(&catalog, &hw, with("ditto")).multiplier, 2.0);
        assert_eq!(budget(&catalog, &hw, with("mvfg")).multiplier, 4.0);
        assert!(one_frame_generator("FSR") && !one_frame_generator("mvfg") && !one_frame_generator("dlss"));
    }

    #[test]
    fn resolution_parsing() {
        assert_eq!(resolution_pixels("3840x2160"), 3840.0 * 2160.0);
        assert_eq!(resolution_pixels("default"), 2560.0 * 1440.0);
    }
}
