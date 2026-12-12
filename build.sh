#!/usr/bin/env bash
# Build the Larp launcher for this machine.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

PROFILE=release
RUN=0
SHORTCUT=0
for arg in "$@"; do
  case "$arg" in
    --debug) PROFILE=debug ;;
    --run) RUN=1 ;;
    --install-shortcut) SHORTCUT=1 ;;
    -h|--help)
      sed -n '2,6p' "$0" | sed 's/^# \{0,1\}//'
      echo "Usage: ./build.sh [--debug] [--run] [--install-shortcut]"
      exit 0
      ;;
    *)
      echo "unknown option: $arg" >&2
      exit 2
      ;;
  esac
done

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo is not installed (install rustup: https://rustup.rs)" >&2
  exit 1
fi

if [[ "$PROFILE" == "release" ]]; then
  cargo build --release
else
  cargo build
fi

BIN="$PWD/target/$PROFILE/llauncher"
echo
echo "built: $BIN"

if [[ "$SHORTCUT" -eq 1 ]]; then
  "$BIN" --install-shortcut
fi
if [[ "$RUN" -eq 1 ]]; then
  "$BIN"
fi
