<!-- markdownlint-disable -->
<div align="center">

<img src="https://capsule-render.vercel.app/api?type=waving&color=0:ff4f8b,50:9b5cf6,100:5b8def&height=220&section=header&text=LLauncher&fontSize=52&fontColor=ffffff&fontAlignY=34&desc=Profiles%20%C2%B7%20Graphics%20%C2%B7%20Components%20%C2%B7%20Builds%20%C2%B7%20Saves%2C%20in%20one%20native%20launcher&descSize=18&descAlignY=55&animation=twinkling" width="100%" alt="LLauncher banner"/>

<img src="assets/logo-256.png" width="96" alt="LLauncher logo">

[![GitHub](https://img.shields.io/badge/GitHub-PotenFYR--Studios-181717?style=for-the-badge&logo=github&logoColor=white&labelColor=1c1e26)](https://github.com/PotenFYR-Studios/LLauncher)
[![Discord](https://img.shields.io/badge/Discord-Join%20us-5865F2?style=for-the-badge&logo=discord&logoColor=white&labelColor=1c1e26)](https://discord.com/invite/zUaN2FPBec)
[![Website](https://img.shields.io/badge/Website-potenfyr.in-8b5cf6?style=for-the-badge&logo=googlechrome&logoColor=white&labelColor=1c1e26)](https://potenfyr.in)
[![Releases](https://img.shields.io/github/v/release/PotenFYR-Studios/LLauncher?style=for-the-badge&logo=github&logoColor=white&labelColor=1c1e26&color=ff4f8b)](https://github.com/PotenFYR-Studios/LLauncher/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/PotenFYR-Studios/LLauncher/total?style=for-the-badge&logo=github&logoColor=white&labelColor=1c1e26&color=5b8def)](https://github.com/PotenFYR-Studios/LLauncher/releases)
[![View](https://komarev.com/ghpvc/?username=PotenFYR-Studios-LLauncher&color=ff4f8b&style=for-the-badge&label=VIEW&labelColor=1c1e26)](https://github.com/PotenFYR-Studios/LLauncher)

[![Release build](https://img.shields.io/github/actions/workflow/status/PotenFYR-Studios/LLauncher/release.yml?branch=main&style=flat-square&logo=githubactions&logoColor=white&label=release&color=2ea043&labelColor=1c1e26)](https://github.com/PotenFYR-Studios/LLauncher/actions/workflows/release.yml)
[![Platforms](https://img.shields.io/badge/platforms-Linux%20%C2%B7%20Windows%20%C2%B7%20x86__64%2FARM64-9b5cf6?style=flat-square&labelColor=1c1e26)](#-install)
[![Rust + Slint](https://img.shields.io/badge/Rust%20%2B%20Slint-2024%20edition%20%C2%B7%20Slint%201.19-dea584?style=flat-square&logo=rust&logoColor=white&labelColor=1c1e26)](https://www.rust-lang.org)
[![license](https://img.shields.io/badge/License-Apache--2.0%20%2B%20Commons%20Clause-ff4f8b.svg?style=flat-square&labelColor=1c1e26)](LICENSE)

[![Typing SVG](https://readme-typing-svg.demolab.com?font=Fira+Code&weight=600&size=20&pause=1200&color=FF4F8B&center=true&vCenter=true&width=800&lines=Profiles%2C+graphics%2C+components+and+builds+in+one+place;Smart+Tune+plans+settings+for+your+GPU+and+display;Several+builds+side+by+side%2C+one+shared+save+vault;Native+Rust+%2B+Slint+for+Linux+and+Windows;Unofficial%2C+fan-made%2C+and+never+ships+game+files)](https://github.com/PotenFYR-Studios/LLauncher)

**LLauncher** is a fast, native launcher for open-source GTA VI PC projects.
Manage profiles, graphics, components, builds, saves and updates from one window.

[Install](#-install) · [Features](#-features) · [Tour](#-a-tour-of-the-launcher) · [Architecture](#%EF%B8%8F-architecture) · [Build](#-build-from-source) · [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

<img src="docs/screenshots/play.png" width="860" alt="The Play page">

</div>

> [!IMPORTANT]
> **LLauncher is an unofficial, fan-made helper tool.** It is not made, endorsed, sponsored or approved by Rockstar Games or Take-Two Interactive. It contains **no game code, game data, assets or keys**, and it does not download, unlock or distribute any game. It only starts and configures open-source projects published on GitHub, for a copy of the game you already own. **We do not support or condone piracy.** See the [legal notice](#%EF%B8%8F-legal-notice).

## 📚 Contents

| | | |
| --- | --- | --- |
| 🚀 [Install](#-install) | ✨ [Features](#-features) | ⚙️ [How settings are applied](#%EF%B8%8F-how-settings-are-applied) |
| 🧭 [Tour](#-a-tour-of-the-launcher) | 🧠 [How Smart Tune learns](#-how-smart-tune-learns) | 🔀 [Builds side by side](#-several-builds-side-by-side) |
| 🛡️ [Safety](#%EF%B8%8F-what-is-never-touched) | 🏗️ [Architecture](#%EF%B8%8F-architecture) | 🔨 [Build from source](#-build-from-source) |
| 🖥️ [Command line](#%EF%B8%8F-command-line) | 📁 [Files and folders](#-files-and-folders) | 📦 [Releases](#-releases) |
| ⚖️ [Legal notice](#%EF%B8%8F-legal-notice) | 🤝 [Contributing](#-contributing) | 📜 [License](#-license) |
| ⭐ [Star History](#-star-history) | | |

## 🚀 Install

One portable file per platform: no installer, no runtime to install, nothing beside it. Four ways to get it, all of them supported.

### 1. One line (Linux)

```sh
mkdir -p ~/.local/bin
curl -fsSL -o ~/.local/bin/llauncher \
  "https://github.com/PotenFYR-Studios/LLauncher/releases/latest/download/llauncher-linux-$(uname -m)" \
  && chmod +x ~/.local/bin/llauncher \
  && llauncher --version
```

`$(uname -m)` is `x86_64` on Intel and AMD, `aarch64` on ARM, which is exactly the file name. The URL carries no version, so it always points at the newest release and the same line updates the launcher.

### 2. One line (Windows PowerShell)

```powershell
$arch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'aarch64' } else { 'x86_64' }
Invoke-WebRequest "https://github.com/PotenFYR-Studios/LLauncher/releases/latest/download/llauncher-windows-$arch.exe" -OutFile llauncher.exe
.\llauncher.exe
```

### 3. One line (Windows cmd)

`curl.exe` ships with Windows 10 and newer, so a plain Command Prompt works too:

```bat
set "ARCH=x86_64"
if /i "%PROCESSOR_ARCHITECTURE%"=="ARM64" set "ARCH=aarch64"
curl -L -o llauncher.exe "https://github.com/PotenFYR-Studios/LLauncher/releases/latest/download/llauncher-windows-%ARCH%.exe"
llauncher.exe
```

### 4. Download it

From the [latest release](https://github.com/PotenFYR-Studios/LLauncher/releases/latest), or from any older release on the [releases page](https://github.com/PotenFYR-Studios/LLauncher/releases):

| System | File |
| --- | --- |
| 🐧 Linux x86_64 | `llauncher-<version>-linux-x86_64` |
| 🐧 Linux ARM64 | `llauncher-<version>-linux-aarch64` |
| 🪟 Windows x86_64 | `llauncher-<version>-windows-x86_64.exe` |
| 🪟 Windows ARM64 | `llauncher-<version>-windows-aarch64.exe` |

The same files without the version in the name (`llauncher-linux-x86_64`, `llauncher-windows-aarch64.exe`, …) always carry the newest release; those are the ones the one-liners above use.

```sh
chmod +x llauncher-<version>-linux-x86_64   # once, on Linux
./llauncher-<version>-linux-x86_64
```

Rename it to `llauncher` if you prefer. `llauncher --install-shortcut` adds it to the Linux application menu, and `llauncher --help` lists the command line.

### 5. From source (git clone)

```sh
git clone https://github.com/PotenFYR-Studios/LLauncher
cd LLauncher
./build.sh --run          # release build, then start it
```

```powershell
git clone https://github.com/PotenFYR-Studios/LLauncher
cd LLauncher
.\build.ps1
```

```bat
git clone https://github.com/PotenFYR-Studios/LLauncher
cd LLauncher
cargo build --release
:: or run the PowerShell script from cmd:
:: powershell -ExecutionPolicy Bypass -File build.ps1
```

Needs Rust 1.85 or newer, plus the GUI development packages on Linux: see [Build from source](#-build-from-source). `cargo install --path .` puts `llauncher` in `~/.cargo/bin` if you would rather have it on `PATH`; `git checkout v0.2.0` builds a specific release instead of the tip of `main`.

### Check the download

Every release carries `SHA256SUMS.txt` for all of its files.

**Linux / macOS shell**

```sh
sha256sum -c SHA256SUMS.txt --ignore-missing
```

**PowerShell**

```powershell
Get-Content SHA256SUMS.txt | ForEach-Object {
  $hash, $file = $_ -split '\s+', 2
  $got = (Get-FileHash $file.Trim() -Algorithm SHA256).Hash
  if ($got -eq $hash.ToUpper()) { "ok   $file" } else { "BAD  $file" }
}
```

**Command Prompt**

```bat
certutil -hashfile llauncher.exe SHA256
```

`certutil` prints the hash with spaces between the bytes; drop them and it must equal the hash for `llauncher-windows-x86_64.exe` (or the ARM64 file) in `SHA256SUMS.txt`.

### Portable by design

Nothing beside the binary is needed: the fonts, the icon and the toolkit are compiled in, so it runs from any folder, a USB stick, or `~/bin`. Settings live in the user's config folder (`~/.config/larp` on Linux, `%APPDATA%\larp` on Windows); turn on **portable mode** in Settings > Launcher to keep them beside the binary instead. Removing the file (and the config folder) removes the launcher.

Every release carries all four builds, and none of them is optional: a build that fails, or whose binary does not start, blocks the release instead of shipping three quarters of it. Before a file is uploaded, CI runs the binary it just made (`--version`) on the same machine and architecture, so what you download is known to start.

| Build | Runs on | Needs |
| --- | --- | --- |
| `linux-x86_64` | any x86_64 desktop | a desktop session (X11 or Wayland), OpenGL, and the usual desktop libraries (`libxkbcommon`, `libwayland-client`, `libX11`, `libfontconfig`): present on a normal install |
| `linux-aarch64` | ARM64 desktops (Asahi, Snapdragon X Linux, servers) | the same, plus **FEX** for the game, because Proton runs an x86_64 `larp.exe` |
| `windows-x86_64` | Windows 10/11 x86_64 | nothing beyond Windows itself (the MSVC runtime ships with it) |
| `windows-aarch64` | Windows 11 on ARM | nothing beyond Windows; the x86_64 game runs through Windows' own emulation |

The launcher itself is native on all four. Only the game stays x86_64. The Windows builds are unsigned, so SmartScreen asks once in both shells ("More info" → "Run anyway"); use the checksums above to be sure of what you downloaded.

### First run

1. On the **Play** page, choose the game executable (`game_scarlett_master.exe`) if it isn't detected automatically.
2. Pick a **Profile** preset, or let **Smart Tune** plan one for your GPU and display.
3. When every pre-flight check is green, press **Play**.

On Linux, the game runs through Proton via `umu-run`, using the same scripts and environment as the build's `linux/run.sh`. On Windows, `larp.exe` runs natively.

## ✨ Features

| | Feature | What it does |
| --- | --- | --- |
| 🎮 | **Launcher profile** | Your choices are applied at launch and take priority over `linux.env` and `settings.ini`, without editing those files. |
| 🎨 | **Themes** | Four palettes (Neon, Aurora, Ember, Graphite) in Settings > Appearance. The whole window is painted from one set of tokens, so a switch is instant and nothing is left behind. |
| ✨ | **A window that moves** | Light pools drift behind the page, with dust, a faint grid, a sheen across the hero and a highlight running under the top bar. Every control is drawn by the launcher itself: rounded fields, a switch that glides, a slider you can drag. |
| 🧠 | **Smart Tune** | Detects your GPUs and displays, rates each GPU by model, and plans resolution, render scale, frame cap and frame generation for the goal you pick. It **learns your PC's real frame rate** from your sessions and benchmarks, and plans from that. |
| 🎛️ | **Every option** | Every option the build supports, read from its own `settings.ini` comments. Searchable, and each value shows where it comes from. |
| 📚 | **Library** | Add as many builds as you like from any GitHub repository, PortWatch or a local folder. Install, update, roll back, clone and build them. |
| 🔀 | **Side by side** | Each build can share storage, keep its own caches, or be fully separate, so several builds can be installed and run at once. New builds keep their own caches by default, **split per build and per version**. |
| 🧩 | **Components** | FSR, DLSS, Streamline, SDL3, OptiScaler, DittoSR and more: found on your PC or fetched from official sources in one click. |
| 💾 | **Saves** | One shared save vault with automatic and scheduled backups, an optional second backup folder, plus restore, export and import. |
| 📈 | **Performance** | A page of its own: every session on one chart, average and 5%-low fps per build, a timed **benchmark** for fair comparisons, a CSV export, and what Smart Tune has learned so far. |
| 🩺 | **Crash reports** | Detects crashes from the exit code and the log (Proton often exits with code 0) and prepares a report ready to copy. |
| 🧰 | **Toolkit** | Compatibility doctor with fallback Proton, dependency checks, library health scan, space optimizer, mod/patch overlays, portable setup bundle export/import, save-folder sync, source subscriptions, benchmark leader and compatibility reports. |
| 🪟 | **Every build layout** | Larp, script, Window exe through Proton on Linux, Linux AppImages and single-file packages; nested/wrapper folders are detected automatically and Windows packages stay selectable on Linux. |
| 🔔 | **Notifications** | Desktop notifications for build updates, finished installs, crashes and a nearly full disk. |
| 🔁 | **Resilient downloads** | Interrupted downloads resume where they stopped and retry automatically. |
| 🛡️ | **Safety checks** | Never deletes the game, your saves or a running build. Detects games started outside the launcher and stops hung ones. |
| 🧹 | **Cleanup** | Removes per-build shader caches, leftover data, broken installs and old downloads, manually or automatically. **Smart cleanup** keeps free space on the drive by clearing the caches you are least likely to need again. |
| 🪶 | **Light footprint** | Polls once a second and draws nothing while hidden or minimized (the background light stops too), and pauses update checks, PortWatch and cleanups while a game runs. |
| 📤 | **Shareable profiles** | Export your launcher profile to a small JSON file and import someone else's. |

## ⚙️ How settings are applied

Every option shows where its value comes from. Sources, from highest to lowest priority:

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

- **Your files are never edited.** On Linux, values go through an overlay file (`~/.cache/llauncher/launch.env`: your `linux.env` plus the profile). On Windows, they are passed as environment variables. Clear one value with the `×` next to it, or reset the whole profile under Settings > Launcher.
- **Options that can't be passed at launch**, such as the output resolution, are written to `settings.ini`. Those rows are labelled *writes settings.ini*, and a backup (`settings.ini.launcher-backup`) is kept.
- **Conflicts are shown.** When `linux.env` overrides a value from `settings.ini`, Play shows a warning with **Use my settings.ini values**.
- **Opt-in file writing** and **per-build profiles** are toggles under Settings > Launcher.
- **Share a profile** with **Export...** and **Import...** under Settings > Launcher. Imports accept only `LARP_*` values and ask before replacing anything.

## 🧭 A tour of the launcher

<details open>
<summary><b>▶️ Play</b>: the active build, resolved settings, presets and pre-flight</summary>

Shows the active build with its upscaler, frame generation, frame cap and output (each labelled with its source), plus the **Play** button. Below are hints (updates, conflicts, missing components, games running outside the launcher), **Profile** presets, **Quick settings** and the pre-flight checklist. If a game crashes, a report opens with the build, settings, launch command and the last lines of output.

<img src="docs/screenshots/play.png" width="820" alt="Play">
</details>

<details>
<summary><b>🧠 Smart Tune</b>: a plan for your GPU and display</summary>

Detects every GPU and display, rates GPUs by model rather than memory size, and plans output size, render scale, frame cap and frame generation for a goal: *Fidelity*, *Balanced*, *Smoothness* or *Low latency*. Apply everything or row by row. On multi-GPU Linux systems, **Render on this** routes Proton to the chosen card.

<img src="docs/screenshots/smart.png" width="820" alt="Smart Tune">
</details>

<details>
<summary><b>📈 Performance</b>: what every session actually did</summary>

Every finished session and benchmark lands here: a bar per session (coloured by build, solid for a benchmark) scaled against your best, the summary across all of them, the newest session and best result per build, the last eight sessions with the settings each ran with, and what the tuner learned from them (how many sessions it can use, what it left out and why, and the frame rate it plans from with its uncertainty).

**Export CSV** writes the whole history as a table: build, version, UTC time, duration, average, slowest 5%, 99th percentile, samples, settings, exit and benchmark flag, ready for a spreadsheet or a bug report. **Benchmark** runs the active build for a fixed time and records it the same way.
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

**Performance** lives on its own page (see the [tour](#-a-tour-of-the-launcher)): the time-weighted average fps, the slowest 5% of play time, the 99th percentile (so menus and loading screens don't count as the peak) and the settings of each session are recorded for every build. Shader warm-up at the start is excluded. Installs and clones are refused when the drive lacks space.

<img src="docs/screenshots/library-builds.png" width="820" alt="Library">
</details>

<details>
<summary><b>🛰️ PortWatch</b>: the project tracker, with one-click install</summary>

Shows the tracker with the site's own score: progress toward Playable, then story, rendering, frame rate and stability. Each project lists its score, stars, commits, fps, proof and blockers. **Install** adds the project as a source, downloads its newest release for this PC and makes it active; projects without packages are cloned instead. The list refreshes every 15 to 720 minutes and works offline from the last good copy.

<img src="docs/screenshots/library-portwatch.png" width="820" alt="PortWatch">
</details>

<details>
<summary><b>⬆️ Updates</b>: channel, verification and rollback</summary>

Shows the parsed `BUILD.txt`, `larp.exe` verification, the update channel, and the release list with the best package for this PC highlighted. Offers one-click update, repair, rollback archives and install history. A package for another platform is never installed silently. If GitHub's hourly limit for anonymous requests runs out, background checks pause for an hour and the launcher explains how a token raises the limit.

<img src="docs/screenshots/library-updates.png" width="820" alt="Updates">
</details>

<details>
<summary><b>🧩 Components</b>: upscalers and helpers in one click</summary>

FSR, DLSS, Streamline, SDL3, OptiScaler, DittoSR and the MFG unlocker. **Find on this PC** looks in Steam, Epic and driver folders, **Install N recommended** installs what this GPU needs, and **Install everything** installs every component that can be downloaded. Downloads come from official sources, and FSR is SHA-256 checked.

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
| Launcher | launcher profile (export and import), file writing, per-build profiles, `linux.env`, appearance (palette, background light, animations, interface scale), tray, notifications, GitHub token |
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

**Tray and single instance.** A tray icon (StatusNotifierItem on Linux, the notification area on Windows) offers Show/Hide, Play, Stop and Quit. Closing the window while a game runs keeps the launcher in the tray, or asks first if no tray is available. Only one launcher instance runs per user.

## 🧠 How Smart Tune learns

Out of the box, Smart Tune estimates frame rates from a table of GPU models. Every finished session and benchmark then teaches it what your PC really does:

- **A small Bayesian model** predicts the base frame rate from the render size and the frame generation in use. It starts from the table estimate, so it is sensible on day one, and each session moves it toward your measurements.
- **Per-build speed.** Builds differ in speed, so each one gets its own correction, held back until it has a few sessions.
- **Only honest data.** Crashed and very short sessions are ignored, and so are sessions that sat on their frame-rate cap (they show the cap, not what the card can do). Recent sessions and timed benchmarks count more.
- **Careful planning.** Smart Tune plans on the cautious end of the predicted range and prefers setups you have actually measured. The Shown tile gives the likely base range.
- **A suggested benchmark.** When a nearly-as-good setup is still uncertain, Smart Tune names it, so one benchmark run sharpens the next plan.

Everything runs on your PC in microseconds. Nothing is uploaded.

## 🔀 Several builds side by side

Every library build has a **storage mode** (Library > Builds > Launch settings > Storage):

| Mode | Prefix, settings.ini, saves | Shader and pipeline caches | Runs next to another build |
| --- | --- | --- | :---: |
| **Shared** | common | common | ❌ |
| **Own caches** (default for new builds) | common | its own, per version (`<cache>/builds/<id>`) | ❌ |
| **Separate** | its own (`<data>/builds/<id>`) | its own | ✅ |

- **Own caches** keeps translated shaders and warmed pipelines per build, so switching builds does not trigger the slow first start every time. Builds that change in place (a local folder or a git clone) get one cache folder per version (`<cache>/builds/<id>/v-<version>`), so an update or `git pull` never runs on caches made for other game files. Caches written before 0.1.1 move into the right version folder on their own.
- **Updates keep your choice.** A new release of a source inherits the storage mode and launcher profile of the version it replaces.
- **Separate** starts with a copy of your `settings.ini`, and its Proton prefix is set up automatically before the first start. Saves are not copied: use **Copy saves here**, or share them through the vault.
- **Start alongside** runs a build next to the active one, with its log lines tagged by name. If the two builds would share files, the launcher refuses and offers *Use separate storage and start* instead.

### 💾 Same saves or separate saves

Two copies of the same build, or two different builds, can continue the **same game** or keep **separate games**. The storage mode and the save vault decide which:

| Build A | Build B | Saves | Run at the same time? |
| --- | --- | --- | :---: |
| Shared or own caches | Shared or own caches | the same common save folder | ❌ |
| Separate | Separate | each has its own saves | ✅ |
| Separate, **Share** on Saves | Separate, **Share** on Saves | the same saves, through the vault | ❌ (the launcher refuses) |
| Shared, **Share** on Saves | Separate, **Share** on Saves | the same saves, through the vault | ❌ (the launcher refuses) |
| Shared | Separate, not shared | different saves | ✅ |

- Every save folder (the common one, each separate build and each account) is listed on the **Saves** page, where **Share** links it to the vault and **Keep separate** gives it its own copy again. Each build's row in Library says which saves it uses.
- Two games never write to the same save files: builds whose saves resolve to the same folder, directly or through the vault, cannot run together.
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
| Automatic cleanup | caches of builds unplayed for N days, caches of old versions, downloads beyond the newest 3 | running and recently played builds |
| Smart cleanup | rebuildable caches (shaders, pipelines, DirectStorage, images) of removed builds, old versions, then the least used builds, only until the free-space minimum is met | the active build, running builds, saves, settings, prefixes; never runs while a game plays |
| Delete saves | the save files, **after** zipping them into the backups | the zip (restore it any time) |
| Launcher settings | nothing on disk | your files; values are passed at launch |

The launcher also refuses to:

- delete the folder that holds the game itself, saves, the vault, backups or the launcher's config;
- delete, switch or change the storage of a build that is running, including one started outside the launcher;
- clear caches that a running game uses;
- start a build that is already running.

**Stop** asks the game to close, and forces it to quit after 10 seconds if it hangs.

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
        Poll["mod.rs: adaptive poll, snapshots"]
    end
    subgraph App["🧠 src/app (state and behaviour)"]
        AppMod["mod.rs: App, tasks, sessions"]
        Ops["ops.rs: launch, builds, saves, storage"]
        Options["options.rs: value sources"]
    end
    subgraph Core["⚙️ src/core (logic, no UI)"]
        Launch["launch, profile, settings"]
        Lib["library, builds, portwatch"]
        Sys["procs, disk, perf, learn, hardware"]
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
| Interface | `ui/` | Slint markup: theme tokens, widgets, `controls.slint` (the launcher's own fields, switches, sliders, combo boxes), one file per page, the `Ui` global |
| Bridge | `src/ui/` | fills the `Ui` models from `App`, turns callbacks into `App` calls |
| Application | `src/app/` | state, navigation, background tasks, game sessions, every operation |
| Core | `src/core/` | builds, library, launch, saves, processes, disk, fps statistics and the fps model, palettes (`theme.rs`), GPU classification; no UI code |

Long-running work (downloads, extraction, shader runs, cleanups) happens in background tasks that stream log lines and progress back to the UI thread, so the window never freezes. The UI polls every 120 ms while it is on screen and once a second while hidden, when it also skips drawing and page rebuilds entirely. One 30 ms clock drives the background light and the page fades; it does not run while the window is hidden, when animations are off, or when the background light is set to 0.

**Screenshots for this file** are made by the launcher itself: `LLAUNCHER_SNAPSHOT=<dir>` renders every page to PNG and quits, `LLAUNCHER_SNAPSHOT_HEIGHT=<px>` renders taller pages, and `LLAUNCHER_SNAPSHOT_PHASE=<0..1>` pins the background light so two runs differ only by that phase.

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

The binary is written to `target/release/llauncher` (`llauncher.exe` on Windows). `cargo test` runs the unit tests (settings precedence, overlay, saves, storage copies, fps statistics, crash detection, process matching and more).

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
| `LLAUNCHER_SNAPSHOT_HEIGHT=<px>` | with `LLAUNCHER_SNAPSHOT`, render taller pages to check content below the fold |
| `LLAUNCHER_SNAPSHOT_VIEW=<projects\|lab\|more>` | with `LLAUNCHER_SNAPSHOT`, render that PortWatch tab |

## 📁 Files and folders

| What | Where (Linux) |
| --- | --- |
| Preferences, profile, play history | `~/.config/larp/launcher.json` |
| Library (sources, builds, storage modes) | `~/.config/larp/library.json` |
| PortWatch cache | `~/.config/larp/portwatch.json` |
| Launch overlay | `~/.cache/llauncher/launch.env` |
| Game data (prefix, settings.ini, saves) | `~/.local/share/larp` |
| Caches (shaders, pipelines, DirectStorage) | `~/.cache/larp` |
| Per-build data and caches | `~/.local/share/larp/builds/<id>`, `~/.cache/larp/builds/<id>` (plus `/v-<version>` for local and git builds) |
| Save vault | `~/.local/share/llauncher/save-vault` |
| Save backups | `~/.cache/larp/save-backups` |
| Library builds | `~/.local/share/llauncher/builds` (changeable) |

On Windows, the config lives in `%APPDATA%\larp`. **Portable mode** keeps config, data, caches and accounts in one folder next to the Larp folder (`Larp-Portable` by default).

## 📦 Releases

[GitHub Actions](.github/workflows/release.yml) builds and publishes a release on every push to `main`:

| Situation | Result |
| --- | --- |
| New `version` in `Cargo.toml` | a new release `v<version>` with packages, a source archive and `SHA256SUMS.txt` |
| Same version as an existing release | the release is rebuilt: the tag moves to the new commit, files are replaced, the changelog is regenerated |
| Version with a suffix (`0.2.0-rc.1`) | published as a pre-release |

Release notes are grouped by [Conventional Commit](https://www.conventionalcommits.org/) type (✨ features, 🐛 fixes, ⚡ performance, 💄 interface, ...). See [CONTRIBUTING.md](CONTRIBUTING.md).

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
