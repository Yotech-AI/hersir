#!/bin/sh
# HT-108: Codex for the tests on Linux and macOS, never the real one: the node fake of its app server
# (fake-codex-app-server.cjs) with the arguments it was given. A CLI saved with this file as its program runs as Hersir starts
# Codex: `codex app-server` for a card's run, the chat, a board check and the heartbeat, `codex login status` and `codex --version`.
exec node "$(dirname "$0")/fake-codex-app-server.cjs" "$@"
