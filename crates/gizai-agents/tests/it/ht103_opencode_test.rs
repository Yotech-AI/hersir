//! HT-103 QA: the kind `opencode` (`kinds::opencode`), as Hersir starts and reads OpenCode.
//! - Its row: key `opencode`, it runs the chat, `opencode auth login` to sign in, and every OpenCode command Hersir starts
//!   other than `acp` has `--standalone`: the sign-in check, the `--version` try of an account that is the command you type.
//! - A card's run and a chat turn start `<program> acp` whatever arguments the entry has; a chat turn's instructions go in
//!   `OPENCODE_CONFIG_CONTENT`'s `instructions` (a private file of their own, your own value of it kept), else in front of the
//!   first prompt.
//! - Whether you are signed in: `auth list --format json --standalone`, `[]` is no.
//! - Jefsev's recording of a full OpenCode 2.5.1 turn (tests/fixtures/opencode-2.5.1.jsonl) replays through the wire with
//!   OpenCode's habits: no `authenticate`, no question for its shell tool, the answer, its usage and cost.
//! - Not signed in: the sign-in line names `opencode auth login`.
use std::path::{Path, PathBuf};

use gizai_agents::chat_stream::ChatEvent;
use gizai_agents::cli::{CliSpec, Kind, TaskRun};
use gizai_agents::kinds::{self, ChatRun, opencode};
use gizai_agents::wire::{Turn, Wire};
use gizai_agents::wires::acp;
use serde_json::{Value, json};

const RECORDING: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/opencode-2.5.1.jsonl");
const FAKE_OPENCODE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-opencode.cjs");

fn spec(bin: &Path, args: &str, env: Vec<(String, String)>) -> CliSpec {
    CliSpec { kind: Kind::OpenCode, bin: bin.to_path_buf(), env, args: args.into() }
}

/// A program named opencode in `dir` that is the node fake (fake-opencode.cjs): a shell script, on Windows opencode.cmd.
fn wrapper(dir: &Path) -> PathBuf {
    let node = gizai_agents::os::find_in("node", &std::env::var_os("PATH").unwrap_or_default()).expect("node on the PATH");
    if cfg!(windows) {
        let p = dir.join("opencode.cmd");
        std::fs::write(&p, format!("@\"{}\" \"{FAKE_OPENCODE}\" %*\r\n", node.display())).unwrap();
        p
    } else {
        let p = dir.join("opencode");
        std::fs::write(&p, format!("#!/bin/sh\nexec '{}' '{FAKE_OPENCODE}' \"$@\"\n", node.display())).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        p
    }
}

fn starts(dir: &Path) -> Vec<Value> {
    std::fs::read_to_string(dir.join("fake-opencode-starts.jsonl")).unwrap_or_default().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn the_kind_opencode_has_its_own_row_runs_the_chat_and_signs_in_with_opencode_auth_login() {
    assert_eq!(Kind::parse("opencode"), Some(Kind::OpenCode));
    assert_eq!(Kind::OpenCode.key(), "opencode");
    let row = kinds::row(Kind::OpenCode);
    assert_eq!(row.key, "opencode");
    assert_eq!(row.kind, Kind::OpenCode);
    assert!(std::ptr::eq(kinds::of_key("opencode").unwrap(), row));
    assert!(row.can.chat && row.can.asks && row.can.always_allow, "{:?}", row.can);
    assert_eq!(row.login_hint, Some("opencode auth login"));
    assert_eq!(row.login_check, Some(&["auth", "list", "--format", "json", "--standalone"][..]));
    assert_eq!(kinds::ROWS.iter().filter(|r| r.key == "opencode").count(), 1);
    assert_eq!(opencode::SETTINGS_LINE, "OpenCode allows everything unless your OpenCode permissions say ask or deny.");
    assert!(opencode::SETTINGS_LINE.chars().count() <= 85, "about 80 characters");
    // Hersir's tools read as hersir_<tool>, given as Hersir names them
    assert_eq!(acp::tool_name("hersir_get_overview", &json!({})), "mcp__hersir__get_overview");
    assert_eq!(opencode::hersir_tool("mcp__hersir__get_overview"), Some("get_overview"));
    // not signed in: the sign-in line names OpenCode's command
    assert_eq!(opencode::HABITS.sign_in_line(), "Not signed in: run `opencode auth login` in a terminal, then try again.");
}

#[test]
fn every_opencode_command_hersir_starts_other_than_acp_has_standalone() {
    // the sign-in check and the --version try of an account that is the command you type
    assert!(kinds::row(Kind::OpenCode).login_check.unwrap().contains(&"--standalone"));
    assert_eq!(kinds::version_args(Some(Kind::OpenCode)), ["--version", "--standalone"]);
    // the other kinds keep a plain --version
    for k in [None, Some(Kind::ClaudeCode), Some(Kind::Codex), Some(Kind::Other), Some(Kind::Acp)] {
        assert_eq!(kinds::version_args(k), ["--version"], "{k:?}");
    }
    // a card's run and a chat turn: `acp` alone, whatever arguments the entry was saved with
    let dir = tempfile::tempdir().unwrap();
    let cli = spec(Path::new("/opt/opencode"), "run -m {model} {prompt}", vec![]);
    let exec = (kinds::row(Kind::OpenCode).task)(&cli, &TaskRun { prompt: "Do the card".into(), ..Default::default() });
    assert_eq!(exec.args, ["acp"]);
    assert_eq!(exec.kind, Some(Kind::OpenCode));
    let run = ChatRun { new_session: "s".into(), max_budget_usd: Some(1.0), mcp_file: dir.path().join("chat").join("r.mcp.json") };
    let (exec, _) = (kinds::row(Kind::OpenCode).chat.unwrap())(&cli, None, &Turn { prompt: "Hi".into(), ..Default::default() }, &run).unwrap();
    assert_eq!(exec.args, ["acp"]);
}

#[test]
fn signed_in_reads_opencodes_list() {
    assert_eq!(opencode::signed_in("[]"), Some(false));
    assert_eq!(opencode::signed_in("[]\n"), Some(false));
    assert_eq!(opencode::signed_in(r#"[{"provider":"opencode","type":"api"}]"#), Some(true));
    // what a shell's startup file writes before it
    assert_eq!(opencode::signed_in("welcome back\n[]"), Some(false));
    assert_eq!(opencode::signed_in("hi [there]\n[{\"provider\":\"anthropic\"}]"), Some(true));
    assert_eq!(opencode::signed_in(r#"{"providers":[]}"#), Some(false));
    assert_eq!(opencode::signed_in(r#"{"providers":[{"id":"x"}]}"#), Some(true));
    // not such an answer: unknown
    for s in ["", "Error: unknown option --standalone", "true", "{}", "\"x\""] {
        assert_eq!(opencode::signed_in(s), None, "{s:?}");
    }
}

#[test]
fn whether_you_are_signed_in_is_asked_with_standalone_and_an_empty_list_is_no() {
    let dir = tempfile::tempdir().unwrap();
    let bin = wrapper(dir.path());
    let fake_dir = ("FAKE_ACP_DIR".to_string(), dir.path().display().to_string());
    assert_eq!(kinds::signed_in(&spec(&bin, "", vec![fake_dir.clone()]), None, dir.path()), Some(false));
    let list = ("FAKE_AUTH_LIST".to_string(), r#"[{"provider":"opencode","type":"api"}]"#.to_string());
    assert_eq!(kinds::signed_in(&spec(&bin, "", vec![fake_dir.clone(), list]), None, dir.path()), Some(true));
    let s = starts(dir.path());
    assert_eq!(s.len(), 2, "{s:?}");
    for x in &s {
        assert_eq!(x["argv"], json!(["auth", "list", "--format", "json", "--standalone"]));
    }
    // a program that isn't there: unknown
    assert_eq!(kinds::signed_in(&spec(&dir.path().join("no-such-opencode"), "", vec![]), None, dir.path()), None);
    // a kind without such a command: unknown, and nothing started
    let other = CliSpec { kind: Kind::Other, ..spec(&bin, "", vec![fake_dir]) };
    assert_eq!(kinds::signed_in(&other, None, dir.path()), None);
    assert_eq!(starts(dir.path()).len(), 2);
}

/// An account that is the command you type (bash runs it, with a home of the test's own): its try before it is saved is
/// `--version --standalone`.
#[cfg(unix)]
#[test]
fn an_opencode_account_that_is_the_command_you_type_is_tried_with_version_and_standalone() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    for f in [".bashrc", ".bash_profile", ".zshrc", ".profile"] {
        std::fs::write(home.path().join(f), "").unwrap();
    }
    let fake = tmp.path().join("oc.sh");
    std::fs::write(&fake, "[ \"$1 $2 $#\" = '--version --standalone 2' ] || { echo \"args: $*\" >&2; exit 9; }\necho 2.5.1\n").unwrap();
    let bash = gizai_agents::os::find_in("bash", &std::env::var_os("PATH").unwrap_or_default()).expect("bash");
    let typed = gizai_agents::typed::Typed { shell: bash, shell_args: if cfg!(target_os = "macos") { vec!["-l".into()] } else { vec![] },
                                             command: format!("sh {}", fake.display()) };
    let env = vec![("HOME".to_string(), home.path().display().to_string())];
    assert_eq!(typed.try_once(&env, Some(Kind::OpenCode), tmp.path()), Ok("2.5.1".to_string()));
    // any other kind is tried with --version alone, which this fake refuses
    let e = typed.try_once(&env, Some(Kind::Acp), tmp.path()).unwrap_err();
    assert!(e.contains("args: --version"), "{e}");
}

#[test]
fn a_chat_turns_instructions_go_in_opencode_config_content_in_a_private_file_of_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let chat = dir.path().join("chat");
    let run = ChatRun { new_session: String::new(), max_budget_usd: None, mcp_file: chat.join("r1.mcp.json") };
    let start = kinds::row(Kind::OpenCode).chat.unwrap();
    let turn = Turn { prompt: "Hello".into(), instructions: Some("You are the Chief.\nBe short.".into()), ..Default::default() };
    let cli = spec(Path::new("opencode"), "", vec![("PATH".into(), "/usr/bin".into())]);
    let (exec, _) = start(&cli, None, &turn, &run).unwrap();
    let content = exec.env.iter().find(|(k, _)| k == "OPENCODE_CONFIG_CONTENT").map(|(_, v)| v.clone()).expect("OPENCODE_CONFIG_CONTENT");
    assert!(exec.env.iter().any(|(k, v)| k == "PATH" && v == "/usr/bin"), "the entry's own lines stay: {:?}", exec.env);
    let config: Value = serde_json::from_str(&content).unwrap();
    let list = config["instructions"].as_array().expect("a list");
    assert_eq!(list.len(), 1, "{config}");
    let file = PathBuf::from(list[0].as_str().unwrap());
    assert_eq!(file.parent(), Some(chat.as_path()), "in the folder of the chat's turns");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "You are the Chief.\nBe short.");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600, "private to you");
    }
    // the next turn with the same instructions uses the same file
    let (again, _) = start(&cli, None, &turn, &ChatRun { mcp_file: chat.join("r2.mcp.json"), ..run.clone() }).unwrap();
    assert!(again.env.contains(&("OPENCODE_CONFIG_CONTENT".into(), content.clone())));
    assert_eq!(std::fs::read_dir(&chat).unwrap().count(), 1, "one file");

    // your own OPENCODE_CONFIG_CONTENT in the entry's lines: its settings stay, the file is added to its list
    let own = r#"{"model":"anthropic/claude","instructions":["/my/rules.md"]}"#;
    let mine = spec(Path::new("opencode"), "", vec![("OPENCODE_CONFIG_CONTENT".into(), own.into())]);
    let (exec, _) = start(&mine, None, &turn, &run).unwrap();
    let got: Vec<_> = exec.env.iter().filter(|(k, _)| k == "OPENCODE_CONFIG_CONTENT").collect();
    assert_eq!(got.len(), 1, "{got:?}");
    let config: Value = serde_json::from_str(&got[0].1).unwrap();
    assert_eq!(config["model"], "anthropic/claude");
    assert_eq!(config["instructions"], json!(["/my/rules.md", file.display().to_string()]));

    // your own value isn't a JSON object: it stays as it is, and no file is written for it
    assert_eq!(opencode::with_instructions(&[("OPENCODE_CONFIG_CONTENT".into(), "not json".into())], &dir.path().join("x"), "t"), None);
    assert!(!dir.path().join("x").exists());
    assert_eq!(opencode::config_content(Some(r#"{"instructions":"one.md"}"#), Path::new("f.md")), None, "instructions that aren't a list");
    let bad = spec(Path::new("opencode"), "", vec![("OPENCODE_CONFIG_CONTENT".into(), "[1]".into())]);
    let (exec, _) = start(&bad, None, &turn, &run).unwrap();
    assert!(exec.env.contains(&("OPENCODE_CONFIG_CONTENT".into(), "[1]".into())), "{:?}", exec.env);

    // no instructions: nothing set
    let (exec, _) = start(&cli, None, &Turn { prompt: "Hi".into(), ..Default::default() }, &run).unwrap();
    assert!(!exec.env.iter().any(|(k, _)| k == "OPENCODE_CONFIG_CONTENT"), "{:?}", exec.env);
}

#[test]
fn instructions_that_cant_go_in_the_config_come_in_front_of_the_first_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let start = kinds::row(Kind::OpenCode).chat.unwrap();
    let turn = Turn { prompt: "Hello".into(), instructions: Some("You are the Chief.".into()), ..Default::default() };
    let session_prompt = |cli: &CliSpec| -> String {
        let run = ChatRun { new_session: String::new(), max_budget_usd: None, mcp_file: dir.path().join("chat").join("r.mcp.json") };
        let (_, mut wire) = start(cli, None, &turn, &run).unwrap();
        wire.open();
        let init = json!({"jsonrpc": "2.0", "id": acp::ID_INITIALIZE, "result": {"protocolVersion": 1,
            "agentCapabilities": {"loadSession": true, "sessionCapabilities": {"resume": {}}}, "authMethods": []}});
        let out = wire.line(&init.to_string());
        assert!(out.write.iter().any(|l| l.contains("session/new")), "{:?}", out.write);
        let new = json!({"jsonrpc": "2.0", "id": acp::ID_NEW, "result": {"sessionId": "s1"}});
        let out = wire.line(&new.to_string());
        let prompt = out.write.iter().find(|l| l.contains("session/prompt")).expect("the prompt");
        let v: Value = serde_json::from_str(prompt).unwrap();
        v["params"]["prompt"][0]["text"].as_str().unwrap().to_string()
    };
    // in the config: the prompt is the message alone
    let ok = session_prompt(&spec(Path::new("opencode"), "", vec![]));
    assert!(!ok.contains("You are the Chief."), "{ok}");
    // your own value isn't a JSON object: in front of the first prompt
    let bad = session_prompt(&spec(Path::new("opencode"), "", vec![("OPENCODE_CONFIG_CONTENT".into(), "oops".into())]));
    assert!(bad.starts_with("You are the Chief.") && bad.ends_with("Hello"), "{bad}");
}

#[test]
fn jefsevs_recording_of_a_full_opencode_turn_replays_through_the_wire_with_opencodes_habits() {
    let recording = std::fs::read_to_string(RECORDING).unwrap();
    let header: Value = serde_json::from_str(recording.lines().next().unwrap()).unwrap();
    assert_eq!((header["recording"].as_str(), header["kind"].as_str(), header["version"].as_str()), (Some("acp"), Some("opencode"), Some("2.5.1")));
    assert!(header["only"].is_null(), "a whole turn");
    let replayed = acp::replay(&recording, opencode::HABITS).unwrap();
    let methods: Vec<&str> = replayed.sent.iter().filter_map(|s| s["method"].as_str()).collect();
    assert_eq!(methods, ["initialize", "session/new", "session/prompt"], "no authenticate: its method only says to run opencode auth login");
    assert!(replayed.sent[1]["params"].get("systemPrompt").is_none(), "OpenCode takes no system prompt");
    let evs = &replayed.events;
    // its session, its shell tool ran with no question, the answer, the end with usage and cost 0 (a free model)
    assert!(evs.iter().any(|e| matches!(e, ChatEvent::Init { session_id, .. } if session_id == "ses_d817c6742ffeHidbz9Il2uW1p1")), "{evs:?}");
    assert!(!evs.iter().any(|e| matches!(e, ChatEvent::PermissionAsk { .. })), "{evs:?}");
    assert!(evs.iter().any(|e| matches!(e, ChatEvent::ToolResult { is_error: false, text, .. } if text.contains("hello.txt"))), "{evs:?}");
    let result = evs.iter().find_map(|e| match e {
        ChatEvent::Result { is_error, text, cost_usd, input_tokens, output_tokens, .. } => Some((*is_error, text.clone(), *cost_usd, *input_tokens, *output_tokens)),
        _ => None,
    }).expect("the turn ends");
    assert!(!result.0, "{result:?}");
    assert!(result.1.starts_with("Hi! Here’s what’s in this folder:"), "{result:?}");
    assert_eq!(result.2.unwrap_or(0.0), 0.0, "{result:?}");
    assert_eq!((result.3 > 0, result.4), (true, 66), "{result:?}");
    // its skills list and its own _meta show as nothing that fails
    assert!(!evs.iter().any(|e| matches!(e, ChatEvent::Result { is_error: true, .. })), "{evs:?}");
    // the scrubbed recording keeps no user name, token or home folder
    for bad in ["jefsev", "token", "Bearer", "sk-", "/home/", "/Users/"] {
        assert!(!recording.contains(bad), "the recording has {bad}");
    }
}
