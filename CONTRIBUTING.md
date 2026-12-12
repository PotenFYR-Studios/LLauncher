# Contributing to LLauncher

Thanks for helping. This page explains how to build the project, how changes are reviewed, and how releases are made. It mirrors the conventions used across PotenFYR Studios repositories.

## Ground rules

- **No game content.** Never add game files, keys, decrypted data, or links to copies of the game. LLauncher only launches and configures open-source projects that the user already has.
- **Respect the user's files.** `linux.env` and `settings.ini` belong to the user. Values are passed at launch; a file is written only when an option cannot be passed, and the UI says so.
- **Be kind.** See the [Code of Conduct](CODE_OF_CONDUCT.md).

## Build

```bash
./build.sh            # release build
./build.sh --run      # build and start
cargo test            # unit tests
cargo clippy          # lints
```

Linux needs `libxkbcommon`, `wayland`, `libX11`, `mesa` and `fontconfig` development packages. Windows builds with the MSVC toolchain (`build.ps1`). A Windows check from Linux:

```bash
rustup target add x86_64-pc-windows-gnu
cargo build --target x86_64-pc-windows-gnu
```

## Project layout

| Folder | What lives there |
| --- | --- |
| `src/core` | Platform, files, builds, downloads, saves, processes. No UI code. |
| `src/app` | Application state and every operation (launch, install, delete, ...). |
| `src/ui` | The bridge between `App` and the Slint window: views and actions. |
| `ui/` | Slint markup: theme, widgets and one file per page. |
| `.github/` | CI, release workflow, changelog script and templates. |

## Commits and pull requests

Use [Conventional Commits](https://www.conventionalcommits.org/). The release notes are generated from them, with an emoji section for each type:

| Prefix | Section |
| --- | --- |
| `feat:` | ✨ New features |
| `fix:` | 🐛 Bug fixes |
| `perf:` | ⚡ Performance |
| `ui:` / `style:` | 💄 Interface |
| `sec:` | 🔒 Security |
| `refactor:` | ♻️ Refactoring |
| `docs:` | 📝 Documentation |
| `test:` | ✅ Tests |
| `build:` / `ci:` | 👷 Build and CI |
| `deps:` | ⬆️ Dependencies |
| `chore:` | 🔧 Maintenance |

Add `!` for a breaking change (`feat!: new storage layout`); it is listed under 💥 Breaking changes. A scope is shown in bold: `fix(saves): ...`.

## Releases

Releases are automatic. Every push to `main` builds Linux and Windows packages and publishes the release `v<version>` from `Cargo.toml`:

- **New version:** bump `version` in `Cargo.toml`. A new release is created.
- **Same version:** the existing release is rebuilt. Its tag moves to the new commit, its files are replaced, and its changelog is regenerated.
- A version with a suffix (`0.2.0-rc.1`) is marked as a pre-release. A manual run can also mark one.

## Security

Do not report vulnerabilities in public issues; follow [SECURITY.md](SECURITY.md) (GitHub private vulnerability reporting).

## License

By contributing, you agree that your contributions are licensed under the project's license: the Apache License 2.0 ([`LICENSE`](LICENSE)) with the Commons Clause condition ([`COMMONS-CLAUSE`](COMMONS-CLAUSE)).
