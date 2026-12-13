#!/usr/bin/env bash
# Write release notes for a version from the git history.
#
#   changelog.sh <version> [<repo> <commit>]
#
# Commits since the previous *different* version tag are grouped by their
# Conventional Commit prefix (feat:, fix:, perf:, ui:, docs:, ...). A rebuild
# of the same version regenerates the whole list, so new commits show up.
set -euo pipefail

VERSION="${1:?version}"
REPO="${2:-}"
SHA="${3:-$(git rev-parse HEAD)}"
TAG="v${VERSION}"

# The newest tag that is not this version, reachable from HEAD.
PREV=""
while read -r t; do
  if [[ -n "$t" && "$t" != "$TAG" ]]; then PREV="$t"; break; fi
done < <(git tag --merged HEAD --sort=-creatordate 'v*' 2>/dev/null)
RANGE="${PREV:+${PREV}..}HEAD"

declare -A TITLE=(
  [feat]="✨ New features"
  [fix]="🐛 Bug fixes"
  [perf]="⚡ Performance"
  [ui]="💄 Interface"
  [style]="💄 Interface"
  [sec]="🔒 Security"
  [security]="🔒 Security"
  [refactor]="♻️ Refactoring"
  [docs]="📝 Documentation"
  [test]="✅ Tests"
  [build]="👷 Build and CI"
  [ci]="👷 Build and CI"
  [deps]="⬆️ Dependencies"
  [chore]="🔧 Maintenance"
  [other]="📦 Other changes"
)
ORDER=(feat fix perf ui sec refactor docs test build deps chore other)
declare -A ITEMS=()
BREAKING=""

while IFS=$'\x1f' read -r hash subject author; do
  [[ -z "$hash" ]] && continue
  # Skip merge noise and release bookkeeping.
  [[ "$subject" =~ ^(Merge |release:|chore\(release\)) ]] && continue
  type="other"; text="$subject"
  if [[ "$subject" =~ ^([a-zA-Z]+)(\(([^\)]+)\))?(!)?:[[:space:]]*(.*)$ ]]; then
    t="${BASH_REMATCH[1],,}"; scope="${BASH_REMATCH[3]}"; bang="${BASH_REMATCH[4]}"; text="${BASH_REMATCH[5]}"
    case "$t" in
      feat|fix|perf|ui|refactor|docs|test|build|ci|deps|chore) type="$t" ;;
      style) type="ui" ;;
      sec|security) type="sec" ;;
      *) type="other"; text="$subject" ;;
    esac
    [[ "$type" == "ci" ]] && type="build"
    [[ -n "$scope" ]] && text="**${scope}:** ${text}"
    [[ -n "$bang" ]] && BREAKING+="- ${text} (\`${hash}\`)"$'\n'
  fi
  ITEMS[$type]+="- ${text} (\`${hash}\`, ${author})"$'\n'
done < <(git log --no-merges --format='%h%x1f%s%x1f%an' "$RANGE")

echo "## 🚀 LLauncher ${TAG}"
echo
echo "> Unofficial helper launcher for open-source GTA VI PC projects. It ships no game files; you need your own legally obtained copy."
echo
if [[ -n "$BREAKING" ]]; then
  echo "### 💥 Breaking changes"
  echo
  printf '%s\n' "$BREAKING"
fi
any=0
for type in "${ORDER[@]}"; do
  [[ -z "${ITEMS[$type]:-}" ]] && continue
  any=1
  echo "### ${TITLE[$type]}"
  echo
  printf '%s\n' "${ITEMS[$type]}"
done
if [[ $any -eq 0 ]]; then
  echo "_No changes since ${PREV:-the first commit}._"
  echo
fi

cat <<NOTES
### 📥 Downloads

| Platform | File |
| --- | --- |
| 🐧 Linux x86_64 | \`llauncher-${VERSION}-linux-x86_64\` |
| 🐧 Linux ARM64 | \`llauncher-${VERSION}-linux-aarch64\` |
| 🪟 Windows x86_64 | \`llauncher-${VERSION}-windows-x86_64.exe\` |
| 🪟 Windows ARM64 | \`llauncher-${VERSION}-windows-aarch64.exe\` |
| 📦 Source | \`llauncher-${VERSION}-source.tar.gz\` |

Each one is a single portable file: no installer, no runtime, nothing beside it. On Linux make it executable once:

\`\`\`sh
chmod +x llauncher-${VERSION}-linux-x86_64
./llauncher-${VERSION}-linux-x86_64
\`\`\`

The same files without the version in the name (\`llauncher-linux-x86_64\`, \`llauncher-windows-x86_64.exe\`, …) always carry the newest release, which is what \`releases/latest/download/<name>\` and the one-line installs use.

Check a download with \`sha256sum -c SHA256SUMS.txt\`.

NOTES
if [[ -n "$REPO" ]]; then
  echo "🔨 Built from [\`${SHA:0:7}\`](https://github.com/${REPO}/commit/${SHA}) on $(date -u '+%Y-%m-%d %H:%M UTC')."
  # An `if`, not `[[ ]] &&`: as the last command, a false test would make the
  # script exit 1 on the first release, when there is no previous tag.
  if [[ -n "$PREV" ]]; then
    echo "📜 Full diff: https://github.com/${REPO}/compare/${PREV}...${TAG}"
  fi
fi
