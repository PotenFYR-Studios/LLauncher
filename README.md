<!-- markdownlint-disable -->
<div align="center">

<img src="https://capsule-render.vercel.app/api?type=waving&color=0:ff4f8b,50:9b5cf6,100:5b8def&height=220&section=header&text=LLauncher&fontSize=52&fontColor=ffffff&fontAlignY=34&desc=Profiles%20%C2%B7%20Graphics%20%C2%B7%20Components%20%C2%B7%20Builds%20%C2%B7%20Saves%20%E2%80%94%20one%20native%20launcher&descSize=18&descAlignY=55&animation=twinkling" width="100%" alt="LLauncher banner"/>

<img src="assets/logo-256.png" width="96" alt="LLauncher logo">

[![GitHub](https://img.shields.io/badge/GitHub-PotenFYR--Studios-181717?style=for-the-badge&logo=github&logoColor=white&labelColor=1c1e26)](https://github.com/PotenFYR-Studios/LLauncher)
[![Discord](https://img.shields.io/badge/Discord-Join%20us-5865F2?style=for-the-badge&logo=discord&logoColor=white&labelColor=1c1e26)](https://discord.com/invite/zUaN2FPBec)
[![Website](https://img.shields.io/badge/Website-potenfyr.in-8b5cf6?style=for-the-badge&logo=googlechrome&logoColor=white&labelColor=1c1e26)](https://potenfyr.in)
[![Releases](https://img.shields.io/github/v/release/PotenFYR-Studios/LLauncher?style=for-the-badge&logo=github&logoColor=white&labelColor=1c1e26&color=ff4f8b)](https://github.com/PotenFYR-Studios/LLauncher/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/PotenFYR-Studios/LLauncher/total?style=for-the-badge&logo=github&logoColor=white&labelColor=1c1e26&color=5b8def)](https://github.com/PotenFYR-Studios/LLauncher/releases)
[![View](https://komarev.com/ghpvc/?username=PotenFYR-Studios-LLauncher&color=ff4f8b&style=for-the-badge&label=VIEW&labelColor=1c1e26)](https://github.com/PotenFYR-Studios/LLauncher)

[![CI](https://img.shields.io/github/actions/workflow/status/PotenFYR-Studios/LLauncher/ci.yml?branch=main&style=flat-square&logo=githubactions&logoColor=white&label=CI&color=2ea043&labelColor=1c1e26)](https://github.com/PotenFYR-Studios/LLauncher/actions/workflows/ci.yml)
[![Release build](https://img.shields.io/github/actions/workflow/status/PotenFYR-Studios/LLauncher/release.yml?branch=main&style=flat-square&logo=githubactions&logoColor=white&label=release&color=2ea043&labelColor=1c1e26)](https://github.com/PotenFYR-Studios/LLauncher/actions/workflows/release.yml)
[![Platforms](https://img.shields.io/badge/platforms-Linux%20%C2%B7%20Windows%20%C2%B7%20x86__64%2FARM64-9b5cf6?style=flat-square&labelColor=1c1e26)](#-install)
[![Rust](https://img.shields.io/badge/Rust-2024%20edition-dea584?style=flat-square&logo=rust&logoColor=white&labelColor=1c1e26)](https://www.rust-lang.org)
[![Slint](https://img.shields.io/badge/UI-Slint%201.19-2379f4?style=flat-square&labelColor=1c1e26)](https://slint.dev)
[![Unofficial](https://img.shields.io/badge/fan--made-unofficial-6e7681?style=flat-square&labelColor=1c1e26)](#%EF%B8%8F-legal-notice)
[![license](https://img.shields.io/badge/License-Apache--2.0%20%2B%20Commons%20Clause-ff4f8b.svg?style=flat-square&labelColor=1c1e26)](LICENSE)

[![Typing SVG](https://readme-typing-svg.demolab.com?font=Fira+Code&weight=600&size=20&pause=1200&color=FF4F8B&center=true&vCenter=true&width=800&lines=Profiles%2C+graphics%2C+components+and+builds+in+one+place;Smart+Tune+plans+settings+for+your+GPU+and+display;Several+builds+side+by+side%2C+one+shared+save+vault;Native+Rust+%2B+Slint+for+Linux+and+Windows;Unofficial+and+fan-made+%E2%80%94+no+game+files%2C+ever)](https://github.com/PotenFYR-Studios/LLauncher)

**LLauncher**: a fast, native helper launcher for open-source GTA VI PC projects.
Profiles, graphics, components, builds, saves and updates in one place.

[Install](#-install) · [Features](#-features) · [Tour](#-a-tour-of-the-launcher) · [Architecture](#%EF%B8%8F-architecture) · [Build](#-build-from-source) · [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

<img src="docs/screenshots/play.png" width="860" alt="The Play page">

</div>

> [!IMPORTANT]
> **LLauncher is an unofficial, fan-made helper tool.** It is not made, endorsed, sponsored or approved by Rockstar Games or Take-Two Interactive. It contains **no game code, game data, assets or keys**, and it does not download, unlock or distribute any game. It only starts and configures open-source projects that are published on GitHub, for a game you already own. **We do not support or condone piracy.** See the [legal notice](#%EF%B8%8F-legal-notice).

## 📚 Contents

| | | |
| --- | --- | --- |
| 🚀 [Install](#-install) | ✨ [Features](#-features) | ⚙️ [How settings are applied](#%EF%B8%8F-how-settings-are-applied) |
| 🧭 [Tour](#-a-tour-of-the-launcher) | 🔀 [Builds side by side](#-several-builds-side-by-side) | 🛡️ [Safety](#%EF%B8%8F-what-is-never-touched) |
| 🏗️ [Architecture](#%EF%B8%8F-architecture) | 🔨 [Build from source](#-build-from-source) | 🖥️ [Command line](#%EF%B8%8F-command-line) |
| 📁 [Files and folders](#-files-and-folders) | 📦 [Releases](#-releases) | ⚖️ [Legal notice](#%EF%B8%8F-legal-notice) |

## 🚀 Install

1. Download the package for your system from the [latest release](https://github.com/PotenFYR-Studios/LLauncher/releases/latest):

   | System | File |
   | --- | --- |
   | 🐧 Linux x86_64 | `llauncher-<version>-linux-x86_64.tar.gz` |
   | 🐧 Linux ARM64 | `llauncher-<version>-linux-aarch64.tar.gz` |
   | 🪟 Windows x86_64 | `llauncher-<version>-windows-x86_64.zip` |
   | 🪟 Windows ARM64 | `llauncher-<version>-windows-aarch64.zip` |

2. Unpack it and start `llauncher` (`llauncher.exe` on Windows). On Linux, `llauncher --install-shortcut` adds it to the application menu.
3. On **Play**, choose the game executable (`game_scarlett_master.exe`) if it is not found automatically.
4. Pick a **Profile** preset, or let **Smart Tune** plan one for your GPU and display.
5. When the pre-flight list is green, press **Play**.

On Linux the game runs through Proton with `umu-run`, with the same scripts and environment as the build's `linux/run.sh`. On Windows `larp.exe` runs natively.

## ✨ Features

| | Feature | What it does |
| --- | --- | --- |
| 🎮 | **Launcher profile** | Your choices are passed at launch, above `linux.env` and `settings.ini`. Your files stay untouched. |
| 🧠 | **Smart Tune** | Detects GPUs and displays, scores GPUs by model and plans resolution, render scale, frame cap and frame generation for a goal. |
| 🎛️ | **Every option** | The full option set, read from the build's own `settings.ini` comments, searchable, each with its source. |
| 📚 | **Library** | Any number of builds from any GitHub source, PortWatch or local folders. Install, update, roll back, clone and build. |
| 🔀 | **Side by side** | Per-build storage (shared, own caches, separate), so several builds can be installed and run at the same time. |
| 🧩 | **Components** | FSR, DLSS, Streamline, SDL3, OptiScaler, DittoSR and more, found on the PC or fetched from official sources in one click. |
| 💾 | **Saves** | A shared save vault, automatic and scheduled backups, a second backup folder, restore, export and import. |
| 📈 | **Performance** | Average and 5% low fps for every session and build, plus a timed **benchmark** run for fair comparisons. |
| 🩺 | **Crash reports** | Detects crashes from the exit code and from the log (Proton often exits with 0), with a ready-to-copy report. |
| 🔔 | **Notifications** | Desktop notifications for build updates, finished installs, crashes and a nearly full disk. |
| 🔁 | **Resilient downloads** | Interrupted downloads resume where they stopped and retry by themselves. |
| 🛡️ | **Safety checks** | Will not delete the game, saves or running builds; detects games running outside the launcher; stops hung games. |
| 🧹 | **Cleanup** | Per-build shader caches, leftover data, broken installs and old downloads, with optional automatic cleanup. |
| 📤 | **Shareable profiles** | Export your launcher profile to a small JSON file and import someone else's. |

## ⚙️ How settings are applied

Every option shows where its value comes from. From highest to lowest:

| Priority | Source | What it is | Shown as |
| :---: | --- | --- | --- |
| 1 | **Launcher profile** | what you pick in LLauncher | `launcher` |
| 2 | **linux.env** | your own environment file | `linux.env` |
| 3 | **settings.ini** | the game's settings file | `settings.ini` |
| 4 | **Default** | the build's default | `default` |

```mermaid
flowchart LR
    P["🎮 Launcher profile"] --> M{"Merge at launch"}
    E["📄 linux.env"] --> M
    S["⚙️ settings.ini"] --> M
    D["🏷️ Build defaults"] --> M
    M -->|"Linux: overlay env file"| G["🕹️ Game"]
    M -->|"Windows: environment"| G
```

- **Your files are not edited.** On Linux the values go through an overlay (`~/.cache/llauncher/launch.env`, which is your `linux.env` plus the profile); on Windows they are passed as environment variables. Clear a value with the `×` next to it, or the whole profile on Settings > Launcher.
- **Options that cannot be passed at launch** (for example the output resolution) are written to `settings.ini`. Those rows say *writes settings.ini*, and a backup (`settings.ini.launcher-backup`) is kept.
- **Conflicts are shown.** When `linux.env` overrides a value from `settings.ini`, Play shows a warning with **Use my settings.ini values**.
- **Opt-in file writing** and **per-build profiles** are switches on Settings > Launcher.
- **Share a profile** with **Export...** and **Import...** on Settings > Launcher. Imports accept only `LARP_*` values and ask before replacing anything.

## 🧭 A tour of the launcher

<details open>
<summary><b>▶️ Play</b>: the active build, resolved settings, presets and pre-flight</summary>

The active build with its upscaler, frame generation, frame cap and output (each with its source), and the **Play** button. Below it are hints (updates, conflicts, missing components, games running outside the launcher), **Profile** presets, **Quick settings** and the pre-flight checklist. When a game crashes, a report opens with the build, settings, launch command and the last lines of output.

<img src="docs/screenshots/play.png" width="820" alt="Play">
</details>

<details>
<summary><b>🧠 Smart Tune</b>: a plan for your GPU and display</summary>

Detects every GPU and display, scores GPUs by model (not by memory size) and plans output size, render scale, frame cap and frame generation for a goal: *Fidelity*, *Balanced*, *Smoothness* or *Low latency*. Apply everything or row by row. On multi-GPU Linux systems, **Render on this** routes Proton to the chosen card.

<img src="docs/screenshots/smart.png" width="820" alt="Smart Tune">
</details>

<details>
<summary><b>🎛️ Video</b>: every option, with a frame budget meter</summary>

| Tab | Contents |
| --- | --- |
| Frames and upscaling | budget meter, upscaler, mode, sharpening, frame generation |
| Display and look | displays, resolution, window mode, HDR, picture options |
| All options | every option, searchable, with its source |
| Build options | options of non-Larp builds, from the schema they ship |

| Frames and upscaling | Display and look |
| --- | --- |
| <img src="docs/screenshots/video-frames.png" alt="Frames"> | <img src="docs/screenshots/video-display.png" alt="Display"> |

<img src="docs/screenshots/video-all.png" width="820" alt="All options">
</details>

<details>
<summary><b>📚 Library</b>: builds, sources, updates and performance</summary>

| Action | What happens |
| --- | --- |
| **Use this build** | makes it the active build |
| **Start alongside** | runs it next to the active one ([details](#-several-builds-side-by-side)) |
| **Update to vX** | installs the newer release next to the old one, which gets **Roll back to this** |
| **Launch settings** | storage mode, start command and environment for the build |
| **Clear shaders** | clears that build's shader caches |
| **Delete** | removes the build folder only; [saves and settings stay](#%EF%B8%8F-what-is-never-touched) |
| **Delete with its data...** | for separate builds: also removes its own prefix, after backing up its saves |
| **Stop it** | stops a game of this build that runs outside the launcher |
| **Benchmark** | runs the active build for a fixed time and records its frame rate |

**Performance by build** keeps the time-weighted average fps, the slowest 5% of play time, the 99th percentile (so menus and loading screens do not count as the maximum) and the settings of each session. Shader warm-up at the start is left out. Installs and clones are refused when the drive does not have room.

<img src="docs/screenshots/library-builds.png" width="820" alt="Library">
</details>

<details>
<summary><b>🛰️ PortWatch</b>: the project tracker, with one-click install</summary>

The tracker with the site's own score: the ladder to Playable, then story, rendering, frame rate and stability. Every project keeps its score, stars, commits, fps, proof and blockers. **Install** adds the project as a source, downloads its newest release for this PC and makes it active; a project without packages is cloned instead. The list refreshes every 15 to 720 minutes and works offline from the last good copy.

<img src="docs/screenshots/library-portwatch.png" width="820" alt="PortWatch">
</details>

<details>
<summary><b>⬆️ Updates</b>: channel, verification and rollback</summary>

Parsed `BUILD.txt`, `larp.exe` verification, the update channel and the release list with the best package for this PC marked. One-click update, repair, rollback archives and install history. A package for a different platform is never installed silently. When GitHub's hourly limit for anonymous requests runs out, background checks pause for an hour and the launcher explains how a token raises the limit.

<img src="docs/screenshots/library-updates.png" width="820" alt="Updates">
</details>

<details>
<summary><b>🧩 Components</b>: upscalers and helpers in one click</summary>

FSR, DLSS, Streamline, SDL3, OptiScaler, DittoSR and the MFG unlocker. **Find on this PC** looks in Steam, Epic and driver folders, **Install N recommended** installs what this GPU needs, and **Install everything** installs every component that can be fetched. Downloads come from official sources (FSR is SHA-256 checked).

<img src="docs/screenshots/components.png" width="820" alt="Components">
</details>

<details>
<summary><b>💾 Saves</b>: vault, backups and a second backup folder</summary>

| Feature | Details |
| --- | --- |
| Share my saves | links every build's saves to one vault, so all builds continue the same game |
| Backups | before every launch, and optionally every 6 hours, day or week (never while a game runs) |
| Copy backups to | copies every backup to a second folder or drive (keeps its newest 30) |
| Delete saves... | zips the folder into the backups first, so it can be undone |
| Export and import | plain zip files with `saves/` and `storage/` at the root |

<img src="docs/screenshots/saves.png" width="820" alt="Saves">
</details>

<details>
<summary><b>🛠️ Settings</b>: launcher, accounts, storage and tools</summary>

| Tab | Contents |
| --- | --- |
| Launcher | launcher profile (export and import), file writing, per-build profiles, `linux.env`, appearance, tray, notifications, GitHub token |
| Accounts | separate data folders for different players |
| Storage | sizes and free space, automatic cleanup, per-build storage, leftover data and broken installs |
| Tools | shader translation, DXIL validation, pipeline warm-up, setup, log bundles |

| Storage | Tools |
| --- | --- |
| <img src="docs/screenshots/settings-storage.png" alt="Storage"> | <img src="docs/screenshots/settings-tools.png" alt="Tools"> |

<img src="docs/screenshots/settings-accounts.png" width="820" alt="Accounts">
</details>

<details>
<summary><b>❓ Help</b>: guides and an option reference</summary>

Quick start, controller prompts, upscalers, frame generation, and a searchable reference of every option.

<img src="docs/screenshots/help.png" width="820" alt="Help">
</details>

**Tray and single instance.** A tray icon (StatusNotifierItem on Linux, the notification area on Windows) offers show and hide, Play, Stop and Quit. Closing the window while a game runs keeps the launcher in the tray, or asks first when there is no tray. Only one launcher runs per user.

## 🔀 Several builds side by side

Every library build has a **storage mode** (Library > Builds > Launch settings > Storage):

| Mode | Prefix, settings.ini, saves | Shader and pipeline caches | Runs next to another build |
| --- | --- | --- | :---: |
| **Shared** (default) | common | common | ❌ |
| **Own caches** | common | its own (`<cache>/builds/<id>`) | ❌ |
| **Separate** | its own (`<data>/builds/<id>`) | its own | ✅ |

- **Own caches** keeps translated shaders and warmed pipelines per build, so switching builds does not trigger the slow first start every time.
- **Separate** starts with a copy of your `settings.ini`. Its Proton prefix is set up automatically before its first start. Saves are not copied: use **Copy saves here**, or share them through the vault.
- **Start alongside** runs a build next to the active one, with its log lines tagged by name. If the two builds would share files, the launcher refuses and offers *Use separate storage and start*.

### 💾 Same saves or separate saves

Two copies of the same build (or two different builds) can continue the **same game** or keep **separate games**. Storage mode and the save vault decide which:

| Build A | Build B | Saves | Run at the same time? |
| --- | --- | --- | :---: |
| Shared or own caches | Shared or own caches | the same common save folder | ❌ |
| Separate | Separate | each has its own saves | ✅ |
| Separate, **Share** on Saves | Separate, **Share** on Saves | the same saves, through the vault | ❌ (the launcher refuses) |
| Shared, **Share** on Saves | Separate, **Share** on Saves | the same saves, through the vault | ❌ (the launcher refuses) |
| Shared | Separate, not shared | different saves | ✅ |

- Every save folder (the common one, each separate build and each account) is listed on the **Saves** page, where **Share** links it to the vault and **Keep separate** gives it its own copy again. Each build's row in Library says which saves it uses.
- Two games never write the same save files: builds whose saves resolve to the same folder, directly or through the vault link, cannot run together.
- **Copy saves here** gives a separate build a copy of the common saves. It refuses when the build already uses the vault, because that would copy the vault onto itself.
- **Delete saves...** on a shared folder warns that every linked build loses those saves. Deleting a build with its data only removes the vault *link*; the vault itself is never cleared.
- Sharing, unsharing, restoring, importing and deleting saves wait until no game is running, including side-by-side games and games started outside the launcher.
- Restore and import go to the active build's save folder: its own folder when it keeps separate saves, the vault when it shares them.
- With *Back up saves before every launch*, a separate build's own saves are also backed up before it starts alongside.

## 🛡️ What is never touched

| Action | Removes | Keeps |
| --- | --- | --- |
| Delete a build | the build folder, its own caches, its leftover download | saves, `settings.ini`, `linux.env`, the vault, backups, the profile |
| Delete with its data | the above, plus the build's own prefix and data | its saves, zipped into the backups first |
| Clear shaders or caches | translated shaders, warmed pipelines, DirectStorage and image caches | everything else; caches rebuild on the next start |
| Automatic cleanup | caches of builds unplayed for N days, downloads beyond the newest 3 | running and recently played builds |
| Delete saves | the save files, **after** zipping them into the backups | the zip (restore it any time) |
| Launcher settings | nothing on disk | your files; values are passed at launch |

The launcher also refuses to:

- delete the folder that holds the game itself, saves, the vault, backups or the launcher's config;
- delete, switch or change the storage of a build that is running, including one started outside the launcher;
- clear caches that a running game uses;
- start a build that is already running.

**Stop** asks the game to close and forces it after 10 seconds if it hangs.

## 🏗️ Architecture

```mermaid
flowchart TB
    subgraph UI["🖼️ ui/ (Slint markup)"]
        Pages["pages/*.slint"] --- Widgets["widgets, theme, parts"]
        Data["data.slint: the Ui global"]
    end
    subgraph Bridge["🔌 src/ui (bridge)"]
        View["view.rs: App to models"]
        Actions["actions.rs: callbacks to App"]
        Poll["mod.rs: 120 ms poll, snapshots"]
    end
    subgraph App["🧠 src/app (state and behaviour)"]
        AppMod["mod.rs: App, tasks, sessions"]
        Ops["ops.rs: launch, builds, saves, storage"]
        Options["options.rs: value sources"]
    end
    subgraph Core["⚙️ src/core (logic, no UI)"]
        Launch["launch, profile, settings"]
        Lib["library, builds, portwatch"]
        Sys["procs, disk, perf, hardware"]
        SavesC["saves, cleanup, components"]
    end
    Data <--> View
    Data <--> Actions
    View --> AppMod
    Actions --> Ops
    Poll --> AppMod
    AppMod --> Core
    Ops --> Core
    Options --> Core
```

| Layer | Folder | Responsibility |
| --- | --- | --- |
| Interface | `ui/` | Slint markup: theme, widgets, one file per page, the `Ui` global |
| Bridge | `src/ui/` | fills the `Ui` models from `App`, turns callbacks into `App` calls |
| Application | `src/app/` | state, navigation, background tasks, game sessions, every operation |
| Core | `src/core/` | builds, library, launch, saves, processes, disk, fps statistics; no UI code |

Long work (downloads, extraction, shader runs) happens in background tasks that stream log lines and progress back to the UI thread, so the window never blocks.

## 🔨 Build from source

**Requirements:** Rust 1.85 or newer. On Linux, the GUI development packages:

```bash
# Debian and Ubuntu
sudo apt install libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev libudev-dev libfontconfig1-dev
# Arch and CachyOS
sudo pacman -S libxkbcommon wayland libx11 mesa fontconfig
```

```bash
./build.sh               # Linux: release build
./build.sh --run         # build and start
```

```powershell
.\build.ps1              # Windows
```

The binary is `target/release/llauncher` (`llauncher.exe` on Windows). `cargo test` runs the unit tests (settings precedence, overlay, saves, storage copies, fps statistics, crash detection, process matching and more).

## 🖥️ Command line

| Flag | What it does |
| --- | --- |
| `--play` | start the game with the saved profile |
| `--print-plan` | print the exact launch command and environment |
| `--print-hardware` | print the detected GPUs, CPU and displays |
| `--print-portwatch` | fetch the tracker, cache it and print the ranking |
| `--print-saves` | print every save folder and the vault state |
| `--list-releases` | print the published builds and exit |
| `--install-shortcut` | write the desktop and application-menu shortcut |
| `--version`, `--help` | version and usage |

| Environment variable | Effect |
| --- | --- |
| `LARP_ROOT` | where the larp package is found |
| `LARP_LAUNCHER_TAB` | open a page, such as `play`, `library`, `saves` or `settings/storage` |
| `LLAUNCHER_SNAPSHOT=<dir>` | render every page to PNG in `<dir>` and exit (how these screenshots were made) |
| `LLAUNCHER_SNAPSHOT_HEIGHT=<px>` | with `LLAUNCHER_SNAPSHOT`, render taller pages to check what is below the fold |

## 📁 Files and folders

| What | Where (Linux) |
| --- | --- |
| Preferences, profile, play history | `~/.config/larp/launcher.json` |
| Library (sources, builds, storage modes) | `~/.config/larp/library.json` |
| PortWatch cache | `~/.config/larp/portwatch.json` |
| Launch overlay | `~/.cache/llauncher/launch.env` |
| Game data (prefix, settings.ini, saves) | `~/.local/share/larp` |
| Caches (shaders, pipelines, DirectStorage) | `~/.cache/larp` |
| Per-build data and caches | `~/.local/share/larp/builds/<id>`, `~/.cache/larp/builds/<id>` |
| Save vault | `~/.local/share/llauncher/save-vault` |
| Save backups | `~/.cache/larp/save-backups` |
| Library builds | `~/.local/share/llauncher/builds` (changeable) |

On Windows the config lives in `%APPDATA%\larp`. **Portable mode** keeps config, data, cache and accounts in one folder next to the Larp folder (default `Larp-Portable`).

## 📦 Releases

Releases are built and published by [GitHub Actions](.github/workflows/release.yml) on every push to `main`:

| Situation | Result |
| --- | --- |
| New `version` in `Cargo.toml` | a new release `v<version>` with packages, a source archive and `SHA256SUMS.txt` |
| Same version as an existing release | the release is rebuilt: the tag moves to the new commit, files are replaced, the changelog is regenerated |
| Version with a suffix (`0.2.0-rc.1`) | published as a pre-release |

The changelog is grouped by [Conventional Commit](https://www.conventionalcommits.org/) type (✨ features, 🐛 fixes, ⚡ performance, 💄 interface, ...). See [CONTRIBUTING.md](CONTRIBUTING.md).

## 🤝 Contributing

Bug reports, ideas and pull requests are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).

- **Found a bug?** [Open an issue](https://github.com/PotenFYR-Studios/LLauncher/issues/new/choose) with the bug report form; include your LLauncher version, OS and the build you started.
- **Have an idea?** Open a feature request or ask in [Discussions](https://github.com/PotenFYR-Studios/LLauncher/discussions).
- **Found a security vulnerability?** Do **not** open a public issue; follow [SECURITY.md](SECURITY.md) and report it privately.
- **Need help?** Join us on Discord.

<div align="center">

[![Discord Server](https://img.shields.io/badge/Discord-Community_Server-5865F2?style=for-the-badge&logo=discord&logoColor=white&labelColor=1c1e26)](https://discord.com/invite/zUaN2FPBec)
[![Website](https://img.shields.io/badge/Official_Website-potenfyr.in-8b5cf6?style=for-the-badge&logo=googlechrome&logoColor=white&labelColor=1c1e26)](https://potenfyr.in)

</div>

## ⚖️ Legal notice

- LLauncher is an **independent, unofficial, fan-made** helper. It is **not affiliated with, made, endorsed, sponsored or approved by Rockstar Games, Inc. or Take-Two Interactive Software, Inc.**
- *Grand Theft Auto*, *GTA* and related names, logos and artwork are trademarks of Take-Two Interactive Software, Inc. They are mentioned only to describe compatibility. **We own none of them.**
- LLauncher contains **no game code, game data, assets, keys or copyrighted material** from any game. It does not download, decrypt, unlock or distribute any game.
- It is a **helper add-on for open-source projects published on GitHub** (such as Larp and projects tracked by PortWatch). Those projects are made by their own authors, under their own licenses and responsibility.
- **We do not support, encourage or condone piracy.** Use LLauncher only with a copy of the game you legally own. Issues or pull requests that request or link to pirated content are closed.
- The software is provided "as is", without warranty of any kind, as described in the [license](LICENSE).

## 📜 License

**LLauncher** is licensed under the **Apache License 2.0** with the **Commons Clause** condition, kept as two files:

| File | What it holds |
|:---|:---|
| [`LICENSE`](LICENSE) | The Apache License 2.0, full and unmodified text |
| [`COMMONS-CLAUSE`](COMMONS-CLAUSE) | The Commons Clause v1.0 condition that applies on top of it |

- ✅ **Free** to use, study, fork, modify and redistribute, including inside larger products or services you build around it.
- ❌ **Not allowed:** selling LLauncher itself, or a product or service whose value derives entirely or substantially from it.
- ❌ Using PotenFYR names, logos or trademarks to imply endorsement (Apache-2.0 §6).
- 📎 Third-party material (Inter typeface, Phosphor icons) and the trademark notice live in [`NOTICE.md`](NOTICE.md).

The two files are the authoritative legal text; this section is a plain-English summary.

---

Built by **[PotenFYR Studios](https://github.com/PotenFYR-Studios)** · [potenfyr.in](https://potenfyr.in) · Part of the **PotenFYR Studios** open-source ecosystem. Not affiliated with Rockstar Games or Take-Two Interactive.

## Contribution Graph

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/PotenFYR-Studios/.github/output/github-snake-dark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/PotenFYR-Studios/.github/output/github-snake.svg" />
  <img alt="LLauncher contribution graph" src="https://raw.githubusercontent.com/PotenFYR-Studios/.github/output/github-snake.svg" width="100%" />
</picture>

## ⭐ Star History

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=PotenFYR-Studios/LLauncher&type=Date&theme=dark" />
  <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=PotenFYR-Studios/LLauncher&type=Date" />
  <img alt="Star history chart for LLauncher" src="https://api.star-history.com/svg?repos=PotenFYR-Studios/LLauncher&type=Date" width="80%" />
</picture>

---

<div align="center">

<img src="https://capsule-render.vercel.app/api?type=waving&color=0:f97316,50:ec4899,100:8b5cf6&height=120&section=footer&text=Made%20with%20%E2%9D%A4%EF%B8%8F%20by%20PotenFYR%20Studios&fontSize=22&fontColor=ffffff&animation=twinkling" width="100%" alt="footer"/>

</div>
<!-- markdownlint-enable -->
