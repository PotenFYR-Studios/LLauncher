//! One model for every option the launcher shows, and where a change goes.
//!
//! * An option the game reads from a `LARP_*` variable is kept in the launcher
//!   profile and passed at launch. linux.env and settings.ini stay untouched.
//! * An option that exists only in settings.ini (and resolution, whose
//!   variable can crash Series X builds) cannot be passed at launch. Changing
//!   it writes settings.ini, and the launcher says so on the row and in a toast.
//! * With "also write changes into my files" on, profile changes are also
//!   copied into settings.ini / linux.env.

use crate::core::profile::{self, Source};

use super::App;

/// Variables never passed at launch even though the layer reads them.
/// LARP_RESOLUTION: Series X builds allocate a fixed 4K backbuffer arena and
/// assert on lower sizes (docs/linux.md); the resolution lives in settings.ini.
pub const FILE_ONLY_VARS: &[&str] = &["LARP_RESOLUTION"];

/// Launcher-only variables that have no settings.ini entry: id, label,
/// description, values (first one is the layer's default), kind.
pub struct EnvOption {
    pub var: &'static str,
    pub label: &'static str,
    pub desc: &'static str,
    pub values: &'static [&'static str],
    pub kind: i32,
}

pub const ENV_OPTIONS: &[EnvOption] = &[
    // Layer options that normally come from settings.ini. They are listed here
    // so the rows still exist before the game has written settings.ini (first
    // start, a new account, an isolated build): otherwise the frame generator
    // (MVFG included), upscaler and the rest vanish from the launcher. When the
    // build's settings.ini has them, its own description and values win.
    EnvOption { var: "LARP_UPSCALER", label: "Upscaler", desc: "What upscales the picture: NVIDIA DLSS, AMD FSR or DittoSR, in place of the title's own (off).", values: &["default", "off", "dlss", "fsr", "dittosr"], kind: 0 },
    EnvOption { var: "LARP_UPSCALER_SCALE", label: "Upscaler mode", desc: "Render size while DLSS, FSR or DittoSR upscales.", values: &["default", "native", "ultra quality", "quality", "balanced", "performance", "ultra performance"], kind: 0 },
    EnvOption { var: "LARP_SHARPENING", label: "Upscaler sharpening", desc: "Sharpening of the upscaled picture.", values: &["default", "off", "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1"], kind: 0 },
    EnvOption { var: "LARP_TEXTURE_DETAIL", label: "Texture detail", desc: "Streamed textures one or two levels coarser than the title asks for.", values: &["default", "full", "1 level down", "2 levels down"], kind: 0 },
    EnvOption { var: "LARP_FRAME_GENERATION", label: "Frame generation", desc: "Pictures generated between the title's frames: 2x to 6x (FSR and DittoSR make one). Needs DLSS, FSR or DittoSR upscaling.", values: &["default", "off", "2x", "3x", "4x", "5x", "6x"], kind: 0 },
    EnvOption { var: "LARP_FRAME_GENERATOR", label: "Frame generator", desc: "What generates the frames: DLSS, FSR, MVFG (the layer's own: any card, up to 6x) or DittoSR's.", values: &["default", "dlss", "fsr", "mvfg", "ditto"], kind: 0 },
    EnvOption { var: "LARP_HDR", label: "HDR10 output", desc: "HDR output on an HDR display.", values: &["default", "off", "on"], kind: 0 },
    EnvOption { var: "LARP_PROMPTS", label: "Button prompts", desc: "auto follows the last input device, so touching the keyboard swaps pad icons for key caps. Pin it to your pad.", values: &["auto", "xbox", "playstation", "keys"], kind: 0 },
    EnvOption { var: "LARP_HIDE_PAD_CURSOR", label: "Hide cursor with controller", desc: "Hides the mouse pointer while you play with a controller.", values: &["0", "1"], kind: 1 },
    EnvOption { var: "LARP_CONTROLS", label: "Controls", desc: "pad locks out mouse and keyboard; mnk keeps both active.", values: &["auto", "pad", "mnk"], kind: 0 },
    EnvOption { var: "LARP_DISPLAY_MODE", label: "Window mode", desc: "Borderless is the friendliest for alt-tab and a second monitor.", values: &["borderless", "fullscreen", "window"], kind: 0 },
    EnvOption { var: "LARP_FRAME_RATE", label: "Frame-rate cap", desc: "The base rate the frame generator multiplies.", values: &["default", "30", "40", "60", "120", "240"], kind: 0 },
    EnvOption { var: "LARP_EVEN_PACING", label: "Even frame pacing", desc: "Generated frames never start early to catch up: steady frame times. The AMD-friendly pacer.", values: &["0", "1"], kind: 1 },
    EnvOption { var: "LARP_NO_TEARING", label: "No tearing", desc: "Holds the present for the vertical blank. A little latency for no tear line.", values: &["0", "1"], kind: 1 },
    EnvOption { var: "LARP_RADV_TRANSFER_QUEUE", label: "RADV transfer queue", desc: "Opt-in RADV transfer queue; lower frame times on RDNA 3/4 (Linux).", values: &["0", "1"], kind: 1 },
    EnvOption { var: "LARP_ANTILAG2", label: "AMD Anti-Lag 2", desc: "Radeon low-latency path. Steps aside while frame generation runs.", values: &["off", "on"], kind: 1 },
    EnvOption { var: "LARP_REFLEX", label: "NVIDIA Reflex", desc: "Starts the game tick as late as the card allows; boost holds the highest clock.", values: &["default", "off", "on", "boost"], kind: 0 },
    EnvOption { var: "LARP_PERF_OVERLAY", label: "Performance panel at start", desc: "F9 cycles the panel in game; this is only its start state.", values: &["default", "off", "small", "medium", "large"], kind: 0 },
    EnvOption { var: "LARP_PANEL_SCALE", label: "Panel scale", desc: "Size of the in-game panel, e.g. 0.8.", values: &[], kind: 2 },
    EnvOption { var: "LARP_PANEL_OPACITY", label: "Panel opacity", desc: "Opacity of the in-game panel, e.g. 0.85.", values: &[], kind: 2 },
];

/// settings.ini keys the launcher can still show (as their LARP_* variable)
/// when the build's settings.ini is missing or lacks them.
pub const INI_FALLBACK: &[(&str, &str)] = &[
    ("upscaler", "LARP_UPSCALER"),
    ("upscaler_mode", "LARP_UPSCALER_SCALE"),
    ("upscaler_sharpening", "LARP_SHARPENING"),
    ("texture_detail", "LARP_TEXTURE_DETAIL"),
    ("frame_generation", "LARP_FRAME_GENERATION"),
    ("frame_generator", "LARP_FRAME_GENERATOR"),
    ("frame_rate", "LARP_FRAME_RATE"),
    ("reflex", "LARP_REFLEX"),
    ("antilag2", "LARP_ANTILAG2"),
    ("hdr", "LARP_HDR"),
];

/// An option id as the UI passes it around.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptKey {
    /// settings.ini key
    Ini(String),
    /// LARP_* (or any) environment variable
    Env(String),
    /// the active non-Larp build's own option file
    Build(String),
}

impl OptKey {
    pub fn parse(id: &str) -> Option<Self> {
        let (kind, key) = id.split_once(':')?;
        match kind {
            "ini" => Some(OptKey::Ini(key.into())),
            "env" => Some(OptKey::Env(key.into())),
            "build" => Some(OptKey::Build(key.into())),
            _ => None,
        }
    }
}

/// Everything a row needs to be drawn.
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct OptView {
    pub id: String,
    pub label: String,
    pub desc: String,
    pub values: Vec<String>,
    pub value: String,
    pub source: String,
    pub source_tone: i32,
    pub restart: bool,
    pub enabled: bool,
    pub reason: String,
    pub kind: i32,
    pub resettable: bool,
    pub changed: bool,
    /// linux.env hides a different value set in settings.ini.
    pub conflict: String,
    /// The settings.ini value, offered as a one-click launcher value.
    pub fix_value: String,
}

/// A value set in settings.ini that linux.env overrides at launch.
pub struct Shadow {
    pub var: String,
    pub label: String,
    pub ini_value: String,
    pub env_value: String,
}

fn source_tone(source: Source) -> i32 {
    match source {
        Source::Launcher => 4,
        Source::EnvFile => 7,
        Source::Settings => 5,
        Source::Default => 0,
    }
}

fn toggle_kind(values: &[String]) -> bool {
    values.len() == 2 && values.iter().all(|v| matches!(v.as_str(), "on" | "off" | "0" | "1"))
}

impl App {
    /// A readable name for a launch variable: the option's own label when the
    /// build describes it, otherwise the variable name in words.
    pub fn var_label(&self, var: &str) -> String {
        if let Some(o) = ENV_OPTIONS.iter().find(|o| o.var == var) {
            return o.label.to_string();
        }
        if let Some(label) = self.ini_key_for(var).and_then(|k| self.catalog.get(&k).map(|o| o.label.clone())).filter(|l| !l.trim().is_empty()) {
            return label;
        }
        let words = var.trim_start_matches("LARP_").replace('_', " ").to_lowercase();
        let mut chars = words.chars();
        chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
    }

    /// The settings.ini key a variable overrides, if the build has one.
    pub fn ini_key_for(&self, var: &str) -> Option<String> {
        profile::ini_key_for(&self.catalog, var)
    }

    /// The value a launch uses for a variable (launcher > linux.env > settings.ini).
    pub fn effective(&self, var: &str) -> Option<String> {
        let key = self.ini_key_for(var);
        let value = profile::resolve(&self.st.prefs.overrides, &self.env, &self.catalog, var, key.as_deref()).value?;
        if let Some(key) = key.as_deref()
            && let Some(opt) = self.catalog.get(key)
            && !opt.values.is_empty()
            && !value.eq_ignore_ascii_case("default")
            && !opt.values.iter().any(|v| v.eq_ignore_ascii_case(&value))
        {
            return None;
        }
        Some(value)
    }

    /// Value of a settings.ini option as the launch will see it.
    pub fn effective_ini(&self, key: &str) -> Option<String> {
        let opt = self.catalog.get(key)?;
        match opt.env_var().filter(|v| !FILE_ONLY_VARS.contains(&v.as_str())) {
            Some(var) => profile::resolve(&self.st.prefs.overrides, &self.env, &self.catalog, &var, Some(key)).value,
            None => (!opt.is_default()).then(|| opt.value.clone()),
        }
    }

    /// settings.ini values that linux.env silently overrides (and the launcher
    /// profile does not), e.g. `frame_generator = fsr` vs `LARP_FRAME_GENERATOR=mvfg`.
    pub fn shadowed_ini(&self) -> Vec<Shadow> {
        self.catalog
            .options
            .iter()
            .filter(|o| !o.is_default())
            .filter_map(|o| {
                let var = o.env_var().filter(|v| !FILE_ONLY_VARS.contains(&v.as_str()))?;
                if self.st.prefs.overrides.contains_key(&var) {
                    return None;
                }
                let env_value = self.env.get(&var)?.to_string();
                (!env_value.eq_ignore_ascii_case(&o.value)).then(|| Shadow {
                    var,
                    label: o.label.clone(),
                    ini_value: o.value.clone(),
                    env_value,
                })
            })
            .collect()
    }

    /// Put every shadowed settings.ini value into the launcher profile, so the
    /// launch uses what the user set in the game's settings. No file is edited.
    pub fn use_ini_values(&mut self) -> usize {
        let shadows = self.shadowed_ini();
        for sh in &shadows {
            self.st.prefs.overrides.insert(sh.var.clone(), sh.ini_value.clone());
        }
        if !shadows.is_empty() {
            self.st.save_prefs();
        }
        shadows.len()
    }

    /// A row for the option with this id (`ini:upscaler`, `env:LARP_PROMPTS`).
    /// An env option is shown as its settings.ini option when the build has one.
    pub fn opt_view(&self, id: &str) -> Option<OptView> {
        let mut view = self.opt_view_raw(id)?;
        // FSR's and DittoSR's generators make one frame (2x): asking for 3x-6x
        // with them silently runs 2x. Say so on the generator row.
        if view.conflict.is_empty() && (view.id == "ini:frame_generator" || view.id == "env:LARP_FRAME_GENERATOR") {
            let generation = self.effective("LARP_FRAME_GENERATION").unwrap_or_default();
            if crate::core::presets::one_frame_generator(&view.value)
                && matches!(generation.as_str(), "3x" | "4x" | "5x" | "6x")
                && view.values.iter().any(|v| v == "mvfg")
            {
                view.conflict = format!("{} makes one frame (2x), so {generation} runs as 2x. MVFG makes up to 6x on any card.", view.value.to_uppercase());
                view.fix_value = "mvfg".into();
            }
        }
        Some(view)
    }

    fn opt_view_raw(&self, id: &str) -> Option<OptView> {
        match OptKey::parse(id)? {
            OptKey::Ini(key) => self.ini_view(&key).or_else(|| {
                let (_, var) = INI_FALLBACK.iter().find(|(k, _)| *k == key)?;
                self.env_view(var)
            }),
            OptKey::Env(var) => match self.ini_key_for(&var) {
                Some(key) if !FILE_ONLY_VARS.contains(&var.as_str()) => self.ini_view(&key),
                _ => self.env_view(&var),
            },
            OptKey::Build(_) => None,
        }
    }

    fn ini_view(&self, key: &str) -> Option<OptView> {
        let opt = self.catalog.get(key)?;
        let var = opt.env_var().filter(|v| !FILE_ONLY_VARS.contains(&v.as_str()));
        let mut values = opt.values.clone();
        let (mut value, mut source, enabled, reason) = match &var {
            Some(var) => {
                let r = profile::resolve(&self.st.prefs.overrides, &self.env, &self.catalog, var, Some(key));
                let supported = self.caps.supports(var);
                (
                    r.value.unwrap_or_else(|| "default".into()),
                    r.source,
                    supported,
                    if supported { String::new() } else { self.caps.why_not(var) },
                )
            }
            None => (
                opt.value.clone(),
                if opt.is_default() { Source::Default } else { Source::Settings },
                true,
                String::new(),
            ),
        };
        // A value saved for another fork (e.g. MVFG on a build without it) is
        // not applied at launch; show the build's own default instead of a
        // stale selection.
        if !values.is_empty()
            && !value.eq_ignore_ascii_case("default")
            && !values.iter().any(|v| v.eq_ignore_ascii_case(&value))
        {
            value = "default".into();
            source = Source::Default;
        }
        // A free-text option (a path, a number) has no list: keep it a text field.
        if !values.is_empty() && !value.is_empty() && !values.iter().any(|v| v.eq_ignore_ascii_case(&value)) {
            values.insert(0, value.clone());
        }
        let kind = if values.is_empty() { 2 } else if toggle_kind(&values) { 1 } else { 0 };
        let (conflict, fix_value) = match &var {
            Some(var) if source == Source::EnvFile && !opt.is_default() && !opt.value.eq_ignore_ascii_case(&value) => (
                format!("Your settings.ini says {}, but linux.env's {var}={value} wins at launch.", opt.value),
                opt.value.clone(),
            ),
            _ => (String::new(), String::new()),
        };
        let mut desc = opt.desc.clone();
        if var.is_none() {
            // Cannot be passed at launch: say plainly that a change edits the file.
            desc = format!("Changing this writes settings.ini. {desc}");
        }
        Some(OptView {
            id: format!("ini:{key}"),
            label: opt.label.clone(),
            desc,
            source: if var.is_none() && source != Source::Default { "writes settings.ini".into() } else { source.label().into() },
            source_tone: if var.is_none() { 2 } else { source_tone(source) },
            restart: opt.needs_restart(),
            enabled,
            reason,
            kind,
            resettable: source == Source::Launcher,
            changed: source != Source::Default,
            values,
            value,
            conflict,
            fix_value,
        })
    }

    fn env_view(&self, var: &str) -> Option<OptView> {
        let def = ENV_OPTIONS.iter().find(|o| o.var == var);
        let r = profile::resolve(&self.st.prefs.overrides, &self.env, &self.catalog, var, None);
        let default = def.and_then(|d| d.values.first()).map(|s| s.to_string()).unwrap_or_default();
        let value = r.value.clone().unwrap_or_else(|| default.clone());
        let mut values: Vec<String> = def.map(|d| d.values.iter().map(|s| s.to_string()).collect()).unwrap_or_default();
        if !values.is_empty() && !values.contains(&value) {
            values.insert(0, value.clone());
        }
        let supported = self.caps.supports(var);
        Some(OptView {
            id: format!("env:{var}"),
            label: def.map(|d| d.label.to_string()).unwrap_or_else(|| var.to_string()),
            desc: def.map(|d| d.desc.to_string()).unwrap_or_default(),
            values,
            value,
            source: r.source.label().into(),
            source_tone: source_tone(r.source),
            restart: true,
            enabled: supported,
            reason: if supported { String::new() } else { self.caps.why_not(var) },
            kind: def.map(|d| d.kind).unwrap_or(2),
            resettable: r.source == Source::Launcher,
            changed: r.source != Source::Default,
            conflict: String::new(),
            fix_value: String::new(),
        })
    }

    /// The user changed an option in the UI.
    pub fn set_option(&mut self, id: &str, value: &str) {
        let Some(key) = OptKey::parse(id) else { return };
        match key {
            OptKey::Ini(key) => {
                let Some(opt) = self.catalog.get(&key).cloned() else { return };
                match opt.env_var().filter(|v| !FILE_ONLY_VARS.contains(&v.as_str())) {
                    Some(var) => {
                        self.set_profile(&var, value, Some(&key));
                        self.toast_tone(format!("{} = {value} (launcher profile; your files are unchanged).", opt.label), 1);
                    }
                    None => {
                        let value = match value.trim() {
                            "" => "default",
                            v => v,
                        };
                        if self.write_setting(&key, value) {
                            self.toast_tone(
                                format!("{} = {value}: written to settings.ini (it cannot be passed at launch).", opt.label),
                                2,
                            );
                        }
                    }
                }
            }
            OptKey::Env(var) => {
                if let Some(ini) = self.ini_key_for(&var).filter(|_| !FILE_ONLY_VARS.contains(&var.as_str())) {
                    return self.set_option(&format!("ini:{ini}"), value);
                }
                let toggle = ENV_OPTIONS.iter().find(|o| o.var == var).map(|o| o.kind == 1).unwrap_or(false);
                let value = if toggle {
                    let on = matches!(value, "on" | "1" | "true");
                    let pair = ENV_OPTIONS.iter().find(|o| o.var == var).map(|o| o.values).unwrap_or(&["0", "1"]);
                    if on { pair[1] } else { pair[0] }.to_string()
                } else {
                    value.trim().to_string()
                };
                if !toggle && ENV_OPTIONS.iter().any(|o| o.var == var && o.kind == 2) && !value.is_empty() && value.parse::<f32>().is_err() {
                    self.toast_tone(format!("“{value}” is not a number."), 3);
                    return;
                }
                self.set_profile(&var, &value, None);
                self.toast_tone(format!("{var} = {value} (launcher profile; your files are unchanged)."), 1);
            }
            OptKey::Build(key) => {
                let Some(schema) = self.caps.schema.clone() else { return };
                let v = value.trim();
                let v = (!v.is_empty() && v != "(default)").then_some(v);
                match crate::core::buildcfg::write_value(&schema.values_path, &key, v) {
                    Ok(()) => self.toast_tone(
                        format!("{key} = {}, written to {}.", v.unwrap_or("default"), schema.values_path.display()),
                        2,
                    ),
                    Err(e) => self.toast(format!("Could not write {}: {e}", schema.values_path.display())),
                }
            }
        }
    }

    /// Put an option back to "whatever the files say".
    pub fn reset_option(&mut self, id: &str) {
        let var = match OptKey::parse(id) {
            Some(OptKey::Env(var)) => var,
            Some(OptKey::Ini(key)) => match self.catalog.get(&key).and_then(|o| o.env_var()) {
                Some(var) => var,
                None => return,
            },
            Some(OptKey::Build(key)) => {
                return self.set_option(&format!("build:{key}"), "");
            }
            None => return,
        };
        if self.st.prefs.overrides.remove(&var).is_some() {
            self.st.save_prefs();
            self.facts.at = None;
            self.toast_tone(format!("{var} now comes from your files again."), 5);
        }
    }

    /// Store a launcher value. "default" (or empty) removes it, so the files decide.
    pub fn set_profile(&mut self, var: &str, value: &str, ini_key: Option<&str>) {
        let value = value.trim();
        if value.is_empty() || value == "default" {
            self.st.prefs.overrides.remove(var);
        } else {
            self.st.prefs.overrides.insert(var.to_string(), value.to_string());
        }
        self.st.save_prefs();
        self.facts.at = None;
        if self.st.prefs.write_config {
            self.mirror_to_files(var, value, ini_key);
        }
    }

    /// Opt-in: copy one launcher value into settings.ini or linux.env.
    fn mirror_to_files(&mut self, var: &str, value: &str, ini_key: Option<&str>) {
        let ini_key = ini_key.map(str::to_string).or_else(|| self.ini_key_for(var));
        match ini_key {
            Some(key) => {
                let v = if value.is_empty() { "default" } else { value };
                self.write_setting(&key, v);
            }
            None => {
                self.env.set(var, (!value.is_empty() && value != "default").then_some(value));
                if let Err(err) = self.env.save() {
                    self.toast(format!("Could not write {}: {err}", self.st.linux_env.display()));
                }
            }
        }
    }

    /// Write one settings.ini option, keeping a backup of the file as it was
    /// before the launcher first touched it.
    pub fn write_setting(&mut self, key: &str, value: &str) -> bool {
        let Some(path) = self.st.settings_ini() else {
            self.toast_tone("No settings.ini yet: start the game once so the layer writes it.", 2);
            return false;
        };
        if !self.settings_backup_done {
            let backup = path.with_extension("ini.launcher-backup");
            if !backup.exists() {
                let _ = std::fs::copy(&path, &backup);
            }
            self.settings_backup_done = true;
        }
        if !self.catalog.set(key, value) {
            return false;
        }
        match self.catalog.save() {
            Ok(()) => {
                self.catalog_stamp = super::file_stamp(Some(path));
                self.facts.at = None;
                true
            }
            Err(err) => {
                self.toast(format!("Could not save settings.ini: {err}"));
                false
            }
        }
    }

    /// Copy the whole launcher profile into the user's files (asked for).
    pub fn export_profile(&mut self) {
        let entries: Vec<(String, String)> = self.st.prefs.overrides.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let mut ini = 0;
        let mut env = 0;
        for (var, value) in entries {
            match self.ini_key_for(&var) {
                Some(key) => {
                    if self.write_setting(&key, &value) {
                        ini += 1;
                    }
                }
                None => {
                    self.env.set(&var, Some(&value));
                    env += 1;
                }
            }
        }
        if env > 0
            && let Err(err) = self.env.save() {
                self.toast(format!("Could not write {}: {err}", self.st.linux_env.display()));
                return;
            }
        self.toast_tone(
            format!("Modified your files: {ini} values written to settings.ini, {env} to a marked block in linux.env."),
            2,
        );
    }
}
