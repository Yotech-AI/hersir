//! HT-101 QA: a chat answer on a CLI that speaks ACP counts its own tokens (the prompt's `usage` is the answer's, not the
//! session's so far) and the session's cost as Claude Code's is (`usage_update` gives the session's cost so far).
use gizai_core::chat::{Totals, acp_turn_cost};

fn t(cost: i64, input: i64, output: i64) -> Totals {
    Totals { cost_usd_micros: cost, input_tokens: input, output_tokens: output }
}

#[test]
fn an_acp_answer_counts_its_own_tokens_and_the_sessions_cost_so_far() {
    // the first answer of a session
    let (own, session) = acp_turn_cost(Totals::default(), t(10_000, 1000, 100));
    assert_eq!((own, session), (t(10_000, 1000, 100), t(10_000, 1000, 100)));
    // the next: its tokens are its own, the cost is the session's so far
    let (own, session) = acp_turn_cost(session, t(25_000, 1200, 150));
    assert_eq!(own, t(15_000, 1200, 150), "the tokens as they came, the cost's difference");
    assert_eq!(session, t(25_000, 2200, 250), "the tokens add up");
    // an answer whose CLI sent no cost (no usage_update): its cost is none, the session's stays
    let (own, after) = acp_turn_cost(session, t(0, 500, 50));
    assert_eq!(own, t(0, 500, 50));
    assert_eq!(after, t(25_000, 2700, 300));
}
