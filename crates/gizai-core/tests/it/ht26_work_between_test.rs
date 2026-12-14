// HT-26 QA: the foot of the Projects tab beside the chat ("Today 1 h 42 min · 1.2M tokens", usage::work_between) and the
// model a run ran with (Run.model, for the Card tab's "Ran on" row).
// - work_between(since, until): the runs created from `since` up to (not including) `until`, of every project and the
//   Chief's chat turns too; each started run's span (to `now` while it runs), an interrupted one at most the run time
//   limit, a queued one none; the tokens of the ended ones. A stretch that ends before it starts is refused. The JSON is
//   the window's WorkTotals word for word (src/types.ts).
// - A run keeps the model its agent had when it was made (None: the CLI's default), and a later change to the agent
//   doesn't rewrite it.
use gizai_core::model::*;
use gizai_core::usage::{self, WorkTotals};
use gizai_core::{Error, chat, db::Db, ids, projects, runs, seed, tasks, team};

const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;
/// The run time limit in these tests: the default, 90 minutes.
const LIMIT: i64 = 90 * MIN;
/// 2026-12-12 00:00 UTC: today's midnight in these tests.
const DAY0: i64 = 1_797_033_600_000;
const DAY: i64 = 24 * HOUR;

struct W {
    db: Db,
    you: String,
    kade: String,
    mobi: String,
    backend: String,
    qa: String,
    lead: String,
}

fn world() -> W {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let kade = projects::create(&db, &s.you_id, ProjectInput { name: "Kade".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    let mobi = projects::create(&db, &s.you_id, ProjectInput { name: "Mobi".into(), key: "MOBI".into(), ..Default::default() }).unwrap();
    let agent = |name: &str, role: &str, chat: Option<bool>, model: Option<&str>| {
        team::add_agent(&db, &s.you_id, &s.team_id, AgentInput { name: name.into(), role_key: role.into(), chat_enabled: chat,
            model: model.map(String::from), ..Default::default() }).unwrap()
    };
    let backend = agent("Backend Agent", "backend", None, Some("claude-opus-5-5"));
    let qa = agent("QA Agent", "qa", None, None);
    let lead = agent("Team Lead", "lead", Some(true), None);
    W { you: s.you_id.clone(), db, kade, mobi, backend, qa, lead }
}

impl W {
    fn state(&self, name: &str) -> String {
        self.db.read(|c| Ok(c.query_row("SELECT id FROM workflow_states WHERE name=?1", [name], |r| r.get(0))?)).unwrap()
    }
    fn card(&self, project: &str, title: &str) -> String {
        tasks::create(&self.db, &self.you, TaskInput { project_id: project.into(), title: title.into(), state_id: Some(self.state("In progress")),
            ..Default::default() }).unwrap()
    }
    fn sql(&self, sql: &str, p: impl rusqlite::Params) {
        self.db.write(None, |w| { w.conn().execute(sql, p)?; Ok(()) }).unwrap();
    }
    /// A run made at `created`, queued (never started).
    fn queued(&self, agent: &str, task: &str, created: i64) -> String {
        let r = runs::create(&self.db, agent, task, "backend", &ids::new_id(), "/tmp", "/tmp", "b", "/tmp/l").unwrap();
        self.sql("UPDATE tasks SET claimed_by_run_id=NULL, lease_expires_at=NULL WHERE id=?1", [task]);
        self.sql("UPDATE runs SET created_at=?2 WHERE id=?1", rusqlite::params![r, created]);
        r
    }
    /// A run made and started at `start`, working now.
    fn running(&self, agent: &str, task: &str, start: i64) -> String {
        let r = self.queued(agent, task, start);
        runs::set_running(&self.db, &r, 4242).unwrap();
        self.sql("UPDATE runs SET started_at=?2 WHERE id=?1", rusqlite::params![r, start]);
        r
    }
    /// A run made and started at `start`, ended at `end` as `status` with `error`, with these tokens.
    #[allow(clippy::too_many_arguments)]
    fn ended_as(&self, agent: &str, task: &str, start: i64, end: i64, input: i64, output: i64, status: &str, error: Option<&str>) -> String {
        let r = self.queued(agent, task, start);
        runs::set_running(&self.db, &r, 4242).unwrap();
        runs::finish(&self.db, &r, status, None, 1_000, input, output, error).unwrap();
        self.sql("UPDATE runs SET started_at=?2, ended_at=?3 WHERE id=?1", rusqlite::params![r, start, end]);
        r
    }
    fn ended(&self, agent: &str, task: &str, start: i64, end: i64, input: i64, output: i64) -> String {
        self.ended_as(agent, task, start, end, input, output, "succeeded", None)
    }
    fn today(&self, now: i64) -> WorkTotals {
        usage::work_between(&self.db, DAY0, DAY0 + DAY, LIMIT, now).unwrap()
    }
}

#[test]
fn today_adds_up_the_time_and_tokens_of_todays_runs_of_every_project() {
    let w = world();
    let (k, m) = (w.card(&w.kade, "Export invoices"), w.card(&w.mobi, "Login"));
    // 38 and 64 minutes, in two projects
    w.ended(&w.backend, &k, DAY0 + 9 * HOUR, DAY0 + 9 * HOUR + 38 * MIN, 150_000, 12_000);
    w.ended(&w.qa, &m, DAY0 + 11 * HOUR, DAY0 + 12 * HOUR + 4 * MIN, 1_000_000, 38_000);
    let now = DAY0 + 15 * HOUR;
    assert_eq!(w.today(now), WorkTotals { runs: 2, time_ms: (38 + 64) * MIN, input_tokens: 1_150_000, output_tokens: 50_000 });
    // "Today 1 h 42 min · 1.2M tokens" in the window: 102 minutes, 1.2M tokens
    assert_eq!(w.today(now).time_ms, HOUR + 42 * MIN);
}

#[test]
fn yesterdays_and_tomorrows_runs_dont_count_and_until_is_left_out() {
    let w = world();
    let k = w.card(&w.kade, "Export invoices");
    w.ended(&w.backend, &k, DAY0 - HOUR, DAY0 - 30 * MIN, 10, 1);
    // made at midnight: today's
    w.ended(&w.backend, &k, DAY0, DAY0 + 5 * MIN, 20, 2);
    // made at the next midnight: tomorrow's
    w.ended(&w.backend, &k, DAY0 + DAY, DAY0 + DAY + 5 * MIN, 40, 4);
    let t = w.today(DAY0 + 2 * DAY);
    assert_eq!((t.runs, t.time_ms, t.input_tokens, t.output_tokens), (1, 5 * MIN, 20, 2));
    // a run made yesterday that ran on past midnight counts on yesterday, by when it was made
    let y = usage::work_between(&w.db, DAY0 - DAY, DAY0, LIMIT, DAY0 + 2 * DAY).unwrap();
    assert_eq!((y.runs, y.time_ms), (1, 30 * MIN));
}

#[test]
fn a_running_run_counts_up_to_now_and_its_tokens_come_when_it_ends() {
    let w = world();
    let k = w.card(&w.kade, "Working");
    let r = w.running(&w.backend, &k, DAY0 + 10 * HOUR);
    let t = w.today(DAY0 + 10 * HOUR + 10 * MIN);
    assert_eq!((t.runs, t.time_ms, t.input_tokens, t.output_tokens), (1, 10 * MIN, 0, 0));
    assert_eq!(w.today(DAY0 + 10 * HOUR + 25 * MIN).time_ms, 25 * MIN, "it grows with now");
    // ended: its span and its tokens
    runs::finish(&w.db, &r, "succeeded", None, 0, 84_000, 1_000, None).unwrap();
    w.sql("UPDATE runs SET ended_at=?2 WHERE id=?1", rusqlite::params![r, DAY0 + 10 * HOUR + 30 * MIN]);
    let t = w.today(DAY0 + 20 * HOUR);
    assert_eq!((t.runs, t.time_ms, t.input_tokens, t.output_tokens), (1, 30 * MIN, 84_000, 1_000));
}

#[test]
fn a_queued_run_counts_as_a_run_without_time_and_an_interrupted_one_at_most_the_limit() {
    let w = world();
    let k = w.card(&w.kade, "Waiting");
    w.queued(&w.qa, &k, DAY0 + HOUR);
    let t = w.today(DAY0 + 2 * HOUR);
    assert_eq!((t.runs, t.time_ms), (1, 0));
    // closed for the night: its recorded end is 14 hours later, it counts the limit
    let u = w.card(&w.kade, "Interrupted");
    w.ended_as(&w.backend, &u, DAY0 + 2 * HOUR, DAY0 + 16 * HOUR, 0, 0, "failed", Some("interrupted"));
    assert_eq!(w.today(DAY0 + 20 * HOUR).time_ms, LIMIT);
    // one that failed otherwise counts all of it
    let v = w.card(&w.kade, "Failed long");
    w.ended_as(&w.backend, &v, DAY0 + 3 * HOUR, DAY0 + 5 * HOUR, 0, 0, "failed", Some("exit 1"));
    assert_eq!(w.today(DAY0 + 20 * HOUR).time_ms, LIMIT + 2 * HOUR);
    // the limit is the one passed in
    assert_eq!(usage::work_between(&w.db, DAY0, DAY0 + DAY, 5 * MIN, DAY0 + 20 * HOUR).unwrap().time_ms, 5 * MIN + 2 * HOUR);
    assert_eq!(w.today(DAY0 + 20 * HOUR).runs, 3);
}

#[test]
fn the_chiefs_chat_turns_count_too() {
    let w = world();
    let thread = chat::create_thread(&w.db, &w.you, &w.lead, "Plan the week").unwrap();
    let r = runs::create_chat(&w.db, &w.lead, &thread, &ids::new_id(), "/tmp", "/tmp/l").unwrap();
    runs::set_running(&w.db, &r, 1).unwrap();
    runs::finish(&w.db, &r, "succeeded", None, 0, 3_000, 300, None).unwrap();
    w.sql("UPDATE runs SET created_at=?2, started_at=?2, ended_at=?3 WHERE id=?1", rusqlite::params![r, DAY0 + 8 * HOUR, DAY0 + 8 * HOUR + 2 * MIN]);
    assert_eq!(w.today(DAY0 + 9 * HOUR), WorkTotals { runs: 1, time_ms: 2 * MIN, input_tokens: 3_000, output_tokens: 300 });
}

#[test]
fn a_day_without_runs_is_all_nought() {
    let w = world();
    assert_eq!(w.today(DAY0 + HOUR), WorkTotals::default());
}

#[test]
fn a_stretch_that_ends_before_it_starts_is_refused() {
    let w = world();
    for (since, until) in [(DAY0, DAY0), (DAY0 + DAY, DAY0)] {
        match usage::work_between(&w.db, since, until, LIMIT, DAY0) {
            Err(Error::Invalid(m)) => assert_eq!(m, "the period ends before it starts"),
            other => panic!("expected Invalid, got {other:?}"),
        }
    }
}

#[test]
fn the_json_is_the_windows_work_totals() {
    let t = WorkTotals { runs: 3, time_ms: 6_120_000, input_tokens: 1_150_000, output_tokens: 50_000 };
    assert_eq!(serde_json::to_value(t).unwrap(), serde_json::json!({"runs": 3, "timeMs": 6_120_000, "inputTokens": 1_150_000, "outputTokens": 50_000}));
}

// ---- the model a run ran with ----

#[test]
fn a_run_keeps_the_model_its_agent_had_when_it_was_made() {
    let w = world();
    let k = w.card(&w.kade, "Dark mode");
    let r = w.ended(&w.backend, &k, DAY0, DAY0 + MIN, 0, 0);
    let q = w.ended(&w.qa, &k, DAY0 + HOUR, DAY0 + HOUR + MIN, 0, 0);
    let model_of = |id: &str| runs::list_for_task(&w.db, &k).unwrap().into_iter().find(|x| x.id == id).unwrap().model;
    assert_eq!(model_of(&r).as_deref(), Some("claude-opus-5-5"));
    assert_eq!(model_of(&q), None, "no model set: the CLI's own default");
    // the agent's model changes later: the run keeps its own
    let a = team::agent(&w.db, &w.backend).unwrap();
    team::update_agent(&w.db, &w.you, &w.backend, AgentInput { name: a.name.clone(), role_key: a.role_key.clone(), model: Some("claude-sonnet-5-5".into()),
        ..Default::default() }).unwrap();
    assert_eq!(model_of(&r).as_deref(), Some("claude-opus-5-5"));
    // and the window gets it as `model`
    let run = runs::list_for_task(&w.db, &k).unwrap().into_iter().find(|x| x.id == r).unwrap();
    assert_eq!(serde_json::to_value(&run).unwrap()["model"], "claude-opus-5-5");
}
