#!/usr/bin/env bash
# Stands in for another coding CLI in tests (GA-3), never a real one: an Other CLI that reads plain text. HT-108: Codex has its
# own fake, its app server's (fake-codex-app-server.cjs; fake-codex.sh starts it on Linux and macOS), since a card's run on Codex
# goes through its app server; the `codex exec` part that was here went with Codex's own `codex exec`. It writes its argv,
# FAKE_ACCOUNT and the prompt's size to stderr, then plain text for a card it finished. A prompt containing FAKE_NO_RESULT ends
# without the GIZAI_RESULT line. FAKE_TEMP=1 (GA-48) also writes TMPDIR, TMP and TEMP, whether that folder is there, what is in
# it and the whole prompt to stderr, and leaves a file and a folder in it for Gizai to empty. FAKE_LEARNED in the prompt adds a
# `learned` line to the result line, "Learned on <FAKE_KIND, else other>." (GA-19).
prompt="$(cat)"   # the prompt on stdin (empty when it came as an argument)
echo "argv: $*" >&2
echo "account: ${FAKE_ACCOUNT:-none}" >&2
# Claude Code's own memory switch (GA-85), which these CLIs aren't given: "unset".
echo "auto memory: ${CLAUDE_CODE_DISABLE_AUTO_MEMORY-unset}" >&2
echo "prompt chars: ${#prompt}" >&2
if [ -n "${FAKE_TEMP:-}" ]; then
  echo "temp: TMPDIR=${TMPDIR:-} TMP=${TMP:-} TEMP=${TEMP:-}" >&2
  if [ -n "${TMPDIR:-}" ] && [ -d "$TMPDIR" ]; then
    echo "temp exists: yes" >&2
    # what was in it when the run started (GA-210: nothing)
    echo "temp entries: $(ls -A "$TMPDIR" | tr '\n' ' ')" >&2
    mkdir -p "$TMPDIR/scratch" && echo x > "$TMPDIR/scratch/test.db" && echo y > "$TMPDIR/left.txt"
  else
    echo "temp exists: no" >&2
  fi
  printf 'prompt>>%s<<prompt\n' "${prompt:-$*}" >&2
fi
all="$prompt $*"
learned=''
if [[ "$all" == *FAKE_LEARNED* ]]; then
  learned=",\"learned\":[\"Learned on ${FAKE_KIND:-other}.\"]"
fi
printf '\033[1mWorking\033[0m on it\n'
echo "progress 50%"$'\r'"progress 100%"
if [[ "$all" != *FAKE_NO_RESULT* ]]; then
  echo 'GIZAI_RESULT: {"outcome":"ready_for_testing","summary":"done on other","issues":[]'"$learned"'}'
fi
