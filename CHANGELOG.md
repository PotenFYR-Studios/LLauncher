# Changelog

All notable changes to LLauncher are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning aims at
[SemVer](https://semver.org/). GitHub release notes are generated from
Conventional Commits by `.github/scripts/changelog.sh`.

## [0.3.0] - 2026-12-17

### Added

- **Toolkit page** (Tune → Toolkit) with five tabs: Compatibility doctor, Health & space, Mods & bundle, Sync & sources, and Benchmark & reports.
- **Compatibility doctor**: diagnoses the last failed launch from its log tail, checks for `umu-run`, Proton, archive tools, PowerShell, Vulkan and git, and offers a one-click fallback Proton override plus per-build Proton/wrapper/pre-launch/post-exit settings.
- **Library health & space optimizer**: flags missing build folders/start files, duplicate paths and unknown layouts with one-click re-detection, shows per-build sizes, and hard-links byte-identical files (SHA-256 checked) across builds.
- **Mod / patch overlays**: installs mod archives per build, stores them with a hash, toggles them on/off, backs up replaced files and restores originals on disable/remove.
- **Portable setup bundle export/import** (`launcher-bundle.json`): carries sources, build profiles, launcher settings and active `settings.ini`, excluding GitHub tokens and keeping this PC's local paths/account on import.
- **Save sync & snapshots**: sync save backup zips both ways with a chosen folder, newest wins, and create on-demand snapshots.
- **Source subscriptions**: per-source stable/test/all channel and automatic download of the newest matching release.
- **Side-by-side variants**: installing another package of the same tag (different platform/asset) creates its own library entry/folder instead of overwriting the first.
- **Benchmark leader & compatibility reports**: recommends the highest measured average-fps build with one-click activation, saves/copies a markdown compatibility report, opens a pre-filled GitHub issue, and saves/search-filters log bundles.
- **Release notes on updates** and **pre/post-exit hook commands** per build.
- **Cmake source builds** are detected and built from the Toolkit/Library source build flow.

### Changed

- Built-in LarpCity is no longer a fixed favourite source; old built-in entries are removed on load and every source can be removed.
- Universal layout detection covers nested folders, Windows exes, Linux AppImages, scripts and single-file packages; Windows packages stay selectable on Linux through Proton.
- Asset chooser lists every installable package with platform/flavour/recommended chips, verifies GitHub digests or companion `.sha256` files, and keeps Update notes visible.

## [0.2.0] - 2026-12-13

### Added

- **Performance page.** Every recorded session in one place: a bar per session
  (coloured by build, solid for a benchmark) scaled against your best, the
  summary across all of them, the newest session and best result per build,
  the last eight sessions with their settings, and what the tuner learned:
  sessions it can use, what it left out and why, and the frame rate it plans
  from with its uncertainty. The old rows in Library moved here.
- **CSV export.** Writes the whole history (build, version, UTC time,
  duration, average, slowest 5%, 99th percentile, samples, settings, exit,
  benchmark flag) through the same native save dialog as the profile export.
- **Themes.** Four palettes (Neon, Aurora, Ember, Graphite) picked in
  Settings > Appearance and applied without a restart: the whole window,
  including cards, chips, buttons, dialogs and the log, is painted from one
  set of tokens instead of fixed colours. `Prefs::theme` was stored but never
  read before; it is now the switch.
- **Ambient light.** Three light pools orbit behind the window on separate
  periods, with drifting motes, a faint parallax grid, two bands of light
  crossing in opposite directions, a highlight running along the top bar's
  rule, a sheen crossing the hero and a breathing wash behind the wordmark.
  The page fades in after a navigation. Strength is the Settings > Appearance
  slider (0 turns it off); motion stops with Animations and while the window
  is hidden or minimized, so a hidden launcher still draws nothing.
- **Own input controls.** `ui/controls.slint` replaces the std-widgets
  ComboBox, LineEdit, Switch, Slider and CheckBox, which the Fluent style
  painted square and grey and which ignored the palette. Same API, so the
  pages only changed their import; the combo box list is a `PopupWindow`, so
  it can leave the card it belongs to and still closes on an outside click.
- **Window menu.** A `⋯` menu in the top bar for the things that are not a
  page: show or hide the log, check for updates, reload everything, Settings,
  Help and Quit. Closes on a click anywhere else.
- **New mark.** The logo is now a hand-drawn "LL" monogram: two letters as
  irregular marker strokes with an ink edge and a pencil underdraw, drawn by
  `assets/logo-gen.py` and legible down to 96 px.
- **Portable downloads.** A release is now four single files — `llauncher-<version>-linux-x86_64`,
  `-linux-aarch64`, `-windows-x86_64.exe`, `-windows-aarch64.exe` — instead of
  tarballs and zips: no installer, no runtime, nothing beside the binary. The
  same four are also published without the version in the name, so
  `releases/latest/download/llauncher-linux-x86_64` is a stable URL and
  `curl`/`Invoke-WebRequest` can install it in one line. The source archive and
  `SHA256SUMS.txt` stay.
- **Every platform, guaranteed.** Each release ships Linux x86_64 and ARM64
  and Windows x86_64 and ARM64; the Windows ARM64 build is no longer optional,
  publishing is blocked if any of the four packages is missing, and CI starts
  the binary it just built (`--version`) on the same machine before packaging,
  so a package that cannot run is never published.
- **Reproducible screenshots.** `LLAUNCHER_SNAPSHOT_PHASE=<0..1>` pins the
  background light in the snapshot aid, so two runs differ only by that phase
  and the frames can be compared or published deterministically.

### Changed

- The sidebar is grouped (Launch, Tune, Builds, System) with a lifted panel
  and a lit active row; Video and Components now sit together, as do Library
  and Saves.
- Panels are opaque again: the ambient light stays behind the page and never
  bleeds through a card, a tile or the sidebar. Depth comes from the shadow
  and the border instead.
- The hero is the one lit surface, so the focus is the game and the Play
  button rather than a stack of equally weighted boxes.
- More room: 34 px page gutters, a 68 px top bar, 40 px nav rows, 22 px card
  padding, a rule under the page header and one 20 px section rhythm across the
  pages, so long settings lists and the two-column Play page can breathe.
- Every colour now comes from the palette; no hardcoded hex left outside
  `ui/theme.slint`. Two accessibility fixes came with it: text on a filled
  accent uses `Theme.on-accent` (white on the pink accent was 3.1:1, below AA
  for button-size text), and the faintest helper tone was lifted.
- **PortWatch Lab is a table.** Every build row now has one figure per column
  (status, milestone reached, frame rate, testers, reports, crashes/h, score,
  sources) under a header band that names them, with fixed column widths, a
  rank badge for the top three, a score bar tinted by band and thousands
  separators, so numbers are compared down a column instead of read out of a
  dot-separated line. Rows are striped and light up on hover, and the "Add to
  sources" button lives inside its own row, under a `SOURCES` header.
- **Rows read as rows across the app.** File and session lists are striped;
  every card draws a rule under its heading; settings and option rows are
  separated by a hairline instead of a 2 px gap; candidate, tool, news and
  takedown items are boxed so their button belongs to them; PortWatch project
  cards moved `Details` up to the title line and end with a rule above their
  actions; a component card ends with a rule above its buttons.

### Fixed

- An AMD APU whose iGPU name the driver does not resolve (the card comes back
  named after the CPU) was classified as "GCN / older Radeon". It is now
  classified by the Ryzen generation (RDNA 2, RDNA 3, or RDNA 3.5 for Ryzen
  AI), shown as "Ryzen iGPU · RDNA 2 iGPU" rather than as an RX 6000 card,
  and scored as the slow integrated part it is.
- Intel names carrying `(TM)`/`(R)` now match the model table, and an
  integrated "Arc Graphics" is no longer labelled as Alchemist.
- Two rows of the PortWatch Lab showed no action at all, which read as a
  broken or missing button next to the row below. A build without a repository
  now says "no repository" in the sources column, so every row has the same
  cells.
- The screenshot aid captured pages while the fade-in was still running, so
  every published PNG was slightly dimmer than the real window. The fade is
  pinned open for the shot.

## [0.1.1]

### Added

- **Per-version caches.** Builds with their own caches now get one cache
  folder per version when their id does not already name it (local folders
  and git clones, which change in place): `<cache>/builds/<id>/v-<version>`.
  An update or `git pull` no longer runs on shaders and pipelines made for
  other game files. Caches from 0.1.0 move into the right folder on their own.
- **Smart Tune learns this PC.** A Bayesian log-linear model of base frame
  rate against render size and generation multiplier, with the model table
  as its prior, a per-build speed offset (empirical-Bayes shrinkage), a
  30-day recency half-life and double weight for benchmarks. Crashed, short
  and cap-bound sessions are left out. Plans use the cautious end of the
  predicted range, prefer measured setups, and the Shown tile gives the
  likely base range.
- **Benchmark suggestion.** Smart Tune names the nearly-as-good setup it is
  least sure about, so one benchmark run sharpens the next plan.
- **Smart cleanup.** Keeps a chosen amount of free space on the cache drive
  (Settings > Storage, default 10 GB) by clearing rebuildable caches ranked
  by how likely they are to be used again: removed builds, then old versions,
  then by recency and frequency of play. Never the active or a running build,
  never saves, settings or prefixes, never while a game runs. A **Free space
  now** button clears every cache that is not in regular use.

### Changed

- New builds keep their own caches by default, and an update of a source
  inherits the storage mode and launcher profile of the version it replaces.
- Git clones record the version they are at (BUILD.txt tag or short commit)
  and update it after a pull.
- Lower resource use: the UI polls once a second and skips drawing and page
  rebuilds while the window is hidden or minimized; idle pages refresh every
  5 s instead of 2 s; disk scans run every 30 s instead of 3 s in the
  background; update checks, PortWatch and cleanups wait while a game runs.
- Automatic cleanup deletes on a worker thread instead of the UI thread, and
  also clears caches of versions a build has moved past.
- Performance history keeps the last 200 sessions instead of 60, as training
  data for Smart Tune.

### Fixed

- Frame-rate samples are timestamped when the game prints them, not when the
  launcher next polls, so session averages and lows stay exact when the
  window is hidden.

### Changed (logo and workflow)

- New doodle logo: a fuller palm, a larger retro sun and a bolder play
  button, with less wobble so it stays readable at tray and sidebar sizes.
  `assets/logo-gen.py` regenerates it exactly (variant b, seed 23).
- Faster release workflow: tests run once in their own job alongside the
  builds instead of a full extra debug compile on every platform; the
  release profile uses the default parallel codegen units with thin LTO.
- CI skips documentation-only changes and no longer does a second, release
  build after the tests.

### Changed (repo hygiene)

- Repository conventions aligned with the PotenFYR org: README header, badges,
  contribution graph and star history; license changed to Apache-2.0 + Commons
  Clause (`LICENSE` + `COMMONS-CLAUSE`); `NOTICE` renamed to `NOTICE.md`;
  `.gitattributes` added; SECURITY.md restructured to the org template; issue
  templates for documentation, questions and security concerns added.

## [0.1.0]

### Added

- Native Rust + Slint launcher for Linux and Windows (x86_64 and ARM64).
- Launcher profiles passed at launch, above `linux.env` and `settings.ini`, without editing user files.
- Smart Tune: GPU and display detection with a planned resolution, render scale, frame cap and frame generation.
- Every `settings.ini` option, read from the build's own comments, searchable, each with its value source.
- Library: builds from any GitHub source, PortWatch or local folders; install, update, roll back, clone and build.
- Side-by-side builds with per-build storage (shared, own caches, separate).
- Components: FSR, DLSS, Streamline, SDL3, OptiScaler, DittoSR and more.
- Shared save vault with automatic and scheduled backups, restore, export and import.
- Performance history (average and 5% low fps) and a timed benchmark.
- Crash detection from exit code and log, desktop notifications, resumable downloads, cleanup tools, shareable profiles.
- System tray on Linux (StatusNotifierItem) and Windows.
