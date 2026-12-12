# Security Policy

## Supported Versions

| Version | Supported |
|---------|-----------|
| 0.1.x (main) | yes |

Only the newest release receives security fixes.

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues.**

Use GitHub's **private vulnerability reporting** for this repository:

1. Go to the **Security** tab of [PotenFYR-Studios/LLauncher](https://github.com/PotenFYR-Studios/LLauncher/security)
2. Click **Report a vulnerability**
3. Describe the issue and how to reproduce it

If private vulnerability reporting is not available, contact the maintainers directly through [PotenFYR Studios](https://potenfyr.in).

Please include as much of the following as you can:

- Affected component (downloads and checksum verification, archive extraction, process launch, GitHub token handling, release pipeline, UI)
- LLauncher version and platform (Linux/Windows, architecture)
- Reproduction steps
- Impact assessment: what an attacker gains, and from what starting position

**Scrub before pasting:** remove GitHub tokens, usernames in paths you consider private, and anything else personal from logs and diagnostic bundles.

## What to Expect

- Acknowledgement target: within 48 hours.
- Triage with you in the thread; severity assessed on real impact.
- The fix ships through the normal release pipeline. Every release carries `SHA256SUMS.txt`.
- Credit in the changelog unless you prefer otherwise.

## Scope Notes

**In scope:** the launcher itself, how it downloads and verifies files (checksums, resumable downloads, archive extraction and path handling), how it starts and stops processes, how it stores and uses GitHub tokens, and the release workflow.

**Out of scope:** bugs in the game builds that LLauncher starts (report those to the build's own project), vulnerabilities in third-party services it queries (GitHub, PortWatch), and social engineering.

**Built-in defenses:**

- Downloads are verified against published SHA-256 checksums where the source provides them.
- Destructive operations refuse to touch the game folder, saves, the vault, backups, the launcher config, or any running build.
- No telemetry: no usage data is collected or uploaded. Network access goes to the build sources you add, PortWatch, and the official component sources.
