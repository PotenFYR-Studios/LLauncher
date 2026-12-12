//! System tray for Linux and Windows.
//!
//! Linux uses a StatusNotifierItem (the KDE/freedesktop tray, via `ksni`), so
//! there is no GTK dependency and it works on KDE, GNOME with an extension and
//! most other desktops. Windows uses the native notification area (`tray-icon`).
//! The tray only posts actions to the app; all state stays on the UI thread.

/// What the user picked in the tray menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Hide,
    Play,
    Stop,
    ToggleMinimize,
    Quit,
}

pub struct Tray {
    /// A menu click that happened since the last poll.
    #[cfg(target_os = "linux")]
    shared: std::sync::Arc<LinuxShared>,
    #[cfg(target_os = "linux")]
    handle: ksni::blocking::Handle<LinuxTray>,

    #[cfg(windows)]
    _icon: tray_icon::TrayIcon,
    #[cfg(windows)]
    show_item: tray_icon::menu::MenuItem,
    #[cfg(windows)]
    hide_item: tray_icon::menu::MenuItem,
    #[cfg(windows)]
    play_item: tray_icon::menu::MenuItem,
    #[cfg(windows)]
    stop_item: tray_icon::menu::MenuItem,
    #[cfg(windows)]
    minimize_item: tray_icon::menu::CheckMenuItem,
    #[cfg(windows)]
    quit_item: tray_icon::menu::MenuItem,

    minimize: bool,
    running: bool,
}

impl Tray {
    /// Create the tray icon. `icon_png` is the launcher logo.
    pub fn start(
        ctx: std::sync::Arc<dyn Fn() + Send + Sync>,
        icon_png: &[u8],
        minimize: bool,
        running: bool,
    ) -> Result<Self, String> {
        #[cfg(target_os = "linux")]
        {
            start_linux(ctx, icon_png, minimize, running)
        }
        #[cfg(windows)]
        {
            let _ = ctx;
            return start_windows(icon_png, minimize, running);
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let _ = (ctx, icon_png, minimize, running);
            Err("the system tray is not implemented on this platform".into())
        }
    }

    /// Actions queued since the last call (usually zero or one).
    pub fn poll(&mut self) -> Vec<TrayAction> {
        let mut out = Vec::new();
        #[cfg(target_os = "linux")]
        {
            if let Ok(mut slot) = self.shared.action.lock()
                && let Some(action) = slot.take() {
                    out.push(action);
                }
        }
        #[cfg(windows)]
        {
            use tray_icon::menu::MenuEvent;
            while let Ok(event) = MenuEvent::receiver().try_recv() {
                if event.id() == self.show_item.id() {
                    out.push(TrayAction::Show);
                } else if event.id() == self.hide_item.id() {
                    out.push(TrayAction::Hide);
                } else if event.id() == self.play_item.id() {
                    out.push(TrayAction::Play);
                } else if event.id() == self.stop_item.id() {
                    out.push(TrayAction::Stop);
                } else if event.id() == self.minimize_item.id() {
                    out.push(TrayAction::ToggleMinimize);
                } else if event.id() == self.quit_item.id() {
                    out.push(TrayAction::Quit);
                }
            }
            while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
                if let tray_icon::TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                } = event
                {
                    out.push(TrayAction::Show);
                }
            }
        }
        out
    }


    pub fn set_minimize(&mut self, checked: bool) {
        if self.minimize == checked {
            return;
        }
        self.minimize = checked;
        #[cfg(target_os = "linux")]
        {
            let _ = self.handle.update(|tray| {
                tray.minimize
                    .store(checked, std::sync::atomic::Ordering::Relaxed)
            });
        }
        #[cfg(windows)]
        {
            let _ = self.minimize_item.set_checked(checked);
        }
    }

    pub fn set_game_running(&mut self, running: bool) {
        if self.running == running {
            return;
        }
        self.running = running;
        #[cfg(target_os = "linux")]
        {
            let _ = self.handle.update(|tray| {
                tray.running
                    .store(running, std::sync::atomic::Ordering::Relaxed)
            });
        }
        #[cfg(windows)]
        {
            let _ = self.play_item.set_enabled(!running);
            let _ = self.stop_item.set_enabled(running);
            let _ = self
                ._icon
                .set_tooltip(Some(if running { "LLauncher: game running" } else { "LLauncher" }));
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        {
            self.handle.shutdown().wait();
        }
    }
}

fn rgba(icon_png: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let image = image::load_from_memory(icon_png)
        .map_err(|e| format!("tray icon: {e}"))?
        .to_rgba8();
    Ok((image.as_raw().clone(), image.width(), image.height()))
}

#[cfg(target_os = "linux")]
fn start_linux(
    ctx: std::sync::Arc<dyn Fn() + Send + Sync>,
    icon_png: &[u8],
    minimize: bool,
    running: bool,
) -> Result<Tray, String> {
    use ksni::blocking::TrayMethods;
    let (rgba, width, height) = rgba(icon_png)?;
    let shared = std::sync::Arc::new(LinuxShared {
        action: std::sync::Mutex::new(None),
        repaint: Box::new(move || ctx()),
    });
    let service = LinuxTray {
        shared: shared.clone(),
        icon: ksni::Icon {
            width: width as i32,
            height: height as i32,
            data: argb(&rgba),
        },
        minimize: std::sync::atomic::AtomicBool::new(minimize),
        running: std::sync::atomic::AtomicBool::new(running),
    };
    let handle = service.spawn().map_err(|e| format!("tray: {e}"))?;
    Ok(Tray { shared, handle, minimize, running })
}

#[cfg(windows)]
fn start_windows(icon_png: &[u8], minimize: bool, running: bool) -> Result<Tray, String> {
    use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
    let (rgba, width, height) = rgba(icon_png)?;
    let icon = tray_icon::Icon::from_rgba(rgba, width, height)
        .map_err(|e| format!("tray icon: {e}"))?;
    let show_item = MenuItem::new("Show LLauncher", true, None);
    let hide_item = MenuItem::new("Hide launcher", true, None);
    let play_item = MenuItem::new("Play", !running, None);
    let stop_item = MenuItem::new("Stop game", running, None);
    let minimize_item = CheckMenuItem::new("Minimize to tray on launch", minimize, true, None);
    let quit_item = MenuItem::new("Quit LLauncher", true, None);
    let menu = Menu::new();
    menu.append_items(&[
        &show_item,
        &hide_item,
        &play_item,
        &stop_item,
        &minimize_item,
        &PredefinedMenuItem::separator(),
        &quit_item,
    ])
    .map_err(|e| format!("tray menu: {e}"))?;
    let icon = tray_icon::TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(if running { "LLauncher: game running" } else { "LLauncher" })
        .with_icon(icon)
        .build()
        .map_err(|e| format!("tray icon: {e}"))?;
    Ok(Tray {
        _icon: icon,
        show_item,
        hide_item,
        play_item,
        stop_item,
        minimize_item,
        quit_item,
        minimize,
        running,
    })
}

// ---------------------------------------------------------------------------
// Linux: StatusNotifierItem through ksni
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
struct LinuxShared {
    action: std::sync::Mutex<Option<TrayAction>>,
    repaint: Box<dyn Fn() + Send + Sync>,
}

#[cfg(target_os = "linux")]
struct LinuxTray {
    shared: std::sync::Arc<LinuxShared>,
    icon: ksni::Icon,
    minimize: std::sync::atomic::AtomicBool,
    running: std::sync::atomic::AtomicBool,
}

#[cfg(target_os = "linux")]
impl LinuxTray {
    fn act(&self, action: TrayAction) {
        // On Wayland the UI loop may be asleep while the window is minimized, so
        // the tray itself asks KWin to restore it before queueing the action.
        if matches!(action, TrayAction::Show | TrayAction::Play) {
            super::kwin::restore_window();
        }
        if let Ok(mut slot) = self.shared.action.lock() {
            *slot = Some(action);
        }
        (self.shared.repaint)();
    }

    fn item(&self, label: &str, action: TrayAction, enabled: bool) -> ksni::menu::StandardItem<Self> {
        ksni::menu::StandardItem {
            label: label.into(),
            enabled,
            activate: Box::new(move |tray: &mut LinuxTray| tray.act(action)),
            ..Default::default()
        }
    }
}

#[cfg(target_os = "linux")]
impl ksni::Tray for LinuxTray {
    fn id(&self) -> String {
        "llauncher".into()
    }

    fn title(&self) -> String {
        "LLauncher".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![self.icon.clone()]
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let running = self.running.load(std::sync::atomic::Ordering::Relaxed);
        ksni::ToolTip {
            title: "LLauncher".into(),
            description: if running {
                "GTA VI is running · click to show the launcher".into()
            } else {
                "Click to show the launcher".into()
            },
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        let running = self.running.load(std::sync::atomic::Ordering::Relaxed);
        let minimize = self.minimize.load(std::sync::atomic::Ordering::Relaxed);
        vec![
            self.item("Show LLauncher", TrayAction::Show, true).into(),
            self.item("Hide launcher", TrayAction::Hide, true).into(),
            self.item("Play", TrayAction::Play, !running).into(),
            self.item("Stop game", TrayAction::Stop, running).into(),
            MenuItem::Separator,
            CheckmarkItem {
                label: "Minimize to tray on launch".into(),
                checked: minimize,
                enabled: true,
                activate: Box::new(|tray: &mut LinuxTray| {
                    let now = !tray.minimize.load(std::sync::atomic::Ordering::Relaxed);
                    tray.minimize
                        .store(now, std::sync::atomic::Ordering::Relaxed);
                    tray.act(TrayAction::ToggleMinimize);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            self.item("Quit LLauncher", TrayAction::Quit, true).into(),
        ]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.act(TrayAction::Show);
    }
}

/// ARGB32 in network byte order, as the StatusNotifierItem spec expects.
#[cfg(target_os = "linux")]
fn argb(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for px in rgba.as_chunks::<4>().0 {
        out.extend_from_slice(&[px[3], px[0], px[1], px[2]]);
    }
    out
}
