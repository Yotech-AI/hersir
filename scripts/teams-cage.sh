# scripts/teams-cage.sh (HT-160): the Teams steps' setup for the headless UI test, sourced by scripts/ui-test.sh from the
# repository's root (or by hand: `source scripts/teams-cage.sh`). A fake Hersir Cloud, and Hersirs that each run in a
# HEADLESS cage of their own (never on your screen) against it, each with its own data folder, keychain file, home,
# CLAUDE_CONFIG_DIR and CODEX_HOME under $TEAMS_DIR (.devdata/teams), so nothing of yours is read or written.
#
# They run the debug build target/debug/hersir-teams (`npm run tauri build -- --debug --no-bundle` with
# VITE_HERSIR_TEAMS=1, copied there so `cargo test` can't put a build without the app's pages in its place): only a debug
# build reads HERSIR_CLOUD_URL, HERSIR_FAKE_KEYCHAIN and HERSIR_CLOUD_SIGN_IN_AS. With the last, Sign in to Hersir Cloud
# fetches the sign-in address itself for that email, so the fake signs that account in without a browser. The other
# steps keep the release build.
#
#   teams_app                        builds the debug app (when a source is newer), the fake and prep_teams
#   teams_cloud [<option>…]          starts the fake Hersir Cloud with its control endpoint, and waits until it is up:
#                                    --workspace <name> --member <email>[:<role>[:<name>]]… sets up a workspace (the
#                                    first member owns it). Sets TEAMS_CLOUD_URL, TEAMS_CLOUD_KEY, TEAMS_CONTROL, TEAMS_WS
#   teams_ctl <GET|POST> <path> [<name>=<value>…]
#                                    one call to the fake's control endpoint (values percent-encoded): its JSON, or a
#                                    status other than 0 (crates/gizai-cloud-client/src/fake_control.rs lists the calls)
#   teams_json <python expression>   reads JSON from stdin as v and prints the expression: teams_json 'v[0]["role"]'
#   teams_hersir <name> <email> [<data folder>]
#                                    a Hersir: a copy of that data folder (none: a new one), a computer of its own called
#                                    <name>, which signs in to the fake as <email>
#   teams_start <name> <route> <mode> [<seconds>]
#                                    starts that Hersir in its own cage, in the background, with HERSIR_ROUTE and
#                                    HERSIR_SELFTEST_MODE as scripts/smoke-cage.sh gives them (40 s by default), and
#                                    the fake Claude Code and Codex first on its PATH as claude and codex
#   teams_wait <name>                waits for that start to end and checks its report: "TEAMS OK <name>" or "TEAMS FAIL
#                                    <name>" with its status; with TEAMS_SHOTS, an error of its steps (a named click, a
#                                    see: or a type: that found nothing: $TEAMS_SHOTS/<name>/steps.json) fails it too
#   teams_run <name> <route> <mode> [<seconds>]   teams_start, then teams_wait
#   teams_report <name>              the self-test's report of that Hersir's last start
#   teams_until <seconds> <command…> runs the command every 0.2 s until it succeeds: a step waits for the other Hersir
#                                    (teams_until 20 teams_claimed ben@example.com)
#   teams_claimed <email>            whether a member with that email holds a live claim in $TEAMS_WS
#   teams_end                        ends what it started that still runs, the Hersirs, then the fake
#
# It ends only the PIDs it started: each Hersir's and the fake's `timeout`, which takes its own program with it (`-k 5`:
# also one that doesn't stop), and then waits until nothing of that `timeout`'s process group is left (cage and WebKit's
# processes close after it), ending what is left after 10 s. teams_cloud sets traps, so that happens when ui-test.sh
# ends, also after a failing step or Ctrl+C; and a `timeout` ends its program by itself (TEAMS_LIFE, 1800 s, for the fake). A Hersir's start leaves
# $TEAMS_DIR/<name>/cage.log, selftest.json and its data, so a second start goes on from the first.

[ -n "$(type -t gz_sources)" ] || source scripts/app-ready.sh

TEAMS_DIR=${TEAMS_DIR:-$PWD/.devdata/teams}
TEAMS_BIN=${TEAMS_BIN:-$PWD/target/debug/hersir-teams}
TEAMS_LIFE=${TEAMS_LIFE:-1800}
declare -ga TEAMS_PIDS=()
declare -gA TEAMS_STARTED=()

teams_app() {
  local bin=$TEAMS_BIN
  if [ ! -x "$bin" ] || [ -n "$(gz_sources -newer "$bin" -print -quit)" ]; then
    echo "building the Teams steps' app (npm run tauri build -- --debug --no-bundle, with VITE_HERSIR_TEAMS=1)"
    (source scripts/env.sh && { [ -d node_modules ] || npm ci; } && VITE_HERSIR_TEAMS=1 npm run tauri build -- --debug --no-bundle) || return 1
    cp target/debug/hersir "$bin.part" && mv "$bin.part" "$bin" || return 1
  fi
  (source scripts/env.sh && cargo build -q -p gizai-cloud-client --example fake-cloud && cargo build -q -p gizai-core --example prep_teams) || return 1
}

# The value of NAME in the fake's ready file.
teams_ready_value() { sed -n "s/^$1='\(.*\)'\$/\1/p" "$TEAMS_DIR/cloud.env"; }

teams_cloud() {
  mkdir -p "$TEAMS_DIR" || return 1
  trap teams_end EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM
  rm -f "$TEAMS_DIR/cloud.env"
  timeout -k 5 "$TEAMS_LIFE" target/debug/examples/fake-cloud --control 0 --ready-file "$TEAMS_DIR/cloud.env" "$@" \
    > "$TEAMS_DIR/cloud.log" 2>&1 &
  TEAMS_CLOUD_PID=$!
  TEAMS_PIDS+=("$TEAMS_CLOUD_PID")
  local i
  for i in $(seq 200); do
    [ -f "$TEAMS_DIR/cloud.env" ] && break
    kill -0 "$TEAMS_CLOUD_PID" 2>/dev/null || break
    sleep 0.1
  done
  if [ ! -f "$TEAMS_DIR/cloud.env" ]; then
    echo "TEAMS FAIL: the fake Hersir Cloud didn't start — see $TEAMS_DIR/cloud.log"
    return 1
  fi
  TEAMS_CLOUD_URL=$(teams_ready_value HERSIR_CLOUD_URL)
  TEAMS_CLOUD_KEY=$(teams_ready_value HERSIR_CLOUD_ENTITLEMENT_KEY)
  TEAMS_CONTROL=$(teams_ready_value HERSIR_FAKE_CLOUD_CONTROL)
  TEAMS_WS=$(teams_ready_value HERSIR_FAKE_CLOUD_WORKSPACE)
  echo "the fake Hersir Cloud at $TEAMS_CLOUD_URL, its control endpoint at $TEAMS_CONTROL${TEAMS_WS:+, workspace $TEAMS_WS}"
}

teams_ctl() {
  local method=$1 path=$2 kv out code
  shift 2
  local args=()
  for kv in "$@"; do args+=(--data-urlencode "$kv"); done
  out=$(curl -sS -G -X "$method" -w '\n%{http_code}' "${args[@]}" "$TEAMS_CONTROL$path") || return 1
  code=${out##*$'\n'}
  out=${out%$'\n'*}
  if [ "$code" = 200 ]; then printf '%s\n' "$out"; else echo "teams_ctl $method $path: $code $out" >&2; return 1; fi
}

teams_json() { python3 -c 'import json, sys; v = json.load(sys.stdin); r = eval(sys.argv[1]); print(r if isinstance(r, str) else json.dumps(r))' "$1"; }

teams_hersir() {
  local name=$1 email=$2 from=${3:-}
  case $name in ''|*/*|.*) echo "teams_hersir: \"$name\" isn't a name for a Hersir"; return 1 ;; esac
  [ -n "$email" ] || { echo "teams_hersir $name: its email is needed"; return 1; }
  local dir=$TEAMS_DIR/$name
  rm -rf "$dir" && mkdir -p "$dir/data" "$dir/home/.claude" "$dir/home/.codex" "$dir/run" "$dir/xdg/data" "$dir/xdg/cache" "$dir/xdg/config" || return 1
  chmod 700 "$dir/run"
  if [ -n "$from" ]; then cp -r "$from/." "$dir/data/" || return 1; fi
  printf '%s\n' "$email" > "$dir/email"
  target/debug/examples/prep_teams "$dir/data" "$name" > /dev/null || { echo "teams_hersir $name: prep_teams failed"; return 1; }
}

teams_start() {
  local name=$1 route=${2:-} mode=${3:-} seconds=${4:-40}
  local dir=$TEAMS_DIR/$name
  [ -f "$dir/email" ] || { echo "teams_start: no Hersir $name (teams_hersir makes it)"; return 1; }
  [ -n "${TEAMS_CLOUD_URL:-}" ] || { echo "teams_start: no fake Hersir Cloud (teams_cloud starts it)"; return 1; }
  # the python3 and node your shell runs, as scripts/smoke-cage.sh gives the cage them (GA-447)
  local py node
  py=$(python3 -c 'import sys; print(sys.executable)') || { echo "TEAMS FAIL $name: python3 doesn't start"; return 1; }
  rm -rf "$dir/cage-bin" && mkdir -p "$dir/cage-bin" && ln -s "$py" "$dir/cage-bin/python3"
  node=$(node -p process.execPath 2>/dev/null) && ln -s "$node" "$dir/cage-bin/node"
  # the fake Claude Code and Codex as claude and codex, first on its PATH, so an agent a Hersir starts (a column that starts
  # cards by itself) never runs the real CLI in /usr/bin; a wrapper, as each fake finds its fixtures next to itself
  local fake
  for fake in claude codex; do
    printf '#!/bin/sh\nexec "%s" "$@"\n' "$PWD/crates/gizai-agents/tests/fake-$fake.sh" > "$dir/cage-bin/$fake" && chmod +x "$dir/cage-bin/$fake" || return 1
  done
  rm -f "$dir/selftest.json"
  [ -z "${TEAMS_SHOTS:-}" ] || { mkdir -p "$TEAMS_SHOTS/$name" && rm -f "$TEAMS_SHOTS/$name/steps.json"; }
  env -i HOME="$dir/home" PATH="$dir/cage-bin:$PATH" USER="${USER:-hersir}" LANG="${LANG:-C.UTF-8}" \
    CLAUDE_CONFIG_DIR="$dir/home/.claude" CODEX_HOME="$dir/home/.codex" \
    XDG_RUNTIME_DIR="$dir/run" XDG_DATA_HOME="$dir/xdg/data" XDG_CACHE_HOME="$dir/xdg/cache" XDG_CONFIG_HOME="$dir/xdg/config" \
    WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=gles2 WLR_RENDER_DRM_DEVICE=/dev/dri/renderD128 \
    HERSIR_DATA_DIR="$dir/data" HERSIR_FAKE_KEYCHAIN="$dir/keychain.json" \
    HERSIR_CLOUD_URL="$TEAMS_CLOUD_URL" HERSIR_CLOUD_ENTITLEMENT_KEY="$TEAMS_CLOUD_KEY" HERSIR_CLOUD_SIGN_IN_AS="$(cat "$dir/email")" \
    HERSIR_SELFTEST="$dir/selftest.json" HERSIR_ROUTE="$route" HERSIR_SELFTEST_MODE="$mode" HERSIR_SKIP_ONBOARDING=1 \
    ${TEAMS_SHOTS:+HERSIR_TOUR_DIR="$TEAMS_SHOTS/$name"} \
    __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json \
    timeout -k 5 "$seconds" dbus-run-session -- cage -- "$TEAMS_BIN" > "$dir/cage.log" 2>&1 &
  TEAMS_STARTED[$name]=$!
  TEAMS_PIDS+=("$!")
}

# Waits up to 10 s until nothing of process group <pgid> runs any more, then ends what is left of it: a `timeout` this
# helper started leads its own group (pgid = its PID), and what its program started stays in it (cage, WebKit's
# processes), so this ends nothing else. `timeout` itself may end before them.
teams_group_gone() {
  local g=$1 i
  for i in $(seq 50); do
    [ -z "$(ps -eo pgid= | awk -v g="$g" '$1 == g')" ] && return 0
    sleep 0.2
  done
  kill -KILL -- "-$g" 2>/dev/null
  for i in $(seq 25); do
    [ -z "$(ps -eo pgid= | awk -v g="$g" '$1 == g')" ] && return 0
    sleep 0.2
  done
  echo "teams: process group $g didn't end"
  return 1
}

teams_report() { cat "$TEAMS_DIR/$1/selftest.json" 2>/dev/null; }

teams_wait() {
  local name=$1 pid=${TEAMS_STARTED[$1]:-}
  [ -n "$pid" ] || { echo "teams_wait: $name wasn't started"; return 1; }
  wait "$pid" 2>/dev/null
  teams_group_gone "$pid"
  unset "TEAMS_STARTED[$name]"
  python3 - "$TEAMS_DIR/$name/selftest.json" "$name" "${TEAMS_SHOTS:+$TEAMS_SHOTS/$name/steps.json}" <<'PY'
import json, os, sys
path, name, steps = sys.argv[1], sys.argv[2], sys.argv[3]
try:
    r = json.load(open(path))
except Exception as e:
    print(f"TEAMS FAIL {name}: no report ({e}) — see {path.rsplit('/', 1)[0]}/cage.log"); sys.exit(1)
# with TEAMS_SHOTS, the steps mode's own report (its named clicks, see: and type:): an error there fails the start too
if steps and os.path.exists(steps):
    errs = json.load(open(steps)).get("errors") or []
    if errs: r["errors"] = (r.get("errors") or []) + [f"steps: {e}" for e in errs]
if r.get("ready") and not r.get("errors"):
    print(f"TEAMS OK {name}", json.dumps({k: v for k, v in r.items() if k != "errors"}))
else:
    print(f"TEAMS FAIL {name}", json.dumps(r)); sys.exit(1)
PY
}

teams_run() { teams_start "$@" && teams_wait "$1"; }

teams_until() {
  local seconds=$1 i
  shift
  for i in $(seq $((seconds * 5))); do
    "$@" > /dev/null 2>&1 && return 0
    sleep 0.2
  done
  echo "teams_until: \"$*\" didn't succeed within $seconds s"
  return 1
}

teams_claimed() {
  local member
  member=$(teams_ctl GET /teams/members ws="$TEAMS_WS" | teams_json "next((m['member_id'] for m in v if m['email'] == '$1'), '')") || return 1
  [ -n "$member" ] || return 1
  [ "$(teams_ctl GET /teams/claims ws="$TEAMS_WS" | teams_json "any(c['member_id'] == '$member' and c['live'] for c in v)")" = true ]
}

teams_end() {
  local pid i running
  # only this shell's own jobs that still run: a PID it reaped already may be another program's by now
  running=" $(jobs -pr | tr '\n' ' ') "
  # the Hersirs first (the fake is the first started)
  for ((i = ${#TEAMS_PIDS[@]} - 1; i >= 0; i--)); do
    pid=${TEAMS_PIDS[i]}
    [[ $running == *" $pid "* ]] && kill -TERM "$pid" 2>/dev/null
  done
  for pid in "${TEAMS_PIDS[@]}"; do
    wait "$pid" 2>/dev/null
    teams_group_gone "$pid"
  done
  TEAMS_PIDS=()
  TEAMS_STARTED=()
}
