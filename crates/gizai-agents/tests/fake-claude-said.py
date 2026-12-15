#!/usr/bin/env python3
"""HT-63: stands in for `claude -p --input-format stream-json --permission-prompt-tool stdio` in the agents crate's tests of a
message written into an answer (`process::Answers::say`). The prompt is stdin's first line, one stream-json user message.
After its init line, the prompt decides what it does:
  take    takes in the next user line on stdin (within 10 s), as Claude Code at its next step: with --replay-user-messages it
          echoes it (a user line with isReplay true and the line's uuid); then answers "took: <text>"
  late    writes `waiting` in its working folder, waits for `go` there, answers "first" without reading stdin, then takes in a
          user line that comes within 5 s, as Claude Code does with one written too late: echoes it as above and answers
          "late: <text>" in a turn of its own, with a second result line
  ignore  writes `waiting`, waits for `go`, answers "first" without echoing anything, then reads stdin until it closes and
          writes how many seconds that took after its result line in `closed-after`
It exits 0."""
import json, os, select, sys, time

argv = sys.argv[1:]
unread = b""


def out(obj):
    print(json.dumps(obj), flush=True)


def line_in(timeout):
    """The next line on stdin within `timeout` seconds; None when none came, or stdin closed."""
    global unread
    end = time.time() + timeout
    while b"\n" not in unread:
        left = end - time.time()
        if left <= 0 or not select.select([0], [], [], left)[0]:
            return None
        chunk = os.read(0, 65536)
        if not chunk:
            return None
        unread += chunk
    line, unread = unread.split(b"\n", 1)
    return line.decode()


def text_of(msg):
    return "\n".join(c["text"] for c in msg["message"]["content"] if c.get("type") == "text")


def take(line):
    msg = json.loads(line)
    if "--replay-user-messages" in argv:
        out({"type": "user", "message": msg["message"], "session_id": "S", "parent_tool_use_id": None, "uuid": msg.get("uuid"), "isReplay": True})
    return text_of(msg)


def answer(text):
    out({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": text}]}, "session_id": "S"})
    out({"type": "result", "subtype": "success", "is_error": False, "result": text, "total_cost_usd": 0.01, "num_turns": 1, "session_id": "S"})


def wait_go():
    open("waiting", "w").close()
    t0 = time.time()
    while not os.path.exists("go") and time.time() - t0 < 30:
        time.sleep(0.02)


first = line_in(10)
if first is None:
    print("no prompt on stdin", file=sys.stderr)
    sys.exit(1)
mode = text_of(json.loads(first)).strip()
out({"type": "system", "subtype": "init", "session_id": "S", "model": "fake-model", "tools": [], "mcp_servers": []})
if mode == "take":
    line = line_in(10)
    answer(f"took: {take(line)}" if line is not None else "took nothing")
elif mode == "late":
    wait_go()
    answer("first")
    line = line_in(5)
    if line is not None:
        answer(f"late: {take(line)}")
elif mode == "ignore":
    wait_go()
    answer("first")
    t0 = time.time()
    while line_in(30) is not None:
        pass
    open("closed-after", "w").write(f"{time.time() - t0:.2f}")
else:
    print(f"unknown mode: {mode}", file=sys.stderr)
    sys.exit(1)
