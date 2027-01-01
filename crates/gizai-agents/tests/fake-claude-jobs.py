#!/usr/bin/env python3
"""HT-187: stands in for `claude -p --input-format stream-json` whose turn ends while a command it started goes on in the
background (Bash with run_in_background), never the real one. It reads stdin all the time: each user line is a turn of its own
in the same process, as in Claude Code, and it stays open until stdin closes and no job runs.

The words in a turn's last paragraph decide what that turn does, in this order:
  OUTSIDE                uses WebSearch, a tool from outside Hersir
  TOOLS <n>              uses Read n times
  JOB <id>               starts the background job <id> (a `sleep 600` in this process group), described as "Watch <id>"; more
                         than one may be named
  CALL <tool> <json>     calls one of Hersir's tools over the MCP server in --mcp-config
  SLOW <seconds>         takes that long before its last text
It ends with the text "Answer: <that paragraph>". A project's board check is SLOW 4, whatever its prompt says.

Words in any turn that hold for the process from then on:
  HELD                   the result line of each turn is held back while a job runs, and comes once none does
  NOLIST                 no background_tasks_changed lines, only task_started, task_updated and task_notification
  NOECHO                 after this turn it reads no more user lines, so it echoes none
  DEAF                   ignores stop_task
  CHATTY                 writes a line every second while it waits for a job
  BARE                   its jobs have no description, and a long command with a secret in it

Files next to the --mcp-config file (the working folder without one) drive it from the test:
  end-<id>               the job <id> ends. With "wake" in it, the process then takes a turn by itself: "Job <id> is done."
                         (with more words after "wake" on that line, they are its paragraph, as above)
  between                one line `<tool> <json>`: it calls that tool now, outside any turn, and writes what came back in
                         between-said
It writes there: turns.jsonl (each turn: pid, session, resumed, prompt, uuid, argv), job-<id>.pid, and stops.jsonl (each stop_task).
Cost is the process's total so far (0.01 a turn), tokens are the turn's own: 1000 and 100, then 500 and 50."""
import json, os, re, select, signal, subprocess, sys, time

argv = sys.argv[1:]


def flag(name):
    return argv[argv.index(name) + 1] if name in argv and argv.index(name) + 1 < len(argv) else None


def out(obj):
    print(json.dumps({**obj, "session_id": sid}), flush=True)


stdio = "--permission-prompt-tool" in argv
if "--input-format" in argv and not stdio:
    # asked for the model list
    sys.stdin.readline()
    sys.stdout.write(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures", "models-init.jsonl")).read())
    sys.stdout.flush()
    sys.stdin.read()
    sys.exit(0)

sid = flag("--resume") or flag("--session-id") or "none"
config = flag("--mcp-config")
here = os.path.dirname(config) if config else os.getcwd()
server = json.load(open(config))["mcpServers"].get("hersir") if config else None
mode = set()
jobs = {}      # id -> its process
held = []      # result lines held back
turns = 0
waiting = []   # user lines read, not taken in yet
unread = b""
closed = False
mcp = None
calls = 0


def there(name):
    return os.path.join(here, name)


def note(name, obj):
    with open(there(name), "a") as f:
        f.write(json.dumps(obj) + "\n")


def rpc(method, params, answer=True):
    global calls
    calls += 1
    msg = {"jsonrpc": "2.0", "method": method, "params": params}
    if answer:
        msg["id"] = calls
    mcp.stdin.write(json.dumps(msg) + "\n")
    mcp.stdin.flush()
    return json.loads(mcp.stdout.readline() or "{}") if answer else None


def hersir(tool, args, use):
    """Calls Hersir's tool: (text, is_error)."""
    global mcp
    if mcp is None:
        mcp = subprocess.Popen([server["command"], *server.get("args", [])], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                               env={**os.environ, **server.get("env", {})}, text=True, bufsize=1)
        rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "fake-claude", "version": "0"}})
        rpc("notifications/initialized", {}, answer=False)
    r = rpc("tools/call", {"name": tool, "arguments": args, "_meta": {"claudecode/toolUseId": use}})
    r = r.get("result") or {"content": [{"type": "text", "text": json.dumps(r)}], "isError": True}
    return r["content"][0]["text"], bool(r.get("isError"))


def event(**e):
    out({"type": "stream_event", "event": e, "parent_tool_use_id": None})


def message(block, stop, usage):
    """One message of the model's, streamed as Claude Code does."""
    event(type="message_start", message={"role": "assistant", "usage": {"input_tokens": usage[0], "output_tokens": 0}})
    start = {**block, "text": ""} if block["type"] == "text" else {**block, "input": {}}
    event(type="content_block_start", index=0, content_block=start)
    if block["type"] == "text":
        event(type="content_block_delta", index=0, delta={"type": "text_delta", "text": block["text"]})
    out({"type": "assistant", "message": {"role": "assistant", "content": [block], "stop_reason": None}, "parent_tool_use_id": None})
    event(type="content_block_stop", index=0)
    event(type="message_delta", delta={"stop_reason": stop}, usage={"output_tokens": usage[1]})
    event(type="message_stop")


uses = 0
THINKS = 0.2


def use_tool(name, args, run):
    global uses
    uses += 1
    use = "toolu_%d_%d" % (os.getpid(), uses)
    message({"type": "tool_use", "id": use, "name": name, "input": args}, "tool_use", (0, 0))
    text, err = run(use)
    out({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": use, "content": text, "is_error": err}]}})


def described(job):
    return "" if "BARE" in mode else "Watch " + job


def command(job):
    return "curl -H 'Authorization: Bearer abcdef1234567890' https://ci.example/%s/%s\necho 2" % (job, "x" * 300) if "BARE" in mode else "watch-%s.sh" % job


def listed():
    if "NOLIST" not in mode:
        out({"type": "system", "subtype": "background_tasks_changed",
             "tasks": [{"task_id": j, "task_type": "local_bash", "description": described(j)} for j in jobs]
             + [{"task_id": "amb", "task_type": "local_bash", "description": "Ambient", "ambient": True}]})


def start_job(job, use):
    jobs[job] = subprocess.Popen(["sleep", "600"], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    with open(there("job-%s.pid" % job), "w") as f:
        f.write(str(jobs[job].pid))
    out({"type": "system", "subtype": "task_started", "task_id": job, "tool_use_id": use, "description": described(job),
         "task_type": "local_bash", "is_backgrounded": True})
    listed()
    return "Command running in background with ID: " + job, False


def end_job(job, status):
    p = jobs.pop(job)
    p.kill()
    p.wait()
    out({"type": "system", "subtype": "task_updated", "task_id": job, "patch": {"status": status}})
    listed()
    out({"type": "system", "subtype": "task_notification", "task_id": job, "status": status, "summary": "Watch " + job})
    if not jobs:
        for r in held:
            out(r)
        held.clear()


def read_in(timeout):
    """Reads stdin for at most `timeout` seconds: control lines are obeyed at once, user lines wait."""
    global unread, closed
    if closed:
        time.sleep(timeout)
        return
    if not select.select([0], [], [], timeout)[0]:
        return
    chunk = os.read(0, 65536)
    if not chunk:
        closed = True
        return
    unread += chunk
    while b"\n" in unread:
        line, unread = unread.split(b"\n", 1)
        msg = json.loads(line)
        if msg["type"] == "user":
            waiting.append(msg)
        elif msg["type"] == "control_request" and msg["request"]["subtype"] == "stop_task":
            job = msg["request"]["task_id"]
            note("stops.jsonl", job)
            if "DEAF" not in mode:
                out({"type": "control_response", "response": {"subtype": "success", "request_id": msg["request_id"]}})
                if job in jobs:
                    end_job(job, "killed")


def turn(what, prompt, uuid, text=None):
    global turns
    turns += 1
    mode.update(w for w in ("HELD", "NOLIST", "NOECHO", "DEAF", "CHATTY", "BARE") if re.search(r"\b%s\b" % w, what))
    note("turns.jsonl", {"pid": os.getpid(), "session": sid, "resumed": "--resume" in argv, "prompt": prompt, "uuid": uuid, "argv": argv})
    out({"type": "system", "subtype": "init", "model": "fake-model", "tools": ["Read", "WebSearch", "Bash"],
         "mcp_servers": [{"name": "hersir", "status": "connected"}]})
    # a model takes a moment before its first word
    time.sleep(THINKS)
    if "OUTSIDE" in what:
        use_tool("WebSearch", {"query": "x"}, lambda _: ("Nothing found.", False))
    n = re.search(r"TOOLS (\d+)", what)
    for _ in range(int(n.group(1)) if n else 0):
        use_tool("Read", {"file_path": "/x"}, lambda _: ("text", False))
    for job in re.findall(r"JOB (\w+)", what):
        use_tool("Bash", {"command": command(job), "run_in_background": True}, lambda use: start_job(job, use))
    call = re.search(r"CALL (\w+) (\{.*\})", what)
    if call:
        args = json.loads(call.group(2))
        use_tool("mcp__hersir__" + call.group(1), args, lambda use: hersir(call.group(1), args, use))
    slow = re.search(r"SLOW ([\d.]+)", what)
    until = time.time() + (float(slow.group(1)) if slow else 0)
    while time.time() < until:
        read_in(0.05)
    usage = (1000, 100) if turns == 1 else (500, 50)
    text = text or "Answer: " + what
    message({"type": "text", "text": text}, "end_turn", usage)
    result = {"type": "result", "subtype": "success", "is_error": False, "result": text, "total_cost_usd": round(0.01 * turns, 2), "num_turns": 1,
              "usage": {"input_tokens": usage[0], "output_tokens": usage[1]}}
    if "HELD" in mode and jobs:
        held.append(result)
    else:
        out(result)


def last_part(prompt):
    return prompt.strip().split("\n\n")[-1].strip()


def words(msg):
    return "\n".join(c["text"] for c in msg["message"]["content"] if c.get("type") == "text")


signal.signal(signal.SIGINT, lambda *_: os._exit(130))
first = words(json.loads(sys.stdin.readline())) if stdio else sys.stdin.read()
if not stdio:
    closed = True
# a project's board check takes a while, so a test can do something meanwhile
turn("SLOW 4" if any("You are checking the board" in a for a in argv) else last_part(first), first, None)
said = time.time()
while jobs or not closed or waiting:
    read_in(0.05)
    if waiting and "NOECHO" not in mode:
        msg = waiting.pop(0)
        if "--replay-user-messages" in argv:
            out({**msg, "isReplay": True, "parent_tool_use_id": None})
        turn(last_part(words(msg)), words(msg), msg.get("uuid"))
    elif waiting:
        waiting.clear()
    for job in list(jobs):
        f = there("end-" + job)
        if os.path.exists(f):
            how = open(f).read().strip()
            os.remove(f)
            end_job(job, "completed")
            if how.startswith("wake"):
                turn(how[4:].strip(), "", None, "Job %s is done. %s" % (job, how[4:].strip()))
    if os.path.exists(there("between")):
        tool, args = open(there("between")).read().strip().split(" ", 1)
        os.remove(there("between"))
        note("between-said", hersir(tool, json.loads(args), "toolu_between"))
    if "CHATTY" in mode and jobs and time.time() - said > 1:
        said = time.time()
        out({"type": "system", "subtype": "task_progress", "task_id": next(iter(jobs)), "description": "still going"})
if mcp:
    mcp.stdin.close()
    mcp.wait(timeout=5)
