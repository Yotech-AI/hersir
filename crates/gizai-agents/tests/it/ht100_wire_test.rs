//! HT-100 QA: the one shape every coding CLI fills in (docs/research/every-coding-cli.md, 7.1).
//! - The table of kinds (`kinds`): a row per kind as it is today (claude_code, codex, other), what each can do
//!   (`wire::Abilities`, in the screens' camelCase words), how you sign in, the keys it keeps and how it names Hersir's tool.
//! - Claude Code's chat turn built from a `wire::Turn` (`kinds::claude_code::chat`) has the command line the Chief's turns had
//!   before HT-100 (`own_setup` in src-tauri's chat.rs at 389c03a0), and its MCP file is private.
//! - With a fake CLI that talks (fake-cli-talks.sh, Linux and macOS): a two-step fake wire writes its first line as the CLI
//!   starts (`Wire::open`), a line after it read one (`Out::write`) and closes stdin when it says so (`Out::close`);
//!   `Answers::answer` and `Answers::say` ask the wire for their lines; Stop writes the wire's `stop` lines before the
//!   signals.
use gizai_agents::claude::ClaudeArgs;
use gizai_agents::cli::{CliSpec, Kind, RunFolder, claude_read_only};
use gizai_agents::kinds::{self, ChatRun, Models};
use gizai_agents::mcp_run::UNTRUSTED;
use gizai_agents::run_env;
use gizai_agents::wire::{Abilities, Asks, McpServer, Turn};
use serde_json::{Value, json};

const ALL: Abilities = Abilities {
    chat: true, asks: true, always_allow: true, text_as_written: true, says: true, context: true, limits: true, cost: true, models: true,
};

#[test]
fn abilities_serialize_in_the_screens_words_word_for_word() {
    let v = serde_json::to_value(ALL).unwrap();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    // CliCan in src/types.ts
    assert_eq!(keys, ["alwaysAllow", "asks", "chat", "context", "cost", "limits", "models", "says", "textAsWritten"]);
    assert!(v.as_object().unwrap().values().all(|b| *b == json!(true)), "{v}");
    let none = serde_json::to_value(Abilities::default()).unwrap();
    assert!(none.as_object().unwrap().values().all(|b| *b == json!(false)), "the default can nothing: {none}");
    assert_eq!(none.as_object().unwrap().len(), 9);
}

#[test]
fn every_kind_has_its_row_in_settings_order_and_a_key_hersir_doesnt_know_can_nothing() {
    // HT-101: an Other that speaks ACP is a kind of its own; HT-103: OpenCode too; HT-104: Grok Build too; HT-107: Antigravity too;
    // HT-105: Muse Code too
    assert_eq!(kinds::ROWS.iter().map(|r| r.key).collect::<Vec<_>>(), ["claude_code", "codex", "other", "acp", "opencode", "grok", "antigravity", "muse"]);
    for (kind, key) in [(Kind::ClaudeCode, "claude_code"), (Kind::Codex, "codex"), (Kind::Other, "other"), (Kind::Acp, "acp"),
                        (Kind::OpenCode, "opencode"), (Kind::Grok, "grok"), (Kind::Antigravity, "antigravity"), (Kind::Muse, "muse")] {
        let row = kinds::row(kind);
        assert_eq!((row.kind, row.key), (kind, key));
        assert_eq!(kinds::of_key(key).map(|r| r.key), Some(key));
        assert_eq!(kinds::of_key(&format!(" {key}\n")).map(|r| r.key), Some(key), "the saved key is trimmed");
        assert_eq!(kinds::can(key), row.can);
        // a kind runs the chat exactly when it has a way to start a chat turn
        assert_eq!(row.chat.is_some(), row.can.chat, "{key}");
        // the keys a run keeps are its row's (`run_env::own`)
        assert_eq!(run_env::own(kind), row.keeps, "{key}");
    }
    // Gemini CLI is gone (HT-99), and the kinds of later cards aren't here yet (HT-107: Antigravity is; HT-105: Muse Code is)
    for key in ["gemini", "", "Claude_Code"] {
        assert!(kinds::of_key(key).is_none(), "{key}");
        assert_eq!(kinds::can(key), Abilities::default(), "{key}");
    }
}

#[test]
fn the_rows_are_the_kinds_as_they_are_today() {
    let claude = kinds::row(Kind::ClaudeCode);
    assert_eq!(claude.can, ALL, "Claude Code can do all Hersir asks of a CLI");
    assert_eq!(claude.login_hint, Some("claude auth login"));
    assert!(claude.login_check.is_none(), "Hersir asks no CLI whether you are signed in yet");
    assert_eq!(claude.models, Models::Initialize);
    for k in ["ANTHROPIC_API_KEY", "CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_AUTH_TOKEN"] {
        assert!(claude.keeps.contains(&k), "{k}");
    }

    let codex = kinds::row(Kind::Codex);
    // HT-102: Codex chats through its own app server: it asks, writes its text as it goes, reports context, limits and
    // models, but no cost in money
    assert_eq!(codex.can, Abilities { cost: false, ..ALL }, "codex app-server: all but a cost in money");
    assert!(codex.chat.is_some());
    assert_eq!(codex.login_hint, Some("codex login"));
    assert_eq!(codex.login_check, Some(&["login", "status"][..]));
    assert_eq!(codex.models, Models::List);
    assert_eq!(codex.keeps, ["OPENAI_API_KEY", "CODEX_API_KEY", "CODEX_ACCESS_TOKEN"]);

    let other = kinds::row(Kind::Other);
    assert_eq!(other.can, Abilities::default(), "Hersir knows nothing of what an Other CLI can do");
    assert!(other.chat.is_none() && other.login_hint.is_none() && other.login_check.is_none() && other.keeps.is_empty());
    assert_eq!(other.models, Models::None);

    // how each names Hersir's own tool
    assert_eq!((claude.hersir_tool)("mcp__hersir__ask_chief"), Some("ask_chief"));
    assert_eq!((claude.hersir_tool)("mcp__otus__get_card"), None);
    assert_eq!((claude.hersir_tool)("hersir.ask_chief"), None);
    // HT-108: `codex exec`'s `hersir.<tool>` went with it: a card's run is on the app server too
    assert_eq!((codex.hersir_tool)("hersir.ask_chief"), None);
    assert_eq!((codex.hersir_tool)("otus.get_card"), None);
    assert_eq!((codex.hersir_tool)("hersir."), None);
    // HT-102: the app server names it as Claude Code does
    assert_eq!((codex.hersir_tool)("mcp__hersir__ask_chief"), Some("ask_chief"));
    assert_eq!((codex.hersir_tool)("mcp__otus__get_card"), None);
    assert_eq!((other.hersir_tool)("mcp__hersir__ask_chief"), None);
    assert_eq!((other.hersir_tool)("hersir.ask_chief"), None);
}

fn spec() -> CliSpec {
    CliSpec { kind: Kind::ClaudeCode, bin: "/x/claude".into(), env: vec![("CLAUDE_CONFIG_DIR".into(), "/c".into())], args: String::new() }
}

fn turn(mcp: Vec<McpServer>) -> Turn {
    Turn {
        prompt: "What runs?".into(), session: None, instructions: Some(format!("You are the Chief.\n\n{UNTRUSTED}")),
        model: Some("sonnet".into()), effort: Some("high".into()), cwd: "/w".into(), dirs: vec!["/code".into(), "/notes".into()], mcp,
        asks: Asks::Deny, ephemeral: true,
    }
}

fn hersir() -> McpServer {
    McpServer { name: "hersir".into(), command: "/x/hersir-mcp".into(), args: vec![],
                env: vec![("HERSIR_SOCKET".into(), "/s".into()), ("HERSIR_TOKEN".into(), "t".into())] }
}

/// What `own_setup` in src-tauri's chat.rs built before HT-100 (389c03a0) for a Chief's turn, written out by hand: a board
/// check, the heartbeat and the look at a question as it is; a chat answer with `resume`, its own `no_session_persistence`
/// and `replay_user_messages`.
fn before(mcp_file: &std::path::Path, session: &str, resume: bool, keep: bool, replay: bool) -> ClaudeArgs {
    let dirs: Vec<String> = vec!["/code".into(), "/notes".into()];
    let read_only: Vec<RunFolder> = dirs.iter().map(|d| RunFolder { path: d.clone(), change: false }).collect();
    ClaudeArgs {
        bin: "/x/claude".into(), env: vec![("CLAUDE_CONFIG_DIR".into(), "/c".into())], typed: None, prompt: "What runs?".into(),
        session_id: session.into(), allowed_tools: vec!["mcp__hersir".into()], model: Some("sonnet".into()), effort: Some("high".into()),
        max_budget_usd: Some(2.5), mcp_config: Some(mcp_file.to_path_buf()), partial_messages: true,
        disallowed_tools: claude_read_only(&read_only), add_dirs: dirs, disable_auto_memory: true, cli_setup: true, permission_prompt: true,
        append_system_prompt: Some(format!("You are the Chief.\n\n{UNTRUSTED}")), resume, no_session_persistence: !keep,
        replay_user_messages: replay,
        ..Default::default()
    }
}

#[test]
fn claude_codes_chat_turn_from_a_turn_has_the_command_line_the_chiefs_turns_had_before() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("run.mcp.json");
    let run = ChatRun { new_session: "S-new".into(), max_budget_usd: Some(2.5), mcp_file: file.clone() };
    let start = kinds::row(Kind::ClaudeCode).chat.expect("Claude Code runs the chat");

    // a board check, the heartbeat, the look at a question: a new session that isn't kept, nobody watches
    let (exec, _wire) = start(&spec(), None, &turn(vec![hersir()]), &run).unwrap();
    let want = before(&file, "S-new", false, false, false).exec();
    assert_eq!(exec.args, want.args);
    assert_eq!((exec.bin.clone(), exec.env.clone(), exec.stdin.clone(), exec.answers, exec.kind, exec.mcp_config.clone()),
               (want.bin, want.env, want.stdin, want.answers, want.kind, want.mcp_config));
    assert!(exec.answers, "it asks on stdin");
    assert!(exec.args.windows(2).any(|w| w == ["--session-id", "S-new"]));
    assert!(exec.args.contains(&"--allowedTools=mcp__hersir".to_string()) && exec.args.contains(&"--no-session-persistence".to_string()));
    assert!(!exec.args.contains(&"--replay-user-messages".to_string()));
    // the turn's MCP servers, in the file Claude Code reads as it starts, private to you
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(written, json!({"mcpServers": {"hersir": {"type": "stdio", "command": "/x/hersir-mcp", "args": [],
                                                          "env": {"HERSIR_SOCKET": "/s", "HERSIR_TOKEN": "t"}}}}));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }

    // a chat answer: it resumes the chat's session, keeps it, and its questions and your messages go to the chat
    std::fs::remove_file(&file).unwrap();
    let answer = Turn { session: Some("S-old".into()), asks: Asks::Chat, ephemeral: false, ..turn(vec![hersir()]) };
    let (exec, _wire) = start(&spec(), None, &answer, &run).unwrap();
    assert_eq!(exec.args, before(&file, "S-old", true, true, true).exec().args);
    assert!(exec.args.windows(2).any(|w| w == ["--resume", "S-old"]) && !exec.args.contains(&"--session-id".to_string()));
    assert!(file.is_file(), "written again for this turn");

    // no MCP server: no MCP file, no rule for it
    let tmp2 = tempfile::tempdir().unwrap();
    let none = ChatRun { mcp_file: tmp2.path().join("none.mcp.json"), ..run.clone() };
    let (exec, _wire) = start(&spec(), None, &turn(vec![]), &none).unwrap();
    assert!(!exec.args.iter().any(|a| a == "--mcp-config" || a.starts_with("--allowedTools")), "{:?}", exec.args);
    assert!(!none.mcp_file.exists());

    // the MCP file can't be written: the turn doesn't start
    let blocked = ChatRun { mcp_file: file.join("under-a-file.json"), ..run };
    assert!(start(&spec(), None, &turn(vec![hersir()]), &blocked).is_err());
}

#[cfg(unix)]
mod with_the_fake {
    use gizai_agents::chat_stream::ChatEvent;
    use gizai_agents::process::{self, AFTER_RESULT, Answer, Caps, Exec, RunHandle};
    use gizai_agents::wire::{Out, Wire};
    use serde_json::json;
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-cli-talks.sh");

    fn caps() -> Caps { Caps { max_time: Duration::from_secs(60), max_tool_calls: 80, after_result: AFTER_RESULT } }

    fn other(s: &str) -> ChatEvent { ChatEvent::Other { raw_type: s.into() } }

    /// What a fake wire saw: the lines it read, the answers and messages it was asked for, and whether Stop asked it.
    #[derive(Default, Debug)]
    struct Seen { read: Vec<String>, answers: Vec<(String, Answer)>, says: Vec<(String, String)>, stopped: bool }

    /// A wire for fake-cli-talks.sh. It writes "hello" as the CLI starts. Then, by what the CLI says:
    /// - `TwoStep`: after "read: hello" it writes "next", after "read: next" it closes stdin;
    /// - `Asks`: "read: hello" is a question q1, whose answer it writes as "answer q1 allow|deny"; after "read: said …" it
    ///   closes stdin;
    /// - `Stops`: nothing more; its `stop` line is "stop".
    #[derive(Clone, Copy, PartialEq)]
    enum Plan { TwoStep, Asks { says: bool }, Stops }

    struct Fake { plan: Plan, seen: Arc<Mutex<Seen>> }

    impl Wire for Fake {
        fn open(&mut self) -> Vec<String> { vec!["hello\n".into()] }

        fn line(&mut self, line: &str) -> Out {
            self.seen.lock().unwrap().read.push(line.to_string());
            let mut out = Out::events(vec![other(&format!("cli: {line}"))]);
            match (self.plan, line) {
                (Plan::TwoStep, "read: hello") => out.write = vec!["next\n".into()],
                (Plan::TwoStep, "read: next") => out.close = true,
                (Plan::Asks { .. }, "read: hello") => {
                    out.events.push(ChatEvent::PermissionAsk { request_id: "q1".into(), tool: "Bash".into(), input: json!({"command": "ls"}),
                                                                suggestions: vec![] });
                }
                (Plan::Asks { .. }, l) if l.starts_with("read: said ") => out.close = true,
                _ => {}
            }
            out
        }

        fn answer(&mut self, request_id: &str, answer: Answer) -> Option<String> {
            let word = if matches!(answer, Answer::Allow { .. }) { "allow" } else { "deny" };
            self.seen.lock().unwrap().answers.push((request_id.to_string(), answer));
            (request_id == "q1").then(|| format!("answer {request_id} {word}\n"))
        }

        fn say(&mut self, uuid: &str, text: &str) -> Option<String> {
            self.seen.lock().unwrap().says.push((uuid.to_string(), text.to_string()));
            matches!(self.plan, Plan::Asks { says: true }).then(|| format!("said {uuid} {text}\n"))
        }

        fn stop(&mut self) -> Vec<String> {
            self.seen.lock().unwrap().stopped = true;
            if self.plan == Plan::Stops { vec!["stop\n".into()] } else { vec![] }
        }

        fn finish(&mut self) -> Vec<ChatEvent> { vec![other("finished")] }
    }

    fn start(plan: Plan, dir: &Path) -> (RunHandle<ChatEvent>, Arc<Mutex<Seen>>) {
        let seen = Arc::new(Mutex::new(Seen::default()));
        // a run that doesn't ask (`answers` off): stdin stays open because the wire talks
        let exec = Exec { bin: FAKE.into(), ..Exec::default() };
        let h = process::spawn_exec::<ChatEvent, _>(&exec, dir, &dir.join("r.log"), caps(), Fake { plan, seen: seen.clone() }).unwrap();
        (h, seen)
    }

    async fn until(h: &mut RunHandle<ChatEvent>, want: &ChatEvent) -> Vec<ChatEvent> {
        let mut evs = vec![];
        loop {
            let e = tokio::time::timeout(Duration::from_secs(20), h.events.recv()).await.expect("within 20 s")
                .unwrap_or_else(|| panic!("the run ended before {want:?}: {evs:?}"));
            let hit = e == *want;
            evs.push(e);
            if hit {
                return evs;
            }
        }
    }

    async fn rest(h: &mut RunHandle<ChatEvent>) -> Vec<ChatEvent> {
        let mut evs = vec![];
        while let Some(e) = tokio::time::timeout(Duration::from_secs(20), h.events.recv()).await.expect("the run ends within 20 s") {
            evs.push(e);
        }
        evs
    }

    #[tokio::test]
    async fn a_two_step_wire_writes_a_line_after_it_read_one_and_closes_stdin_when_it_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut h, seen) = start(Plan::TwoStep, tmp.path());
        let evs = rest(&mut h).await;
        let raw: Vec<String> = evs.iter().map(|e| match e { ChatEvent::Other { raw_type } => raw_type.clone(), e => format!("{e:?}") }).collect();
        // its open line went in, the line it wrote after "read: hello" went in after it, and its close ended the CLI's stdin
        assert_eq!(raw, ["cli: ready", "cli: read: hello", "cli: read: next", "cli: bye", "finished", "exit:0"]);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.read, ["ready", "read: hello", "read: next", "bye"]);
        assert!(seen.answers.is_empty() && seen.says.is_empty() && !seen.stopped);
        // every line of the CLI is in the run's log as it came
        assert_eq!(std::fs::read_to_string(tmp.path().join("r.log")).unwrap(), "ready\nread: hello\nread: next\nbye\n");
    }

    #[tokio::test]
    async fn answers_and_messages_ask_the_wire_for_their_lines() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut h, seen) = start(Plan::Asks { says: true }, tmp.path());
        let ask = ChatEvent::PermissionAsk { request_id: "q1".into(), tool: "Bash".into(), input: json!({"command": "ls"}), suggestions: vec![] };
        until(&mut h, &ask).await;
        assert_eq!(h.answers.waiting(), ["q1"]);
        // a question that doesn't wait never reaches the wire
        let e = h.answer("q9", Answer::Allow { updated_permissions: vec![] }).unwrap_err().to_string();
        assert!(e.contains("no question q9 waits"), "{e}");
        h.answer("q1", Answer::Allow { updated_permissions: vec![] }).unwrap();
        until(&mut h, &other("cli: read: answer q1 allow")).await;
        assert!(h.answers.waiting().is_empty());
        assert!(h.answer("q1", Answer::Deny { message: "no".into() }).is_err(), "answered once");
        h.answers.say("u-1", "also this").unwrap();
        let evs = rest(&mut h).await;
        assert!(evs.contains(&other("cli: read: said u-1 also this")), "{evs:?}");
        assert_eq!(evs.last(), Some(&other("exit:0")));
        let seen = seen.lock().unwrap();
        assert_eq!(seen.answers, [("q1".to_string(), Answer::Allow { updated_permissions: vec![] })]);
        assert_eq!(seen.says, [("u-1".to_string(), "also this".to_string())]);
        // the answer is done: no message goes in any more
        assert!(h.answers.say("u-2", "too late").unwrap_err().to_string().contains("done"));
    }

    #[tokio::test]
    async fn a_wire_that_takes_no_message_leaves_it_out_and_stop_writes_its_lines_before_the_signals() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut h, seen) = start(Plan::Asks { says: false }, tmp.path());
        until(&mut h, &other("cli: read: hello")).await;
        let e = h.answers.say("u-1", "also this").unwrap_err().to_string();
        assert!(e.contains("takes no messages"), "{e}");
        assert_eq!(seen.lock().unwrap().says.len(), 1, "the wire was asked");
        h.stop.stop();
        let evs = rest(&mut h).await;
        assert!(!evs.iter().any(|e| matches!(e, ChatEvent::Other { raw_type } if raw_type.contains("said"))), "{evs:?}");
        assert!(seen.lock().unwrap().stopped);

        // a wire with a stop line: the CLI reads it before any signal and ends by itself (it ignores SIGINT; SIGTERM would
        // come only 5 s later)
        let (mut h, seen) = start(Plan::Stops, tmp.path());
        until(&mut h, &other("cli: read: hello")).await;
        let t0 = Instant::now();
        h.stop.stop();
        let evs = rest(&mut h).await;
        assert!(t0.elapsed() < Duration::from_secs(4), "it ended by its stop line, not a signal: {:?}", t0.elapsed());
        assert!(evs.contains(&other("cli: stopping")), "{evs:?}");
        assert_eq!(evs.last(), Some(&other("exit:0")));
        assert!(seen.lock().unwrap().stopped);
    }
}
