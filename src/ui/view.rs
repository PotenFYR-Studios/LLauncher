//! Turns `App` into what the Slint pages show.

use std::time::Instant;

use slint::{ComponentHandle, ModelRc, SharedString};

use super::*;
use crate::app::{options::OptView, App, PAGES};
use crate::core::{
    builds, cleanup, components, help, icon, launch, learn, library::{InstallKind, Layout, Origin}, platform::Os, portwatch, presets,
    procs, saves, smart, state, theme, util,
};

// Tones, as in theme.slint.
const MUTED: i32 = 0;
const GOOD: i32 = 1;
const WARN: i32 = 2;
const BAD: i32 = 3;
const ACCENT: i32 = 4;
const CYAN: i32 = 5;
const VIOLET: i32 = 6;
const ORANGE: i32 = 7;
const TEXT: i32 = 8;

fn s(text: impl AsRef<str>) -> SharedString {
    text.as_ref().into()
}
fn chip(text: impl AsRef<str>, tone: i32) -> Chip {
    Chip { text: s(text), tone }
}
fn stat(label: &str, value: impl AsRef<str>, tone: i32, note: impl AsRef<str>) -> Stat {
    Stat { label: s(label), value: s(value), tone, note: s(note) }
}
fn kv(key: impl AsRef<str>, value: impl AsRef<str>, mono: bool) -> KV {
    KV { key: s(key), value: s(value), mono, note: SharedString::new(), tone: 0, hint: SharedString::new() }
}
/// An info row with a coloured tag after its value.
fn kv_note(key: impl AsRef<str>, value: impl AsRef<str>, mono: bool, note: impl AsRef<str>, tone: i32) -> KV {
    KV { note: s(note), tone, ..kv(key, value, mono) }
}
fn action(label: &str, ic: &str, act: &str, arg: impl AsRef<str>, kind: i32, enabled: bool) -> Action {
    Action { label: s(label), icon: s(ic), action: s(act), arg: s(arg), kind, enabled }
}
fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    format!("{}…", text.chars().take(max).collect::<String>().trim_end())
}
fn path_text(p: &std::path::Path) -> String {
    procs::home_relative(p)
}

fn color(v: u32) -> slint::Color {
    slint::Color::from_rgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Write the active palette and the motion settings into the Slint theme.
pub fn apply_look(window: &MainWindow, prefs: &state::Prefs) {
    let p = crate::core::theme::find(&prefs.theme);
    let t = window.global::<Theme>();
    t.set_bg(color(p.bg));
    t.set_sidebar(color(p.sidebar));
    t.set_surface(color(p.surface));
    t.set_surface_2(color(p.surface_2));
    t.set_surface_3(color(p.surface_3));
    t.set_hover(color(p.hover));
    t.set_line(color(p.line));
    t.set_line_strong(color(p.line_strong));
    t.set_text(color(p.text));
    t.set_text_dim(color(p.text_dim));
    t.set_muted(color(p.muted));
    t.set_faint(color(p.faint));
    t.set_accent(color(p.accent));
    t.set_cyan(color(p.cyan));
    t.set_violet(color(p.violet));
    t.set_orange(color(p.orange));
    t.set_good(color(p.good));
    t.set_warn(color(p.warn));
    t.set_bad(color(p.bad));
    t.set_well(color(p.well));
    t.set_on_accent(color(p.on_accent));
    t.set_animate(prefs.animations);
    t.set_effects(prefs.effects.clamp(0.0, 1.5));
}

/// Push everything that changed to the window.
pub fn sync(window: &MainWindow, b: &mut Bridge) {
    chrome(window, b);
    let here = format!("{}/{}", b.app.page, b.app.sub);
    // Pages refresh every 2 s while something changes, every 5 s when idle.
    let every = if b.app.lively() { 2.0 } else { 5.0 };
    let stale = b.built_at.map(|t| t.elapsed().as_secs_f32() > every).unwrap_or(true);
    if b.dirty || stale || here != b.built_where {
        if here != b.built_where {
            // Fade the new page in (src/ui/mod.rs ramps it back to 1).
            b.enter = 0.0;
            window.global::<Ui>().set_enter(0.0);
        }
        b.dirty = false;
        b.built_at = Some(Instant::now());
        b.built_where = here;
        page(window, b);
    }
}

// ----------------------------------------------------------------------
// Chrome: navigation, top bar, status bar, log, toast, dialogs
// ----------------------------------------------------------------------

fn chrome(window: &MainWindow, b: &mut Bridge) {
    // One string compare per tick; the palette is only written when it changed.
    let look = format!("{}|{}|{:.2}", b.app.st.prefs.theme, b.app.st.prefs.animations, b.app.st.prefs.effects);
    if b.look != look {
        apply_look(window, &b.app.st.prefs);
        b.look = look;
    }
    let ui = window.global::<Ui>();
    let app = &b.app;
    let lists = &mut b.lists;

    let update = app.update_offer();
    let failing = app.facts.checks.iter().filter(|c| !c.ok).count();
    let missing = app.missing_recommended().len();
    let nav_icon = |id: &str| match id {
        "play" => icon::PLAY_CIRCLE,
        "smart" => icon::SPARKLE,
        "perf" => icon::GAUGE,
        "toolkit" => icon::WRENCH,
        "video" => icon::MONITOR_PLAY,
        "library" => icon::BOOKS,
        "components" => icon::PUZZLE_PIECE,
        "saves" => icon::FLOPPY_DISK,
        "settings" => icon::GEAR_SIX,
        _ => icon::QUESTION,
    };
    let nav: Vec<NavEntry> = PAGES
        .iter()
        .map(|(id, label, _)| {
            let (badge, tone) = match *id {
                "play" if failing > 0 => (failing.to_string(), WARN),
                "library" if update.is_some() => ("new".to_string(), ACCENT),
                "components" if missing > 0 && !app.comp_status.is_empty() => (missing.to_string(), CYAN),
                _ => (String::new(), MUTED),
            };
            let group = match *id {
                "play" | "smart" => "Launch",
                "video" | "components" | "perf" | "toolkit" => "Tune",
                "library" | "saves" => "Builds",
                _ => "System",
            };
            NavEntry { id: s(id), label: s(label), icon: s(nav_icon(id)), badge: s(badge), badge_tone: tone, enabled: true, group: s(group) }
        })
        .collect();
    ui.set_nav(lists.list("nav", nav));
    let themes: Vec<ThemeCard> = theme::PALETTES
        .iter()
        .map(|p| ThemeCard {
            id: s(p.id),
            label: s(p.label),
            note: s(p.note),
            swatch: color(p.accent),
            active: p.id == app.st.prefs.theme,
        })
        .collect();
    ui.set_themes(lists.list("themes", themes));
    ui.set_effects(app.st.prefs.effects.clamp(0.0, 1.5));
    ui.set_page(s(&app.page));
    ui.set_sub(s(&app.sub));
    let subs: Vec<SubTab> = PAGES
        .iter()
        .find(|(id, ..)| *id == app.page)
        .map(|(_, _, subs)| {
            subs.iter()
                .map(|(id, label)| SubTab { id: s(id), label: s(label), enabled: app.page_available(&app.page, id) })
                .collect()
        })
        .unwrap_or_default();
    ui.set_subtabs(lists.list("subtabs", subs));
    let (title, subtitle) = page_title(app);
    ui.set_page_title(s(title));
    ui.set_page_subtitle(s(subtitle));

    // Top bar
    let mut top = Vec::new();
    let build = app.facts.build.as_ref();
    let tag = build.map(|b| b.tag.clone()).filter(|t| !t.is_empty());
    match app.st.library.active_install().filter(|i| i.layout != Layout::Larp) {
        Some(i) => top.push(chip(&i.name, VIOLET)),
        None => top.push(chip(tag.clone().unwrap_or_else(|| "no build".into()), if tag.is_some() { CYAN } else { WARN })),
    }
    if let Some((t, ..)) = &update {
        top.push(chip(format!("update {t}"), ACCENT));
    }
    if let Some(g) = smart::render_gpu(&app.hw, &app.st.prefs.render_gpu) {
        top.push(chip(g.short, MUTED));
    }
    if let Some(a) = app.st.active_account() {
        top.push(chip(format!("account: {}", a.name), VIOLET));
    }
    ui.set_top_chips(lists.list("top", top));
    ui.set_version(s(format!("v{}", env!("CARGO_PKG_VERSION"))));
    ui.set_build_tag(s(tag.clone().unwrap_or_default()));
    let (vt, vtone) = match &app.exe_verify {
        Some(Ok(true)) => ("larp.exe verified", GOOD),
        Some(Ok(false)) => ("larp.exe modified", WARN),
        Some(Err(_)) => ("larp.exe unreadable", BAD),
        None if app.verify_rx.is_some() => ("verifying…", MUTED),
        None => ("", MUTED),
    };
    ui.set_verified_text(s(vt));
    ui.set_verified_tone(vtone);
    ui.set_build_line(s(match build {
        Some(b) => {
            let name = app.st.library.active.as_ref().and_then(|id| app.install_by_id(id)).map(|i| i.name).unwrap_or_else(|| "Larp".into());
            format!("{name} · {} · {}", b.kind.to_lowercase(), b.platform)
        }
        // With no build the root falls back to the launcher's own folder:
        // showing that path reads as if it were a build.
        None => match app.st.library.active_install() {
            Some(i) => i.name.clone(),
            None => "no build active".to_string(),
        },
    }));

    // Game
    let running = app.game.is_some();
    ui.set_game_running(running);
    ui.set_game_time(s(app.game.as_ref().map(|g| clock(g.elapsed().as_secs())).unwrap_or_default()));
    let exe_ok = app.st.game_exe().is_some();
    let can_play = !running && exe_ok;
    ui.set_can_play(can_play);
    ui.set_play_hint(s(if exe_ok { "" } else { "Choose the game executable on the Play page first." }));

    // Task / status
    let task = app.task.as_ref();
    let active = task.map(|t| !t.done).unwrap_or(false);
    let done = task.map(|t| t.done).unwrap_or(false);
    ui.set_task_active(active);
    ui.set_task_done(done);
    ui.set_busy(active);
    ui.set_task_progress(task.map(|t| t.progress).unwrap_or(0.0));
    ui.set_task_stage(s(task.map(|t| if t.stage.is_empty() { format!("{:.0}%", t.progress * 100.0) } else { t.stage.clone() }).unwrap_or_default()));
    let ok = task.and_then(|t| t.result.as_ref()).map(|r| r.is_ok()).unwrap_or(true);
    ui.set_task_summary(s(task.and_then(|t| t.summary()).map(|x| format!("{}: {x}", task.map(|t| t.title.as_str()).unwrap_or(""))).unwrap_or_default()));
    ui.set_task_summary_tone(if ok { GOOD } else { BAD });
    let (status, tone) = if let Some(t) = task.filter(|t| !t.done) {
        (format!("{} · {:.0}%", t.title, t.progress * 100.0), CYAN)
    } else if let Some(g) = &app.game {
        (format!("Game running · {}", clock(g.elapsed().as_secs())), GOOD)
    } else if failing > 0 {
        (format!("{failing} pre-flight check(s) need attention"), WARN)
    } else {
        ("Ready".to_string(), GOOD)
    };
    ui.set_status_text(s(status));
    ui.set_status_tone(tone);

    // Log drawer
    ui.set_show_log(app.st.prefs.show_log);
    ui.set_log_query(s(&app.log_query));
    let lines = app.current_log();
    let title = match task {
        Some(t) if !t.logs.is_empty() => t.title.clone(),
        _ if app.game.is_some() || !app.game_log.is_empty() => "Game output".to_string(),
        _ => "Log".to_string(),
    };
    ui.set_log_title(s(&title));
    let key = format!("{title}:{}:{}", app.log_query, lines.first().map(String::as_str).unwrap_or(""));
    if lines.len() != b.log_len || key != b.log_key {
        let q = app.log_query.trim().to_lowercase();
        let shown: Vec<&String> = if q.is_empty() { lines.iter().collect() } else { lines.iter().filter(|l| l.to_lowercase().contains(&q)).collect() };
        let start = shown.len().saturating_sub(400);
        let rows: Vec<LogLine> = shown[start..].iter().map(|l| LogLine { text: s(l), tone: line_tone(l) }).collect();
        ui.set_log(b.lists.list("log", rows));
        b.log_len = lines.len();
        b.log_key = key;
        if app.st.prefs.show_log {
            window.invoke_log_to_end();
        }
    }

    // Toast, dialogs
    match &app.toast {
        Some(t) => {
            ui.set_toast_text(s(&t.text));
            ui.set_toast_tone(t.tone);
            ui.set_toast_visible(true);
        }
        None => ui.set_toast_visible(false),
    }
    match &app.confirm {
        Some(c) => {
            ui.set_confirm_title(s(&c.title));
            ui.set_confirm_message(s(&c.message));
            ui.set_confirm_yes(s(&c.yes));
            ui.set_confirm_danger(c.action.danger());
            ui.set_confirm_visible(true);
        }
        None => ui.set_confirm_visible(false),
    }
    match &app.error {
        Some((t, m)) => {
            ui.set_error_title(s(t));
            ui.set_error_message(s(m));
            ui.set_error_visible(true);
        }
        None => ui.set_error_visible(false),
    }

    let available = app.page_available(&app.page, &app.sub);
    ui.set_unavailable(!available);
    ui.set_unavailable_text(s(if available {
        String::new()
    } else if app.st.library.active_install().is_none() {
        "No build is active, so there are no options to show. Pick or install one in Library → Builds.".to_string()
    } else if app.page == "video" && app.sub == "build" {
        format!("{} has no option file the launcher can read.", app.caps.name)
    } else {
        format!("{} is not a Larp build, so these options do not apply to it.", app.caps.name)
    }));
    ui.set_unavailable_has_schema(app.caps.schema.is_some());
    let n = app.st.prefs.overrides.len();
    ui.set_profile_text(s(if n == 0 {
        "Changes you make here are kept by LLauncher and passed to the game at launch. Your linux.env and settings.ini stay untouched; options that cannot be passed at launch say “writes settings.ini”.".to_string()
    } else {
        format!(
            "{n} value(s) from LLauncher are passed at launch and win over linux.env and settings.ini. Your files are untouched{}.",
            if app.st.prefs.write_config { ", except that “write changes into my files” is on" } else { "" }
        )
    }));
    ui.set_write_config(app.st.prefs.write_config);
    ui.set_is_linux(app.st.os == Os::Linux);
    ui.set_is_larp(app.is_larp());
    ui.set_gamepad_status(s(crate::core::gamepad::status_text()));
    ui.set_custom_var(s(&app.custom_var));
    ui.set_custom_var_value(s(&app.custom_value));
}

fn page_title(app: &App) -> (&'static str, &'static str) {
    match (app.page.as_str(), app.sub.as_str()) {
        ("play", _) => ("Play", "Pre-flight, profile and launch."),
        ("smart", _) => ("Smart Tune", "Settings planned for this PC's render GPU and display."),
        ("perf", _) => ("Performance", "What every build and setting actually did on this PC."),
        ("toolkit", "doctor") => ("Compatibility doctor", "Diagnose failures, check dependencies and try a fallback Proton."),
        ("toolkit", "health") => ("Health & space", "Find broken builds, measure them and hard-link duplicate files."),
        ("toolkit", "studio") => ("Mods & bundle", "Install mods/patch overlays, move settings between builds and export a setup bundle."),
        ("toolkit", "sync") => ("Sync & sources", "Sync save snapshots with a folder and manage source subscriptions."),
        ("toolkit", _) => ("Benchmark & reports", "Pick the fastest measured build and save a compatibility report."),
        ("video", "frames") => ("Frames & upscaling", "What renders, how it is upscaled and how many frames are generated."),
        ("video", "display") => ("Display & look", "Output size, window mode, HDR and the look of the picture."),
        ("video", "all") => ("All options", "Every option in settings.ini, with where its value comes from."),
        ("video", "build") => ("Build options", "The active build's own option file."),
        ("library", "builds") => ("Builds", "Every build you have, where they come from, and which one plays."),
        ("library", "updates") => ("Updates", "New releases of the active Larp build, rollbacks and downloads."),
        ("library", "portwatch") => ("PortWatch", "Who is porting GTA VI to PC and how far each project got."),
        ("components", _) => ("Components", "Upscalers and frame generators the layer can use."),
        ("saves", _) => ("Saves", "One save vault for every build, with backups."),
        ("settings", "launcher") => ("Launcher", "How LLauncher behaves and what it passes at launch."),
        ("settings", "accounts") => ("Accounts", "Separate data folders for different players."),
        ("settings", "storage") => ("Storage", "Caches and what they hold."),
        ("settings", "tools") => ("Tools", "Shaders, setup and diagnostics."),
        ("help", _) => ("Help", "Answers and the option reference."),
        _ => ("LLauncher", ""),
    }
}

fn clock(secs: u64) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
}

fn line_tone(line: &str) -> i32 {
    let l = line.to_lowercase();
    if l.contains("error") || l.contains("fatal") || l.contains("panic") || l.starts_with('✖') || l.contains("failed") {
        BAD
    } else if l.contains("warn") {
        WARN
    } else if l.starts_with('✔') || l.contains("verified") || l.contains("finished") {
        GOOD
    } else if l.starts_with("larp:") || l.starts_with("==") {
        CYAN
    } else {
        TEXT
    }
}

// ----------------------------------------------------------------------
// Options
// ----------------------------------------------------------------------

/// The first sentence or so of a settings.ini description: rows stay short,
/// Help → Option reference has the full text.
fn short_desc(desc: &str) -> String {
    const MAX: usize = 120;
    let mut out = String::new();
    for sentence in desc.split_inclusive(". ") {
        if !out.is_empty() && out.len() + sentence.len() > MAX {
            break;
        }
        out.push_str(sentence);
    }
    let out = out.trim().to_string();
    if out.chars().count() <= MAX {
        return out;
    }
    let cut: String = out.chars().take(MAX).collect();
    match cut.rfind(' ') {
        Some(i) => format!("{}…", &cut[..i]),
        None => format!("{cut}…"),
    }
}

fn opt(lists: &mut Lists, v: OptView) -> Opt {
    let index = v.values.iter().position(|x| *x == v.value).map(|i| i as i32).unwrap_or(-1);
    Opt {
        values: lists.strings(&format!("vals:{}:{}", v.id, v.values.join("|")), &v.values),
        key: s(&v.id),
        label: s(&v.label),
        desc: s(short_desc(&v.desc)),
        index,
        value: s(&v.value),
        source: s(&v.source),
        source_tone: v.source_tone,
        restart: v.restart,
        enabled: v.enabled,
        reason: s(&v.reason),
        kind: v.kind,
        resettable: v.resettable,
        changed: v.changed,
        conflict: s(&v.conflict),
        fix: s(&v.fix_value),
    }
}

fn opts(app: &App, lists: &mut Lists, ids: &[&str]) -> Vec<Opt> {
    let mut seen = std::collections::HashSet::new();
    ids.iter()
        .filter_map(|id| app.opt_view(id))
        .filter(|v| seen.insert(v.id.clone()))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|v| opt(lists, v))
        .collect()
}

fn group(app: &App, lists: &mut Lists, title: &str, note: &str, ids: &[&str]) -> Option<OptGroup> {
    let items = opts(app, lists, ids);
    if items.is_empty() {
        return None;
    }
    Some(OptGroup { title: s(title), note: s(note), options: lists.list(&format!("group:{title}"), items) })
}

/// Every option the active build puts in its own settings.ini, grouped by the
/// file's own sections. This is what makes Frames/Display work for any layer
/// (VODKA, forks, new builds) instead of only the Larp option names.
fn catalog_groups(app: &App, lists: &mut Lists, extra_env: bool) -> Vec<OptGroup> {
    let mut groups = Vec::new();
    for (section, label) in app.catalog.sections() {
        let ids: Vec<String> = app
            .catalog
            .options
            .iter()
            .filter(|o| o.section == section)
            .map(|o| format!("ini:{}", o.key))
            .collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        groups.extend(group(app, lists, &label, "From the active build's settings.ini.", &refs));
    }
    if extra_env {
        groups.extend(group(
            app,
            lists,
            "Input & controller",
            "Passed at launch (and written to bindings.ini where the build reads it).",
            &["env:LARP_PROMPTS", "env:LARP_HIDE_PAD_CURSOR", "env:LARP_MNK"],
        ));
    }
    groups
}

// ----------------------------------------------------------------------
// Pages
// ----------------------------------------------------------------------

fn page(window: &MainWindow, b: &mut Bridge) {
    let ui = window.global::<Ui>();
    let page = b.app.page.clone();
    match page.as_str() {
        "play" => play(&ui, b),
        "smart" => smart_page(&ui, b),
        "perf" => perf_page(&ui, b),
        "video" => video(&ui, b),
        "library" => match b.app.sub.as_str() {
            "updates" => updates(&ui, b),
            "portwatch" => portwatch_page(&ui, b),
            _ => library(&ui, b),
        },
        "components" => components_page(&ui, b),
        "toolkit" => toolkit_page(&ui, b),
        "saves" => saves_page(&ui, b),
        "settings" => settings(&ui, b),
        _ => help_page(&ui, b),
    }
}

fn resolved(app: &App, var: &str) -> (String, &'static str) {
    let key = app.ini_key_for(var);
    let r = crate::core::profile::resolve(&app.st.prefs.overrides, &app.env, &app.catalog, var, key.as_deref());
    (r.value.unwrap_or_else(|| "default".into()), r.source.label())
}

fn play(ui: &Ui, b: &mut Bridge) {
    let app = &mut b.app;
    let lists = &mut b.lists;
    let output = app.effective_ini("resolution").unwrap_or_else(|| "2560x1440".into());
    let (up, up_src) = resolved(app, "LARP_UPSCALER");
    let (scale, _) = resolved(app, "LARP_UPSCALER_SCALE");
    let (fg, fg_src) = resolved(app, "LARP_FRAME_GENERATION");
    let (generator, _) = resolved(app, "LARP_FRAME_GENERATOR");
    let (cap, cap_src) = resolved(app, "LARP_FRAME_RATE");
    let mode = app.effective("LARP_DISPLAY_MODE").unwrap_or_else(|| "borderless".into());
    let shadows = app.shadowed_ini();
    let shadow_text = if shadows.is_empty() {
        String::new()
    } else {
        let list: Vec<String> = shadows.iter().map(|sh| format!("{} ({} → {})", sh.label, sh.ini_value, sh.env_value)).collect();
        format!(
            "linux.env overrides {} value(s) you set in settings.ini: {}. The game uses the linux.env values. \"Use my settings.ini values\" passes yours at launch instead; no file is edited.",
            shadows.len(),
            list.join(", ")
        )
    };
    ui.set_ini_shadow_text(s(shadow_text));
    let fg_text = if fg == "off" || fg == "default" { fg.clone() } else { format!("{fg} {generator}") };
    let up_text = if up == "off" || up == "default" { up.clone() } else { format!("{up} {scale}") };
    ui.set_hero_line(s(format!("{output} · {mode} · {}", app.hw.primary_gpu().map(|g| g.short_name()).unwrap_or_default())));
    ui.set_hero_stats(lists.list(
        "hero",
        vec![
            stat("Upscaler", up_text, TEXT, format!("from {up_src}")),
            stat("Frame generation", fg_text, TEXT, format!("from {fg_src}")),
            stat("Frame cap", if cap == "default" { cap.clone() } else { format!("{cap} fps") }, TEXT, format!("from {cap_src}")),
            stat("Output", output, TEXT, "settings.ini"),
        ],
    ));

    // Insights: the most useful things to look at next.
    let mut insights = Vec::new();
    let failing = app.facts.checks.iter().filter(|c| !c.ok).count();
    if failing > 0 {
        insights.push(Insight { text: s(format!("{failing} pre-flight check(s) failing")), icon: s(icon::WARNING), tone: WARN, page: s("play"), sub: s("") });
    }
    if let Some((tag, ..)) = app.update_offer() {
        insights.push(Insight { text: s(format!("{tag} is available")), icon: s(icon::ARROW_CIRCLE_UP), tone: ACCENT, page: s("library"), sub: s("updates") });
    }
    let missing = app.missing_recommended();
    if !missing.is_empty() && !app.comp_status.is_empty() {
        insights.push(Insight { text: s(format!("{} recommended component(s) missing", missing.len())), icon: s(icon::PUZZLE_PIECE), tone: CYAN, page: s("components"), sub: s("") });
    }
    let shadowed: Vec<String> = app
        .st
        .prefs
        .overrides
        .keys()
        .filter(|k| app.env.get(k).is_some())
        .cloned()
        .collect();
    if !shadowed.is_empty() {
        insights.push(Insight {
            text: s(format!("Launcher overrides linux.env for {}", shadowed.len())),
            icon: s(icon::SLIDERS_HORIZONTAL),
            tone: VIOLET,
            page: s("settings"),
            sub: s("launcher"),
        });
    }
    let budget = presets::budget(&app.catalog, &app.hw, |k| app.effective(k));
    if budget.verdict != presets::Verdict::Good {
        insights.push(Insight { text: s("Frame generation near the card's limit"), icon: s(icon::GAUGE), tone: WARN, page: s("video"), sub: s("frames") });
    }
    if !app.external_games.is_empty() {
        insights.push(Insight {
            text: s("A game is running outside the launcher"),
            icon: s(icon::WARNING),
            tone: WARN,
            page: s("library"),
            sub: s("builds"),
        });
    }
    let lib_updates = app.st.library.installs.iter().filter(|i| app.library_update(i).is_some()).count();
    if lib_updates > 0 {
        insights.push(Insight {
            text: s(format!("{lib_updates} build update(s) available")),
            icon: s(icon::ARROW_CIRCLE_UP),
            tone: ACCENT,
            page: s("library"),
            sub: s("builds"),
        });
    }
    if app.save_info.locations.iter().any(|l| l.exists) && !app.save_info.locations.iter().any(|l| l.linked) && app.save_info.locations.len() > 1 {
        insights.push(Insight { text: s("Saves are not shared between builds"), icon: s(icon::FLOPPY_DISK), tone: MUTED, page: s("saves"), sub: s("") });
    }
    insights.truncate(4);
    ui.set_insights(lists.list("insights", insights));

    let active_preset = presets::PRESETS.iter().find(|p| {
        app.effective("LARP_UPSCALER").as_deref() == Some(p.upscaler)
            && app.effective("LARP_UPSCALER_SCALE").as_deref() == Some(p.scale)
            && app.effective("LARP_FRAME_GENERATION").as_deref() == Some(p.generation)
            && (p.generation == "off" || app.effective("LARP_FRAME_GENERATOR").as_deref() == Some(p.generator))
            && app.effective_ini("resolution").as_deref().unwrap_or("2560x1440") == p.output
    });
    let ps: Vec<Preset> = presets::PRESETS
        .iter()
        .map(|p| Preset {
            id: s(p.id),
            name: s(p.name),
            tagline: s(p.tagline),
            summary: s(presets::preset_summary(p)),
            active: active_preset.map(|a| a.id == p.id).unwrap_or(false),
        })
        .collect();
    ui.set_presets(lists.list("presets", ps));
    let generic_dynamic = !app.is_larp() && !app.catalog.options.is_empty();
    let quick: Vec<Opt> = if generic_dynamic {
        let priority = ["upscaler", "upscaler_mode", "frame_generation", "frame_generator", "display_mode", "hdr", "resolution"];
        let mut ids: Vec<String> = priority.iter().filter(|k| app.catalog.get(k).is_some()).map(|k| format!("ini:{k}")).collect();
        if ids.is_empty() {
            ids = app.catalog.options.iter().take(7).map(|o| format!("ini:{}", o.key)).collect();
        }
        ids.push("env:LARP_PROMPTS".into());
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        opts(app, lists, &refs)
    } else {
        opts(
            app,
            lists,
            &["ini:upscaler", "ini:upscaler_mode", "ini:frame_generation", "ini:frame_generator", "env:LARP_FRAME_RATE", "env:LARP_DISPLAY_MODE", "env:LARP_PROMPTS"],
        )
    };
    ui.set_quick_opts(lists.list("quick", quick));

    ui.set_game_exe(s(&app.st.prefs.game_exe));
    let mut info = vec![kv("Build", path_text(&app.st.root), true)];
    if let Some(b) = &app.facts.build {
        info.push(kv("Version", format!("{} ({}, {})", b.tag, b.kind, b.channel), false));
    }
    info.push(kv("Data", path_text(&app.st.data_dir()), true));
    if let Some(i) = app.st.library.active_install() {
        info.push(kv("Library", format!("{} · {}", i.name, i.layout.label()), false));
    }
    ui.set_game_info(lists.list("game-info", info));
    let checks: Vec<Check> = app
        .facts
        .checks
        .iter()
        .map(|c: &launch::Check| Check { label: s(&c.label), ok: c.ok, detail: s(&c.detail), hint: s(&c.hint) })
        .collect();
    ui.set_checks_failing(checks.iter().filter(|c| !c.ok).count() as i32);
    ui.set_checks(lists.list("checks", checks));
    let consoles = ["auto", "series-x", "series-s"].map(String::from);
    ui.set_consoles(lists.strings("consoles", &consoles));
    ui.set_console_index(consoles.iter().position(|c| *c == app.st.prefs.console).unwrap_or(0) as i32);
    ui.set_stream_budget(s(&app.st.prefs.stream_budget));
    ui.set_card_budget(s(&app.st.prefs.card_budget));
    ui.set_last_command(s(app.last_launch.clone().unwrap_or_default()));
    ui.set_resolved_env(s(app.resolved_env.clone().unwrap_or_default()));
}

fn smart_page(ui: &Ui, b: &mut Bridge) {
    let app = &b.app;
    let lists = &mut b.lists;
    let plan = app.smart_plan();
    let display = app.hw.primary_display();
    ui.set_pc_stats(lists.list(
        "pc",
        vec![
            stat("CPU", app.hw.cpu.split('@').next().unwrap_or("").trim(), TEXT, format!("{} threads", app.hw.threads)),
            stat("Memory", format!("{:.0} GB", app.hw.ram_gb), TEXT, ""),
            stat(
                "Display",
                display.map(|d| format!("{}x{}", d.width, d.height)).unwrap_or_else(|| "unknown".into()),
                TEXT,
                display.map(|d| format!("{:.0} Hz", d.refresh_hz)).unwrap_or_default(),
            ),
            stat("Vulkan", if app.hw.vulkan_ok { "ok" } else { "missing" }, if app.hw.vulkan_ok { GOOD } else { BAD }, ""),
        ],
    ));
    let render = plan.gpu.as_ref().map(|g| g.index);
    let profiles = smart::profiles(&app.hw);
    let top = profiles.iter().map(|g| g.score).fold(1.0f32, f32::max);
    let gpus: Vec<GpuRow> = profiles
        .iter()
        .map(|g| {
            let mut chips = vec![chip(g.arch_label(), MUTED), chip(format!("{} GB", g.vram_mb / 1024), MUTED)];
            if !g.discrete {
                chips.push(chip("integrated", MUTED));
            }
            GpuRow {
                name: s(&g.name),
                short: s(&g.short),
                chips: lists.list(&format!("gpu-chips:{}", g.index), chips),
                score: (g.score / top).clamp(0.0, 1.0),
                score_text: s(format!("{:.0}", g.score)),
                features: s(g.features().join(" · ")),
                render: Some(g.index) == render,
                pinned: !app.st.prefs.render_gpu.is_empty() && g.name.contains(&app.st.prefs.render_gpu),
            }
        })
        .collect();
    ui.set_multi_gpu(gpus.len() > 1);
    ui.set_gpus(lists.list("gpus", gpus));
    let goals: Vec<Goal> = smart::Goal::all()
        .iter()
        .map(|g| Goal {
            id: s(g.id()),
            label: s(g.label()),
            icon: s(match g.id() {
                "fidelity" => icon::DIAMOND,
                "smoothness" => icon::WAVE_SINE,
                "latency" => icon::LIGHTNING,
                _ => icon::SCALES,
            }),
            blurb: s(g.blurb()),
        })
        .collect();
    ui.set_goals(lists.list("goals", goals));
    ui.set_goal(s(app.smart_goal.id()));
    ui.set_goal_blurb(s(app.smart_goal.blurb()));
    ui.set_best_stats(lists.list(
        "best",
        vec![
            stat("Output", &plan.output, TEXT, format!("renders {}", plan.render)),
            stat("Upscaler", format!("{} {}", plan.upscaler, plan.scale), CYAN, ""),
            stat("Frames", format!("{} × {}", plan.cap, plan.multiplier), VIOLET, format!("{} {}", plan.generator, if plan.multiplier > 1 { "generator" } else { "" })),
            stat("Shown", format!("~{:.0} fps", plan.shown_fps), GOOD, match plan.base_range {
                Some((lo, hi)) => format!("base {lo:.0}-{hi:.0} fps (learned)"),
                None => format!("base ~{:.0} fps", plan.base_fps),
            }),
        ],
    ));
    let load = if plan.budget_mpx > 0.0 { plan.generated_mpx / plan.budget_mpx } else { 0.0 };
    ui.set_gen_load(load.clamp(0.0, 1.0) as f32);
    ui.set_gen_load_text(s(format!("{:.1} of {:.1} Mpx/s generator budget", plan.generated_mpx, plan.budget_mpx)));
    let used = if plan.refresh > 0.0 { plan.shown_fps / plan.refresh } else { 0.0 };
    ui.set_refresh_used(used.clamp(0.0, 1.0) as f32);
    ui.set_refresh_text(s(format!("{:.0} of {:.0} Hz", plan.shown_fps.min(plan.refresh.max(1.0)), plan.refresh)));
    ui.set_display_note(s(&plan.display));
    let mut notes: Vec<String> = plan.notes.clone();
    if let Some(hint) = &plan.bench_hint {
        notes.push(hint.clone());
    }
    ui.set_smart_notes(lists.strings("smart-notes", &notes));
    let mut last_group = "";
    let mut pending = 0;
    let recs: Vec<Rec> = plan
        .recs
        .iter()
        .map(|r| {
            let now = app.rec_current(r);
            let same = now == r.value;
            let supported = r.target == smart::Target::Setting || app.caps.supports(&r.key);
            if !same && supported {
                pending += 1;
            }
            let first = r.group != last_group;
            last_group = r.group;
            let mut reason = r.reason.clone();
            if app.rec_writes_file(r) {
                reason.push_str(" (writes settings.ini)");
            }
            Rec {
                key: s(&r.key),
                label: s(&r.label),
                reason: s(reason),
                group: s(r.group),
                first,
                now: s(now.unwrap_or_else(|| "default".into())),
                new: s(r.value.clone().unwrap_or_else(|| "default".into())),
                same,
                supported,
            }
        })
        .collect();
    ui.set_recs(lists.list("recs", recs));
    ui.set_recs_pending(pending);
    ui.set_smart_can_apply(pending > 0);
}

fn video(ui: &Ui, b: &mut Bridge) {
    let app = &b.app;
    let lists = &mut b.lists;
    let linux = app.st.os == Os::Linux;
    match app.sub.as_str() {
        "frames" => {
            let budget = presets::budget(&app.catalog, &app.hw, |k| app.effective(k));
            let (verdict, tone) = match budget.verdict {
                presets::Verdict::Good => ("Within budget", GOOD),
                presets::Verdict::Caution => ("Near the limit", WARN),
                presets::Verdict::TooHeavy => ("Too heavy", BAD),
            };
            ui.set_budget_verdict(s(verdict));
            ui.set_budget_tone(tone);
            ui.set_budget_text(s(format!(
                "{} → renders {} · {} · about {} base, {} shown",
                budget.output,
                budget.render,
                budget.generation,
                presets::fps_text(budget.estimated_base_fps),
                presets::fps_text(budget.estimated_shown_fps)
            )));
            ui.set_budget_fraction(presets::budget_bar(&budget));
            ui.set_budget_bar(s(format!("{:.1} / {:.1} Mpx generated per frame", budget.generated_pixels, budget.budget_million)));
            ui.set_budget_kv(lists.list(
                "budget-kv",
                vec![
                    kv("Output", format!("{} ({:.1} Mpx)", budget.output, budget.output_pixels / 1e6), false),
                    kv("Render size", format!("{} ({:.1} Mpx)", budget.render, budget.render_pixels / 1e6), false),
                    kv("Generation", format!("{} (×{:.0})", budget.generation, budget.multiplier), false),
                ],
            ));
            ui.set_budget_advice(s(&budget.advice));
            let mut groups = Vec::new();
            let generic_dynamic = !app.is_larp() && !app.catalog.options.is_empty();
            if generic_dynamic {
                groups.extend(catalog_groups(app, lists, true));
            } else {
                groups.extend(group(app, lists, "Upscaling", "What renders the picture and at what size.", &["ini:upscaler", "ini:upscaler_mode", "ini:upscaler_sharpening", "ini:texture_detail"]));
                let mut fg_ids = vec!["ini:frame_generation", "ini:frame_generator", "env:LARP_FRAME_RATE", "env:LARP_EVEN_PACING", "env:LARP_NO_TEARING"];
                if linux {
                    fg_ids.push("env:LARP_RADV_TRANSFER_QUEUE");
                }
                groups.extend(group(app, lists, "Frame generation", "Generated frames multiply the frame cap.", &fg_ids));
                groups.extend(group(app, lists, "Latency", "", &["ini:reflex", "env:LARP_REFLEX", "ini:antilag2", "env:LARP_ANTILAG2", "ini:sync_interval"]));
                groups.extend(group(app, lists, "Input", "", &["env:LARP_PROMPTS", "env:LARP_HIDE_PAD_CURSOR", "env:LARP_CONTROLS"]));
            }
            ui.set_opt_groups(lists.list("groups-frames", groups));
            let scalers: Vec<Chip> = app.st.scaler_status().into_iter().map(|(name, ok, _)| chip(name, if ok { GOOD } else { MUTED })).collect();
            ui.set_scalers(lists.list("scalers", scalers));
        }
        "display" => {
            let displays: Vec<KV> = app
                .hw
                .displays
                .iter()
                .map(|d| kv(&d.name, format!("{}x{} @ {:.0} Hz{}", d.width, d.height, d.refresh_hz, if d.primary { " · primary" } else { "" }), false))
                .collect();
            ui.set_displays(lists.list("displays", displays));
            let out = app.effective_ini("resolution").unwrap_or_default();
            let warn = match app.hw.primary_display() {
                Some(d) if !out.is_empty() && presets::resolution_dims(&out).0 > d.width as f64 => {
                    format!("The output ({out}) is larger than the primary display ({}x{}); it will be scaled down.", d.width, d.height)
                }
                _ => String::new(),
            };
            ui.set_display_warning(s(warn));
            let mut groups = Vec::new();
            let generic_dynamic = !app.is_larp() && !app.catalog.options.is_empty();
            if generic_dynamic {
                groups.extend(catalog_groups(app, lists, false));
            } else {
                groups.extend(group(
                    app,
                    lists,
                    "Screen",
                    "The output size can only be set in settings.ini (LARP_RESOLUTION can crash Series X builds), so changing it writes the file.",
                    &["ini:resolution", "env:LARP_DISPLAY_MODE", "ini:hud_placement", "ini:hud_scale", "ini:scaling_mode", "ini:taa", "ini:language"],
                ));
                groups.extend(group(app, lists, "HDR", "", &["ini:hdr", "ini:hdr_paper_white", "ini:hdr_peak_nits"]));
                groups.extend(group(
                    app,
                    lists,
                    "Look",
                    "",
                    &[
                        "ini:exposure",
                        "ini:gamma",
                        "ini:motion_blur",
                        "ini:motion_blur_limit",
                        "ini:motion_blur_scale",
                        "ini:vignette",
                        "ini:film_grain",
                        "ini:lens_flares",
                        "ini:weather_fix",
                        "ini:first_person",
                    ],
                ));
                groups.extend(group(app, lists, "Field of view", "", &["ini:fov_third_on_foot", "ini:fov_third_vehicle", "ini:fov_first_on_foot", "ini:fov_first_vehicle"]));
                groups.extend(group(app, lists, "Performance panel", "F9 cycles it in game.", &["env:LARP_PERF_OVERLAY", "env:LARP_PANEL_SCALE", "env:LARP_PANEL_OPACITY"]));
            }
            ui.set_opt_groups(lists.list("groups-display", groups));
        }
        "build" => {
            ui.set_has_schema(app.caps.schema.is_some());
            if let Some(schema) = &app.caps.schema {
                ui.set_schema_files(s(format!("{} → {}", path_text(&schema.source), path_text(&schema.values_path))));
                let values = crate::core::buildcfg::read_values(&schema.values_path);
                let q = app.build_query.trim().to_lowercase();
                let items: Vec<OptView> = schema
                    .items
                    .iter()
                    .filter(|i| q.is_empty() || i.key.to_lowercase().contains(&q) || i.label.to_lowercase().contains(&q) || i.desc.to_lowercase().contains(&q))
                    .map(|i| {
                        let set = values.get(&i.key).cloned();
                        let value = set.clone().unwrap_or_else(|| i.default.clone());
                        let mut vals = i.choices.clone();
                        if i.is_bool() && vals.is_empty() {
                            vals = vec!["false".into(), "true".into()];
                        }
                        if !vals.is_empty() && !vals.contains(&value) {
                            vals.insert(0, value.clone());
                        }
                        OptView {
                            id: format!("build:{}", i.key),
                            label: i.label.clone(),
                            desc: if i.group.is_empty() { i.desc.clone() } else { format!("{} · {}", i.group, i.desc) },
                            kind: if vals.is_empty() { 2 } else { 0 },
                            values: vals,
                            value,
                            source: if set.is_some() { "file".into() } else { "default".into() },
                            source_tone: if set.is_some() { CYAN } else { MUTED },
                            restart: true,
                            enabled: true,
                            reason: String::new(),
                            resettable: set.is_some(),
                            changed: set.is_some(),
                            conflict: String::new(),
                            fix_value: String::new(),
                        }
                    })
                    .collect();
                let rows: Vec<Opt> = items.into_iter().map(|v| opt(lists, v)).collect();
                ui.set_build_options(lists.list("build-opts", rows));
            }
        }
        _ => {
            ui.set_has_settings(!app.catalog.options.is_empty());
            ui.set_settings_path(s(app.st.settings_ini().map(|p| path_text(&p)).unwrap_or_else(|| "settings.ini not found".into())));
            let sections: Vec<SubTab> = app.catalog.sections().into_iter().map(|(id, label)| SubTab { id: s(id), label: s(label), enabled: true }).collect();
            ui.set_sections(lists.list("sections", sections));
            ui.set_section(s(&app.options_section));
            let q = app.options_query.trim().to_lowercase();
            let ids: Vec<String> = app
                .catalog
                .options
                .iter()
                .filter(|o| {
                    if q.is_empty() {
                        o.section == app.options_section
                    } else {
                        o.key.to_lowercase().contains(&q) || o.label.to_lowercase().contains(&q) || o.desc.to_lowercase().contains(&q)
                    }
                })
                .map(|o| format!("ini:{}", o.key))
                .collect();
            let views: Vec<OptView> = ids.iter().filter_map(|id| app.opt_view(id)).collect();
            let n = views.len();
            let rows: Vec<Opt> = views.into_iter().map(|v| opt(lists, v)).collect();
            ui.set_all_options(lists.list("all-opts", rows));
            ui.set_options_count(s(format!("{n} of {}", app.catalog.options.len())));
        }
    }
}

// ----------------------------------------------------------------------
// Performance: what the sessions actually measured
// ----------------------------------------------------------------------

/// A stable colour per build, so a bar and its legend chip always match.
fn build_tone(build: &str) -> i32 {
    const TONES: [i32; 5] = [ACCENT, CYAN, VIOLET, ORANGE, GOOD];
    let sum: usize = build.bytes().map(|b| b as usize).sum();
    TONES[sum % TONES.len()]
}

fn perf_page(ui: &Ui, b: &mut Bridge) {
    let app = &b.app;
    let lists = &mut b.lists;
    let now = util::now_secs();
    ui.set_bench_label(s(format!(
        "Benchmark the active build ({})",
        util::duration_text(app.st.prefs.bench_secs.clamp(30, 1800) as u64)
    )));
    let sessions = app.st.prefs.sessions.clone();
    let mut seen = std::collections::HashSet::new();
    let mut prow = Vec::new();
    for ses in sessions.iter().rev() {
        if !seen.insert(ses.build_id.clone()) {
            continue;
        }
        let all: Vec<&crate::core::perf::Session> = sessions.iter().filter(|x| x.build_id == ses.build_id).collect();
        let best = all.iter().map(|x| x.avg).fold(0.0f32, f32::max);
        prow.push(FileRow {
            name: s(format!("{} {}", ses.build_name, ses.version)),
            size: s(format!("{:.0} fps", ses.avg)),
            info: s(format!(
                "Last: {:.0} avg · {:.0} low · {:.0} max · {}. Best of {} session(s): {:.0} avg.",
                ses.avg, ses.low, ses.max, ses.settings, all.len(), best
            )),
            path: s(""),
            actions: lists.list(&format!("perf-b:{}", ses.build_id), vec![]),
        });
    }
    let srows: Vec<FileRow> = sessions
        .iter()
        .rev()
        .take(8)
        .map(|x| FileRow {
            name: s(format!(
                "{}{} · {} · {}",
                x.build_name,
                if x.bench { " · benchmark" } else { "" },
                util::age_text(now.saturating_sub(x.at)),
                util::duration_text(x.secs)
            )),
            size: s(format!("{:.0} / {:.0} fps", x.avg, x.low)),
            info: s(if x.exit == "ok" { x.settings.clone() } else { format!("{} · ended: {}", x.settings, x.exit) }),
            path: s(""),
            actions: lists.list(&format!("perf-s:{}", x.at), vec![]),
        })
        .collect();
    ui.set_perf_builds(lists.list("perf-builds", prow));
    ui.set_perf_sessions(lists.list("perf-sessions", srows));

    // ---- the whole history at a glance
    let played: u64 = sessions.iter().map(|x| x.secs).sum();
    let weighted: f32 = sessions.iter().map(|x| x.secs as f32).sum();
    let avg = if weighted > 0.0 {
        sessions.iter().map(|x| x.avg * x.secs as f32).sum::<f32>() / weighted
    } else {
        0.0
    };
    let low = sessions.iter().map(|x| x.low).fold(f32::MAX, f32::min);
    let best = sessions.iter().max_by(|a, b| a.avg.partial_cmp(&b.avg).unwrap_or(std::cmp::Ordering::Equal));
    let mut stats = vec![
        stat("Sessions", sessions.len().to_string(), TEXT, util::duration_text(played)),
        stat("Average", format!("{:.0} fps", avg), GOOD, "time-weighted"),
        stat("Slowest 5%", if sessions.is_empty() { "—".into() } else { format!("{low:.0} fps") }, WARN, "worst session"),
    ];
    if let Some(best) = best {
        stats.push(stat("Best build", best.build_name.clone(), ACCENT, format!("{:.0} fps", best.avg)));
    }
    ui.set_perf_stats(lists.list("perf-stats", stats));

    // Bars for the last 24 sessions, newest at the right, scaled to the best.
    let top = sessions.iter().map(|x| x.avg).fold(0.0f32, f32::max).max(1.0);
    let recent: Vec<&crate::core::perf::Session> = sessions.iter().rev().take(24).collect();
    let bars: Vec<PerfBar> = recent
        .iter()
        .rev()
        .map(|x| PerfBar {
            value: (x.avg / top).clamp(0.06, 1.0),
            tone: if x.bench { GOOD } else { build_tone(&x.build_id) },
            label: s(format!("{:.0}", x.avg)),
            bench: x.bench,
        })
        .collect();
    ui.set_perf_bars(lists.list("perf-bars", bars));

    let mut named: Vec<(String, i32)> = Vec::new();
    for x in &recent {
        if !named.iter().any(|(n, _)| *n == x.build_name) {
            named.push((x.build_name.clone(), build_tone(&x.build_id)));
        }
    }
    let mut legend: Vec<Chip> = named.into_iter().map(|(n, t)| chip(n, t)).collect();
    legend.push(chip("benchmark", GOOD));
    ui.set_perf_legend(lists.list("perf-legend", legend));
    ui.set_perf_caption(s(if sessions.is_empty() {
        "Play a build, or run a timed benchmark, and the frame rate of every session lands here.".to_string()
    } else {
        let n = recent.len();
        format!("The last {n} session(s), oldest first, as average fps against the best of them ({top:.0} fps). Benchmarks are solid; free play is faded.")
    }));
    ui.set_perf_empty(s(if sessions.is_empty() {
        "No sessions recorded yet. Play for a couple of minutes, or run a benchmark from the Library, and this page fills in."
    } else {
        ""
    }));

    // ---- what the learner has to work with
    let score = smart::render_gpu(&app.hw, &app.st.prefs.render_gpu).map(|g| g.score as f64).unwrap_or(100.0);
    let usable = learn::observations(&sessions, now).len();
    let mut model = vec![
        kv("Sessions used", format!("{usable} of {}", sessions.len()), false),
        kv(
            "Left out",
            format!("{} (capped, crashed, under 90 s or unreadable settings)", sessions.len().saturating_sub(usable)),
            false,
        ),
        kv("Recency", "30-day half-life; benchmarks count double", false),
    ];
    match learn::Learned::from_sessions(&sessions, score, now) {
        Some(l) => {
            // 1440p at FSR quality, no generation: the shape of a normal plan.
            let mpx = 2560.0 * 0.667 * 1440.0 * 0.667 / 1e6;
            let sd = l.model.uncertainty(mpx, 1);
            let p = l.model.predict(mpx, 1, app.st.library.active.as_deref());
            model.push(kv("Plans from", format!("{:.0} fps at 1440p quality (±{:.0}%)", p.fps, (sd.exp() - 1.0) * 100.0), false));
            model.push(kv("Builds known", l.model.offsets.len().to_string(), false));
        }
        None => model.push(kv("Plans from", "the GPU model table, until a session is recorded", false)),
    }
    ui.set_perf_model(lists.list("perf-model", model));
}

fn library(ui: &Ui, b: &mut Bridge) {
    b.app.prune_library();
    let app = &mut b.app;
    let lists = &mut b.lists;
    let busy = app.task_running();
    let active = app.st.library.active.clone();
    let installs = app.st.library.installs.clone();
    let mut rows = Vec::new();
    for i in &installs {
        let is_active = active.as_deref() == Some(i.id.as_str());
        let size = app.sizes.get(&i.path);
        let mut chips = vec![chip(i.layout.label(), if i.layout.runnable() { CYAN } else { MUTED }), chip(i.kind.label(), MUTED)];
        if !i.version.is_empty() {
            chips.insert(0, chip(&i.version, ORANGE));
        }
        if let Some(bytes) = size {
            chips.push(chip(util::human_bytes(bytes), MUTED));
        }
        if !i.path.exists() {
            chips.push(chip("folder missing", BAD));
        }
        let running = app.is_running(&i.id);
        let outside = app.external_games.iter().any(|(e, _)| *e == i.id);
        if outside {
            chips.insert(0, chip("running outside the launcher", WARN));
        } else if running {
            chips.insert(0, chip("running", GOOD));
        }
        if i.isolation != crate::core::library::Isolation::Shared {
            chips.push(chip(i.isolation.label(), CYAN));
        }
        let update = app.library_update(i);
        if let Some(tag) = &update {
            chips.insert(0, chip(format!("update {tag}"), ACCENT));
        }
        let newer_sibling = installs.iter().any(|o| o.source == i.source && !i.source.is_empty() && o.id != i.id && o.added > i.added);
        if newer_sibling {
            chips.push(chip("older version", MUTED));
        }
        if app.st.prefs.per_build_profiles && i.profile.is_some() {
            chips.push(chip("own profile", MUTED));
        }
        let git = if matches!(i.kind, InstallKind::Clone { .. }) {
            app.git_summaries
                .entry(i.path.clone())
                .or_insert_with(|| crate::core::library::git_summary(&i.path).unwrap_or_default())
                .clone()
        } else {
            String::new()
        };
        let mut actions = Vec::new();
        let side = app.side_games.iter().any(|g| g.id == i.id);
        if let Some(tag) = &update {
            actions.push(action(&format!("Update to {tag}"), icon::ARROW_CIRCLE_UP, "update-install", &i.id, 1, !busy));
        }
        if !is_active && i.layout.runnable() {
            let rollback = newer_sibling && active.as_ref().and_then(|a| installs.iter().find(|o| &o.id == a)).map(|o| o.source == i.source).unwrap_or(false);
            actions.push(action(if rollback { "Roll back to this" } else { "Use this build" }, if rollback { icon::ARROW_COUNTER_CLOCKWISE } else { icon::CHECK }, "activate-install", &i.id, 4, app.game.is_none() && !side));
            if side {
                actions.push(action("Stop", icon::STOP, "stop-side", &i.id, 3, true));
            } else {
                actions.push(action("Start alongside", icon::PLAY, "start-side", &i.id, 0, i.path.exists()));
            }
        }
        if !app.build_cache_items(&i.id).is_empty() {
            actions.push(action("Clear shaders", icon::BROOM, "clear-build-shaders", &i.id, 0, !running));
        }
        if outside {
            actions.insert(0, action("Stop it", icon::STOP, "stop-external", &i.id, 3, true));
        }
        if i.isolation == crate::core::library::Isolation::Separate {
            actions.push(action("Copy saves here", icon::COPY, "copy-saves-into", &i.id, 0, !running));
        }
        if matches!(i.kind, InstallKind::Clone { .. }) {
            actions.push(action("Pull updates", icon::GIT_BRANCH, "pull-clone", &i.id, 0, !busy));
            actions.push(action("Clean", icon::BROOM, "clean-clone", &i.id, 0, !busy));
        }
        if crate::app::ops::build_method(i).is_some() {
            actions.push(action("Build", icon::HAMMER, "build-install", &i.id, 0, !busy));
        }
        actions.push(action("Open", icon::FOLDER_OPEN, "open-path", i.path.display().to_string(), 0, true));
        actions.push(action("Launch settings", icon::SLIDERS, "expand-install", &i.id, 2, true));
        actions.push(action("Forget", icon::X, "forget-install", &i.id, 2, true));
        let deletable = i.path.starts_with(app.st.library_dir()) || i.kind == InstallKind::Local;
        actions.push(action("Delete", icon::TRASH, "delete-install", &i.id, 3, deletable && !busy && !running));
        if i.isolation == crate::core::library::Isolation::Separate {
            actions.push(action("Delete with its data…", icon::TRASH, "delete-install-data", &i.id, 3, deletable && !busy && !running));
        }
        rows.push(InstallRow {
            id: s(&i.id),
            name: s(&i.name),
            path: s(path_text(&i.path)),
            chips: lists.list(&format!("inst-chips:{}", i.id), chips),
            git: s(git),
            active: is_active,
            actions: lists.list(&format!("inst-act:{}", i.id), actions),
            expanded: app.expanded_install.as_deref() == Some(i.id.as_str()),
            command: s(&i.command),
            env: s(&i.env),
            storage: s(i.isolation.id()),
            storage_info: s({
                let (data, cache) = (
                    if i.layout == crate::library::Layout::Larp { app.st.build_data_dir(i) } else { app.st.generic_data_dir(i) },
                    app.st.build_cache_dir(i),
                );
                let what = match i.isolation {
                    crate::core::library::Isolation::Shared => "Uses the common Proton prefix, settings, saves and shader caches. Fine for one build at a time; switching builds rebuilds shaders.",
                    crate::core::library::Isolation::Caches => "Common prefix, settings and saves; its own translated shaders and pipelines, so switching back and forth keeps them warm.",
                    crate::core::library::Isolation::Separate => "Its own prefix, settings.ini, saves and caches. Can run at the same time as another build. Share saves on the Saves page to continue the same game.",
                };
                let found = crate::core::saves::saves_under(&data);
                let saves_mode = if found.is_empty() {
                    "Saves: none yet (created on the first start)".to_string()
                } else if found.iter().all(|p| crate::core::saves::is_link(p)) {
                    "Saves: the shared save vault (same game as every linked build)".to_string()
                } else if found.iter().any(|p| crate::core::saves::is_link(p)) {
                    "Saves: partly shared through the vault".to_string()
                } else if i.isolation == crate::core::library::Isolation::Separate {
                    "Saves: its own (not shared)".to_string()
                } else {
                    "Saves: the common folder, shared by every shared-storage build".to_string()
                };
                format!("{what}\n{saves_mode}\nData: {} · Cache: {}", path_text(&data), path_text(&cache))
            }),
            running,
            wrapper: s(&i.wrapper),
            proton: s(&i.proton),
            pre_launch: s(&i.pre_launch),
            post_launch: s(&i.post_launch),
        });
    }
    ui.set_installs(lists.list("installs", rows));

    let sources = app.st.library.sources.clone();
    let mut srows = Vec::new();
    for src in &sources {
        let open = app.selected_source.as_deref() == Some(src.id.as_str());
        let loading = app.source_rx.iter().any(|(id, _)| *id == src.id);
        let (releases, error) = match app.source_releases.get(&src.id) {
            Some(Ok(list)) if open => {
                let mut out = Vec::new();
                for r in list.iter().take(12) {
                    let key = format!("src:{}:{}", src.id, r.tag_name);
                    let ropen = app.open_releases.contains(&key);
                    let os_now = Os::detect();
                    let vendor = app.hw.vendor().to_string();
                    let best = r
                        .assets
                        .iter()
                        .filter(|a| a.is_package())
                        .max_by_key(|a| a.fit(os_now, &vendor))
                        .map(|a| a.name.clone());
                    let assets: Vec<AssetRow> = r
                        .assets
                        .iter()
                        .filter(|a| a.is_package())
                        .map(|a| {
                            let mut c = vec![chip(builds::describe_os(a.os()), if a.os() == builds::BuildOs::Linux { GOOD } else { MUTED })];
                            if a.flavor() != builds::Flavor::Generic {
                                c.push(chip(a.flavor_label(), CYAN));
                            }
                            if matches!(a.kind(), builds::Kind::Update) {
                                c.push(chip("UPDATE", CYAN));
                            }
                            if a.name.to_lowercase().ends_with(".exe") || a.name.to_lowercase().ends_with(".appimage") {
                                c.push(chip("single file", ORANGE));
                            }
                            if Some(&a.name) == best.as_ref() {
                                c.push(chip("recommended", GOOD));
                            }
                            AssetRow {
                                name: s(&a.name),
                                chips: lists.list(&format!("asset-chips:{key}:{}", a.name), c),
                                size: s(util::human_bytes(a.size)),
                                best: Some(&a.name) == best.as_ref(),
                                action: s("lib-install"),
                                arg: s(format!("{}|{}|{}", src.id, r.tag_name, a.name)),
                                label: s("Install to library"),
                            }
                        })
                        .collect();
                    let mut chips = Vec::new();
                    if r.prerelease {
                        chips.push(chip("pre-release", WARN));
                    }
                    chips.push(chip(format!("{} files", r.assets.len()), MUTED));
                    out.push(Release {
                        title: s(&r.tag_name),
                        subtitle: s(r.published_at.clone().unwrap_or_default().get(..10).unwrap_or("")),
                        chips: lists.list(&format!("rel-chips:{key}"), chips),
                        open: ropen,
                        key: s(&key),
                        rows: lists.list(&format!("rel-rows:{key}"), assets),
                        note: s(r.body.clone().unwrap_or_default().lines().take(6).collect::<Vec<_>>().join("\n")),
                    });
                }
                (out, if list.is_empty() { "No releases published; clone the source instead.".to_string() } else { String::new() })
            }
            Some(Err(e)) if open => (Vec::new(), e.clone()),
            _ => (Vec::new(), String::new()),
        };
        let mut chips = vec![chip(
            match src.origin {
                Origin::Builtin => "built in",
                Origin::PortWatch => "from PortWatch",
                _ => "added by you",
            },
            if src.origin == Origin::Builtin { CYAN } else { MUTED },
        )];
        let n = installs.iter().filter(|i| i.source == src.id).count();
        if n > 0 {
            chips.push(chip(format!("{n} installed"), GOOD));
        }
        chips.push(chip(format!("channel: {}", src.channel_or_all()), MUTED));
        if src.auto_download {
            chips.push(chip("auto-download", ACCENT));
        }
        srows.push(SourceRow {
            id: s(&src.id),
            name: s(&src.name),
            repo: s(&src.repo),
            chips: lists.list(&format!("src-chips:{}", src.id), chips),
            open,
            note: s(&src.note),
            loading,
            error: s(error),
            releases: lists.list(&format!("src-rel:{}", src.id), releases),
            builtin: false,
            channel: s(src.channel_or_all()),
            auto: src.auto_download,
        });
    }
    ui.set_sources(lists.list("sources", srows));
    ui.set_new_source_valid(crate::core::library::parse_repo(app.new_source.trim()).is_some());
    let dir = app.st.library_dir();
    ui.set_library_dir(s(path_text(&dir)));
    let free = crate::core::disk::free_space(&dir).map(|f| format!(" · {} free", util::human_bytes(f))).unwrap_or_default();
    ui.set_library_size(s(format!("{}{free}", app.sizes.get(&dir).map(util::human_bytes).unwrap_or_else(|| "…".into()))));
    ui.set_library_actions(lists.list(
        "lib-actions",
        vec![
            action("Add a build folder…", icon::FOLDER_OPEN, "add-folder", "", 0, true),
            action("Find builds on this PC", icon::MAGNIFYING_GLASS, "discover-local", "", 0, true),
        ],
    ));
    ui.set_shallow_clones(app.st.prefs.shallow_clones);
    ui.set_per_build_profiles(app.st.prefs.per_build_profiles);
    ui.set_notifications(app.st.prefs.notifications);
    ui.set_bench_label(s(format!("Benchmark the active build ({})", util::duration_text(app.st.prefs.bench_secs.clamp(30, 1800) as u64))));
    ui.set_auto_components(app.st.prefs.auto_components);
}

fn updates(ui: &Ui, b: &mut Bridge) {
    let app = &mut b.app;
    let lists = &mut b.lists;
    let busy = app.task_running();
    let build = app.facts.build.clone();
    ui.set_upd_has_build(build.is_some());
    ui.set_upd_tag(s(build.as_ref().map(|b| b.tag.clone()).unwrap_or_else(|| "No Larp build found".into())));
    let mut chips = Vec::new();
    let mut info = Vec::new();
    if let Some(b) = &build {
        chips.push(chip(&b.kind, CYAN));
        chips.push(chip(&b.channel, MUTED));
        chips.push(chip(&b.platform, MUTED));
        info.push(kv("Folder", path_text(&app.st.root), true));
        if !b.commit.is_empty() {
            info.push(kv("Commit", format!("{} ({})", &b.commit[..b.commit.len().min(12)], b.branch), true));
        }
        if !b.shader_impact.is_empty() {
            info.push(kv("Shaders", &b.shader_impact, false));
        }
        if !b.note.is_empty() {
            info.push(kv("Note", &b.note, false));
        }
    }
    // Release notes of the next build, so updating is an informed choice.
    if let Some(next) = app
        .releases
        .iter()
        .find(|r| app.channel_ok(r) && build.as_ref().map(|b| builds::version_order(&r.tag_name) > builds::version_order(&b.tag)).unwrap_or(false) && app.best_asset(r, None).is_some())
    {
        let notes: Vec<String> = next.body.clone().unwrap_or_default().lines().map(str::trim).filter(|l| !l.is_empty()).take(8).map(str::to_string).collect();
        if !notes.is_empty() {
            info.push(kv(format!("New in {}", next.tag_name), notes.join(" · "), false));
        }
    }
    match &app.exe_verify {
        Some(Ok(true)) => chips.push(chip("verified", GOOD)),
        Some(Ok(false)) => chips.push(chip("larp.exe differs from BUILD.txt", WARN)),
        _ => {}
    }
    ui.set_upd_chips(lists.list("upd-chips", chips));
    ui.set_upd_info(lists.list("upd-info", info));
    let offer = app.update_offer();
    ui.set_upd_offer(s(offer.as_ref().map(|(t, a, _, size)| format!("{t} · {a} · {}", util::human_bytes(*size))).unwrap_or_default()));
    ui.set_upd_current(offer.is_none() && !app.releases.is_empty() && build.is_some());
    ui.set_upd_can_repair(app.repair_offer().is_some() && !busy);
    let channels = ["Stable builds", "Test builds", "Everything"].map(String::from);
    ui.set_channels(lists.strings("channels", &channels));
    ui.set_channel_index(match app.st.prefs.channel {
        state::Channel::Stable => 0,
        state::Channel::Test => 1,
        state::Channel::All => 2,
    });
    ui.set_upd_checking(app.releases_rx.is_some());
    ui.set_upd_all_flavors(app.updates_all_flavors);
    ui.set_upd_auto_check(app.st.prefs.auto_check_updates);
    ui.set_keep_downloads(app.st.prefs.keep_downloads);
    ui.set_upd_error(s(app.updates_error.clone().unwrap_or_default()));
    let installed = build.as_ref().map(|b| b.tag.clone());
    let os = Os::detect();
    let mut rels = Vec::new();
    for r in app.releases.iter().filter(|r| app.channel_ok(r) || Some(&r.tag_name) == installed.as_ref()).take(15) {
        let key = format!("upd:{}", r.tag_name);
        let best = app.best_asset(r, installed.as_deref()).map(|a| a.name.clone());
        let assets: Vec<AssetRow> = r
            .assets
            .iter()
            .filter(|a| matches!(a.kind(), builds::Kind::Full | builds::Kind::Update | builds::Kind::Package))
            .filter(|a| {
                app.updates_all_flavors
                    || Some(&a.name) == best.as_ref()
                    || a.os() == builds::BuildOs::Other
                    || (os == Os::Linux && a.os() == builds::BuildOs::Linux)
                    || (os == Os::Windows && a.os() == builds::BuildOs::Windows)
            })
            .map(|a| {
                let mut c = vec![chip(format!("{:?}", a.kind()).to_uppercase(), if a.kind() == builds::Kind::Update { CYAN } else { MUTED })];
                c.push(chip(builds::describe_os(a.os()), MUTED));
                if a.flavor() != builds::Flavor::Generic {
                    c.push(chip(a.flavor_label(), MUTED));
                }
                AssetRow {
                    name: s(&a.name),
                    chips: lists.list(&format!("upd-asset:{key}:{}", a.name), c),
                    size: s(util::human_bytes(a.size)),
                    best: Some(&a.name) == best.as_ref(),
                    action: s("upd-install"),
                    arg: s(format!("{}|{}", r.tag_name, a.name)),
                    label: s(if Some(&r.tag_name) == installed.as_ref() { "Reinstall" } else { "Install" }),
                }
            })
            .collect();
        let mut chips = Vec::new();
        if Some(&r.tag_name) == installed.as_ref() {
            chips.push(chip("installed", GOOD));
        } else if installed.as_ref().map(|t| builds::version_order(&r.tag_name) > builds::version_order(t)).unwrap_or(false) {
            chips.push(chip("newer", ACCENT));
        }
        if r.prerelease {
            chips.push(chip("test", WARN));
        }
        rels.push(Release {
            title: s(&r.tag_name),
            subtitle: s(r.published_at.clone().unwrap_or_default().get(..10).unwrap_or("")),
            chips: lists.list(&format!("upd-chips:{key}"), chips),
            open: app.open_releases.contains(&key),
            key: s(&key),
            rows: lists.list(&format!("upd-rows:{key}"), assets),
            note: s(r.body.clone().unwrap_or_default().lines().filter(|l| !l.trim().is_empty()).take(8).collect::<Vec<_>>().join("\n")),
        });
    }
    ui.set_upd_empty(s(if app.releases_rx.is_some() {
        "Checking GitHub…"
    } else if app.releases.is_empty() {
        "Press “Check now” to list the published builds."
    } else if rels.is_empty() {
        "No release on this channel; pick “Everything” to see them all."
    } else {
        ""
    }));
    ui.set_releases(lists.list("releases", rels));
    let rollbacks: Vec<FileRow> = app
        .facts
        .backups
        .iter()
        .map(|(name, path, bytes)| FileRow {
            name: s(name),
            size: s(util::human_bytes(*bytes)),
            info: s(""),
            path: s(path_text(&path)),
            actions: lists.list(
                &format!("rb:{}", path.display()),
                vec![
                    action("Roll back", icon::CLOCK_COUNTER_CLOCKWISE, "restore-rollback", path.display().to_string(), 0, !busy),
                    action("", icon::TRASH, "delete-rollback", path.display().to_string(), 3, true),
                ],
            ),
        })
        .collect();
    ui.set_rollbacks(lists.list("rollbacks", rollbacks));
    ui.set_rollback_dir(s(path_text(&app.st.base_cache_dir().join("backups"))));
    let total: u64 = app.facts.downloads.iter().map(|(_, _, b)| *b).sum();
    let downloads: Vec<FileRow> = app
        .facts
        .downloads
        .iter()
        .map(|(name, path, bytes)| FileRow {
            name: s(name),
            size: s(util::human_bytes(*bytes)),
            info: s(""),
            path: s(path_text(&path)),
            actions: lists.list(&format!("dl:{}", path.display()), vec![action("", icon::TRASH, "delete-download", path.display().to_string(), 3, true)]),
        })
        .collect();
    ui.set_downloads(lists.list("downloads", downloads));
    ui.set_downloads_total(s(util::human_bytes(total)));
    let now = util::now_secs();
    let history: Vec<FileRow> = app
        .st
        .prefs
        .install_history
        .iter()
        .rev()
        .take(10)
        .map(|h| FileRow {
            name: s(&h.tag),
            size: s(if h.ok { "ok" } else { "failed" }),
            info: s(util::age_text(now.saturating_sub(h.at))),
            path: s(""),
            actions: ModelRc::default(),
        })
        .collect();
    ui.set_history(lists.list("history", history));
}

fn portwatch_page(ui: &Ui, b: &mut Bridge) {
    let app = &b.app;
    let lists = &mut b.lists;
    let feed = &app.portwatch;
    let now = util::now_secs();
    let mut chips = vec![
        chip(format!("{} projects", feed.entries.len()), TEXT),
        chip(format!("{} downloadable", feed.available_count()), GOOD),
        chip(format!("{} playable", feed.playable_count()), CYAN),
    ];
    if let Some(exe) = &feed.exe {
        chips.push(chip(format!("PC release: {}", exe.status), ORANGE));
    }
    ui.set_pw_chips(lists.list("pw-chips", chips));
    ui.set_pw_loading(app.portwatch_rx.is_some());
    ui.set_pw_auto(app.st.prefs.portwatch_auto);
    let intervals = ["15", "30", "60", "180", "720"].map(String::from);
    let mins = [15u64, 30, 60, 180, 720];
    ui.set_pw_intervals(lists.strings("pw-int", &intervals));
    ui.set_pw_interval_index(mins.iter().position(|m| *m == app.st.prefs.portwatch_interval_min).unwrap_or(2) as i32);
    ui.set_pw_next(s(if !app.st.prefs.portwatch_auto {
        "automatic refresh off".to_string()
    } else if app.portwatch_next > now {
        format!("next refresh in {} min", (app.portwatch_next - now).div_ceil(60))
    } else {
        "refreshing soon".to_string()
    }));
    ui.set_pw_fetched(s(if feed.fetched_at == 0 { "never fetched".to_string() } else { format!("fetched {}", util::age_text(now.saturating_sub(feed.fetched_at))) }));
    ui.set_pw_error(s(app.portwatch_error.clone().unwrap_or_default()));
    ui.set_pw_view(s(&app.portwatch_view));
    let gpus = ["All", "AMD", "NVIDIA", "Intel", "Any"].map(String::from);
    ui.set_pw_gpus(lists.strings("pw-gpus", &gpus));
    ui.set_pw_gpu_index(gpus.iter().position(|g| g.to_lowercase() == app.portwatch_gpu).unwrap_or(0) as i32);
    let tiers = ["All", "Tracked", "Watchlist"].map(String::from);
    ui.set_pw_tiers(lists.strings("pw-tiers", &tiers));
    ui.set_pw_tier_index(tiers.iter().position(|t| t.to_lowercase() == app.portwatch_tier).unwrap_or(0) as i32);
    let sorts = ["PortWatch score", "Lab score", "Frame rate", "Stars", "Commits this week"].map(String::from);
    let sort_ids = ["rank", "lab", "fps", "stars", "activity"];
    ui.set_pw_sorts(lists.strings("pw-sorts", &sorts));
    ui.set_pw_sort_index(sort_ids.iter().position(|x| *x == app.portwatch_sort).unwrap_or(0) as i32);
    ui.set_pw_show_unavailable(app.show_unavailable);
    ui.set_pw_projects_count(s(format!("Projects · {}", feed.entries.len())));
    ui.set_pw_lab_count(s(format!("Lab builds · {}", feed.lab.builds.len())));

    let entries = app.portwatch_listing();
    ui.set_projects_title(s(format!("Projects ({})", entries.len())));
    let mut projects = Vec::new();
    for e in &entries {
        let ef = &e.effort;
        let id = ef.id.clone();
        let mut chips = vec![chip(&ef.tier, VIOLET), chip(&e.stage, CYAN)];
        let (platforms, vendors) = ef.support(e.lab.as_ref());
        for platform in platforms {
            chips.push(chip(&platform, if platform.eq_ignore_ascii_case("linux") { GOOD } else { MUTED }));
        }
        for vendor in vendors {
            chips.push(chip(vendor, MUTED));
        }
        if ef.repo.as_deref().is_some_and(|r| !r.is_empty()) {
            chips.push(chip("source", MUTED));
        }
        if !e.available {
            chips.push(chip(if e.reason.to_lowercase().contains("dmca") { "taken down (DMCA)".to_string() } else { clip(&e.reason, 34) }, BAD));
        }
        let mut stats = Vec::new();
        if let Some(st) = &ef.stats {
            stats.push(chip(format!("★ {}", st.stars), ORANGE));
            stats.push(chip(format!("{} commits/7d", st.commits_7d), MUTED));
            if st.archived {
                stats.push(chip("archived", WARN));
            }
        }
        if let Some(g) = &ef.gta
            && g.fps > 0.0 {
                stats.push(chip(format!("{:.0} fps", g.fps), GOOD));
            }
        if let Some(lab) = e.lab.as_ref().and_then(|l| l.lab.as_ref()) {
            stats.push(chip(format!("lab {:.0}", lab.score), CYAN));
        }
        let expanded = app.portwatch_expanded.as_deref() == Some(id.as_str());
        let mut details = String::new();
        if expanded {
            if let Some(a) = &ef.approach {
                details.push_str(&format!("Approach: {a}\n"));
            }
            if !ef.highlights.is_empty() {
                details.push_str(&format!("Highlights: {}\n", ef.highlights.join("; ")));
            }
            if !ef.blockers.is_empty() {
                details.push_str(&format!("Blockers: {}\n", ef.blockers.join("; ")));
            }
            if let Some(by) = &ef.assessed_by {
                details.push_str(&format!("Assessed by {by} {}", ef.assessed_at.clone().unwrap_or_default()));
            }
        }
        let milestones: Vec<Stat> = if expanded {
            ef.gta
                .as_ref()
                .map(|g| portwatch::milestones(g).iter().map(|(label, v)| stat(label, format!("{v:.3}"), if *v >= 1.0 { GOOD } else if *v > 0.0 { WARN } else { MUTED }, format!("{:.0}%", v * 100.0))).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut links = Vec::new();
        if let Some(repo) = &ef.repo {
            links.push(Link { label: s("GitHub"), url: s(format!("https://github.com/{repo}")) });
        }
        if let Some(p) = &ef.proof {
            links.push(Link { label: s(&p.label), url: s(&p.url) });
        }
        if let Some(l) = &ef.link {
            links.push(Link { label: s("Website"), url: s(l) });
        }
        let has_repo = ef.repo.as_deref().map(|r| !r.is_empty()).unwrap_or(false);
        let known = ef.repo.as_ref().map(|r| app.st.library.sources.iter().any(|x| x.repo.eq_ignore_ascii_case(r))).unwrap_or(false);
        let mut acts = Vec::new();
        if has_repo {
            let installed = ef.repo.as_ref().and_then(|r| app.st.library.sources.iter().find(|x| x.repo.eq_ignore_ascii_case(r))).map(|src| {
                app.st.library.installs.iter().any(|i| i.source == src.id && matches!(i.kind, crate::core::library::InstallKind::Release { .. }))
            }).unwrap_or(false);
            let fetching = ef.repo.as_ref().and_then(|r| app.st.library.sources.iter().find(|x| x.repo.eq_ignore_ascii_case(r))).map(|src| app.pending_installs.contains(&src.id)).unwrap_or(false);
            acts.push(action(
                if fetching { "Finding release…" } else if installed { "Install newest" } else { "Install" },
                icon::DOWNLOAD_SIMPLE,
                "pw-install",
                &ef.name,
                1,
                e.available && !fetching && !app.task_running(),
            ));
            acts.push(action(if known { "In your sources" } else { "Add to sources" }, icon::PLUS, "pw-add", &ef.name, 0, !known));
            acts.push(action("From source", icon::GIT_BRANCH, "pw-clone", &ef.name, 0, e.available && !app.task_running()));
        }
        projects.push(Project {
            id: s(&id),
            rank: e.rank as i32,
            name: s(&ef.name),
            dim: !e.available,
            tone: if e.available { GOOD } else { MUTED },
            chips: lists.list(&format!("pw-chips:{id}"), chips),
            sub: s(match (e.available, ef.summary.clone().unwrap_or_default()) {
                (false, sum) if !e.reason.is_empty() => {
                    let r = e.reason.trim_end_matches('.');
                    let mut c = r.chars();
                    let cap = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
                    format!("{cap}. {sum}")
                }
                (_, sum) => sum,
            }),
            progress: (e.progress / 100.0).clamp(0.0, 1.0) as f32,
            progress_text: s(format!("{:.0}% · score {:.0}", e.progress, e.score)),
            stats: lists.list(&format!("pw-stats:{id}"), stats),
            stats_text: s(""),
            expanded,
            details: s(details.trim()),
            milestones: lists.list(&format!("pw-ms:{id}"), milestones),
            links: lists.list(&format!("pw-links:{id}"), links),
            actions: lists.list(&format!("pw-act:{id}"), acts),
        });
    }
    ui.set_projects(lists.list("projects", projects));

    let busy = app.task_running();
    let scored = feed.lab.scored();
    let top = scored.iter().filter_map(|b| b.lab.as_ref().map(|l| l.score)).fold(1.0f64, f64::max);
    ui.set_lab_head(s(format!(
        "{} testers · {} reports · updated {}. Community test results, not the project ranking.",
        util::count(feed.lab.totals.testers), util::count(feed.lab.totals.reports), feed.lab.updated
    )));
    let query = app.portwatch_query.trim().to_lowercase();
    let gpu_filter = app.portwatch_gpu.to_lowercase();
    let ranked: Vec<portwatch::LabBuild> = feed
        .lab
        .ranked()
        .into_iter()
        .filter(|l| {
            (gpu_filter == "all"
                || gpu_filter == "any"
                || l.vendors().iter().any(|v| v.to_lowercase() == gpu_filter))
                && (query.is_empty()
                    || l.name.to_lowercase().contains(&query)
                    || l.repo.as_deref().unwrap_or("").to_lowercase().contains(&query))
        })
        .collect();
    let total_lab = feed.lab.builds.len();
    ui.set_pw_lab_count(s(if ranked.len() == total_lab {
        format!("Lab builds · {total_lab}")
    } else {
        format!("Lab builds · {} of {total_lab}", ranked.len())
    }));
    let lab: Vec<LabRow> = ranked
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let score = l.lab.as_ref().map(|x| x.score).unwrap_or(0.0);
            let scored = score > 0.0;
            let has_repo = l.repo.as_deref().map(|r| !r.is_empty()).unwrap_or(false);
            let arg = format!("{}|{}", l.repo.clone().unwrap_or_default(), l.name);
            let known = l.repo.as_ref().is_some_and(|r| app.st.library.sources.iter().any(|x| x.repo.eq_ignore_ascii_case(r)));
            let acts = if has_repo {
                vec![
                    action("Install", icon::DOWNLOAD_SIMPLE, "pw-repo-install", &arg, 1, !busy),
                    action("Source", icon::GIT_BRANCH, "pw-repo-source", &arg, 0, !busy),
                    action(if known { "In sources" } else { "Add" }, icon::PLUS, "pw-add-repo", &arg, 0, !known),
                ]
            } else {
                Vec::new()
            };
            let (platforms, vendors) = l.support();
            let platform_chips: Vec<Chip> = platforms.iter().map(|p| chip(p, if p.eq_ignore_ascii_case("linux") { GOOD } else { MUTED })).collect();
            let vendor_chips: Vec<Chip> = vendors.iter().map(|v| chip(v, MUTED)).collect();
            LabRow {
                rank: i as i32 + 1,
                name: s(&l.name),
                status: s(&l.status),
                status_tone: match l.status.as_str() {
                    "testing" => GOOD,
                    "held" => WARN,
                    _ => MUTED,
                },
                reached: s(l.lab.as_ref().map(|x| x.reached.as_str()).unwrap_or("")),
                fps: s(match &l.fps_range {
                    Some(r) if r.len() == 2 => format!("{:.0}–{:.0}", r[0], r[1]),
                    _ => "—".to_string(),
                }),
                testers: s(util::count(l.testers)),
                reports: s(util::count(l.reports)),
                crashes: s(l.crashes_per_hour.map(|c| format!("{c:.1}")).unwrap_or_else(|| "—".to_string())),
                crashes_tone: match l.crashes_per_hour {
                    Some(c) if c >= 1.0 => BAD,
                    Some(c) if c >= 0.5 => WARN,
                    Some(_) => TEXT,
                    None => MUTED,
                },
                note: s(if has_repo { "" } else { "no repository" }),
                score: if scored { (score / top) as f32 } else { 0.0 },
                score_tone: if score >= 90.0 { ACCENT } else if score >= 80.0 { CYAN } else { MUTED },
                score_text: s(if scored { format!("{score:.0}") } else { "—".to_string() }),
                platforms: lists.list(&format!("lab-os:{i}"), platform_chips),
                vendors: lists.list(&format!("lab-gpu:{i}"), vendor_chips),
                actions: lists.list(&format!("lab-act:{i}"), acts),
            }
        })
        .collect();
    ui.set_lab(lists.list("lab", lab));
    let cands: Vec<InfoItem> = feed
        .candidates
        .iter()
        .take(20)
        .map(|c| InfoItem {
            title: s(&c.name),
            chips: lists.list(&format!("cand-chips:{}", c.repo), vec![chip(&c.kind, VIOLET), chip(&c.status, MUTED), chip(format!("★ {}", c.stars), ORANGE)]),
            text: s(&c.description),
            actions: lists.list(&format!("cand-act:{}", c.repo), vec![action("Add to sources", icon::PLUS, "pw-add-repo", format!("{}|{}", c.repo, c.name), 0, true)]),
            url: s(format!("https://github.com/{}", c.repo)),
        })
        .collect();
    ui.set_pw_candidates(lists.list("pw-cands", cands));
    let tools: Vec<InfoItem> = feed
        .tools
        .iter()
        .map(|t| InfoItem {
            title: s(&t.name),
            chips: lists.list(&format!("tool-chips:{}", t.repo), vec![chip(&t.kind, CYAN)]),
            text: s(&t.desc),
            actions: ModelRc::default(),
            url: s(format!("https://github.com/{}", t.repo)),
        })
        .collect();
    ui.set_pw_tools(lists.list("pw-tools", tools));
    let mut safety: Vec<InfoItem> = feed
        .flagged
        .iter()
        .map(|f| InfoItem {
            title: s(&f.label),
            chips: lists.list(&format!("flag-chips:{}", f.id), vec![chip("flagged", BAD)]),
            text: s(&f.reason),
            actions: ModelRc::default(),
            url: s(""),
        })
        .collect();
    safety.extend(feed.nuked_builds.iter().take(10).map(|n| InfoItem {
        title: s(&n.name),
        chips: lists.list(&format!("nuked-chips:{}", n.name), vec![chip("taken down", WARN), chip(&n.at, MUTED)]),
        text: s(&n.cause),
        actions: ModelRc::default(),
        url: s(&n.url),
    }));
    ui.set_pw_safety(lists.list("pw-safety", safety));
    let news: Vec<InfoItem> = feed
        .news
        .iter()
        .take(15)
        .map(|n| InfoItem {
            title: s(&n.title),
            chips: lists.list(&format!("news-chips:{}", n.id), vec![chip(&n.category, VIOLET), chip(&n.date, MUTED)]),
            text: s(&n.dek),
            actions: ModelRc::default(),
            url: s(n.url.clone().unwrap_or_default()),
        })
        .collect();
    ui.set_pw_news(lists.list("pw-news", news));
}

fn components_page(ui: &Ui, b: &mut Bridge) {
    let app = &mut b.app;
    let lists = &mut b.lists;
    let busy = app.task_running();
    let vendor = app.hw.vendor().to_string();
    let present = app.comp_status.iter().filter(|s| s.present).count();
    let missing = app.missing_recommended();
    ui.set_comp_stats(lists.list(
        "comp-stats",
        vec![
            stat("Installed", format!("{present} of {}", components::DEFS.len()), GOOD, ""),
            stat("Recommended missing", missing.len().to_string(), if missing.is_empty() { GOOD } else { WARN }, ""),
            stat("Found on this PC", app.comp_found.len().to_string(), VIOLET, if app.scan_done { "scan finished" } else { "not scanned yet" }),
            stat("Render GPU", smart::render_gpu(&app.hw, &app.st.prefs.render_gpu).map(|g| g.short).unwrap_or_default(), TEXT, &vendor),
        ],
    ));
    ui.set_comp_can_auto(!missing.is_empty());
    ui.set_comp_auto_label(s(if missing.is_empty() { "All recommended installed".to_string() } else { format!("Install {} recommended", missing.len()) }));
    ui.set_comp_scanning(app.scan_rx.is_some());
    ui.set_comp_scan_text(s(if app.scan_rx.is_some() {
        format!("{} folders searched…", app.scan_progress.load(std::sync::atomic::Ordering::Relaxed))
    } else {
        String::new()
    }));
    let current_up = app.effective("LARP_UPSCALER").unwrap_or_default();
    let mut rows = Vec::new();
    for def in components::DEFS.iter() {
        let st = app.component(def.id).cloned();
        let present = st.as_ref().map(|x| x.present).unwrap_or(false);
        let partial = st.as_ref().map(|x| x.partial).unwrap_or(false);
        let builtin_mfg = def.id == "mfg"
            && smart::render_gpu(&app.hw, &app.st.prefs.render_gpu).map(|g| g.native_mfg || g.builtin_mfg_unlock).unwrap_or(false);
        let applicable = match def.need {
            components::Need::Nvidia => vendor == "nvidia" || present,
            _ => true,
        };
        let builtin = matches!(def.source, components::Source::BuiltIn { .. });
        let mut chips = vec![if present {
            chip("installed", GOOD)
        } else if builtin {
            chip(if app.is_larp() { "not in this build" } else { "needs a Larp build" }, WARN)
        } else if builtin_mfg {
            chip("built into the layer", GOOD)
        } else if partial {
            chip("incomplete", WARN)
        } else {
            chip("not installed", MUTED)
        }];
        chips.push(match def.need {
            components::Need::Recommended => chip("recommended", CYAN),
            components::Need::Nvidia if vendor == "nvidia" => chip("recommended for NVIDIA", CYAN),
            components::Need::Nvidia => chip("NVIDIA only", MUTED),
            components::Need::Optional => chip("optional", VIOLET),
        });
        if let Some(v) = st.as_ref().and_then(|x| x.version.clone()) {
            chips.push(chip(format!("v{v}"), ORANGE));
        }
        if builtin && present {
            chips.push(chip("built into the layer", ACCENT));
        } else if let Some(o) = st.as_ref().and_then(|x| x.origin.clone()) {
            chips.push(match o {
                components::Origin::Package => chip("from the build package", MUTED),
                components::Origin::Launcher => chip("added by LLauncher", ACCENT),
                components::Origin::DataFolder => chip("from the data folder", MUTED),
            });
        }
        if def.upscaler.is_some() && present && def.upscaler == Some(current_up.as_str()) {
            chips.push(chip("in use", GOOD));
        }
        let mvfg_in_use = def.id == "mvfg"
            && app.effective("LARP_FRAME_GENERATOR").as_deref() == Some("mvfg")
            && !matches!(app.effective("LARP_FRAME_GENERATION").as_deref(), None | Some("off") | Some("default"));
        if present && mvfg_in_use {
            chips.push(chip("in use", GOOD));
        }
        let found: Vec<FileRow> = app
            .comp_found
            .iter()
            .filter(|f| f.id == def.id)
            .take(4)
            .enumerate()
            .map(|(i, f)| FileRow {
                name: s(format!("{}{}", if i == 0 { "★ " } else { "" }, f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())),
                size: s(f.version.clone().map(|v| format!("v{v}")).unwrap_or_else(|| util::human_bytes(f.size))),
                info: s(path_text(&f.path)),
                path: s(path_text(&f.path)),
                actions: lists.list(
                    &format!("found-act:{}", f.path.display()),
                    vec![action("Use this copy", icon::CHECK, "comp-use-copy", format!("{}|{}", def.id, f.path.display()), 0, !busy)],
                ),
            })
            .collect();
        let mut acts = Vec::new();
        let manual = matches!(def.source, components::Source::Manual);
        if builtin {
            // Comes with larp.exe: "install" means getting a build that has it.
            if present && !mvfg_in_use {
                acts.push(action("Use for frame generation", icon::CHECK, "comp-use-fg", def.id, 4, true));
            }
            let label = if present { "Check for build updates" } else { "Get a build with it" };
            acts.push(action(label, icon::ARROW_CIRCLE_UP, "go", "library|updates", if present { 0 } else { 1 }, true));
        } else if !manual {
            acts.push(action(if present { "Update / reinstall" } else { "Install" }, if present { icon::ARROWS_CLOCKWISE } else { icon::DOWNLOAD_SIMPLE }, "comp-install", def.id, if present { 0 } else { 1 }, !busy));
        } else if !present {
            // No public download: install from a copy found on this PC, or find one first.
            if app.comp_found.iter().any(|f| f.id == def.id) {
                acts.push(action("Install from this PC", icon::DOWNLOAD_SIMPLE, "comp-install", def.id, 1, !busy));
            } else {
                acts.push(action("Find on this PC", icon::MAGNIFYING_GLASS, "comp-scan", def.id, 1, !busy && app.scan_rx.is_none()));
            }
        }
        if !builtin {
            acts.push(action("Import…", icon::FOLDER_OPEN, "comp-import", def.id, 0, !busy));
        }
        if let (Some(up), true, true) = (def.upscaler, present, !matches!(def.need, components::Need::Nvidia) || vendor == "nvidia")
            && current_up != up {
                acts.push(action("Use as upscaler", icon::CHECK, "comp-use", def.id, 4, true));
            }
        if (present || partial) && !builtin {
            if let Some(loc) = st.as_ref().and_then(|x| x.location.clone()) {
                acts.push(action("Open folder", icon::FOLDER_OPEN, "open-path", loc.display().to_string(), 2, true));
            }
            acts.push(action("Remove", icon::TRASH, "comp-remove", def.id, 3, !busy));
        }
        let (location, files) = match &st {
            Some(x) => (
                x.location.as_ref().map(|l| path_text(l)).unwrap_or_default(),
                format!(
                    "{}{}",
                    x.files.iter().map(|(f, _)| f.as_str()).collect::<Vec<_>>().join("  "),
                    if x.bytes > 0 { format!("  ({})", util::human_bytes(x.bytes)) } else { String::new() }
                ),
            ),
            None => (String::new(), String::new()),
        };
        rows.push(CompRow {
            id: s(def.id),
            name: s(def.name),
            icon: s(def.icon),
            blurb: s(def.blurb),
            chips: lists.list(&format!("comp-chips:{}", def.id), chips),
            location: s(location),
            files: s(files),
            present: present || builtin_mfg,
            applicable,
            found: lists.list(&format!("comp-found:{}", def.id), found),
            actions: lists.list(&format!("comp-act:{}", def.id), acts),
        });
    }
    ui.set_comps(lists.list("comps", rows));
    let manifest = components::Manifest::load(&app.st.manifest_path());
    let added: usize = manifest.installed.values().map(|r| r.files.len()).sum();
    let work = app.st.base_cache_dir().join("components");
    let cache = app.sizes.get(&work).unwrap_or(0);
    ui.set_comp_cleanup(lists.list(
        "comp-clean",
        vec![chip(format!("{added} files added by LLauncher"), ACCENT), chip(format!("{} in component downloads", util::human_bytes(cache)), MUTED)],
    ));
    let mut acts = vec![
        action("Remove everything LLauncher added", icon::TRASH, "comp-remove-all", "", 3, added > 0 && !busy),
        action("Clear component downloads", icon::BROOM, "comp-clear-downloads", "", 0, cache > 0),
    ];
    if !app.comp_found.is_empty() {
        acts.push(action("Forget scan results", icon::X, "comp-forget-scan", "", 2, true));
    }
    ui.set_comp_cleanup_actions(lists.list("comp-clean-act", acts));
}

fn saves_page(ui: &Ui, b: &mut Bridge) {
    b.app.refresh_saves(false);
    let app = &mut b.app;
    let lists = &mut b.lists;
    let info = app.save_info.clone();
    let shared = info.locations.iter().any(|l| l.linked);
    ui.set_saves_shared(shared);
    ui.set_saves_can_share(info.locations.iter().any(|l| l.exists && !l.linked && l.foreign_link.is_none()));
    ui.set_saves_title_note(s(if shared {
        "Every linked build reads and writes the same saves. Back-ups are zips in the cache folder."
    } else if info.locations.is_empty() {
        "No save folder yet. Start the game once and come back."
    } else {
        "Each build keeps its own saves. Share them so every build continues the same game."
    }));
    let mut chips = vec![if shared { chip("shared", GOOD) } else { chip("separate", ORANGE) }];
    if app.st.prefs.save_auto_backup {
        chips.push(chip("backup before launch", CYAN));
    }
    ui.set_saves_chips(lists.list("saves-chips", chips));
    ui.set_vault_path(s(path_text(&saves::vault_dir(&app.st))));
    let now = util::now_secs();
    ui.set_saves_stats(lists.list(
        "saves-stats",
        vec![
            stat("Save files", info.save_files.to_string(), TEXT, ""),
            stat("Vault size", util::human_bytes(info.vault_bytes), TEXT, if info.vault_exists { "" } else { "no vault yet" }),
            stat("Folders", info.locations.len().to_string(), TEXT, format!("{} linked", info.locations.iter().filter(|l| l.linked).count())),
            stat("Last backup", info.last_backup.map(|t| util::age_text(now.saturating_sub(t))).unwrap_or_else(|| "never".into()), if info.last_backup.is_some() { GOOD } else { WARN }, ""),
        ],
    ));
    ui.set_saves_auto_backup(app.st.prefs.save_auto_backup);
    let hours = [0u32, 6, 24, 168];
    ui.set_backup_choices(lists.strings("backup-choices", &["Only before launches", "Every 6 hours", "Every day", "Every week"].map(String::from)));
    ui.set_backup_index(hours.iter().position(|h| *h == app.st.prefs.backup_every_hours).unwrap_or(0) as i32);
    ui.set_backup_copy_dir(s(if app.st.prefs.backup_copy_dir.trim().is_empty() {
        String::new()
    } else {
        path_text(&util::expand_path(&app.st.prefs.backup_copy_dir))
    }));
    let running = app.game.is_some();
    let locs: Vec<LocRow> = info
        .locations
        .iter()
        .map(|l| {
            let (state, tone) = if l.linked {
                ("shared", GOOD)
            } else if l.foreign_link.is_some() {
                ("linked elsewhere", WARN)
            } else if l.exists {
                ("separate", ORANGE)
            } else {
                ("not created yet", MUTED)
            };
            let mut acts = Vec::new();
            if l.linked {
                acts.push(action("Keep separate", icon::LINK_BREAK, "save-unlink", l.saves.display().to_string(), 2, !running));
            } else if l.exists && l.foreign_link.is_none() {
                acts.push(action("Share", icon::LINK, "save-share-one", l.saves.display().to_string(), 4, !running));
            }
            if l.exists {
                acts.push(action("Open", icon::FOLDER_OPEN, "open-path", l.saves.display().to_string(), 0, true));
                if l.foreign_link.is_none() {
                    acts.push(action("Delete saves…", icon::TRASH, "save-wipe", l.saves.display().to_string(), 3, !running));
                }
            }
            let size = if l.exists && !l.linked { app.sizes.get(&l.saves).map(util::human_bytes).unwrap_or_default() } else { String::new() };
            let mut chips = vec![chip(state, tone)];
            if !size.is_empty() {
                chips.push(chip(size, MUTED));
            }
            LocRow {
                label: s(&l.label),
                chips: lists.list(&format!("loc-chips:{}", l.key), chips),
                path: s(path_text(&l.saves)),
                note: s(l.foreign_link.as_ref().map(|p| format!("Points at {}; left alone.", p.display())).unwrap_or_default()),
                tone,
                actions: lists.list(&format!("loc-act:{}", l.key), acts),
            }
        })
        .collect();
    ui.set_save_locations(lists.list("save-locs", locs));
    let backups: Vec<FileRow> = info
        .backups
        .iter()
        .take(30)
        .map(|bk| FileRow {
            name: s(&bk.name),
            size: s(util::human_bytes(bk.bytes)),
            info: s(util::age_text(now.saturating_sub(bk.modified))),
            path: s(path_text(&bk.path)),
            actions: lists.list(
                &format!("sb:{}", bk.path.display()),
                vec![
                    action("Restore", icon::CLOCK_COUNTER_CLOCKWISE, "save-restore", bk.path.display().to_string(), 0, !running),
                    action("", icon::TRASH, "save-delete", bk.path.display().to_string(), 3, true),
                ],
            ),
        })
        .collect();
    ui.set_save_backups_note(s(format!(
        "A restore goes into {}. The newest 30 backups are kept.",
        path_text(&saves::restore_target(&app.st))
    )));
    ui.set_save_backups(lists.list("save-backups", backups));
    ui.set_export_path(s(&app.saves_export));
    ui.set_import_path(s(&app.saves_import));
}

fn settings(ui: &Ui, b: &mut Bridge) {
    let app = &mut b.app;
    let lists = &mut b.lists;
    match app.sub.as_str() {
        "accounts" => {
            ui.set_account_name(s(app.st.active_account().map(|a| a.name.clone()).unwrap_or_else(|| "Default (per-user folders)".into())));
            ui.set_account_chips(lists.list(
                "acc-chips",
                vec![if app.st.prefs.account.is_some() { chip("isolated data folder", GOOD) } else { chip("standard locations", MUTED) }],
            ));
            ui.set_account_paths(lists.list(
                "acc-paths",
                vec![kv("Data", path_text(&app.st.data_dir()), true), kv("Cache", path_text(&app.st.cache_dir()), true)],
            ));
            let active = app.st.prefs.account.clone();
            let now = util::now_secs();
            let entries = app.st.accounts.entries.clone();
            let rows: Vec<AccountRow> = entries
                .iter()
                .map(|a| {
                    let dir = app.st.accounts_root.join(&a.slug);
                    let is_active = active.as_deref() == Some(a.slug.as_str());
                    let size = app.sizes.get(&dir).map(util::human_bytes).unwrap_or_default();
                    let mut acts = Vec::new();
                    if !is_active {
                        acts.push(action("Use", icon::CHECK, "account-use", &a.slug, 4, app.game.is_none()));
                    }
                    acts.push(action("Open", icon::FOLDER_OPEN, "open-path", dir.display().to_string(), 0, true));
                    acts.push(action("Delete", icon::TRASH, "account-delete", &a.slug, 3, true));
                    AccountRow {
                        slug: s(&a.slug),
                        name: s(&a.name),
                        note: s(&a.note),
                        info: s(format!("{} · created {} · {}", path_text(&dir), util::age_text(now.saturating_sub(a.created)), size)),
                        active: is_active,
                        actions: lists.list(&format!("acc-act:{}", a.slug), acts),
                    }
                })
                .collect();
            ui.set_accounts(lists.list("accounts", rows));
        }
        "storage" => {
            let items = cleanup::items(&app.st);
            let mut total = 0;
            let mut measuring = false;
            let mut rows = Vec::new();
            let mut shader = Vec::new();
            for item in items {
                let size = app.sizes.get(&item.path);
                total += size.unwrap_or(0);
                measuring |= size.is_none() && item.path.exists();
                let mut acts = vec![action("Open", icon::FOLDER_OPEN, "open-path", item.path.display().to_string(), 0, item.path.exists())];
                acts.push(action("Delete", icon::TRASH, "clear-cache", format!("{}|{}", item.path.display(), item.label), 3, item.safe && size.unwrap_or(0) > 0));
                let row = FileRow {
                    name: s(&item.label),
                    size: s(size.map(util::human_bytes).unwrap_or_else(|| "…".into())),
                    info: s(if item.safe { item.note.clone() } else { format!("{} Not marked safe to delete.", item.note) }),
                    path: s(path_text(&item.path)),
                    actions: lists.list(&format!("st-act:{}", item.path.display()), acts),
                };
                let l = item.label.to_lowercase();
                if l.contains("shader") || l.contains("pipeline") {
                    shader.push(row.clone());
                }
                rows.push(row);
            }
            // Sizes arrive from a worker: "0 B total" while they are measured would be wrong.
            ui.set_storage_total(s(if measuring { "measuring…".to_string() } else { format!("{} total", util::human_bytes(total)) }));
            ui.set_disk_free(s(crate::core::disk::free_space(&app.st.base_cache_dir()).map(|f| format!("{} free on disk", util::human_bytes(f))).unwrap_or_default()));
            let choices = ["Never", "After 14 days", "After 30 days", "After 60 days", "After 90 days"];
            let days = [0u32, 14, 30, 60, 90];
            ui.set_clean_choices(lists.strings("clean-choices", &choices.iter().map(|c| c.to_string()).collect::<Vec<_>>()));
            ui.set_clean_index(days.iter().position(|d| *d == app.st.prefs.auto_clean_days).unwrap_or(0) as i32);
            let keep = ["Off", "5 GB", "10 GB", "20 GB", "50 GB"];
            let gbs = [0u32, 5, 10, 20, 50];
            ui.set_min_free_choices(lists.strings("min-free-choices", &keep.iter().map(|c| c.to_string()).collect::<Vec<_>>()));
            ui.set_min_free_index(gbs.iter().position(|g| *g == app.st.prefs.min_free_gb).unwrap_or(2) as i32);
            ui.set_storage(lists.list("storage", rows));
            ui.set_shader_caches(lists.list("shader-caches", shader));
            let mut brows = Vec::new();
            for i in app.st.library.installs.clone() {
                let cache = app.st.build_cache_dir(&i);
                let data = app.st.build_data_dir(&i);
                let mut bytes = app.build_cache_items(&i.id).iter().map(|(_, p, _)| app.sizes.get(p).unwrap_or(0)).sum::<u64>();
                if i.isolation == crate::core::library::Isolation::Separate {
                    bytes += app.sizes.get(&data).unwrap_or(0);
                }
                let running = app.is_running(&i.id);
                let has_caches = !app.build_cache_items(&i.id).is_empty();
                let acts = vec![
                    action("Clear shaders", icon::BROOM, "clear-build-shaders", &i.id, 0, has_caches && !running),
                    action("Clear all caches", icon::TRASH, "clear-build-caches", &i.id, 3, has_caches && !running),
                    action("Open", icon::FOLDER_OPEN, "open-path", cache.display().to_string(), 0, cache.exists()),
                ];
                brows.push(FileRow {
                    name: s(format!("{} · {}{}", i.name, i.isolation.label(), if running { " · running" } else { "" })),
                    size: s(util::human_bytes(bytes)),
                    info: s(if i.isolation == crate::core::library::Isolation::Separate {
                        format!("Cache {} · data {}", path_text(&cache), path_text(&data))
                    } else {
                        format!("Cache {}", path_text(&cache))
                    }),
                    path: s(""),
                    actions: lists.list(&format!("bst-act:{}", i.id), acts),
                });
            }
            for dir in app.build_leftovers() {
                let size = app.sizes.get(&dir).unwrap_or(0);
                brows.push(FileRow {
                    name: s(format!("Leftover: {}", dir.file_name().unwrap_or_default().to_string_lossy())),
                    size: s(util::human_bytes(size)),
                    info: s("From a build that is no longer in the library. Saves inside are backed up before deleting."),
                    path: s(path_text(&dir)),
                    actions: lists.list(
                        &format!("bst-left:{}", dir.display()),
                        vec![action("Delete", icon::TRASH, "delete-build-leftover", dir.display().to_string(), 3, true)],
                    ),
                });
            }
            ui.set_build_storage(lists.list("build-storage", brows));
        }
        "tools" => {
            let dir = app.st.game_exe().and_then(|p| p.parent().map(|p| p.to_path_buf()));
            ui.set_shader_game_dir(s(dir.map(|d| path_text(&d)).unwrap_or_else(|| "choose the game on the Play page first".into())));
            ui.set_shader_jobs(s(app.shader_jobs.to_string()));
            ui.set_threads(app.hw.threads as i32);
        }
        _ => {
            let overrides: Vec<ProfileRow> = app
                .st
                .prefs
                .overrides
                .iter()
                .map(|(k, v)| ProfileRow { label: s(app.var_label(k)), var: s(k), value: s(v) })
                .collect();
            ui.set_overrides(lists.list("overrides", overrides));
            let lines: Vec<KV> = app
                .env
                .environment()
                .into_iter()
                .map(|(k, v)| {
                    let shown = if v.starts_with('/') { path_text(std::path::Path::new(&v)) } else { v.clone() };
                    let mut row = match app.st.prefs.overrides.get(&k) {
                        Some(mine) if *mine != v => kv_note(&k, &shown, true, format!("launcher uses {mine}"), WARN),
                        Some(_) => kv_note(&k, &shown, true, "same in launcher", GOOD),
                        None if k.starts_with("LARP_") => kv_note(&k, &shown, true, "in effect", CYAN),
                        None => kv(&k, &shown, true),
                    };
                    if k.starts_with("LARP_") {
                        row.hint = s(app.var_label(&k));
                    }
                    row
                })
                .collect();
            ui.set_env_lines(lists.list("env-lines", lines));
            ui.set_linux_env(s(path_text(&app.st.linux_env)));
            ui.set_animations(app.st.prefs.animations);
            ui.set_ui_scale(if app.st.prefs.ui_scale > 0.0 { app.st.prefs.ui_scale } else { 1.0 });
            ui.set_auto_check(app.st.prefs.auto_check_updates);
            ui.set_keep_downloads(app.st.prefs.keep_downloads);
            ui.set_pass_game_arg(app.st.prefs.pass_game_arg);
            ui.set_github_token(s(&app.st.prefs.github_token));
            ui.set_tray_enabled(app.st.prefs.tray_enabled);
            ui.set_minimize_to_tray(app.st.prefs.minimize_to_tray);
            let tray = if !app.st.prefs.tray_enabled {
                chip("tray off", MUTED)
            } else if app.tray.is_some() {
                chip("tray icon active", GOOD)
            } else {
                chip("tray unavailable on this desktop", WARN)
            };
            ui.set_tray_chips(lists.list("tray-chips", vec![tray]));
            ui.set_desktop_name(s(&app.st.prefs.desktop_name));
            ui.set_desktop_comment(s(&app.st.prefs.desktop_comment));
            ui.set_desktop_icon(s(&app.desktop_icon));
            ui.set_desktop_icon_ok(std::path::Path::new(&app.desktop_icon).is_file());
            ui.set_has_shortcut(!crate::core::desktop::existing_entries(&app.st, &app.st.prefs.desktop_name).is_empty());
            ui.set_portable(app.st.prefs.portable);
            ui.set_portable_root(s(&app.st.prefs.portable_root));
            ui.set_portable_placeholder(s(app.st.default_portable_root().display().to_string()));
        }
    }
}

fn tk_item(lists: &mut Lists, key: &str, title: impl Into<String>, chip_text: impl Into<String>, tone: i32, text: impl Into<String>, acts: Vec<Action>, url: String) -> InfoItem {
    InfoItem {
        title: s(title.into()),
        chips: lists.list(&format!("tk-chip:{key}"), vec![chip(chip_text.into(), tone)]),
        text: s(text.into()),
        actions: lists.list(&format!("tk-act:{key}"), acts),
        url: s(url),
    }
}

fn toolkit_page(ui: &Ui, b: &mut Bridge) {
    let app = &b.app;
    let lists = &mut b.lists;
    let mut items: Vec<InfoItem> = Vec::new();
    let mut empty = String::new();
    let head: String;
    let note: String;
    match app.sub.as_str() {
        "doctor" => {
            head = "Crash diagnosis from the last session and the tools this PC needs.".into();
            note = "local checks".into();
            let failure = app.last_failure.clone().or_else(|| app.game.as_ref().and_then(|g| g.failed.clone()));
            let tail: Vec<String> = if !app.last_tail.is_empty() { app.last_tail.clone() } else { app.game.as_ref().map(|g| g.tail.iter().cloned().collect()).unwrap_or_default() };
            for (i, row) in crate::core::toolkit::diagnose_crash(failure.as_deref(), &tail).into_iter().enumerate() {
                let tone = match row.chips.first().map(String::as_str) {
                    Some("found") => BAD,
                    Some("idle") => MUTED,
                    Some("check log") => WARN,
                    _ => CYAN,
                };
                let mut acts = Vec::new();
                if let Some((label, act, arg)) = row.action {
                    acts.push(action(label, icon::WRENCH, act, arg, 0, true));
                }
                items.push(tk_item(lists, &format!("doc:{i}"), row.title, row.chips.join(""), tone, row.text, acts, String::new()));
            }
            for (i, row) in crate::core::toolkit::dependencies(&app.st, &app.hw).into_iter().enumerate() {
                let tone = if row.chips.first().map(String::as_str) == Some("ok") { GOOD } else { WARN };
                items.push(tk_item(lists, &format!("dep:{i}"), row.title, row.chips.join(""), tone, row.text.clone(), vec![action("Copy fix", icon::COPY, "copy-text", row.text, 0, true)], String::new()));
            }
        }
        "health" => {
            head = "Missing folders, unknown layouts, duplicate entries and per-build sizes.".into();
            note = format!("{} build(s)", app.st.library.installs.len());
            let findings = crate::core::toolkit::health(&app.st);
            if findings.is_empty() && app.st.library.installs.is_empty() {
                empty = "No builds in the library yet.".into();
            }
            for (i, f) in findings.into_iter().enumerate() {
                let tone = if f.level == "duplicate" { WARN } else { BAD };
                let acts = f.action.map(|(label, act, arg)| vec![action(label, icon::CHECK, act, arg, 0, true)]).unwrap_or_default();
                items.push(tk_item(lists, &format!("health:{i}"), f.title, f.level, tone, f.detail, acts, String::new()));
            }
            for (i, (name, bytes)) in crate::core::toolkit::space_breakdown(&app.st).into_iter().enumerate() {
                items.push(tk_item(lists, &format!("space:{i}"), format!("Space · {name}"), util::human_bytes(bytes), VIOLET, "Files in this build folder. Identical files across builds can be hard-linked to reclaim duplicate space.", vec![], String::new()));
            }
            items.push(tk_item(lists, "dedupe", "Hard-link duplicate files", "optimizer", CYAN, "Scans every library build, writes a SHA-256 check, and replaces byte-identical copies with hard links. Originals are never deleted; if linking fails the file is left untouched.", vec![action("Deduplicate library", icon::COPY, "space-dedupe", "", 4, !app.task_running())], String::new()));
        }
        "studio" => {
            head = "Mods/patch overlays, per-build settings migration, source builds and portable setup bundles.".into();
            note = "project-local".into();
            let active = app.st.library.active_install().cloned();
            items.push(tk_item(lists, "bundle", "Portable setup bundle", "export / import", CYAN, "One JSON file with sources, build profiles (Proton, wrapper, command, env, hooks), launcher settings and active settings.ini. GitHub tokens are never included, and import keeps this PC's paths/account.", vec![action("Export bundle…", icon::FLOPPY_DISK, "bundle-export", "", 0, true), action("Import bundle…", icon::DOWNLOAD_SIMPLE, "bundle-import", "", 0, true)], String::new()));
            if let Some(i) = &active {
                items.push(tk_item(lists, "mods-add", "Mods & patch overlays", "active build", CYAN, format!("Overlays for {}. Each archive is stored and hash-checked; enabling copies its files into the build and backs up replaced files so disabling restores them.", i.name), vec![action("Add mod archive…", icon::PLUS, "mod-add", &i.id, 4, true)], String::new()));
                let mods = crate::core::toolkit::list_mods(&app.st, &i.id);
                if mods.is_empty() {
                    items.push(tk_item(lists, "mods-none", format!("No mods for {}", i.name), "empty", MUTED, "Add a mod archive from Toolkit → Mods & bundle or the active build's Launch settings.", vec![], String::new()));
                }
                for (n, m) in mods.into_iter().enumerate() {
                    let acts = vec![
                        action(if m.enabled { "Disable" } else { "Enable" }, if m.enabled { icon::X } else { icon::CHECK }, "mod-toggle", format!("{}|{}|{}", i.id, m.id, if m.enabled { 0 } else { 1 }), if m.enabled { 2 } else { 4 }, true),
                        action("Remove", icon::TRASH, "mod-remove", format!("{}|{}", i.id, m.id), 3, true),
                    ];
                    items.push(tk_item(lists, &format!("mod:{n}"), format!("Mod · {}", m.name), if m.enabled { "enabled" } else { "disabled" }, if m.enabled { GOOD } else { MUTED }, format!("{} file(s) · hash {} · {}", m.files, m.hash, path_text(&m.dir)), acts, String::new()));
                }
            }
            for (n, i) in app.st.library.installs.iter().enumerate() {
                let is_source = matches!(i.layout, Layout::Source { .. }) || matches!(i.kind, InstallKind::Clone { .. });
                if is_source {
                    let prereqs = crate::core::toolkit::build_prereqs(i);
                    let missing: Vec<String> = prereqs.iter().filter(|p| !p.1).map(|p| p.0.clone()).collect();
                    let text = if prereqs.is_empty() { "No recognised build script yet; check build.sh / Cargo.toml / CMakeLists.txt / Makefile / package.json… or set a start command.".into() } else if missing.is_empty() { format!("Prerequisites ready: {}.", prereqs.iter().map(|p| p.0.clone()).collect::<Vec<_>>().join(", ")) } else { format!("Missing: {}. Install: {}.", missing.join(", "), prereqs.iter().filter(|p| !p.1).map(|p| format!("{} → {}", p.0, p.2)).collect::<Vec<_>>().join("; ")) };
                    let mut acts = Vec::new();
                    if crate::app::ops::build_method(i).is_some() {
                        acts.push(action("Build now", icon::HAMMER, "build-install", &i.id, 4, !app.task_running()));
                    }
                    items.push(tk_item(lists, &format!("src:{n}"), format!("Source build · {}", i.name), if missing.is_empty() { "ready" } else { "needs tools" }, if missing.is_empty() { GOOD } else { WARN }, text, acts, String::new()));
                } else if app.st.library.active.as_deref() != Some(i.id.as_str()) {
                    items.push(tk_item(lists, &format!("mig:{n}"), format!("Copy settings here · {}", i.name), "migrate", CYAN, "Copy the active build's settings.ini and launcher profile into this build.", vec![action("Copy active settings", icon::COPY, "migrate-settings", &i.id, 0, true)], String::new()));
                }
            }
        }
        "sync" => {
            head = "Sync save backup snapshots both ways with a folder (a synced drive or cloud folder) and manage source subscriptions.".into();
            note = if app.st.prefs.save_sync_dir.trim().is_empty() { "no folder".into() } else { path_text(&util::expand_path(&app.st.prefs.save_sync_dir)) };
            let backups = crate::core::saves::list_backups(&app.st);
            items.push(tk_item(lists, "sync-row", "Save snapshots sync", if app.st.prefs.save_sync_dir.trim().is_empty() { "not set" } else { "ready" }, if app.st.prefs.save_sync_dir.trim().is_empty() { WARN } else { GOOD }, format!("{} local backup(s). Newer zip snapshots win; nothing is deleted.", backups.len()), vec![action("Choose folder…", icon::FOLDER_OPEN, "save-sync-pick", "", 0, true), action("Sync now", icon::ARROWS_CLOCKWISE, "save-sync-now", "", 4, true), action("Snapshot now", icon::ARCHIVE_BOX, "save-snapshot", "", 0, true)], String::new()));
            for (n, src) in app.st.library.sources.iter().enumerate() {
                items.push(tk_item(lists, &format!("sub:{n}"), format!("Subscription · {}", src.name), src.channel_or_all(), CYAN, format!("{} · channel {} · auto-download {} · {}", src.repo, src.channel_or_all(), if src.auto_download { "on" } else { "off" }, if src.auto_download { "newest matching release installs beside the current one when checked" } else { "manual installs only" }), vec![action("Change channel", icon::BROADCAST, "source-channel", &src.id, 0, true), action(if src.auto_download { "Auto: on" } else { "Auto: off" }, icon::DOWNLOAD_SIMPLE, "source-auto", &src.id, 0, true), action("Open sources", icon::BOOKS, "go", "library|builds", 0, true)], String::new()));
            }
        }
        _ => {
            head = "Compare measured sessions, pick the fastest build and save a compatibility report for the community.".into();
            note = format!("{} session(s)", app.st.prefs.sessions.len());
            if let Some((id, text)) = crate::core::toolkit::bench_recommendation(&app.st) {
                items.push(tk_item(lists, "bench-best", "Measured leader", "recommended", GOOD, text, vec![action("Use this build", icon::CHECK, "activate-install", &id, 4, app.game.is_none())], String::new()));
            } else {
                items.push(tk_item(lists, "bench-none", "No benchmark comparison yet", "no sessions", MUTED, "Run a benchmark on one or more builds from the Performance page; the fastest average fps build will be recommended here.", vec![action("Run benchmark", icon::GAUGE, "benchmark", "", 4, app.game.is_none())], String::new()));
            }
            let report = crate::core::toolkit::report_markdown(&app.st, &app.hw, app.last_failure.as_deref(), &app.last_tail);
            items.push(tk_item(lists, "report", "Compatibility report", "ready", CYAN, "Hardware, build, Proton, failure reason and the last log lines. Copies it and saves a markdown file; the external button opens a pre-filled GitHub issue.", vec![action("Save & copy report", icon::COPY, "tk-report", "", 4, true)], crate::core::toolkit::report_url(&report)));
            items.push(tk_item(lists, "logb", "Launcher log bundle", "ready", MUTED, "Saves the current launcher/game log with build and Proton details for a bug report.", vec![action("Save log bundle", icon::FLOPPY_DISK, "log-bundle", "", 0, true)], String::new()));
            items.push(tk_item(lists, "cmd", "Command preview", "composer", CYAN, "Preview the exact launch command, working folder and environment with the active build's wrapper/proton/extra flags.", vec![action("Preview on Play page", icon::TERMINAL, "preview-plan", "", 0, true)], String::new()));
        }
    }
    ui.set_tk_head(s(head));
    ui.set_tk_note(s(note));
    ui.set_tk_empty(s(empty));
    ui.set_tk_items(lists.list("tk-items", items));
    let none: Vec<Action> = Vec::new();
    ui.set_tk_actions(lists.list("tk-actions", none));
}

fn help_page(ui: &Ui, b: &mut Bridge) {
    let app = &b.app;
    let lists = &mut b.lists;
    let links: Vec<Link> = help::LINKS.iter().map(|(l, u)| Link { label: s(l), url: s(u) }).collect();
    ui.set_help_links(lists.list("help-links", links));
    let sections: Vec<HelpSection> = help::search(&app.help_query).into_iter().map(|x| HelpSection { title: s(x.title), body: s(x.body) }).collect();
    ui.set_help_sections(lists.list("help-sections", sections));
    let q = app.help_query.trim().to_lowercase();
    let reference: Vec<HelpSection> = app
        .catalog
        .options
        .iter()
        .filter(|o| q.len() >= 2 && (o.key.contains(&q) || o.label.to_lowercase().contains(&q) || o.desc.to_lowercase().contains(&q)))
        .take(30)
        .map(|o| HelpSection {
            title: s(format!("{} ({}){}", o.label, o.key, o.env_var().map(|v| format!(" · {v}")).unwrap_or_default())),
            body: s(format!("{}\nValues: {}. {}", o.desc, o.values.join(", "), o.effect)),
        })
        .collect();
    ui.set_option_reference(lists.list("opt-ref", reference));
}
