//! Non-UI logic: builds, the library, hardware probing, launching, settings,
//! saves and the shared helpers. Nothing in here draws.

pub mod buildcfg;
pub mod builds;
pub mod cleanup;
pub mod components;
pub mod cross;
pub mod desktop;
pub mod disk;
pub mod envcfg;
pub mod gamepad;
pub mod hardware;
pub mod help;
pub mod icon;
pub mod instance;
pub mod kwin;
pub mod launch;
pub mod learn;
pub mod library;
pub mod platform;
pub mod perf;
pub mod presets;
pub mod portwatch;
pub mod procs;
pub mod profile;
pub mod runtime_pack;
pub mod saves;
pub mod settings;
pub mod smart;
pub mod state;
pub mod theme;
pub mod toolkit;
pub mod tray;
pub mod util;
