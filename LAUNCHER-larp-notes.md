# Larp launcher (GUI)

`launcher/` is a native Rust launcher for this LarpCity package. It replaces the
hand-edited config workflow with one window:

- game path + pre-flight checks + one-click launch, live log
- upscalers (DLSS / FSR 4 / DittoSR), frame generation 2x to 6x (MVFG / FSR / DLSS),
  sharpening, Anti-Lag 2 / Reflex, even pacing, no-tearing, button prompts
- every `settings.ini` option, generated from the installed build's own comments
- resolution, borderless/fullscreen, HDR, HUD and FOV
- shader translation, DXIL validation, pipeline warm-up and cache cleanup
- isolated accounts (own settings, Proton prefix, saves, caches)
- one shared save vault for every build: link existing folders, automatic
  backups before launch, restore, export and import as plain zips
- PortWatch page: all tracked projects with milestones, fps, stability, stars,
  proof, blockers and takedown state; periodic updates, offline cache, Add /
  Add & clone / Use
- tray icon on Linux (StatusNotifierItem) and Windows (notification area):
  show/hide, play/stop, quit, and minimize-to-tray on launch (on by default,
  skipped when no tray host exists)
- GitHub builds: Linux / Windows NVIDIA / AMD / Arc, FULL and UPDATE, with
  SHA-256 verification, rollback archives and a recommendation for this machine
- desktop shortcut with the game icon, portable mode, storage cleanup,
  `larp recommend`, diagnostic bundle and searchable help

## Build

```bash
cd launcher
./build.sh          # or: cargo build --release
```

Windows: `.\build.ps1` (or `cargo build --release`).

## Run

```bash
./launcher/target/release/larp-launcher          # window
./launcher/target/release/larp-launcher --play   # window + launch
```

The launcher uses the same `bin/larp.exe` and `linux/` scripts as `run.sh`, so
the two keep working side by side. See [launcher/README.md](launcher/README.md)
for flags, portable mode and configuration details.
