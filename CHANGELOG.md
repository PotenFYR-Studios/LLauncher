# Changelog

All notable changes to LLauncher are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning aims at
[SemVer](https://semver.org/). GitHub release notes are generated from
Conventional Commits by `.github/scripts/changelog.sh`.

## [Unreleased]

### Changed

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
