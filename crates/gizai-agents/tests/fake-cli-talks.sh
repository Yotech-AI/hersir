#!/bin/sh
# HT-100 QA: stands in for a coding CLI that talks on stdin and stdout, a line at a time (an ACP agent, Codex's app server),
# never a real one. It says "ready", then for each line it reads on stdin "read: <line>"; the line "stop" makes it say
# "stopping" and end by itself with 0; at the end of stdin it says "bye" and ends with 0. It ignores SIGINT, so a Stop that
# didn't write its "stop" line first only ends it later, with a signal.
trap '' INT
echo "ready"
while IFS= read -r line; do
  case "$line" in
    stop) echo "stopping"; exit 0 ;;
    *) echo "read: $line" ;;
  esac
done
echo "bye"
exit 0
