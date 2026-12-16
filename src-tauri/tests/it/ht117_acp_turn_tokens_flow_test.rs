//! HT-117 QA: a chat answer on a CLI that speaks ACP counts that turn's own tokens (`chat::acp_turn_cost`), whatever its kind:
//! an Other that speaks ACP (`acp`), Grok Build (`grok`, a kind of its own, Linux and macOS as in HT-104's flows) and an Other with
//! OpenCode's habits. ACP's `end_turn` gives each answer's own usage (the fake: 1000 input and 100 output tokens a turn), so in
//! one session every answer's chat run has 1000 and 100, and the session's totals grow by them: 2000 and 200 after two. (Before
//! HT-117 a `grok` entry went by Claude Code's session totals: its second answer showed 0 and 0, and the totals stayed 1000/100.)
//! A failed answer with no result keeps the session's earlier totals. OpenCode as a kind of its own: ht103_opencode_flow_test.
use gizai_core::{chat, runs as core_runs};

use crate::ht101_acp_flow_test::{kinds, methods, setup};

/// The chat run's own (input, output) tokens.
fn own(t: &crate::ht101_acp_flow_test::T, run_id: &str) -> (i64, i64) {
    let run = core_runs::get(&t.st.db, run_id).unwrap();
    (run.input_tokens, run.output_tokens)
}

/// The main chat's session totals (input, output).
fn totals(t: &crate::ht101_acp_flow_test::T) -> (i64, i64) {
    let th = chat::get_thread(&t.st.db, &t.main).unwrap();
    (th.input_tokens, th.output_tokens)
}

#[tokio::test]
async fn each_answer_on_a_cli_that_speaks_acp_counts_its_own_turns_tokens_and_the_session_totals_add_up() {
    // "" is an `acp` entry with every ability; "grok" is Grok Build's own kind (on Linux and macOS)
    for kind in kinds().into_iter().filter(|k| ["", "opencode", "grok"].contains(k)) {
        let t = setup(kind).await;
        let one = t.ok("What is on the board?").await;
        assert_eq!(own(&t, &one.run_id), (1_000, 100), "{kind}: the first answer");
        assert_eq!(totals(&t), (1_000, 100), "{kind}");

        let two = t.ok("Next").await;
        assert!(methods(&t.last()).contains(&"session/resume".to_string()), "{kind}: the same session");
        assert_eq!(own(&t, &two.run_id), (1_000, 100), "{kind}: the second answer counts its own tokens, not 0 and 0");
        assert_eq!(totals(&t), (2_000, 200), "{kind}: the session's totals add up");

        let three = t.ok("And again").await;
        assert_eq!(own(&t, &three.run_id), (1_000, 100), "{kind}");
        assert_eq!(totals(&t), (3_000, 300), "{kind}");
    }
}

#[tokio::test]
async fn a_failed_answer_with_no_result_keeps_the_sessions_earlier_totals() {
    for kind in kinds().into_iter().filter(|k| ["", "grok"].contains(k)) {
        let t = setup(kind).await;
        t.ok("What is on the board?").await;
        assert_eq!(totals(&t), (1_000, 100), "{kind}");
        let failed = t.turn("Look around FAKE_CHAT_FAIL").await;
        assert_eq!(failed.status, "failed", "{kind}: {failed:?}");
        assert_eq!(own(&t, &failed.run_id), (0, 0), "{kind}: no result, no tokens of its own");
        assert_eq!(totals(&t), (1_000, 100), "{kind}: the earlier totals stay");
    }
}
