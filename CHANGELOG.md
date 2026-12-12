# Changelog

All notable changes to LLauncher are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning aims at
[SemVer](https://semver.org/). GitHub release notes are generated from
Conventional Commits by `.github/scripts/changelog.sh`.

## [Unreleased]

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
