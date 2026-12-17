#!/usr/bin/env bash
# Headless smoke test. Starts Gizai inside a HEADLESS cage (never on Jeffrey's screen),
# with its own runtime dir and data dir, and waits for the UI's self-test report.
# Env: DATA=<data dir> (default .devdata/data), ROUTE=<start route> (ROUTE=board also runs the drag probe),
# MODE=<extra self-test> (MODE=run drives an agent run on a task route), TIMEOUT=<seconds> (default 40); GZ_HOME and
# GZ_SHELL give the app another home folder and $SHELL (the terminal test: a scratch home, so a shell in it reads and
# writes nothing in yours); GZ_SHOTS=<folder> lets the self-test take stills of the screen there (tour_still, as
# HERSIR_TOUR_DIR: the HT-73 start's board-summary-dark.png and board-summary-light.png). A new, empty data folder
# starts without the first start's onboarding
# (GIZAI_SKIP_ONBOARDING=1); GIZAI_SKIP_ONBOARDING=0 shows it.
set -uo pipefail
cd "$(dirname "$0")/.."
GZ=$PWD
BIN=${1:-$GZ/target/release/hersir}
DEV=$GZ/.devdata
DATA=${DATA:-$DEV/data}; ROUTE=${ROUTE:-}; MODE=${MODE:-}; TIMEOUT=${TIMEOUT:-40}
mkdir -p "$DEV/run" "$DATA" "$DEV/xdg"; chmod 700 "$DEV/run"
REPORT=$DEV/selftest.json; rm -f "$REPORT"
# The fake Claudes start with `env python3`, and Hersir asks node for its version. The cage has XDG folders of its own, and
# sometimes another HOME, so one that is a version manager's shim doesn't start as it does for you: mise takes
# ~/.config/mise/config.toml, above a card's worktree, for a project's file there, and refuses it or first downloads the
# program into the cage's empty data folder, with the probe waiting (GA-447). So the cage's PATH starts with a folder with
# the python3 and the node your shell runs.
PY=$(python3 -c 'import sys; print(sys.executable)') || { echo "SMOKE FAIL: python3 doesn't start"; exit 1; }
rm -rf "$DEV/cage-bin"; mkdir -p "$DEV/cage-bin"; ln -s "$PY" "$DEV/cage-bin/python3"
NODE=$(node -p process.execPath 2>/dev/null) && ln -s "$NODE" "$DEV/cage-bin/node"
env -i HOME="${GZ_HOME:-$HOME}" ${GZ_SHELL:+SHELL="$GZ_SHELL"} PATH="$DEV/cage-bin:$PATH" USER="${USER:-gizai}" LANG="${LANG:-C.UTF-8}" \
  XDG_RUNTIME_DIR="$DEV/run" \
  WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=gles2 WLR_RENDER_DRM_DEVICE=/dev/dri/renderD128 \
  GIZAI_DATA_DIR="$DATA" GIZAI_SELFTEST="$REPORT" GIZAI_ROUTE="$ROUTE" GIZAI_SELFTEST_MODE="$MODE" \
  GIZAI_SKIP_ONBOARDING="${GIZAI_SKIP_ONBOARDING-1}" ${GZ_SHOTS:+HERSIR_TOUR_DIR="$GZ_SHOTS"} \
  XDG_DATA_HOME="$DEV/xdg/data" XDG_CACHE_HOME="$DEV/xdg/cache" XDG_CONFIG_HOME="$DEV/xdg/config" \
  __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json \
  timeout -k 5 "$TIMEOUT" dbus-run-session -- cage -- "$BIN" > "$DEV/smoke.log" 2>&1
python3 - "$REPORT" <<'PY'
import json, sys
try:
    r = json.load(open(sys.argv[1]))
except Exception as e:
    print("SMOKE FAIL: no report (", e, ") — see .devdata/smoke.log"); sys.exit(1)
if r.get("ready") and not r.get("errors"):
    print("SMOKE OK", json.dumps({k: v for k, v in r.items() if k != "errors"}))
else:
    print("SMOKE FAIL", json.dumps(r)); sys.exit(1)
PY
