//! The Slint window: builds the view from `App` and turns clicks into calls.
//!
//! A timer polls the controller a few times a second. Chrome (status bar,
//! log, toast, dialogs) is refreshed every tick; the page itself is rebuilt
//! after an action and every few seconds, and lists are diffed row by row so
//! open combo boxes and text fields are not disturbed.
//!
//! While the window is hidden or minimized the timer slows to once a second
//! and nothing is drawn or rebuilt, so the launcher costs next to nothing
//! while a game runs.

mod actions;
mod view;

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, Model, ModelRc, VecModel};

use crate::app::{App, WindowCmd};

slint::include_modules!();

/// Persistent list models, keyed by where they appear. Reusing the same model
/// and updating only the rows that changed keeps widget state intact.
#[derive(Default)]
pub struct Lists {
    map: HashMap<String, Rc<dyn Any>>,
}

impl Lists {
    pub fn list<T: Clone + PartialEq + 'static>(&mut self, key: &str, items: Vec<T>) -> ModelRc<T> {
        let entry = self.map.entry(key.to_string()).or_insert_with(|| Rc::new(VecModel::<T>::default()) as Rc<dyn Any>);
        let model = match entry.clone().downcast::<VecModel<T>>() {
            Ok(m) => m,
            Err(_) => {
                let m = Rc::new(VecModel::<T>::default());
                *entry = m.clone();
                m
            }
        };
        let old = model.row_count();
        for (i, item) in items.iter().enumerate() {
            if i < old {
                if model.row_data(i).as_ref() != Some(item) {
                    model.set_row_data(i, item.clone());
                }
            } else {
                model.push(item.clone());
            }
        }
        for i in (items.len()..old).rev() {
            model.remove(i);
        }
        ModelRc::from(model)
    }

    /// Plain string lists (combo box entries) shared by content.
    pub fn strings(&mut self, key: &str, items: &[String]) -> ModelRc<slint::SharedString> {
        self.list(key, items.iter().map(|s| s.into()).collect())
    }
}

pub struct Bridge {
    pub app: App,
    pub lists: Lists,
    pub dirty: bool,
    pub built_at: Option<Instant>,
    pub built_where: String,
    pub log_len: usize,
    pub log_key: String,
    /// Palette + motion settings currently in the window ("theme|anim|effects").
    pub look: String,
    /// Background light phase (0..1) and page fade-in progress (0..1).
    pub phase: f32,
    pub enter: f32,
}

/// Timer period while the window is on screen, and while it is hidden.
const FAST_TICK: u64 = 120;
const SLOW_TICK: u64 = 1000;

pub fn run(autostart: bool, snapshot: Option<std::path::PathBuf>) -> Result<(), String> {
    let _ = slint::set_xdg_app_id("llauncher");
    let window = MainWindow::new().map_err(|e| format!("could not open the window: {e}"))?;

    let weak = window.as_weak();
    let waker: crate::app::Waker = std::sync::Arc::new(move || {
        let weak = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(w) = weak.upgrade() {
                w.window().request_redraw();
            }
        });
    });
    let app = App::new(autostart, waker);
    let bridge = Rc::new(RefCell::new(Bridge {
        app,
        lists: Lists::default(),
        dirty: true,
        built_at: None,
        built_where: String::new(),
        log_len: 0,
        log_key: String::new(),
        look: String::new(),
        phase: 0.0,
        enter: 1.0,
    }));

    actions::connect(&window, &bridge);
    view::sync(&window, &mut bridge.borrow_mut());

    let timer = Rc::new(slint::Timer::default());
    {
        let weak = window.as_weak();
        let bridge = bridge.clone();
        let timer_ref = Rc::downgrade(&timer);
        let mut interval = Duration::from_millis(FAST_TICK);
        timer.start(slint::TimerMode::Repeated, interval, move || {
            let Some(window) = weak.upgrade() else { return };
            let Ok(mut b) = bridge.try_borrow_mut() else { return };
            let hidden = !window.window().is_visible() || window.window().is_minimized();
            if b.app.window_hidden && !hidden {
                b.dirty = true; // back on screen: rebuild what changed meanwhile
            }
            b.app.window_hidden = hidden;
            b.app.poll();
            if !hidden {
                view::sync(&window, &mut b);
            }
            let want = Duration::from_millis(if hidden { SLOW_TICK } else { FAST_TICK });
            if want != interval
                && let Some(t) = timer_ref.upgrade()
            {
                interval = want;
                t.set_interval(want);
            }
            let cmds: Vec<WindowCmd> = std::mem::take(&mut b.app.window_cmds);
            drop(b);
            for cmd in cmds {
                match cmd {
                    WindowCmd::Hide => {
                        let _ = window.hide();
                    }
                    WindowCmd::Show => {
                        let _ = window.show();
                        window.window().set_minimized(false);
                    }
                    WindowCmd::Quit => {
                        let _ = slint::quit_event_loop();
                    }
                }
            }
        });
    }

    // Ambient light and the page fade-in. Two property writes per tick, and
    // nothing at all while the window is hidden or motion is off.
    // LLAUNCHER_SNAPSHOT_PHASE=<0..1> pins the background light, so two runs
    // of the snapshot aid produce frames that differ only by the phase.
    let pinned_phase = std::env::var("LLAUNCHER_SNAPSHOT_PHASE").ok().and_then(|v| v.parse::<f32>().ok());
    if let Some(p) = pinned_phase {
        window.global::<Ui>().set_phase(p.clamp(0.0, 1.0));
    }
    let ambience = slint::Timer::default();
    {
        let weak = window.as_weak();
        let bridge = bridge.clone();
        ambience.start(slint::TimerMode::Repeated, Duration::from_millis(33), move || {
            let Some(window) = weak.upgrade() else { return };
            let Ok(mut b) = bridge.try_borrow_mut() else { return };
            if !window.window().is_visible() || window.window().is_minimized() {
                return;
            }
            let ui = window.global::<Ui>();
            if b.enter < 1.0 {
                b.enter = if b.app.st.prefs.animations { (b.enter + 0.12).min(1.0) } else { 1.0 };
                ui.set_enter(b.enter);
            }
            if let Some(p) = pinned_phase {
                b.phase = p;
                ui.set_phase(p);
            } else if b.app.st.prefs.animations && b.app.st.prefs.effects > 0.0 {
                b.phase = (b.phase + 0.005) % 1.0;
                ui.set_phase(b.phase);
            }
        });
    }

    // Closing the window quits, unless the tray keeps the launcher around
    // while the game runs.
    {
        let bridge = bridge.clone();
        window.window().on_close_requested(move || {
            let mut b = bridge.borrow_mut();
            let playing = b.app.game.is_some() || !b.app.side_games.is_empty();
            if playing && b.app.tray.is_some() {
                b.app.auto_hidden = true;
                b.app.toast_tone("The launcher keeps running in the tray while a game runs.", 5);
                return slint::CloseRequestResponse::HideWindow;
            }
            if !b.app.side_games.is_empty() || b.app.game.is_some() {
                // No tray to hide in: closing would stop the games, so ask.
                b.app.ask(
                    "Quit and stop the games?",
                    "A game started from LLauncher is still running. Quitting stops it (unsaved progress is lost). Minimize the window instead to keep playing.",
                    "Quit and stop",
                    crate::app::ConfirmAction::QuitAndStop,
                );
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            b.app.quit();
            let _ = slint::quit_event_loop();
            slint::CloseRequestResponse::HideWindow
        });
    }

    window.show().map_err(|e| e.to_string())?;
    if let Some(dir) = snapshot {
        snapshot_pages(&window, &bridge, dir);
    }
    slint::run_event_loop_until_quit().map_err(|e| e.to_string())?;
    bridge.borrow_mut().app.st.save_prefs();
    Ok(())
}

/// Development aid (LLAUNCHER_SNAPSHOT=dir): render every page to PNG, then quit.
fn snapshot_pages(window: &MainWindow, bridge: &Rc<RefCell<Bridge>>, dir: std::path::PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    // LLAUNCHER_SNAPSHOT_HEIGHT=<px> renders taller pages, to check what is
    // below the fold.
    if let Some(h) = std::env::var("LLAUNCHER_SNAPSHOT_HEIGHT").ok().and_then(|v| v.parse::<f32>().ok()) {
        window.window().set_size(slint::LogicalSize::new(1320.0, h.clamp(600.0, 6000.0)));
    }
    // LLAUNCHER_SNAPSHOT_VIEW=lab renders the PortWatch tab that asks for it
    // (projects / lab / more), to check a page's inner views.
    if let Ok(view) = std::env::var("LLAUNCHER_SNAPSHOT_VIEW") {
        bridge.borrow_mut().app.portwatch_view = view;
    }
    let mut shots: Vec<(String, String)> = Vec::new();
    for (page, _, subs) in crate::app::PAGES {
        if subs.is_empty() {
            shots.push((page.to_string(), String::new()));
        }
        for (sub, _) in subs.iter() {
            shots.push((page.to_string(), sub.to_string()));
        }
    }
    let weak = window.as_weak();
    let bridge = bridge.clone();
    let index = Rc::new(RefCell::new(0usize));
    let last_tab = bridge.borrow().app.st.prefs.last_tab.clone();
    // Screenshots show the pages, not the log drawer; the setting is restored.
    let show_log = std::mem::replace(&mut bridge.borrow_mut().app.st.prefs.show_log, false);
    let timer = Box::leak(Box::new(slint::Timer::default()));
    // Give background work (hardware, components) a moment before the first shot.
    let started = Instant::now();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(700), move || {
        if started.elapsed() < Duration::from_secs(3) {
            return;
        }
        let Some(window) = weak.upgrade() else { return };
        let i = *index.borrow();
        if i > 0 {
            let (page, sub) = &shots[i - 1];
            // The page fade-in is still running a beat after a navigation and
            // would leave every shot dimmer than the real window.
            let ui = window.global::<Ui>();
            let enter = ui.get_enter();
            ui.set_enter(1.0);
            let shot = window.window().take_snapshot();
            ui.set_enter(enter);
            if let Ok(shot) = shot {
                let name = if sub.is_empty() { page.clone() } else { format!("{page}-{sub}") };
                let path = dir.join(format!("{name}.png"));
                let img = image::RgbaImage::from_raw(shot.width(), shot.height(), shot.as_bytes().to_vec());
                if let Some(img) = img {
                    let _ = img.save(&path);
                }
            }
        }
        if i >= shots.len() {
            let mut b = bridge.borrow_mut();
            b.app.st.prefs.last_tab = last_tab.clone();
            b.app.st.prefs.show_log = show_log;
            b.app.st.save_prefs();
            let _ = slint::quit_event_loop();
            return;
        }
        let (page, sub) = shots[i].clone();
        {
            let mut b = bridge.borrow_mut();
            b.app.navigate(&page, &sub);
            // LLAUNCHER_SNAPSHOT_TOAST=<text> keeps a toast on screen, to check its layout.
            if let Ok(text) = std::env::var("LLAUNCHER_SNAPSHOT_TOAST") {
                b.app.toast_tone(text, 1);
            }
            b.dirty = true;
            view::sync(&window, &mut b);
        }
        *index.borrow_mut() = i + 1;
    });
}
