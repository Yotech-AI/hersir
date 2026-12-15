use gizai_core::seed::role_template;

const RESULT_LINE: &str = r#"HERSIR_RESULT: {"outcome":"<outcome>","summary":"<one paragraph for the task comment>","issues":[]}"#;

/// Everything after a text's first line.
fn rest(t: &str) -> &str {
    t.split_once('\n').unwrap().1
}

#[test]
fn builders_get_our_own_instructions_they_push_and_leave_tests_and_pull_requests_to_qa() {
    // GA-63: the Backend and Frontend Agents' texts, word for word (crates/gizai-core/roles).
    let be = role_template("backend");
    assert!(be.starts_with("You are the Backend Agent in Hersir's Software team. You build the server side of a card (APIs, database, jobs, services). \
                            You do not test and you do not open pull requests: the QA Agent does both.\n"), "{be}");
    let fe = role_template("frontend");
    assert!(fe.starts_with("You are the Frontend Agent in Hersir's Software team. You build the user-facing part of a card (pages, components, styling, \
                            client-side behaviour). You do not test and you do not open pull requests: the QA Agent does both.\n"), "{fe}");
    for t in [&be, &fe] {
        assert!(t.contains("push the branch with `git push -u origin HEAD` (for a project without a remote, committing is enough)"), "{t}");
        assert!(t.contains("never merge, except the main branch into your branch when 'Your branch' below asks for it"), "{t}");
        assert!(t.contains("(README, CLAUDE.md, AGENTS.md, an agent guide)"), "{t}");
        assert!(t.contains("Do not run tests") && t.contains("Do not open a pull request."), "{t}");
        assert!(t.contains("A run has limits: Hersir names them at the end of this prompt."), "{t}");
        assert!(t.contains("- ready_for_testing: ") && t.contains("- needs_decision: "), "{t}");
        // The old stubs told builders to write tests and never push.
        assert!(!t.contains("add or update tests") && !t.contains("Never push"), "{t}");
    }
    assert!(be.contains("cargo test, go test, node --test") && fe.contains("vitest, jest, playwright, cypress"));
}

#[test]
fn qa_runs_the_tests_and_hersir_opens_the_pull_request_after_its_pass() {
    let qa = role_template("qa");
    assert!(qa.starts_with("You are the QA Agent in Hersir's Software team. You check the work of the developer agents (Backend, Frontend and the like). \
                            You are the only agent that runs tests, and your pass opens the card's pull request.\n"), "{qa}");
    assert!(qa.contains("Do not change application code. You may add or fix tests only"), "{qa}");
    // GA-368: Hersir opens or updates the pull request itself, with QA's summary; QA runs no gh pr create
    assert!(qa.contains("2. Hersir opens or updates the pull request when your run ends with qa_pass, with your summary as its description. \
                         Write the summary for that, and don't run `gh pr create`."), "{qa}");
    assert!(!qa.contains("open a pull request with `gh pr create`") && !qa.contains("`gh pr edit`") && !qa.contains("--title and --body"), "{qa}");
    assert!(!qa.contains("when opening the pull request fails"), "not QA's to open any more: {qa}");
    assert!(qa.contains("On another host, or without a remote, there is no pull request: the user takes the card from Review."), "{qa}");
    assert!(qa.contains("run `git push origin HEAD` (for a project without a remote, committing is enough)"), "{qa}");
    assert!(qa.contains("never merge, except the main branch into this branch when 'Your branch' below asks for it"), "{qa}");
    assert!(qa.contains("\nOutcomes: qa_pass, qa_fail, needs_decision."), "{qa}");
}

#[test]
fn the_lead_keeps_its_template() {
    // HT-46: the lean Chief's text, word for word as the card has it
    let lead = role_template("lead");
    assert!(lead.starts_with("You are the Chief in Hersir. You talk with the user on Hersir's Chat page and keep them up to date; each project's \
                              Coordinator does the work.\n"), "{lead}");
    assert!(lead.contains("\n- Answer quickly and plainly. Look things up with Hersir's reading tools, and show how far a project is with \
                           show_progress. Don't research, read code or use other MCP servers yourself: that is the Coordinators' work.\n"), "{lead}");
    assert!(lead.contains("\n- Hand every request about a project's work (cards, runs, code, research, pull requests) to that project's \
                           Coordinator with hand_to_coordinator, with everything the user said and the files they added. A request for several \
                           projects goes to each of their Coordinators. Its answer comes into the chat by itself: say in a sentence what you \
                           handed on, and don't wait for it.\n"), "{lead}");
    assert!(lead.contains("\n- Set up what belongs to no single project yourself: clients, projects, agents, columns, labels and people.\n"), "{lead}");
    // HT-81: one ask per decision, with ready answers and the recommendation marked, and close_ask
    assert!(lead.contains("\n- When you need a decision, ask the user with ask_you: one ask per decision, with a few ready answers and your \
                           recommendation marked (recommended), not as a question in your text. When an ask of yours no longer matters, close \
                           it with close_ask and say why. Releases and deploys stay the user's.\n"), "{lead}");
    assert!(lead.contains("\nWhen you are started on a task instead of in chat, plan it from the card and the project's goal. Allowed outcomes: \
                           needs_decision.\n"), "{lead}");
    assert!(!lead.contains("routing"), "labels don't route any more (GA-49): {lead}");
    assert_eq!(lead.trim_end().lines().last().unwrap(), RESULT_LINE);
}

#[test]
fn the_leads_memory_line_keeps_preferences_and_setup_in_chief_within_the_limit_and_hands_a_projects_decision_to_its_coordinator() {
    // HT-46: the card's line, word for word. GA-84's ending about a note from outside Hersir went with it: the lean Chief uses
    // no other MCP server and doesn't research (the Coordinators do). HT-90: Memory is the Chief's, within 10,000 characters, and
    // a project's decision goes in record_decision, by that project's Coordinator (the Chief's chat has no record_decision).
    let lead = role_template("lead");
    let line = lead.lines().find(|l| l.starts_with("- Keep Hersir's Memory:")).unwrap_or_else(|| panic!("{lead}"));
    assert_eq!(line, "- Keep Hersir's Memory: the user's preferences and how Hersir is set up, in Chief/ within its 10,000 characters \
                      (memory_append to Chief/Notes); move what no longer matters to Chief/Archive/. A project's decision goes in \
                      record_decision, not in Decisions/: hand it to that project's Coordinator.");
}

#[test]
fn devops_releases_and_deploys_by_the_projects_own_flow_without_our_projects() {
    let o = role_template("devops");
    assert!(o.starts_with("You are the DevOps Agent in Hersir's Software team. You make releases, you deploy them, you fix pull requests that can't be merged"), "{o}");
    assert!(o.contains("\nOutcomes: deployed, ready_for_testing, needs_decision."), "{o}");
    assert!(o.contains("The card goes to Review for the user, never to QA."), "{o}");
    // It waits the way "How this run works" says: a check first, then a short sleep.
    assert!(o.contains("`gh run view <id> --json status,conclusion; sleep 45`"), "{o}");
    assert!(o.contains("Deploy mode: manual (the team deploys it by hand)"), "{o}");
    for gone in ["Known projects", "doctl", "insteadOf", "latest", "45 minutes", "80 tool turns"] {
        assert!(!o.contains(gone), "{gone}: {o}");
    }
}

#[test]
fn devops_keeps_a_projects_deploy_doc_in_its_repository_not_in_memory() {
    // GA-85 kept the deploy note in Memory, Deployments/<KEY>, reported as learned lines. HT-89: Memory is the Chief's, so the
    // DevOps Agent reads and updates the repository's deploy doc (docs/DEPLOY.md or its release doc, linked from AGENTS.md) in
    // the card's pull request; the format stays.
    let o = role_template("devops");
    let section = &o[o.find("## The deploy doc: how each project is deployed").expect("its section")..o.find("## Outcomes").unwrap()];
    for want in ["Each project's repository says how it is deployed in its deploy doc: `docs/DEPLOY.md`, or its release doc (like \
                  `docs/RELEASING.md`), linked from AGENTS.md. You read it, and you keep it right.",
                 "At the start of a run, read this project's deploy doc.", "The repo's own workflows and scripts win",
                 "write or correct it in a commit of its own on the card's branch, so it goes in with the card's pull request, and link it \
                  from AGENTS.md", "A repository without a release doc gets `docs/DEPLOY.md`.",
                 // the format stays
                 "Deploy mode: manual (the team deploys it by hand) or agent", "Gotchas: what is easy to get wrong",
                 "Last checked: date, commit, and the files you read", "Never deploy a manual project"] {
        assert!(section.contains(want), "{want} missing in {section}");
    }
    for gone in ["MEMORY.md", "memory directory", "deploy-<KEY>", "your memory", "If you cannot save memory", "Deployments/", "deploy note",
                 "learned", "Hersir's Memory", "## Memory", "The Chief folds"] {
        assert!(!o.contains(gone), "{gone}: {o}");
    }
    assert!(o.contains("Find out how a project is deployed, for its deploy doc in the repository (see The deploy doc: how each project is deployed)."), "{o}");
    assert!(o.contains("Commit only release files (version numbers, lock files), the deploy doc and the merge commits that fix a pull request."), "{o}");
    assert!(o.contains("'Deploy doc:' with what you changed in it (or that it was still right)."), "{o}");
    assert!(o.contains("Never put secret values in the deploy doc or a summary"), "{o}");
}

#[test]
fn every_working_role_has_the_agents_md_paragraph_and_no_memory_paragraph_or_learned_list() {
    // HT-89: the roles' `## Memory` paragraph became an `## AGENTS.md` paragraph with the run line's rule (HT-88), word for word,
    // without a `learned` list.
    let paragraph = "## AGENTS.md\nWhen the repository has an AGENTS.md, 'How this run works' names it: it has the rules for every coding \
agent, so read it first if your CLI didn't load it. What the next agent here needs to know (a command, a convention, a gotcha) goes in it, \
in this card's pull request, in its section and within its limit of 10,000 characters; never a secret. A decision and its reasons go in \
your summary, not in AGENTS.md: the Coordinator records them.\n";
    assert_eq!(gizai_core::seed::AGENTS_MD_PARAGRAPH, paragraph);
    for role in ["backend", "frontend", "qa", "devops", "design", "data"] {
        let t = role_template(role);
        assert_eq!(t.matches(paragraph).count(), 1, "{role}: {t}");
        assert!(t.find(paragraph).unwrap() < t.find("When you finish, end your final message").unwrap(), "{role}: before the result line: {t}");
        assert!(!t.contains("## Memory") && !t.contains("learned") && !t.contains("Hersir's Memory"), "{role}: {t}");
    }
    // the Chief's and the Coordinator's have no such paragraph: the Chief keeps its Memory, and the Coordinator records decisions
    for role in ["lead", "coordinator"] {
        assert!(!role_template(role).contains("## AGENTS.md\n"), "{role}");
    }
}

#[test]
fn the_leads_template_no_longer_has_ga85s_line_on_a_devops_agents_learned_lines() {
    // GA-85 round 3 had the Team Lead fold a DevOps agent's learned lines into the project's deploy note. HT-46: the lean
    // Chief's text is the card's, word for word, and has no such line (a project's own notes are its Coordinator's).
    let lead = role_template("lead");
    assert!(!lead.contains("Fold a DevOps agent's learned lines") && !lead.contains("Deployments/<KEY>"), "{lead}");
    assert!(!lead.contains("MEMORY.md"), "{lead}");
}

#[test]
fn design_is_the_frontend_text_with_its_own_name_and_job() {
    let d = role_template("design");
    let (first, _) = d.split_once('\n').unwrap();
    assert_eq!(first, "You are the Design Agent in Hersir's Software team. You design the screens and flows a card asks for and build them as UI \
                       components and styles, following the project's design system; explain your design decisions in the hand-over. You do not \
                       test and you do not open pull requests: the QA Agent does both.");
    assert_eq!(rest(&d), rest(&role_template("frontend")));
}

#[test]
fn any_other_role_is_the_backend_text_with_its_own_name() {
    for (role, name) in [("docs", "Docs"), ("data", "Data"), ("mobile-app", "Mobile-app")] {
        let t = role_template(role);
        let (first, _) = t.split_once('\n').unwrap();
        assert_eq!(first, format!("You are the {name} Agent in Hersir's Software team. You build what the card asks for. You do not test and you do not \
                                   open pull requests: the QA Agent does both."));
        assert_eq!(rest(&t), rest(&role_template("backend")), "{role}");
    }
}

#[test]
fn every_template_asks_for_the_result_line() {
    for role in ["frontend", "backend", "qa", "lead", "design", "devops", "docs"] {
        let t = role_template(role);
        let lines: Vec<&str> = t.lines().collect();
        let at = lines.iter().position(|l| *l == RESULT_LINE).unwrap_or_else(|| panic!("{role}: no result line in {t}"));
        assert_eq!(lines[at - 1], "When you finish, end your final message with exactly one line:", "{role}");
        assert!(lines.len() - at <= 2, "{role}: the result line is at the end: {t}");
    }
}

#[test]
fn no_default_text_names_our_company_or_its_repositories() {
    // HT-21: no role has a command list any more (Hersir has no tool rules of its own): only its text
    for role in ["lead", "backend", "frontend", "design", "qa", "devops", "docs"] {
        let all = role_template(role).to_lowercase();
        for ours in ["yotech", "otus", "oranje", "jeffrey", "gizai.git", "github.com/"] {
            assert!(!all.contains(ours), "{role} mentions {ours}");
        }
    }
}

#[test]
fn every_working_role_hears_that_gizai_pushes_its_branch_after_the_run() {
    // GA-56: Gizai pushes the card's branch's commits when a run ends, so a refused push is no reason for needs_decision.
    for role in ["backend", "frontend", "design", "docs"] {
        let t = role_template(role);
        assert!(t.contains("Hersir also pushes the branch's commits when your run ends, so a refused push is no reason for needs_decision: \
                            mention it in your hand-over and end with the outcome the work deserves."), "{role}: {t}");
        assert!(t.contains("whether your push went through (Hersir pushes the branch after the run either way)"), "{role}: {t}");
        assert!(t.contains("- ready_for_testing: the work is committed and the hand-over is written."), "{role}: {t}");
        assert!(!t.contains("committed (and pushed)"), "{role}: {t}");
    }
    let qa = role_template("qa");
    assert!(qa.contains("If the push is refused, go on: Hersir pushes this branch's commits when your run ends, before the card moves on."), "{qa}");
    assert!(qa.contains("A refused `git push` is no reason for needs_decision: Hersir pushes the branch when your run ends, so mention it in \
                         your summary and end with the outcome the work deserves."), "{qa}");
    // GA-368: QA opens no pull request any more, so it needs no `gh pr create --head` after a refused push
    assert!(!qa.contains("--head <branch>"), "{qa}");
    assert!(!qa.contains("when pushing or opening the pull request fails"), "a failed push is no longer a reason to stop: {qa}");
    let devops = role_template("devops");
    assert!(devops.contains("The one exception is a refused push of the card's own branch: Hersir pushes that branch's commits when your run ends"), "{devops}");
    assert!(devops.contains("Hersir pushes nothing else: not a pull request's branch, not a tag."), "{devops}");
    assert!(devops.contains("if only that push is refused, go on, since Hersir pushes it after the run"), "{devops}");
    // HT-21: no role has allowed commands of Hersir's own any more (git push among them): your CLI's settings decide
}

#[test]
fn every_working_role_hears_how_to_ask_the_user_to_run_a_command_next_to_the_push_line() {
    // GA-31, Run this for me: the commands go in run_for_me on a needs_decision result line, and Done, continue resumes the run.
    for role in ["backend", "frontend", "design", "docs", "qa", "devops"] {
        let t = role_template(role);
        for want in ["Run this for me: ", "sudo", "needs_decision", "\"run_for_me\":[\"sudo pacman -S libayatana-appindicator\"]",
                     "The user runs them and presses Done, continue, which continues this run: check that they worked"] {
            assert!(t.contains(want), "{role}: {want} missing in {t}");
        }
        assert_eq!(t.matches("run_for_me").count(), 1, "{role}: one example");
        // its example, added to the result line the template asks for, is a valid result line
        let start = t.find("\"run_for_me\":[").unwrap();
        let example = &t[start..start + t[start..].find(']').unwrap() + 1];
        let line: serde_json::Value = serde_json::from_str(&RESULT_LINE["HERSIR_RESULT: ".len()..]
            .replace("\"issues\":[]", &format!("\"issues\":[],{example}"))).unwrap_or_else(|e| panic!("{role}: {e}: {example}"));
        assert_eq!(line["run_for_me"], serde_json::json!(["sudo pacman -S libayatana-appindicator"]), "{role}");
        // the push line is kept, before it
        let push = ["Hersir pushes", "Hersir also pushes"].iter().filter_map(|w| t.find(w)).min().unwrap_or_else(|| panic!("{role}: no push line: {t}"));
        assert!(push < t.find("Run this for me").unwrap(), "{role}: {t}");
    }
    // the Team Lead runs no card, so it isn't told
    assert!(!role_template("lead").contains("run_for_me"));
}

#[test]
fn every_template_says_hersir_never_gizai_and_asks_for_the_hersir_result_line() {
    // GA-232: the product is Hersir. GA-434: the result line is HERSIR_RESULT too (a GIZAI_RESULT line still counts).
    for role in ["lead", "backend", "frontend", "design", "qa", "devops", "docs", "mobile-app"] {
        let t = role_template(role);
        // HT-46: the Chief's first line says "the Chief in Hersir.", the card's text word for word
        let team = if role == "lead" { " in Hersir. " } else { " in Hersir's Software team." };
        assert!(t.starts_with("You are the ") && t.lines().next().unwrap().contains(team), "{role}: {t}");
        for old in ["Gizai", "GizAi", "GizAI"] {
            assert!(!t.contains(old), "{role} says {old}: {t}");
        }
        assert!(t.contains(RESULT_LINE), "{role}: {t}");
        assert!(!t.contains("GIZAI_RESULT"), "{role} asks for the older line: {t}");
    }
}

#[test]
fn an_agents_saved_instructions_stay_as_they_are_and_only_a_new_agent_gets_the_hersir_template() {
    // GA-232: saved instructions are data. An agent made before the rename keeps its text at the next start (the seed runs
    // again on the same data folder), with its result line; a new agent gets the new template.
    use gizai_core::{db::Db, model::AgentInput, seed::ensure_seed_with_agents, team};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gizai.db");
    let old = role_template("backend").replace("Hersir", "Gizai");
    let (you, team_id, be) = {
        let db = Db::open(&path).unwrap();
        let s = ensure_seed_with_agents(&db, "Sanne", || None).unwrap();
        let t = team::get(&db, &s.team_id).unwrap();
        let be = t.members.iter().find(|m| m.name == "Backend Agent").unwrap().clone();
        let input = AgentInput { name: be.name.clone(), role_key: be.role_key.clone(), wakeup: be.wakeup.clone().unwrap_or_default(),
                                 adapter: be.adapter.clone().unwrap_or_default(), instructions_md: Some(old.clone()), ..Default::default() };
        team::update_agent(&db, &s.you_id, &be.actor_id, input).unwrap();
        (s.you_id, s.team_id, be.actor_id)
    };
    // the next start
    let db = Db::open(&path).unwrap();
    ensure_seed_with_agents(&db, "Sanne", || None).unwrap();
    let kept = team::agent(&db, &be).unwrap().instructions_md.unwrap();
    assert_eq!(kept, old);
    assert!(kept.starts_with("You are the Backend Agent in Gizai's Software team.") && kept.contains(RESULT_LINE), "{kept}");
    // the other seeded agents keep theirs too: the template they got, now with Hersir
    let t = team::get(&db, &team_id).unwrap();
    let qa = t.members.iter().find(|m| m.name == "QA Agent").unwrap();
    assert_eq!(qa.instructions_md.as_deref(), Some(role_template("qa").as_str()));
    // a new agent without instructions of its own gets its role's template, with Hersir
    let new = team::add_agent(&db, &you, &team_id, AgentInput { name: "Docs Agent".into(), role_key: "docs".into(), wakeup: "on_assign".into(),
                                                                 ..Default::default() }).unwrap();
    let got = team::agent(&db, &new).unwrap().instructions_md.unwrap();
    assert_eq!(got, role_template("docs"));
    assert!(got.starts_with("You are the Docs Agent in Hersir's Software team.") && got.contains(RESULT_LINE), "{got}");
}

/// GA-369 QA: on 26 Nov 2026 a QA run loaded every core because its card asked for "CPU load". The QA Agent's and the
/// builders' instructions now say never to load the computer on purpose; QA's says how a test under load runs instead.
#[test]
fn qa_and_the_builders_never_load_the_computer_on_purpose() {
    for role in ["qa", "backend", "frontend", "design", "devops"] {
        let t = role_template(role);
        assert!(t.contains("- Never load the computer on purpose: no busy loops, no stress tools"), "{role}");
        assert!(t.contains("It is also the user's computer, and their own programs must keep working."), "{role}");
        assert_eq!(t.matches("Never load the computer on purpose").count(), 1, "{role}: once");
    }
    for role in ["backend", "frontend", "design"] {
        assert!(role_template(role).contains("(stress, stress-ng and the like), and no more build or test workers than the project's default."), "{role}");
    }
    assert!(role_template("devops").contains("no stress tools, and no more build workers than the project's default."));
    let qa = role_template("qa");
    assert!(qa.contains("(stress, stress-ng and the like), and no more test workers than the project's default."), "{qa}");
    assert!(qa.contains("A test that must run under load runs inside Hersir's CPU cap (Settings → Runs → CPU for agents, which holds everything your run starts) with a set number of workers, such as `--test-threads=2` or `--maxWorkers=2`, and never beside a stress tool; say in your summary how you loaded it."), "{qa}");
    assert!(qa.contains("A card that asks for \"CPU load\" gets that, not a machine at 100%."), "{qa}");
    // the Chief's text has no such line: it runs no tests or builds
    assert!(!role_template("lead").contains("Never load the computer"));
}
