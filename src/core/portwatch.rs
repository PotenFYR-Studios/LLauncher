//! PortWatch: the community tracker of GTA VI PC projects.
//!
//! `fetch()` downloads and ranks every effort. The feed is cached next to the
//! launcher preferences so the page opens instantly and still shows the last
//! known state when the network is down.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::util;

pub const PORTWATCH_URL: &str = "https://portwatch-vi.xyz/data/tracker.json";
pub const COMMUNITY_URL: &str = "https://portwatch-vi.xyz/data/community.json";
pub const PORTWATCH_SITE: &str = "https://portwatch-vi.xyz/";

// ---------------------------------------------------------------------------
// Tracker model
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwGta {
    #[serde(deserialize_with = "loose_f64")]
    pub loads: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub boots: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub menu: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub world: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub playable: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub story: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub render: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub fps: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub stability: f64,
}

/// The tracker uses `"unknown"` where a number is not measured yet.
fn loose_f64<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Number {
        Float(f64),
        Integer(i64),
        Text(String),
        Bool(bool),
        Null,
    }
    Ok(match Number::deserialize(deserializer)? {
        Number::Float(v) => v,
        Number::Integer(v) => v as f64,
        Number::Text(text) => text.trim().parse().unwrap_or(0.0),
        Number::Bool(v) => {
            if v {
                1.0
            } else {
                0.0
            }
        }
        Number::Null => 0.0,
    })
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwDmca {
    pub date: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwStats {
    pub stars: u64,
    pub forks: u64,
    #[serde(rename = "openIssues")]
    pub open_issues: u64,
    #[serde(rename = "createdAt")]
    pub created_at: Option<String>,
    #[serde(rename = "pushedAt")]
    pub pushed_at: Option<String>,
    pub archived: bool,
    pub missing: bool,
    #[serde(rename = "missingStatus")]
    pub missing_status: Option<u32>,
    #[serde(rename = "commits7d")]
    pub commits_7d: u64,
    #[serde(rename = "mentions7d")]
    pub mentions_7d: u64,
    pub dmca: Option<PwDmca>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwProof {
    pub label: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwGroundwork {
    #[serde(deserialize_with = "loose_f64")]
    pub loader: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub shaders: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub graphics: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub proven: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwEffort {
    pub id: String,
    pub name: String,
    pub repo: Option<String>,
    pub branch: Option<String>,
    pub tier: String,
    pub gpu: Option<Vec<String>>,
    pub approach: Option<String>,
    pub target: Option<String>,
    pub summary: Option<String>,
    pub highlights: Vec<String>,
    pub blockers: Vec<String>,
    pub proof: Option<PwProof>,
    pub groundwork: Option<PwGroundwork>,
    pub gta: Option<PwGta>,
    pub stats: Option<PwStats>,
    #[serde(rename = "manualScore")]
    pub manual_score: Option<f64>,
    #[serde(rename = "basedOn")]
    pub based_on: Vec<String>,
    #[serde(rename = "assessedAt")]
    pub assessed_at: Option<String>,
    #[serde(rename = "assessedBy")]
    pub assessed_by: Option<String>,
    pub link: Option<String>,
    pub avatar: Option<String>,
    pub nuked: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwExe {
    pub status: String,
    pub expected: String,
    #[serde(rename = "releasedAt")]
    pub released_at: Option<String>,
    pub by: Option<String>,
    pub note: Option<String>,
    pub source: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwNews {
    pub id: String,
    pub date: String,
    pub category: String,
    pub title: String,
    pub dek: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwHeadline {
    pub title: String,
    pub outlet: String,
    pub link: String,
    pub date: String,
    pub via: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwDmcaEntry {
    pub path: String,
    pub url: String,
    pub date: String,
    #[serde(rename = "repoCount")]
    pub repo_count: u64,
    pub gta6: bool,
    pub tracked: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwNukedBuild {
    pub lab: String,
    pub name: String,
    pub repo: String,
    pub at: String,
    pub cause: String,
    pub url: String,
    pub last: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwTool {
    pub repo: String,
    pub name: String,
    pub kind: String,
    pub desc: String,
    pub stats: Option<PwToolStats>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwToolStats {
    pub stars: u64,
    #[serde(rename = "pushedAt")]
    pub pushed_at: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwCandidate {
    pub repo: String,
    pub name: String,
    pub description: String,
    pub language: Option<String>,
    pub stars: u64,
    #[serde(rename = "createdAt")]
    pub created_at: Option<String>,
    #[serde(rename = "pushedAt")]
    pub pushed_at: Option<String>,
    pub substance: f64,
    pub kind: String,
    pub status: String,
    pub signals: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwFlagged {
    pub id: String,
    pub pattern: String,
    pub label: String,
    pub count: Option<u64>,
    pub reason: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PwHistory {
    pub date: String,
    pub leader: f64,
    #[serde(rename = "leaderId")]
    pub leader_id: String,
    pub top3: f64,
    pub furthest: String,
    pub tracked: u64,
}

// --- PortWatch Lab (data/community.json) -----------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LabTotals {
    pub testers: u64,
    pub reports: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LabGta {
    #[serde(deserialize_with = "loose_f64")]
    pub loads: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub boots: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub menu: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub world: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub playable: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub render: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub fps: f64,
    #[serde(rename = "vramGb", deserialize_with = "loose_f64")]
    pub vram_gb: f64,
    #[serde(rename = "ramGb", deserialize_with = "loose_f64")]
    pub ram_gb: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LabTracks {
    #[serde(deserialize_with = "loose_f64")]
    pub perf: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub render: f64,
    #[serde(rename = "renderCounted", deserialize_with = "loose_f64")]
    pub render_counted: f64,
    #[serde(deserialize_with = "loose_f64")]
    pub memory: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LabScore {
    #[serde(deserialize_with = "loose_f64")]
    pub score: f64,
    pub reached: String,
    pub tracks: LabTracks,
    pub playable: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LabMemory {
    pub vram: bool,
    pub ram: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LabVendor {
    pub reports: u64,
    #[serde(deserialize_with = "loose_f64")]
    pub fps: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LabBuild {
    pub name: String,
    pub repo: Option<String>,
    #[serde(rename = "effortId")]
    pub effort_id: Option<String>,
    pub status: String,
    #[serde(rename = "siteScore")]
    pub site_score: Option<f64>,
    pub gta: Option<LabGta>,
    pub lab: Option<LabScore>,
    pub testers: u64,
    pub reports: u64,
    #[serde(rename = "withEvidence")]
    pub with_evidence: u64,
    #[serde(rename = "fpsRange")]
    pub fps_range: Option<Vec<f64>>,
    #[serde(rename = "worksShare")]
    pub works_share: Option<f64>,
    #[serde(rename = "crashesPerHour")]
    pub crashes_per_hour: Option<f64>,
    #[serde(rename = "memoryAtLeast")]
    pub memory_at_least: Option<LabMemory>,
    #[serde(rename = "byVendor")]
    pub by_vendor: HashMap<String, LabVendor>,
    #[serde(rename = "byOs")]
    pub by_os: HashMap<String, LabVendor>,
    pub rt: String,
    pub burst: bool,
}

fn platform_rank(value: &str) -> u8 {
    match value {
        "windows" => 0,
        "linux" => 1,
        "macos" | "mac" => 2,
        _ => 3,
    }
}

fn vendor_rank(value: &str) -> u8 {
    match value {
        "nvidia" => 0,
        "amd" => 1,
        "intel" => 2,
        _ => 3,
    }
}

fn order_support(mut values: Vec<String>, rank: fn(&str) -> u8) -> Vec<String> {
    values.sort_by_key(|v| (rank(&v.to_lowercase()), v.to_lowercase()));
    values.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    values
}

impl PwEffort {
    /// Platforms and GPU vendors this project supports: the tracker's declared
    /// GPUs plus what the community actually ran it on in the Lab.
    pub fn support(&self, lab: Option<&LabBuild>) -> (Vec<String>, Vec<String>) {
        let platforms = lab.map(LabBuild::platforms).unwrap_or_default();
        let mut vendors = self.gpu.clone().unwrap_or_default();
        if let Some(lab) = lab {
            vendors.extend(lab.vendors());
        }
        (platforms, order_support(vendors, vendor_rank))
    }
}

impl LabBuild {
    pub fn platforms(&self) -> Vec<String> {
        order_support(self.by_os.keys().cloned().collect(), platform_rank)
    }

    pub fn vendors(&self) -> Vec<String> {
        order_support(self.by_vendor.keys().cloned().collect(), vendor_rank)
    }

    /// Platforms and vendors this build has tested on.
    pub fn support(&self) -> (Vec<String>, Vec<String>) {
        (self.platforms(), self.vendors())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Community {
    pub updated: String,
    pub note: String,
    pub reference: String,
    pub totals: LabTotals,
    pub builds: HashMap<String, LabBuild>,
}

impl Community {
    fn status_rank(status: &str) -> u8 {
        match status.to_ascii_lowercase().as_str() {
            "testing" => 0,
            "held" => 1,
            "retired" => 2,
            _ => 3,
        }
    }

    /// Every Lab build: scored builds by score first, then unscored testing,
    /// held and retired ones. Showing only scored rows hid most new builds.
    pub fn ranked(&self) -> Vec<LabBuild> {
        let mut out: Vec<LabBuild> = self.builds.values().cloned().collect();
        out.sort_by(|a, b| {
            let sa = a.lab.as_ref().map(|l| l.score).unwrap_or(0.0);
            let sb = b.lab.as_ref().map(|l| l.score).unwrap_or(0.0);
            let a_scored = sa > 0.0;
            let b_scored = sb > 0.0;
            b_scored
                .cmp(&a_scored)
                .then_with(|| {
                    if a_scored || b_scored {
                        sb.partial_cmp(&sa)
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then_with(|| b.testers.cmp(&a.testers))
                    } else {
                        Self::status_rank(&a.status)
                            .cmp(&Self::status_rank(&b.status))
                            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                    }
                })
        });
        out
    }

    /// Scored builds only, for callers that need a leaderboard.
    pub fn scored(&self) -> Vec<LabBuild> {
        self.ranked().into_iter().filter(|b| b.lab.as_ref().map(|l| l.score > 0.0).unwrap_or(false)).collect()
    }

    fn best_for(&self, e: &PwEffort) -> Option<LabBuild> {
        let repo = e.repo.as_deref().unwrap_or("");
        self.builds
            .values()
            .filter(|b| {
                b.effort_id.as_deref() == Some(e.id.as_str())
                    || (!repo.is_empty() && b.repo.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(repo)))
                    || (b.effort_id.is_none() && b.name.eq_ignore_ascii_case(&e.name))
            })
            .max_by(|a, b| {
                let sa = a.lab.as_ref().map(|l| l.score).unwrap_or(0.0);
                let sb = b.lab.as_ref().map(|l| l.score).unwrap_or(0.0);
                sa.partial_cmp(&sb)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(a.testers.cmp(&b.testers))
            })
            .cloned()
    }
}

/// A ranked project, ready for the page.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CatalogEntry {
    pub rank: usize,
    pub effort: PwEffort,
    /// PortWatch's own 0-100 score (scoring.js), not a launcher heuristic.
    pub score: f64,
    /// Same as `score`; kept for the meter in the page.
    pub progress: f64,
    pub available: bool,
    pub reason: String,
    /// Furthest confirmed milestone ("Playable", "Menu", …).
    pub stage: String,
    /// Lab result for this project, when the community has tested one.
    pub lab: Option<LabBuild>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Feed {
    /// When this launcher downloaded the data (unix seconds).
    pub fetched_at: u64,
    /// The tracker's own timestamp.
    pub updated: String,
    pub site: String,
    pub exe: Option<PwExe>,
    pub news: Vec<PwNews>,
    pub headlines: Vec<PwHeadline>,
    pub dmca: Vec<PwDmcaEntry>,
    #[serde(rename = "nukedBuilds")]
    pub nuked_builds: Vec<PwNukedBuild>,
    pub tools: Vec<PwTool>,
    pub candidates: Vec<PwCandidate>,
    pub flagged: Vec<PwFlagged>,
    pub history: Vec<PwHistory>,
    pub entries: Vec<CatalogEntry>,
    pub lab: Community,
}

impl Feed {
    pub fn available_count(&self) -> usize {
        self.entries.iter().filter(|e| e.available).count()
    }

    /// Projects that have reached a playable state, available or not (a
    /// taken-down build still tells you how far the scene got).
    pub fn playable_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| matches!(e.stage.as_str(), "Playable" | "Complete"))
            .count()
    }

    pub fn top(&self) -> Option<&CatalogEntry> {
        self.entries.first()
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Tracker {
    updated: Option<String>,
    site: Option<PwSite>,
    exe: Option<PwExe>,
    news: Vec<PwNews>,
    headlines: Vec<PwHeadline>,
    dmca: Vec<PwDmcaEntry>,
    #[serde(rename = "nukedBuilds")]
    nuked_builds: Vec<PwNukedBuild>,
    tools: Vec<PwTool>,
    candidates: Vec<PwCandidate>,
    flagged: Vec<PwFlagged>,
    history: Vec<PwHistory>,
    efforts: Vec<PwEffort>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PwSite {
    title: String,
}

// ---------------------------------------------------------------------------
// Ranking
// ---------------------------------------------------------------------------

/// PortWatch's own scoring model (`scoring.js`): groundwork fills 0-10%,
/// the ladder runs to 50% at Playable, and four quality tracks fill 50-100%.
/// `manualScore` overrides the result exactly as the website does.
pub fn score_effort(e: &PwEffort) -> (f64, String) {
    let gta = e.gta.clone().unwrap_or_default();
    let gw = e
        .groundwork
        .as_ref()
        .map(|g| {
            0.20 * g.loader.clamp(0.0, 1.0)
                + 0.28 * g.shaders.clamp(0.0, 1.0)
                + 0.32 * g.graphics.clamp(0.0, 1.0)
                + 0.20 * g.proven.clamp(0.0, 1.0)
        })
        .unwrap_or(0.0);
    let mut score = 10.0 * gw;
    let mut reached = "Groundwork";
    let mut prev = score;
    for (label, value, tick) in [
        ("Exe runs", gta.loads, 10.0),
        ("First frame", gta.boots, 20.0),
        ("Main menu", gta.menu, 30.0),
        ("In the world", gta.world, 40.0),
        ("Playable", gta.playable, 50.0),
    ] {
        let v = value.clamp(0.0, 1.0);
        if v >= 1.0 {
            score = tick;
            prev = tick;
            reached = label;
            continue;
        }
        if v > 0.0 {
            score = score.max(prev + v * (tick - prev));
        }
        break;
    }
    if reached == "Playable" {
        let story = gta.story.clamp(0.0, 1.0);
        let render = gta.render.clamp(0.0, 1.0);
        let perf = (gta.fps / 30.0).clamp(0.0, 1.0);
        let stability = gta.stability.clamp(0.0, 1.0);
        let quality = 0.35 * story + 0.25 * render + 0.20 * perf + 0.20 * stability;
        score = 50.0 + quality * 50.0;
        if quality >= 1.0 {
            reached = "Complete";
        }
    }
    if let Some(manual) = e.manual_score.filter(|v| v.is_finite()) {
        score = manual.clamp(0.0, 100.0);
    }
    ((score * 10.0).round() / 10.0, reached.to_string())
}

/// The furthest milestone the scoring model reached, using the site's labels.
pub fn stage_of(e: &PwEffort) -> String {
    score_effort(e).1
}

/// Milestone rows for the detail view: `(label, 0..1)`.
pub fn milestones(g: &PwGta) -> [(&'static str, f64); 9] {
    [
        ("Exe runs", g.loads),
        ("First frame", g.boots),
        ("Main menu", g.menu),
        ("In the world", g.world),
        ("Playable", g.playable),
        ("Story", g.story),
        ("Rendering", g.render),
        ("Stability", g.stability),
        ("FPS ÷ 30", (g.fps / 30.0).clamp(0.0, 1.0)),
    ]
}

pub fn fetch() -> Result<Feed, String> {
    let response = ureq::get(PORTWATCH_URL)
        .header("User-Agent", "llauncher")
        .call()
        .map_err(|e| format!("PortWatch: {e}"))?;
    let text = response
        .into_body()
        .read_to_string()
        .map_err(|e| format!("PortWatch: {e}"))?;
    let tracker: Tracker = serde_json::from_str(&text).map_err(|e| format!("PortWatch data: {e}"))?;
    // The Lab is optional: the tracker still works when community.json is down.
    let lab = ureq::get(COMMUNITY_URL)
        .header("User-Agent", "llauncher")
        .call()
        .ok()
        .and_then(|r| r.into_body().read_to_string().ok())
        .and_then(|t| serde_json::from_str::<Community>(&t).ok())
        .unwrap_or_default();
    Ok(build_feed(tracker, lab))
}

fn build_feed(tracker: Tracker, lab: Community) -> Feed {
    let mut entries: Vec<CatalogEntry> = tracker
        .efforts
        .into_iter()
        .map(|e| {
            let (score, stage) = score_effort(&e);
            let stats = e.stats.clone().unwrap_or_default();
            let (available, reason) = if e.repo.as_deref().unwrap_or("").is_empty() {
                (false, "no public repository".to_string())
            } else if let Some(n) = &e.nuked {
                let note = n.get("note").and_then(|v| v.as_str()).unwrap_or("taken down");
                (false, note.split(". ").next().unwrap_or(note).to_string())
            } else if stats.missing {
                (
                    false,
                    format!("repository unavailable (HTTP {})", stats.missing_status.unwrap_or(404)),
                )
            } else {
                (true, String::new())
            };
            let best = lab.best_for(&e);
            CatalogEntry { rank: 0, effort: e, score, progress: score, available, reason, stage, lab: best }
        })
        .collect();
    // The real ranking: PortWatch's score first, more stars on a tie. Availability
    // is a status badge, never a reason to push a 90% project below a 0% one.
    entries.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                let sa = a.effort.stats.as_ref().map(|s| s.stars).unwrap_or(0);
                let sb = b.effort.stats.as_ref().map(|s| s.stars).unwrap_or(0);
                sb.cmp(&sa)
            })
            .then_with(|| a.effort.name.to_lowercase().cmp(&b.effort.name.to_lowercase()))
    });
    for (i, e) in entries.iter_mut().enumerate() {
        e.rank = i + 1;
    }
    Feed {
        fetched_at: util::now_secs(),
        updated: tracker.updated.unwrap_or_default(),
        site: tracker.site.map(|s| s.title).unwrap_or_else(|| "PortWatch VI".into()),
        exe: tracker.exe,
        news: tracker.news,
        headlines: tracker.headlines,
        dmca: tracker.dmca,
        nuked_builds: tracker.nuked_builds,
        tools: tracker.tools,
        candidates: tracker.candidates,
        flagged: tracker.flagged,
        history: tracker.history,
        entries,
        lab,
    }
}

// ---------------------------------------------------------------------------
// Cache
// ---------------------------------------------------------------------------

pub fn cache_path(config_dir: &Path) -> PathBuf {
    config_dir.join("portwatch.json")
}

pub fn load_cache(config_dir: &Path) -> Option<Feed> {
    let text = util::read_text(&cache_path(config_dir))?;
    serde_json::from_str(&text).ok()
}

pub fn save_cache(config_dir: &Path, feed: &Feed) {
    if let Ok(text) = serde_json::to_string(feed) {
        let _ = util::write_text(&cache_path(config_dir), &text);
    }
}

/// A short local date/time for a unix timestamp, e.g. `2026-12-11 01:23`.
pub fn clock_text(secs: u64) -> String {
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (y, m, d) = civil(days as i64);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rem / 3600, (rem % 3600) / 60)
}

fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoring_matches_the_site_model() {
        let mut effort = PwEffort {
            gta: Some(PwGta {
                loads: 1.0,
                boots: 1.0,
                menu: 1.0,
                world: 1.0,
                playable: 1.0,
                story: 1.0,
                render: 1.0,
                fps: 30.0,
                stability: 1.0,
            }),
            ..Default::default()
        };
        assert_eq!(score_effort(&effort), (100.0, "Complete".into()));
        effort.gta.as_mut().unwrap().story = 0.0;
        let (score, stage) = score_effort(&effort);
        assert_eq!(stage, "Playable");
        assert!((score - 82.5).abs() < 0.11, "score was {score}");
    }

    #[test]
    fn stage_follows_the_ladder_labels() {
        let effort = PwEffort {
            gta: Some(PwGta { loads: 1.0, boots: 1.0, menu: 1.0, world: 1.0, ..Default::default() }),
            ..Default::default()
        };
        assert_eq!(stage_of(&effort), "In the world");
        assert_eq!(stage_of(&PwEffort::default()), "Groundwork");
    }

    #[test]
    fn manual_score_wins() {
        let effort = PwEffort { manual_score: Some(42.5), ..Default::default() };
        assert_eq!(score_effort(&effort).0, 42.5);
    }

    #[test]
    fn support_lists_platforms_and_vendors() {
        let mut by_os = HashMap::new();
        by_os.insert("Linux".to_string(), LabVendor::default());
        by_os.insert("Windows".to_string(), LabVendor::default());
        let mut by_vendor = HashMap::new();
        by_vendor.insert("AMD".to_string(), LabVendor::default());
        by_vendor.insert("NVIDIA".to_string(), LabVendor::default());
        let lab = LabBuild { by_os, by_vendor, ..Default::default() };
        assert_eq!(lab.platforms(), vec!["Windows", "Linux"]);
        assert_eq!(lab.vendors(), vec!["NVIDIA", "AMD"]);
        let effort = PwEffort { gpu: Some(vec!["AMD".into(), "Intel".into()]), ..Default::default() };
        let (platforms, vendors) = effort.support(Some(&lab));
        assert_eq!(platforms, vec!["Windows", "Linux"]);
        assert_eq!(vendors, vec!["NVIDIA", "AMD", "Intel"]);
    }
}
