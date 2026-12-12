//! Learns this PC's real frame rate from finished play sessions, so Smart Tune
//! plans from measurements instead of a model-table guess.
//!
//! Model: Bayesian linear regression in log space,
//!
//! ```text
//! ln fps = b0 + b1 · ln(render megapixels) + b2 · ln(generation multiplier) + build offset
//! ```
//!
//! The prior comes from Smart Tune's own calibration (fps ∝ score / pixels),
//! so with no history the prediction equals the table estimate, and each
//! session pulls it toward what this machine really does. Older sessions count
//! less (30-day half-life), timed benchmarks count double, and sessions that
//! sat on their frame-rate cap are left out (they show the cap, not what the
//! card can do). Each build gets its own offset, shrunk toward zero until it
//! has a few sessions (empirical Bayes), since builds differ in speed.
//!
//! Everything is closed form on a 3x3 system: microseconds per fit.

use crate::core::perf::Session;

/// Render scales Smart Tune and the layer use, by name.
pub const SCALES: &[(&str, f64)] = &[
    ("native", 1.0),
    ("ultra quality", 0.77),
    ("quality", 0.667),
    ("balanced", 0.58),
    ("performance", 0.5),
    ("ultra performance", 0.333),
];

/// The measurable settings of one session.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub output: String,
    pub upscaler: String,
    pub scale: String,
    pub mult: u32,
    pub cap: u32,
}

impl Config {
    /// Render megapixels for this config.
    pub fn render_mpx(&self) -> Option<f64> {
        let (w, h) = crate::core::presets::resolution_dims(&self.output);
        if w < 16.0 || h < 16.0 {
            return None;
        }
        let s = if self.upscaler == "off" { 1.0 } else { scale_factor(&self.scale)? };
        Some(w * h * s * s / 1e6)
    }
}

pub fn scale_factor(name: &str) -> Option<f64> {
    let n = name.trim().to_lowercase();
    SCALES.iter().find(|(k, _)| *k == n).map(|(_, v)| *v).or_else(|| n.parse::<f64>().ok().filter(|v| (0.2..=1.0).contains(v)))
}

/// Parses the settings line a session stores:
/// `"{res} · {upscaler} {scale} · {generation} {generator} · cap {fps}"`.
/// Returns `None` when a part that sets the pixel count is unknown.
pub fn parse_settings(text: &str) -> Option<Config> {
    let parts: Vec<&str> = text.split(" · ").map(str::trim).collect();
    if parts.len() < 4 {
        return None;
    }
    let output = parts[0].to_string();
    if !output.contains('x') {
        return None;
    }
    let (upscaler, scale) = parts[1].split_once(' ').unwrap_or((parts[1], ""));
    let upscaler = upscaler.trim().to_lowercase();
    if upscaler == "default" || upscaler.is_empty() {
        return None;
    }
    let scale = scale.trim().to_lowercase();
    if upscaler != "off" && scale_factor(&scale).is_none() {
        return None;
    }
    let generation = parts[2].split_whitespace().next().unwrap_or("off").to_lowercase();
    let mult = generation.trim_end_matches('x').parse::<u32>().ok().filter(|m| (1..=8).contains(m)).unwrap_or(1);
    let cap = parts[3].trim_start_matches("cap").trim().parse::<u32>().unwrap_or(0);
    Some(Config { output, upscaler, scale, mult, cap })
}

/// One usable session, reduced to what the model needs.
#[derive(Clone, Debug)]
pub struct Obs {
    pub build_id: String,
    pub config: Config,
    pub x: [f64; 3],
    pub ln_fps: f64,
    pub weight: f64,
    pub low_ratio: f64,
}

/// Sessions worth learning from: long enough, not crashed, not capped.
pub fn observations(sessions: &[Session], now: u64) -> Vec<Obs> {
    sessions
        .iter()
        .filter_map(|s| {
            if s.exit != "ok" || s.avg <= 1.0 || s.samples < 5 || s.secs < 90 {
                return None;
            }
            let config = parse_settings(&s.settings)?;
            let mpx = config.render_mpx()?;
            let avg = s.avg as f64;
            // Sitting on the cap: shows the cap, not the card's limit.
            if config.cap > 0 && avg >= 0.93 * config.cap as f64 {
                return None;
            }
            let age_days = now.saturating_sub(s.at) as f64 / 86_400.0;
            let weight = 0.5f64.powf(age_days / 30.0) * if s.bench { 2.0 } else { 1.0 } * (s.secs as f64 / 600.0).clamp(0.3, 1.0);
            Some(Obs {
                build_id: s.build_id.clone(),
                x: [1.0, mpx.ln(), (config.mult.max(1) as f64).ln()],
                config,
                ln_fps: avg.ln(),
                weight,
                low_ratio: if s.low > 0.0 { (s.low / s.avg).clamp(0.05, 1.0) as f64 } else { 0.7 },
            })
        })
        .collect()
}

/// A fitted model.
#[derive(Clone, Debug)]
pub struct Model {
    pub mean: [f64; 3],
    pub cov: [[f64; 3]; 3],
    pub noise_var: f64,
    pub offsets: Vec<(String, f64, f64)>,
    pub sessions: usize,
    pub low_ratio: f64,
}

/// A frame-rate prediction: median and spread, in fps.
#[derive(Clone, Copy, Debug)]
pub struct Prediction {
    pub fps: f64,
    /// Conservative estimate used for planning (about the 30th percentile).
    pub safe: f64,
    pub high: f64,
}

fn inv3(m: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let c = |r: usize, k: usize| {
        let (r1, r2) = ((r + 1) % 3, (r + 2) % 3);
        let (k1, k2) = ((k + 1) % 3, (k + 2) % 3);
        m[r1][k1] * m[r2][k2] - m[r1][k2] * m[r2][k1]
    };
    let det = m[0][0] * c(0, 0) + m[0][1] * c(0, 1) + m[0][2] * c(0, 2);
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let mut out = [[0.0; 3]; 3];
    for (r, row) in out.iter_mut().enumerate() {
        for (k, v) in row.iter_mut().enumerate() {
            *v = c(k, r) / det;
        }
    }
    Some(out)
}

/// The prior for a card of this Smart Tune score.
pub fn prior_mean(score: f64) -> [f64; 3] {
    [(1.4 * score.max(1.0)).ln(), -1.0, 0.0]
}
const PRIOR_SD: [f64; 3] = [0.6, 0.25, 0.4];
const NOISE_PRIOR: f64 = 0.15 * 0.15;

/// Fits the model to the observations, starting from the prior for `score`.
pub fn fit(obs: &[Obs], score: f64) -> Model {
    let m0 = prior_mean(score);
    let mut noise_var = NOISE_PRIOR;
    let mut mean = m0;
    let mut cov = [[0.0; 3]; 3];
    for (i, sd) in PRIOR_SD.iter().enumerate() {
        cov[i][i] = sd * sd;
    }
    let mut offsets: Vec<(String, f64, f64)> = Vec::new();
    for _ in 0..3 {
        // Posterior with the current noise and build offsets.
        let mut prec = [[0.0; 3]; 3];
        let mut rhs = [0.0; 3];
        for i in 0..3 {
            prec[i][i] = 1.0 / (PRIOR_SD[i] * PRIOR_SD[i]);
            rhs[i] = m0[i] * prec[i][i];
        }
        for o in obs {
            let off = offsets.iter().find(|b| b.0 == o.build_id).map(|b| b.1).unwrap_or(0.0);
            let y = o.ln_fps - off;
            let w = o.weight / noise_var;
            for i in 0..3 {
                rhs[i] += w * o.x[i] * y;
                for k in 0..3 {
                    prec[i][k] += w * o.x[i] * o.x[k];
                }
            }
        }
        let Some(c) = inv3(&prec) else { break };
        cov = c;
        for i in 0..3 {
            mean[i] = (0..3).map(|k| cov[i][k] * rhs[k]).sum();
        }
        // Build offsets from the residuals, shrunk toward zero.
        let mut by_build: Vec<(String, f64, f64)> = Vec::new();
        let mut sse = 0.0;
        let mut wsum = 0.0;
        for o in obs {
            let r = o.ln_fps - dot(&mean, &o.x);
            match by_build.iter_mut().find(|b| b.0 == o.build_id) {
                Some(b) => {
                    b.1 += o.weight * r;
                    b.2 += o.weight;
                }
                None => by_build.push((o.build_id.clone(), o.weight * r, o.weight)),
            }
        }
        for b in &mut by_build {
            b.1 /= b.2 + 3.0;
        }
        for o in obs {
            let off = by_build.iter().find(|b| b.0 == o.build_id).map(|b| b.1).unwrap_or(0.0);
            let r = o.ln_fps - dot(&mean, &o.x) - off;
            sse += o.weight * r * r;
            wsum += o.weight;
        }
        noise_var = ((sse + 2.0 * NOISE_PRIOR) / (wsum + 2.0)).clamp(0.0025, 0.5);
        offsets = by_build;
    }
    Model { mean, cov, noise_var, offsets, sessions: obs.len(), low_ratio: low_ratio(obs) }
}

fn dot(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Weighted median of low / average across sessions (how far the slowest
/// moments fall below the average on this PC).
fn low_ratio(obs: &[Obs]) -> f64 {
    let mut v: Vec<(f64, f64)> = obs.iter().map(|o| (o.low_ratio, o.weight)).collect();
    if v.is_empty() {
        return 0.7;
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = v.iter().map(|x| x.1).sum::<f64>() / 2.0;
    let mut acc = 0.0;
    for (r, w) in &v {
        acc += w;
        if acc >= half {
            return *r;
        }
    }
    v.last().map(|x| x.0).unwrap_or(0.7)
}

impl Model {
    /// Base frame rate (no generation) at this render size, for `build`.
    pub fn predict(&self, render_mpx: f64, mult: u32, build: Option<&str>) -> Prediction {
        let x = [1.0, render_mpx.max(0.01).ln(), (mult.max(1) as f64).ln()];
        let off = build.and_then(|b| self.offsets.iter().find(|o| o.0 == b)).map(|o| o.1).unwrap_or(0.0);
        let mu = dot(&self.mean, &x) + off;
        let mut var = self.noise_var;
        for i in 0..3 {
            for k in 0..3 {
                var += x[i] * self.cov[i][k] * x[k];
            }
        }
        let sd = var.max(0.0).sqrt();
        Prediction { fps: mu.exp(), safe: (mu - 0.5 * sd).exp(), high: (mu + 0.5 * sd).exp() }
    }

    /// How sure the model is about this config (log-space sd from the
    /// parameters alone, without session noise).
    pub fn uncertainty(&self, render_mpx: f64, mult: u32) -> f64 {
        let x = [1.0, render_mpx.max(0.01).ln(), (mult.max(1) as f64).ln()];
        let mut var = 0.0;
        for i in 0..3 {
            for k in 0..3 {
                var += x[i] * self.cov[i][k] * x[k];
            }
        }
        var.max(0.0).sqrt()
    }
}

/// Learned facts for Smart Tune.
#[derive(Clone, Debug)]
pub struct Learned {
    pub model: Model,
    pub obs: Vec<Obs>,
}

impl Learned {
    pub fn from_sessions(sessions: &[Session], score: f64, now: u64) -> Option<Learned> {
        let obs = observations(sessions, now);
        if obs.is_empty() {
            return None;
        }
        Some(Learned { model: fit(&obs, score), obs })
    }

    /// Measured base rate (no generation) at this output, upscaler and scale.
    pub fn measured_base(&self, output: &str, upscaler: &str, scale: &str, build: Option<&str>) -> Option<(f64, usize)> {
        let hits: Vec<&Obs> = self
            .obs
            .iter()
            .filter(|o| {
                o.config.mult == 1
                    && o.config.output == output
                    && o.config.upscaler == upscaler
                    && (upscaler == "off" || o.config.scale == scale)
                    && build.is_none_or(|b| b == o.build_id)
            })
            .collect();
        if hits.is_empty() {
            return None;
        }
        let w: f64 = hits.iter().map(|o| o.weight).sum();
        let ln = hits.iter().map(|o| o.weight * o.ln_fps).sum::<f64>() / w.max(1e-9);
        Some((ln.exp(), hits.len()))
    }

    /// The weighted average measured fps for exactly this config, if played.
    pub fn measured(&self, c: &Config, build: Option<&str>) -> Option<(f64, usize)> {
        let hits: Vec<&Obs> = self.obs.iter().filter(|o| &o.config == c && build.is_none_or(|b| b == o.build_id)).collect();
        if hits.is_empty() {
            return None;
        }
        let w: f64 = hits.iter().map(|o| o.weight).sum();
        let ln = hits.iter().map(|o| o.weight * o.ln_fps).sum::<f64>() / w.max(1e-9);
        Some((ln.exp(), hits.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ses(settings: &str, avg: f32, at: u64, build: &str) -> Session {
        Session {
            build_id: build.into(),
            build_name: build.into(),
            version: "v".into(),
            at,
            secs: 900,
            avg,
            low: avg * 0.8,
            max: avg * 1.2,
            samples: 100,
            settings: settings.into(),
            exit: "ok".into(),
            bench: false,
        }
    }

    #[test]
    fn parses_session_settings() {
        let c = parse_settings("2560x1440 · fsr ultra quality · 4x mvfg · cap 60").unwrap();
        assert_eq!(c, Config { output: "2560x1440".into(), upscaler: "fsr".into(), scale: "ultra quality".into(), mult: 4, cap: 60 });
        let c = parse_settings("1920x1080 · off default · off default · cap default").unwrap();
        assert_eq!((c.mult, c.cap), (1, 0));
        assert!(parse_settings("default · fsr quality · off off · cap 60").is_none());
        assert!(parse_settings("2560x1440 · fsr default · off off · cap 60").is_none());
        assert!(parse_settings("garbage").is_none());
    }

    #[test]
    fn prior_matches_the_table_estimate() {
        // Score 100 at 1440p ultra quality: about 1.4e8 / (1968*1104) ≈ 64 fps.
        let m = fit(&[], 100.0);
        let mpx = 2560.0 * 0.77 * 1440.0 * 0.77 / 1e6;
        let p = m.predict(mpx, 1, None);
        assert!((p.fps - 1.4e8 / (mpx * 1e6)).abs() < 0.5, "{}", p.fps);
        assert!(p.safe < p.fps && p.high > p.fps);
    }

    #[test]
    fn learns_a_slower_machine_and_tightens() {
        let now = 1_800_000_000;
        // This PC runs at ~70% of the table estimate across sizes.
        let mut s = Vec::new();
        for (i, (res, scale)) in [("2560x1440", "quality"), ("1920x1080", "native"), ("2560x1440", "performance"), ("3840x2160", "performance")]
            .iter()
            .enumerate()
        {
            let c = parse_settings(&format!("{res} · fsr {scale} · off off · cap 240")).unwrap();
            let fps = 0.7 * 140.0 / c.render_mpx().unwrap();
            for k in 0..3 {
                s.push(ses(&format!("{res} · fsr {scale} · off off · cap 240"), fps as f32, now - (i as u64 * 3 + k) * 3600, "b1"));
            }
        }
        let l = Learned::from_sessions(&s, 100.0, now).unwrap();
        assert_eq!(l.model.sessions, 12);
        let prior = fit(&[], 100.0);
        let mpx = 2560.0 * 0.667 * 1440.0 * 0.667 / 1e6;
        let p = l.model.predict(mpx, 1, Some("b1"));
        let want = 0.7 * 140.0 / mpx;
        assert!((p.fps / want - 1.0).abs() < 0.08, "{} vs {}", p.fps, want);
        assert!(l.model.uncertainty(mpx, 1) < prior.uncertainty(mpx, 1));
        assert!((l.model.low_ratio - 0.8).abs() < 0.01);
    }

    #[test]
    fn skips_capped_crashed_and_short_sessions() {
        let now = 1_800_000_000;
        let mut capped = ses("2560x1440 · fsr quality · off off · cap 60", 59.5, now, "b");
        let mut crashed = ses("2560x1440 · fsr quality · off off · cap 240", 80.0, now, "b");
        crashed.exit = "crash".into();
        let mut short = ses("2560x1440 · fsr quality · off off · cap 240", 80.0, now, "b");
        short.secs = 30;
        capped.bench = true;
        assert!(observations(&[capped, crashed, short], now).is_empty());
    }

    #[test]
    fn measured_configs_are_found() {
        let now = 1_800_000_000;
        let s = vec![ses("2560x1440 · fsr quality · off off · cap 240", 90.0, now, "b")];
        let l = Learned::from_sessions(&s, 100.0, now).unwrap();
        let c = parse_settings("2560x1440 · fsr quality · off off · cap 240").unwrap();
        let (fps, n) = l.measured(&c, None).unwrap();
        assert!((fps - 90.0).abs() < 0.01 && n == 1);
    }
}
