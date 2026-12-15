use gizai_agents::prompt::{build, continue_prompt, BaseInfo, RunLimits, TaskContext};

fn ctx() -> TaskContext {
    TaskContext { identifier: "KADE-41".into(), title: "Export invoices as CSV".into(), description_md: "Use semicolons.".into(),
                  acceptance_md: "- [ ] opens in Excel NL".into(), recent_comments: vec![("Jeffrey".into(), "Sample file is attached.".into())],
                  role: "backend".into(), qa_issues: vec![], limits: None, base: None, project_goal_md: String::new(), builds_on: vec![] }
}

#[test]
fn puts_instructions_first_then_the_task() {
    let p = build(&ctx(), "You are the Backend Agent.");
    assert!(p.starts_with("You are the Backend Agent."));
    let (i_task, i_desc, i_acc, i_com) = (p.find("KADE-41: Export invoices as CSV").unwrap(), p.find("Use semicolons.").unwrap(),
        p.find("opens in Excel NL").unwrap(), p.find("Jeffrey: Sample file is attached.").unwrap());
    assert!(i_task < i_desc && i_desc < i_acc && i_acc < i_com);
    assert!(!p.contains("QA found"));
}

#[test]
fn lists_qa_issues_and_fills_gaps() {
    let p = build(&TaskContext { qa_issues: vec!["Pin overlaps the header".into()], acceptance_md: "".into(), recent_comments: vec![], ..ctx() }, "R");
    assert!(p.contains("QA found these issues"));
    assert!(p.contains("1. Pin overlaps the header"));
    assert!(p.contains("No acceptance criteria were written"));
}

#[test]
fn qa_issues_keep_numbers_that_are_not_list_markers() {
    let p = build(&TaskContext { qa_issues: vec!["404 on /login".into(), "2) 3 tests fail in CI".into(), "3.Bad spacing".into()], ..ctx() }, "R");
    assert!(p.contains("1. 404 on /login"), "{p}");
    assert!(p.contains("2. 3 tests fail in CI"), "{p}");
    assert!(p.contains("3. Bad spacing"), "{p}");
}

#[test]
fn tells_the_agent_its_limits_and_to_save_work_early() {
    let p = build(&TaskContext { limits: Some(RunLimits { minutes: 60, tool_calls: 200 }), ..ctx() }, "R");
    assert!(p.contains("200 tool calls") && p.contains("60 minutes"), "{p}");
    assert!(p.contains("commit"), "{p}");
    assert!(!build(&ctx(), "R").contains("tool calls"));
}

#[test]
fn a_continued_run_hears_why_it_stopped_and_what_to_check_first() {
    let p = continue_prompt("stopped at the limit of 200 tool calls per run", Some(RunLimits { minutes: 90, tool_calls: 200 }));
    assert!(p.contains("stopped at the limit of 200 tool calls"), "{p}");
    assert!(p.contains("git status") && p.contains("HERSIR_RESULT") && p.contains("90 minutes"), "{p}");
}

#[test]
fn says_where_the_branch_started_and_when_github_main_moved_on() {
    let fresh = build(&TaskContext { base: Some(BaseInfo { from: "acme-labs/main".into(), behind: 0 }), ..ctx() }, "R");
    assert!(fresh.contains("acme-labs/main") && !fresh.contains("Merge"), "{fresh}");
    let behind = build(&TaskContext { base: Some(BaseInfo { from: "acme-labs/main".into(), behind: 3 }), ..ctx() }, "R");
    assert!(behind.contains("3 commits") && behind.contains("Merge acme-labs/main"), "{behind}");
    assert!(!build(&ctx(), "R").contains("## Your branch"));
}

#[test]
fn includes_the_project_goal_the_project_page_promises() {
    let p = build(&TaskContext { project_goal_md: "Read CLAUDE.md first.".into(), ..ctx() }, "R");
    let goal = p.find("## Project goal").expect("a goal section");
    assert!(p[goal..].contains("Read CLAUDE.md first.") && goal < p.find("## Description").unwrap(), "{p}");
    assert!(!build(&ctx(), "R").contains("## Project goal"));
}

// GA-228: a card that builds on others lists them after its description, one line each, so the agent knows that code is
// on main; a card without Builds on gets no such line.
#[test]
fn lists_the_cards_it_builds_on_after_its_description_one_line_each() {
    use gizai_agents::prompt::BuiltOn;
    let on = |identifier: &str, title: &str, merged: bool, column: &str| BuiltOn {
        identifier: identifier.into(), title: title.into(), merged, column: column.into() };
    let p = build(&TaskContext { builds_on: vec![on("GA-225", "Team templates.", true, "Done"), on("GA-226", "Team templates (backend)", true, "Deploy")],
                                 ..ctx() }, "R");
    assert!(p.contains("Use semicolons.\n\nBuilds on GA-225: Team templates, merged.\nBuilds on GA-226: Team templates (backend), merged.\n\n## Acceptance criteria"),
            "{p}");
    assert_eq!(on("GA-226", "Team templates (backend)", true, "Deploy").line(), "Builds on GA-226: Team templates (backend), merged.");
    assert_eq!(on("GA-9", "Base", false, "In progress").line(), "Builds on GA-9: Base, in In progress, not merged yet.");
    assert!(!build(&ctx(), "R").contains("Builds on"), "none without Builds on");
}

// GA-48: "How this run works" at the end of every task prompt.
use gizai_agents::cli::Kind;
use gizai_agents::prompt::{answered_prompt, rules_section, with_rules, RunRules};

// HT-21: RunRules has no allowed commands: Hersir has no tool rules of its own.
fn rules(kind: Kind, mode: &str) -> RunRules {
    RunRules { kind, mode: mode.into(), folders: vec!["/home/u/notes".into()], temp_dir: Some("/w/KADE-1/.gizai-tmp".into()), agents_md: None }
}

fn bullets(s: &str) -> usize {
    s.lines().filter(|l| l.starts_with("- ")).count()
}

/// The bullet that says where throwaway files go. Run this for me names `.gizai-tmp` too, only to keep output out of it (GA-236).
fn throwaway_line(s: &str) -> &str {
    s.lines().find(|l| l.contains("Throwaway files")).unwrap()
}

#[test]
fn every_task_prompt_new_continued_and_answered_ends_with_how_this_run_works() {
    let r = rules(Kind::ClaudeCode, "");
    for p in [build(&ctx(), "You are the Backend Agent."), continue_prompt("stopped at the limit of 200 tool calls per run", None),
              answered_prompt("Use semicolons.", None)] {
        let full = with_rules(&p, &r);
        assert!(full.starts_with(p.trim_end()), "the prompt comes first: {full}");
        assert!(full.trim_end().ends_with(rules_section(&r).trim_end()), "the section comes last: {full}");
        assert_eq!(full.matches("## How this run works").count(), 1);
    }
}

// HT-19: a Claude Code run goes on your CLI's own setup and asks you in the chat for what your settings don't allow, so it
// hears that (`CLAUDE_ASKS`) instead of "nobody can approve anything", Hersir's allowed list and the shell rules checked
// against Hersir's list in acceptEdits. (Before HT-19 this test checked the list and those shell rules.)
#[test]
fn claude_code_in_accept_edits_hears_that_your_settings_decide_and_it_asks_in_the_chat_and_the_temp_path() {
    for mode in ["", "acceptEdits"] {
        let s = rules_section(&rules(Kind::ClaudeCode, mode));
        for want in ["## How this run works", gizai_agents::prompt::CLAUDE_ASKS, "Make files with the Write tool.", "`/w/KADE-1/.gizai-tmp`",
                     "write this path, not `$TMPDIR`", "never in `/tmp`", "never committed", "don't try other spellings of it",
                     "under what you could not check"] {
            assert!(s.contains(want), "{mode:?}: {want} missing in {s}");
        }
        assert!(s.contains("Your CLI's own settings and this project's decide what you may run. Something they don't allow asks the user in \
Hersir's chat, and the run waits for the answer: if it is no, go on without it."), "{s}");
        // no Hersir rules: not "nobody can approve", not the agent's list, not the shell rules of Hersir's acceptEdits
        for gone in ["Nobody can approve anything", "The commands you may run", "`npm test` (exact)", "WebFetch(domain:docs.rs)",
                     "Commands and file tools reach only", "`$(…)`", "`<<EOF`", "Pipes, `2>&1`"] {
            assert!(!s.contains(gone), "{mode:?}: {gone} in {s}");
        }
        assert!(bullets(&s) <= 12, "at most about 12 lines: {s}");
    }
}

#[test]
fn only_rules_that_hold_for_the_mode_and_the_cli_go_in() {
    // HT-19: Claude Code in any mode: your settings decide and it asks in the chat, never Hersir's list or shell rules
    for mode in ["bypassPermissions", "auto", "default", "plan"] {
        let s = rules_section(&rules(Kind::ClaudeCode, mode));
        assert!(s.contains(gizai_agents::prompt::CLAUDE_ASKS) && s.contains("`/w/KADE-1/.gizai-tmp`"), "{mode}: {s}");
        assert!(!s.contains("The commands you may run") && !s.contains("`$(…)`") && !s.contains("Nobody can approve anything"), "{mode}: {s}");
        // only acceptEdits hears that `$TMPDIR` in a command is refused
        assert!(!s.contains("not `$TMPDIR`"), "{mode}: {s}");
    }
    // bypassPermissions and auto write files without asking: the Write tool makes them
    for mode in ["bypassPermissions", "auto"] {
        assert!(rules_section(&rules(Kind::ClaudeCode, mode)).contains("Make files with the Write tool."), "{mode}");
    }
    // a stricter mode: no Write tool to make files (HT-21: no allowed commands of Hersir's own can give it)
    let s = rules_section(&rules(Kind::ClaudeCode, "default"));
    assert!(!s.contains("Write tool"), "{s}");
    // Codex: no allowed list (its sandbox decides), no Claude Code shell rules
    let s = rules_section(&rules(Kind::Codex, ""));
    assert!(s.contains("Nobody can approve anything") && s.contains("`/w/KADE-1/.gizai-tmp`") && s.contains("don't try other spellings"), "{s}");
    assert!(!s.contains("The commands you may run") && !s.contains("`$(…)`") && !s.contains("Write tool"), "{s}");
    // HT-21: Gemini: your Gemini settings decide what it may run (no allowed commands of Hersir's own), its own file tool,
    // whatever mode was saved before (its run always goes in auto_edit)
    for mode in ["", "auto_edit", "yolo", "plan"] {
        let s = rules_section(&rules(Kind::Gemini, mode));
        assert!(s.contains(gizai_agents::prompt::GEMINI_OWN) && s.contains("Make files with the write_file tool.") && s.contains("Nobody can approve anything"),
                "{mode}: {s}");
        assert!(!s.contains("The commands you may run") && !s.contains("No commands are allowed") && !s.contains("`$(…)`"), "{mode}: {s}");
    }
    assert_eq!(gizai_agents::prompt::GEMINI_OWN, "Your CLI's own settings decide which commands you may run: anything else is refused.");
    // another CLI: no approvals, the temp folder
    let s = rules_section(&rules(Kind::Other, ""));
    assert!(s.contains("Nobody can approve anything during this run.") && s.contains("`/w/KADE-1/.gizai-tmp`") && !s.contains("commands"), "{s}");
    // without a temp folder (Gizai couldn't make it): no path, still not /tmp
    let s = rules_section(&RunRules { temp_dir: None, ..rules(Kind::ClaudeCode, "") });
    assert!(throwaway_line(&s).contains("Throwaway files never go in `/tmp`") && !throwaway_line(&s).contains(".gizai-tmp"), "{s}");
    assert!(!s.contains("TMPDIR, TMP and TEMP point"), "{s}");
}

// GA-54: the waiting rule in "How this run works", and Gizai's nudge.
use gizai_agents::prompt::nudge_prompt;

const ENDS: &str = "Ending your message ends the run: nothing wakes you up later";
const WAIT: &str = "To wait for something outside this run (a CI run, a release or deploy workflow, a pull request's checks)";
const LIMIT: &str = "If it won't be done before the limit, don't wait for it: end with your HERSIR_RESULT line, and say in your summary what to \
check and what is left.";

fn names_sleep(r: &RunRules) -> bool {
    let s = rules_section(r);
    let named = s.contains("`<check>; sleep 45`");
    assert_eq!(named, s.contains("about once a minute") && s.contains("then the sleep in one command"), "{s}");
    // without it, sleep isn't named anywhere (an allowed `sleeper` is only the agent's own list)
    assert_eq!(named, s.replace("`sleeper`", "").contains("sleep"), "sleep is named in the waiting rule or not at all: {s}");
    named
}

#[test]
fn every_task_prompt_new_continued_answered_and_nudged_has_the_waiting_rule_on_every_cli() {
    let limits = Some(RunLimits { minutes: 90, tool_calls: 200 });
    for kind in [Kind::ClaudeCode, Kind::Codex, Kind::Gemini, Kind::Other] {
        for r in [rules(kind, ""), rules(kind, "bypassPermissions")] {
            for (which, p) in [("new", build(&TaskContext { limits, ..ctx() }, "You are the DevOps Agent.")),
                               ("continued", continue_prompt("stopped at the limit of 200 tool calls per run", limits)),
                               ("answered", answered_prompt("Release 1.11.0, please.", limits)), ("nudged", nudge_prompt(limits))] {
                let full = with_rules(&p, &r);
                let sec = &full[full.find("## How this run works").unwrap_or_else(|| panic!("{kind:?} {which}: no section in {full}"))..];
                for want in [ENDS, WAIT, "in the foreground", LIMIT] {
                    assert!(sec.contains(want), "{kind:?} {which}: {want} missing in {sec}");
                }
                assert_eq!(full.matches(ENDS).count(), 1, "{kind:?} {which}: once: {full}");
                // it goes before the last line, about refusals, and the section stays about 12 lines
                assert!(sec.find(LIMIT).unwrap() < sec.find("don't try other spellings").unwrap(), "{kind:?} {which}: {sec}");
                assert!(bullets(sec) <= 12, "{kind:?} {which}: at most about 12 lines: {sec}");
            }
        }
    }
}

// HT-21: Hersir has no allowed commands of its own, so the waiting rule names sleep only where the run may run every command:
// Claude Code in bypassPermissions (your settings' mode) and Codex (its sandbox decides). (Before HT-21 an agent's list with
// sleep named it too.)
#[test]
fn the_waiting_rule_names_sleep_only_when_the_agent_may_run_it() {
    assert!(names_sleep(&rules(Kind::ClaudeCode, "bypassPermissions")), "every command runs");
    for mode in ["", "acceptEdits", "auto", "default", "plan"] {
        assert!(!names_sleep(&rules(Kind::ClaudeCode, mode)), "{mode}: your settings decide, Hersir doesn't know");
    }
    // Codex has no list (its sandbox decides): always
    assert!(names_sleep(&rules(Kind::Codex, "")));
    // Gemini: your Gemini settings decide, whatever mode was saved before HT-21 (its run always goes in auto_edit)
    assert!(!names_sleep(&rules(Kind::Gemini, "")) && !names_sleep(&rules(Kind::Gemini, "yolo")));
    // another CLI: Gizai doesn't know what it may run
    assert!(!names_sleep(&rules(Kind::Other, "")));
    // without sleep the agent still hears to check again in the foreground
    let s = rules_section(&rules(Kind::ClaudeCode, ""));
    assert!(s.contains("check it again in the foreground until it is done, within this run's limits"), "{s}");
}

#[test]
fn claude_code_also_hears_what_was_checked_against_it_and_other_clis_do_not() {
    let s = rules_section(&rules(Kind::ClaudeCode, "bypassPermissions"));
    for want in ["a command still running in the background (run_in_background) is stopped", "Don't write a loop (`for`, `while`, `until`)",
                 "A command that starts with a sleep longer than 20 seconds is blocked.", "longer than 2 minutes", "at most 10 minutes",
                 "is moved to the background", "one check and then the sleep in one command"] {
        assert!(s.contains(want), "{want} missing in {s}");
    }
    assert!(!s.contains("Monitor"), "the rule doesn't offer a Monitor: {s}");
    // without sleep: the loop and timeout lines, not the 20-second block
    let s = rules_section(&rules(Kind::ClaudeCode, ""));
    assert!(s.contains("Don't write a loop") && s.contains("2 minutes") && !s.contains("20 seconds"), "{s}");
    for kind in [Kind::Codex, Kind::Gemini, Kind::Other] {
        let s = rules_section(&rules(kind, "yolo"));
        assert!(s.contains("anything still running in the background is stopped"), "{kind:?}: {s}");
        for not in ["run_in_background", "Don't write a loop", "20 seconds", "2 minutes", "10 minutes"] {
            assert!(!s.contains(not), "{kind:?}: {not} is Claude Code's only: {s}");
        }
    }
}

#[test]
fn the_nudge_says_the_run_ended_without_its_result_and_to_check_in_the_foreground_now() {
    let p = nudge_prompt(Some(RunLimits { minutes: 90, tool_calls: 200 }));
    for want in ["Your run ended without your HERSIR_RESULT line", "nothing wakes you up later", "If you were waiting for something",
                 "check it in the foreground now", "End with your HERSIR_RESULT line.", "## Limits of this run", "200 tool calls", "90 minutes"] {
        assert!(p.contains(want), "{want} missing in {p}");
    }
    assert!(p.starts_with("Your run ended") && p.ends_with('\n') && !p.ends_with("\n\n"), "{p:?}");
    let short = nudge_prompt(None);
    assert!(!short.contains("## Limits") && short.contains("check it in the foreground now"), "{short}");
    assert!(!p.contains("was stopped") && !p.contains("asking for a decision"), "not Continue's or an answer's words: {p}");
}

// GA-56: Gizai pushes the card's branch after every run, so a refused push is no reason to stop.
use gizai_agents::prompt::PUSHED_BY_GIZAI;

#[test]
fn every_task_prompt_on_every_cli_says_gizai_pushes_the_branch_after_the_run() {
    for want in ["When the run ends, Hersir itself pushes this branch's commits (not uncommitted changes)", "a refused `git push` of this branch",
                 "is no reason for `needs_decision`", "mention it in your summary", "end with the outcome your work deserves"] {
        assert!(PUSHED_BY_GIZAI.contains(want), "{want} missing in {PUSHED_BY_GIZAI}");
    }
    let limits = Some(RunLimits { minutes: 90, tool_calls: 200 });
    for kind in [Kind::ClaudeCode, Kind::Codex, Kind::Gemini, Kind::Other] {
        for mode in ["", "acceptEdits", "auto", "default", "bypassPermissions", "yolo"] {
            for r in [rules(kind, mode)] {
                for (which, p) in [("new", build(&TaskContext { limits, ..ctx() }, "You are the Backend Agent.")),
                                   ("continued", continue_prompt("stopped at the limit of 200 tool calls per run", limits)),
                                   ("answered", answered_prompt("Use semicolons.", limits)), ("nudged", nudge_prompt(limits))] {
                    let full = with_rules(&p, &r);
                    let sec = &full[full.find("## How this run works").unwrap()..];
                    assert_eq!(sec.matches(PUSHED_BY_GIZAI).count(), 1, "{kind:?} {mode:?} {which}: {sec}");
                    assert_eq!(full.matches("Hersir itself pushes").count(), 1, "{kind:?} {mode:?} {which}: once");
                    // a bullet of its own, before the last line about refusals, and the section stays about 12 lines
                    assert!(sec.contains(&format!("\n- {PUSHED_BY_GIZAI}\n")), "{kind:?} {mode:?} {which}: {sec}");
                    assert!(sec.find(PUSHED_BY_GIZAI).unwrap() < sec.find("don't try other spellings").unwrap(), "{kind:?} {mode:?} {which}: {sec}");
                    assert!(bullets(sec) <= 12, "{kind:?} {mode:?} {which}: at most about 12 lines: {sec}");
                }
            }
        }
    }
}

// GA-31: Continue with a message (a note next to why the run stopped, or next to the answer), and "Run this for me" in
// How this run works.
use gizai_agents::prompt::{answered_prompt_with, continue_prompt_with, Note, RUN_FOR_ME};

fn note(from: &str, text: &str) -> Note {
    Note { from: from.into(), text: text.into() }
}

#[test]
fn a_continue_with_a_note_quotes_it_after_why_the_run_stopped_and_before_the_instructions() {
    let limits = Some(RunLimits { minutes: 90, tool_calls: 200 });
    let n = note("Jeffrey", "  Use the existing CSV writer.\nKeep the column order.\n ");
    let p = continue_prompt_with("stopped at the limit of 200 tool calls per run.", Some(&n), limits);
    let (why, by, first, second, go) = (p.find("Your last run on this task was stopped: stopped at the limit of 200 tool calls per run.").unwrap(),
        p.find("Jeffrey wrote a note for this run:\n\n").unwrap(), p.find("> Use the existing CSV writer.\n> Keep the column order.").unwrap(),
        p.find("> Keep the column order.").unwrap(), p.find("Continue where you left off.").unwrap());
    assert!(why < by && by < first && first < second && second < go, "{p}");
    assert!(p.contains("## Limits of this run") && p.find("## Limits of this run").unwrap() > go, "{p}");
    assert_eq!(p.matches("wrote a note").count(), 1);
    // no note, an empty one or only spaces: the plain Continue, word for word
    let plain = continue_prompt("stopped at the limit of 200 tool calls per run", limits);
    for empty in [None, Some(note("Jeffrey", "")), Some(note("Jeffrey", " \n  "))] {
        assert_eq!(continue_prompt_with("stopped at the limit of 200 tool calls per run", empty.as_ref(), limits), plain);
    }
    assert!(!plain.contains("wrote a note"));
    // a note without a name still reads
    let p = continue_prompt_with("it ended without a result", Some(&note(" ", "Try again")), None);
    assert!(p.contains("Someone wrote a note for this run:\n\n> Try again\n\n"), "{p}");
}

#[test]
fn an_answered_continue_quotes_the_answer_then_the_note_and_a_note_alone_is_the_answer() {
    let n = note("Team Lead", "Use JSON: the client's importer reads it.");
    let p = answered_prompt_with("Jeffrey: CSV or JSON? JSON.", Some(&n), None);
    let (asked, answer, by, text, go) = (p.find("Your last run on this task ended asking for a decision.").unwrap(),
        p.find("It was answered on the card since:\n\n> Jeffrey: CSV or JSON? JSON.").unwrap(), p.find("Team Lead wrote a note for this run:").unwrap(),
        p.find("> Use JSON: the client's importer reads it.").unwrap(), p.find("Continue where you left off, with this answer.").unwrap());
    assert!(asked < answer && answer < by && by < text && text < go, "{p}");
    // Done, continue: the note is the whole answer
    let ran = note("Jeffrey", "Done: I ran the command you asked me to run.\n\n```sh\nsudo pacman -S libayatana-appindicator\n```\n\nCheck that it worked, then carry on.");
    let p = answered_prompt_with("", Some(&ran), Some(RunLimits { minutes: 90, tool_calls: 200 }));
    assert!(!p.contains("It was answered on the card since"), "{p}");
    // (a blank line in the note is quoted as "> ")
    assert!(p.contains("Jeffrey wrote a note for this run:\n\n> Done: I ran the command you asked me to run.\n> \n> ```sh\n\
> sudo pacman -S libayatana-appindicator\n> ```\n> \n> Check that it worked, then carry on.\n\nContinue where you left off"), "{p}");
    assert!(p.contains("## Limits of this run"), "{p}");
    // without a note: as before
    assert_eq!(answered_prompt_with("Use semicolons.", None, None), answered_prompt("Use semicolons.", None));
    assert!(answered_prompt("Use semicolons.", None).contains("It was answered on the card since:\n\n> Use semicolons.\n\n"));
}

// GA-236, word for word: the Inbox shows no folder, and Hersir empties these two folders when a run starts and when it ends.
// HT-57: between them, the commands are written for bash, which the window wraps them in for a user whose shell is fish.
const FOLDER_AND_OUTPUT: &str = "The user pastes each one into a terminal that can be in any folder, so one that uses a relative path or a \
project's files starts with a `cd` to the full path of its folder. Write each one for bash: Hersir wraps it in `bash -c` when the user's shell \
is another one, such as fish. Hersir empties `.gizai-tmp` and your temp folder when a run starts and when \
it ends, so output you need to read afterwards goes to a file in your worktree outside `.gizai-tmp`, named by its full path and never committed.";

#[test]
fn every_task_prompt_on_every_cli_says_how_to_ask_the_user_to_run_a_command() {
    for want in ["a command you may not run", "sudo", "an install", "not a push of this branch", "finish what you can", "`needs_decision`",
                 "exactly as it is to be typed", "`run_for_me`", "The user runs them and continues this run", "check that they worked"] {
        assert!(RUN_FOR_ME.contains(want), "{want} missing in {RUN_FOR_ME}");
    }
    // the folder and the output: right after the sentence with the example, before "The user runs them", on the one line
    assert!(RUN_FOR_ME.contains(&format!("libayatana-appindicator\"]`. {FOLDER_AND_OUTPUT} The user runs them")), "{RUN_FOR_ME}");
    assert!(!RUN_FOR_ME.contains('\n'), "{RUN_FOR_ME}");
    // its example is a working result line
    let example = RUN_FOR_ME.split('`').find(|s| s.starts_with("\"run_for_me\"")).unwrap();
    let line = format!("GIZAI_RESULT: {{\"outcome\":\"needs_decision\",\"summary\":\"s\",\"issues\":[],{example}}}");
    assert_eq!(gizai_agents::outcome::parse(&line).unwrap().run_for_me, ["sudo pacman -S libayatana-appindicator"]);
    let limits = Some(RunLimits { minutes: 90, tool_calls: 200 });
    for kind in [Kind::ClaudeCode, Kind::Codex, Kind::Gemini, Kind::Other] {
        for mode in ["", "acceptEdits", "auto", "default", "bypassPermissions", "yolo"] {
            for r in [rules(kind, mode)] {
                for (which, p) in [("new", build(&TaskContext { limits, ..ctx() }, "You are the Backend Agent.")),
                                   ("continued", continue_prompt_with("it ended without a result", Some(&note("Jeffrey", "Use the CSV writer")), limits)),
                                   ("answered", answered_prompt("Use semicolons.", limits)), ("nudged", nudge_prompt(limits))] {
                    let full = with_rules(&p, &r);
                    let sec = &full[full.find("## How this run works").unwrap()..];
                    // a bullet of its own, once, with the push line kept, and the section stays about 12 lines
                    assert!(sec.contains(&format!("\n- {RUN_FOR_ME}\n")), "{kind:?} {mode:?} {which}: {sec}");
                    assert_eq!(full.matches("run_for_me").count(), 2, "{kind:?} {mode:?} {which}: once, with its example: {full}");
                    assert_eq!(full.matches(FOLDER_AND_OUTPUT).count(), 1, "{kind:?} {mode:?} {which}: {full}");
                    assert_eq!(sec.matches(PUSHED_BY_GIZAI).count(), 1, "{kind:?} {mode:?} {which}");
                    assert!(bullets(sec) <= 12, "{kind:?} {mode:?} {which}: at most about 12 lines ({}): {sec}", bullets(sec));
                }
            }
        }
    }
    // it names neither "commands" (another CLI's section names none) nor sleep (named only when the agent may run it)
    assert!(!RUN_FOR_ME.contains("commands") && !RUN_FOR_ME.contains("sleep"), "{RUN_FOR_ME}");
}

// GA-236: the Inbox doc says it too, under Run this for me, once and after "Older result lines still work". HT-13: that
// section moved with the Inbox's page into the Chief's doc (What waits for you).
#[test]
fn the_inbox_doc_says_a_command_starts_with_its_folder_and_where_its_output_goes() {
    let doc = include_str!("../../../../docs/features/chief.md");
    let section = &doc[doc.find("### Run this for me").unwrap()..doc.find("### Notifications").unwrap()];
    let sentence = "An agent starts a command that needs a folder with a `cd` to its full path, and sends output it must read afterwards to a file in \
its worktree outside `.gizai-tmp`, because Hersir empties that folder when a run starts and when it ends.";
    assert_eq!(section.matches(sentence).count(), 1, "{section}");
    assert!(section.find("Older result lines still work").unwrap() < section.find(sentence).unwrap(), "{section}");
}

// GA-210: the run's temp folder is short and outside the worktree. "How this run works" names it for every CLI, and
// Claude Code in acceptEdits hears that its commands and file tools reach it.
const SHORT_TEMP: &str = "/var/tmp/hersir-1000/KADE-1-1a2b3c4d";

#[test]
fn how_this_run_works_names_the_short_temp_folder_for_every_cli() {
    for kind in [Kind::ClaudeCode, Kind::Codex, Kind::Gemini, Kind::Other] {
        let s = rules_section(&RunRules { temp_dir: Some(SHORT_TEMP.into()), ..rules(kind, "") });
        assert!(s.contains(&format!("Throwaway files go only in `{SHORT_TEMP}` (TMPDIR, TMP and TEMP point there")), "{kind:?}: {s}");
        assert!(s.contains("never in `/tmp` or anywhere else, and are never committed. Hersir empties that folder when the run ends."),
                "{kind:?}: {s}");
        // GA-236: `.gizai-tmp` isn't where throwaway files go; only Run this for me names it, to keep output out of it
        assert!(!throwaway_line(&s).contains(".gizai-tmp"), "{kind:?}: {s}");
        assert!(!s.replace(RUN_FOR_ME, "").contains(".gizai-tmp"), "{kind:?}: {s}");
        // only Claude Code in acceptEdits: a variable such as $TMPDIR is refused in its commands
        assert_eq!(s.contains("; in a command, write this path, not `$TMPDIR`)"), kind == Kind::ClaudeCode, "{kind:?}: {s}");
    }
    // HT-19: Claude Code no longer hears where Hersir's acceptEdits rules let its commands reach: your settings decide, and
    // what they don't allow asks in the chat. (Before HT-19 these lines named the worktree, the folders and the temp folder.)
    for (temp, folders) in [(Some(SHORT_TEMP), vec!["/home/u/notes".to_string()]), (Some(SHORT_TEMP), vec![]), (None, vec![])] {
        let s = rules_section(&RunRules { temp_dir: temp.map(String::from), folders, ..rules(Kind::ClaudeCode, "") });
        assert!(!s.contains("Commands and file tools reach only") && s.contains(gizai_agents::prompt::CLAUDE_ASKS), "{s}");
    }
}

// HT-88: a card run whose worktree has an AGENTS.md hears it first in "How this run works", with its size, on every CLI; one
// without hears nothing new.
#[test]
fn how_this_run_works_starts_with_the_agents_md_line_on_every_cli_when_the_worktree_has_one_and_says_nothing_without() {
    let line = "This repository's AGENTS.md has its rules for every coding agent (7,412 of 10,000 characters of its own text). Read it \
first if your CLI didn't load it. What the next agent here needs to know (a command, a convention, a gotcha) goes in it, in this pull \
request, in its section and within its limit; never a secret.";
    for kind in [Kind::ClaudeCode, Kind::Codex, Kind::Gemini, Kind::Other] {
        for mode in ["", "acceptEdits", "bypassPermissions", "default"] {
            let without = rules_section(&rules(kind, mode));
            assert!(!without.contains("AGENTS.md"), "{kind:?} {mode:?}: nothing new without one: {without}");
            let with = rules_section(&RunRules { agents_md: Some(7_412), ..rules(kind, mode) });
            assert!(with.starts_with(&format!("\n## How this run works\n\n- {line}\n- ")), "{kind:?} {mode:?}: the first bullet: {with}");
            assert_eq!(with.matches("AGENTS.md").count(), 1, "{kind:?} {mode:?}: {with}");
            // the rest is as it was without one
            assert_eq!(with.replacen(&format!("- {line}\n"), "", 1), without, "{kind:?} {mode:?}");
            assert_eq!(bullets(&with), bullets(&without) + 1);
        }
    }
    // its size as counted, with a thousands separator; a short file and one over its limit too
    for (own, says) in [(0, "(0 of 10,000"), (812, "(812 of 10,000"), (10_000, "(10,000 of 10,000"), (10_001, "(10,001 of 10,000")] {
        let s = rules_section(&RunRules { agents_md: Some(own), ..rules(Kind::ClaudeCode, "") });
        assert!(s.contains(&format!("{says} characters of its own text). Read it first")), "{own}: {s}");
    }
    // new, continued and answered prompts all end with it, once
    let r = RunRules { agents_md: Some(7_412), ..rules(Kind::Codex, "") };
    for p in [build(&ctx(), "You are the Backend Agent."), continue_prompt("stopped at the limit of 200 tool calls per run", None),
              answered_prompt("Use semicolons.", None)] {
        let full = with_rules(&p, &r);
        assert_eq!(full.matches(line).count(), 1, "{full}");
        assert!(full.find("## How this run works").unwrap() < full.find(line).unwrap(), "{full}");
    }
}
