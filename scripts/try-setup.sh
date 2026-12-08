#!/usr/bin/env bash
# Try the first start's onboarding in a real Hersir, next to the one you use. Builds a Hersir and starts it on test
# data of its own:
#   - data in .devdata/onboarding-test, so the onboarding shows;
#   - secrets in a file beside it (HERSIR_FAKE_KEYCHAIN), not in your keychain. Only a debug build reads that, so this
#     is one: it starts and runs slower than the Hersir you use;
#   - its own app id (dev.hersir.try), so the window's storage isn't the installed Hersir's;
#   - its own build folder (target/try-setup), so scripts/run.sh never starts this build;
#   - its agents paused (HERSIR_PAUSE_AGENTS=1): the projects it makes are your real repositories.
# The Hersir you use (its app, data, keychain and window storage) is never touched. A build outside an install never
# updates itself. The Chief's chat runs for real, on your Claude Code.
#   scripts/try-setup.sh               build when needed, then start
#   scripts/try-setup.sh --again       start over on empty data (the old test data moves to .devdata/onboarding-test-<time>)
#   scripts/try-setup.sh --build-only  build, don't start
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/env.sh
again=0 start=1
for arg in "$@"; do
  case "$arg" in
    --again) again=1 ;;
    --build-only) start=0 ;;
    *) echo "try-setup.sh: unknown option $arg (use --again or --build-only)" >&2; exit 2 ;;
  esac
done

# At most two compile jobs: slower, but the computer stays usable.
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
export CARGO_TARGET_DIR="$PWD/target/try-setup"
BIN="$CARGO_TARGET_DIR/debug"
[ -d node_modules ] || npm ci
if [ ! -x "$BIN/hersir" ] || [ -n "$(find src src-tauri/src src-tauri/tauri.conf.json src-tauri/capabilities crates index.html package.json -newer "$BIN/hersir" -print -quit)" ]; then
  npm run tauri build -- --debug --no-bundle --config '{"identifier":"dev.hersir.try"}'
fi
if [ ! -x "$BIN/hersir-mcp" ] || [ -n "$(find crates/gizai-mcp -newer "$BIN/hersir-mcp" -print -quit)" ]; then
  cargo build -q -p gizai-mcp
fi
[ "$start" = 1 ] || { echo "Built: ${BIN/#$HOME/~}/hersir"; exit 0; }

DATA="$PWD/.devdata/onboarding-test"
if [ "$again" = 1 ] && [ -e "$DATA" ]; then
  old="$DATA-$(date +%Y%m%d-%H%M%S)"
  mv "$DATA" "$old"
  [ -e "$DATA.keychain.json" ] && mv "$DATA.keychain.json" "$old.keychain.json"
  echo "The old test data is in ${old/#$HOME/~}."
fi
mkdir -p "$PWD/.devdata"
export HERSIR_DATA_DIR="$DATA"
export HERSIR_FAKE_KEYCHAIN="$DATA.keychain.json"
export HERSIR_SKIP_ONBOARDING=0
# The projects are your real repositories: no agent takes a card (and pushes a branch) until you resume them in Settings.
export HERSIR_PAUSE_AGENTS=1
unset GIZAI_DATA_DIR GIZAI_FAKE_KEYCHAIN GIZAI_SKIP_ONBOARDING GIZAI_PAUSE_AGENTS
# Linux without an NVIDIA GPU: Mesa's EGL, as scripts/run.sh does
if [ "$(uname)" = Linux ] && ! lspci 2>/dev/null | grep -qi nvidia; then
  export __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json
fi
echo "Hersir on the test data in ${DATA/#$HOME/~}, starting with the onboarding. Quit it with Cmd+Q (Ctrl+Q on Linux)."
# --window: in a terminal, hersir alone opens the terminal app (GA-417)
exec "$BIN/hersir" --window
