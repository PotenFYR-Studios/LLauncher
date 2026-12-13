//! Frame-rate statistics from larp's own log lines, so builds and settings
//! can be compared after a session.
//!
//! larp reports every few seconds, e.g.
//! `larp_gpu::host: 66.2 fps, 15.1 ms/frame (…)`.

use serde::{Deserialize, Serialize};

/// The frame rate in one log line, if it is a larp frame report.
pub fn parse_fps(line: &str) -> Option<f32> {
    let at = line.find(" fps, ")?;
    let head = &line[..at];
    let start = head.rfind(|c: char| !(c.is_ascii_digit() || c == '.')).map(|i| i + 1).unwrap_or(0);
    let value: f32 = head[start..].parse().ok()?;
    (value.is_finite() && (0.0..10_000.0).contains(&value)).then_some(value)
}

/// One finished play session.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Session {
    pub build_id: String,
    pub build_name: String,
    pub version: String,
    /// Unix seconds when it ended.
    pub at: u64,
    pub secs: u64,
    pub avg: f32,
    /// Average fps over the slowest 5% of play time (a stand-in for "1% lows" at this sample rate).
    pub low: f32,
    pub max: f32,
    pub samples: usize,
    /// Output, upscaler, frame generation and cap in use.
    pub settings: String,
    pub exit: String,
    /// A timed benchmark run (stopped by the launcher), not free play.
    #[serde(default)]
    pub bench: bool,
}

/// Summarise `(seconds since start, fps)` samples. The first minute (shader
/// translation and pipeline warm-up) is left out when the session is long
/// enough for that to matter.
pub fn summarize(samples: &[(f32, f32)]) -> Option<(f32, f32, f32, usize)> {
    let longest = samples.last().map(|s| s.0).unwrap_or(0.0);
    // Shader compilation and streaming make the first minute unrepresentative.
    let skip = if longest > 180.0 { 60.0 } else if longest > 45.0 { 15.0 } else { 0.0 };
    // Each report stands for the time since the previous one, so reports that
    // come at uneven intervals are weighted by the time they cover. Gaps over
    // 10 s (paused, minimized, loading) count as 10 s at most.
    let mut prev_t: Option<f32> = None;
    let mut v: Vec<(f32, f32)> = Vec::new(); // (fps, seconds)
    for &(t, fps) in samples {
        let dt = prev_t.map(|p| (t - p).clamp(0.05, 10.0)).unwrap_or(1.0);
        prev_t = Some(t);
        if t >= skip && fps > 0.0 && fps.is_finite() {
            v.push((fps, dt));
        }
    }
    if v.is_empty() {
        return None;
    }
    let total: f32 = v.iter().map(|x| x.1).sum();
    // Average frame rate over the time played (frames / seconds).
    let frames: f32 = v.iter().map(|x| x.0 * x.1).sum();
    let avg = frames / total;
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    // "Low": the average over the slowest 5% of play time.
    let low = weighted_mean_until(&v, total * 0.05);
    // "Max": the 99th percentile, so a menu or loading screen running at
    // hundreds of fps for a second does not stand for the session.
    let mut acc = 0.0;
    let mut max = v.last().map(|x| x.0).unwrap_or(0.0);
    for (fps, dt) in &v {
        acc += dt;
        if acc >= total * 0.99 {
            max = *fps;
            break;
        }
    }
    Some((avg, low, max, v.len()))
}

/// Time-weighted mean fps of the slowest samples covering `budget` seconds.
fn weighted_mean_until(sorted: &[(f32, f32)], budget: f32) -> f32 {
    let mut time = 0.0;
    let mut frames = 0.0;
    for (fps, dt) in sorted {
        let take = dt.min(budget - time);
        if take <= 0.0 {
            break;
        }
        time += take;
        frames += fps * take;
    }
    if time > 0.0 { frames / time } else { sorted.first().map(|x| x.0).unwrap_or(0.0) }
}

/// A line near the end of a session that says the game crashed, even when
/// the process (often Proton's wrapper) exited with code 0.
pub fn crash_line<'a>(lines: impl DoubleEndedIterator<Item = &'a String>) -> Option<String> {
    const SIGNS: [&str; 10] = [
        "panicked at",
        "unhandled exception",
        "unhandled page fault",
        "access violation",
        "segmentation fault",
        "sigsegv",
        "stack overflow",
        "device lost",
        "device_lost",
        "fatal error",
    ];
    lines.rev().take(60).find_map(|l| {
        let lower = l.to_lowercase();
        SIGNS.iter().any(|s| lower.contains(s)).then(|| l.trim().chars().take(200).collect())
    })
}

/// `YYYY-MM-DDTHH:MM:SSZ` from unix seconds (UTC), for exports.
pub fn iso_utc(secs: u64) -> String {
    // Howard Hinnant's civil-from-days, so no date crate is needed.
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, (rem % 3600) / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_timestamps() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(1_800_000_000), "2027-01-15T08:00:00Z");
        assert_eq!(iso_utc(1_797_000_000), "2026-12-11T14:40:00Z");
    }

    #[test]
    fn statistics_weight_by_time_and_ignore_spikes() {
        // 300 s at 60 fps, a one-second 900 fps menu spike, a 15 s dip to 30
        // (the first minute is warm-up and left out).
        let mut s: Vec<(f32, f32)> = (1..=300).map(|t| (t as f32, 60.0)).collect();
        s.push((301.0, 900.0));
        s.extend((302..=316).map(|t| (t as f32, 30.0)));
        let (avg, low, max, _) = summarize(&s).unwrap();
        assert!((low - 30.0).abs() < 0.5, "low {low}");
        assert!(max < 100.0, "max {max} should ignore the spike");
        assert!(avg > 50.0 && avg < 70.0, "avg {avg}");
        // Uneven intervals: 50 fps for 9 s then a single 100 fps report 1 s later.
        let s = vec![(0.0, 50.0), (9.0, 50.0), (10.0, 100.0)];
        let (avg, ..) = summarize(&s).unwrap();
        assert!(avg < 60.0, "a short report must not count like a long one ({avg})");
    }

    #[test]
    fn spots_crashes_in_output() {
        let ok: Vec<String> = vec!["title: ending (suspended)".into(), "[larp exited with code 0]".into()];
        assert_eq!(crash_line(ok.iter()), None);
        let bad: Vec<String> = vec!["frame".into(), "wine: Unhandled page fault on read access to 0x0".into(), "[larp exited with code 0]".into()];
        assert!(crash_line(bad.iter()).unwrap().contains("Unhandled page fault"));
        let vk: Vec<String> = vec!["vkQueueSubmit: VK_ERROR_DEVICE_LOST".into()];
        assert!(crash_line(vk.iter()).is_some());
    }

    #[test]
    fn reads_larp_frame_reports() {
        let line = "\u{1b}[2m2026-12-11T06:35:10Z\u{1b}[0m INFO larp_gpu::host: 66.2 fps, 15.1 ms/frame (0.1 ms preparing)";
        assert_eq!(parse_fps(line), Some(66.2));
        assert_eq!(parse_fps("larp_gpu::host: 120 fps, 8.3 ms/frame"), Some(120.0));
        assert_eq!(parse_fps("settings frame_rate=60"), None);
        assert_eq!(parse_fps("no number fps, here"), None);
    }

    #[test]
    fn summary_skips_warm_up_and_reports_lows() {
        let mut s: Vec<(f32, f32)> = (0..12).map(|i| (i as f32 * 5.0, 10.0)).collect();
        s.extend((12..100).map(|i| (i as f32 * 5.0, if i % 20 == 0 { 30.0 } else { 60.0 })));
        let (avg, low, max, n) = summarize(&s).unwrap();
        assert_eq!(n, 88);
        assert!(avg > 55.0 && avg < 60.0, "{avg}");
        assert!(low < 60.0, "{low}");
        assert_eq!(max, 60.0);
        assert!(summarize(&[]).is_none());
    }
}
