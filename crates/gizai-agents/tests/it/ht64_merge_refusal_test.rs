//! HT-64 QA: `github::merge_refusal` reads a failed `gh pr merge`: GitHub refused the merge because of a conflict
//! (`merge_conflict`), or for another reason of GitHub's (`blocked`), or GitHub gave no answer (None), which is no refusal and
//! changes nothing on the card.
use gizai_agents::github::merge_refusal;

#[test]
fn a_conflict_is_merge_conflict() {
    for msg in [
        "Pull request #7 is not mergeable: the merge commit cannot be cleanly created.",
        "GraphQL: Pull Request has merge conflicts (mergePullRequest)",
        "X Pull request acme/shop#7 is not mergeable: CONFLICTING",
    ] {
        assert_eq!(merge_refusal(msg), Some("merge_conflict"), "{msg}");
    }
}

#[test]
fn any_other_answer_of_github_is_blocked() {
    for msg in [
        "GraphQL: Head branch was modified. Review and try the merge again. (mergePullRequest)",
        "GraphQL: At least 1 approving review is required by reviewers with write access. (mergePullRequest)",
        "GraphQL: Required status check \"ci\" is expected. (mergePullRequest)",
        "X Pull request acme/shop#7 is not mergeable: the base branch policy prohibits the merge.",
    ] {
        assert_eq!(merge_refusal(msg), Some("blocked"), "{msg}");
    }
}

#[test]
fn no_answer_from_github_is_no_refusal() {
    for msg in [
        "",
        "   ",
        "GitHub CLI not found at /usr/bin/gh: install gh, or set its path in Settings",
        "The GitHub CLI isn't logged in: run gh auth login in a terminal",
        "gh gave no answer within 60 s",
        "can't run gh: Permission denied (os error 13)",
        "error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com",
        "Post \"https://api.github.com/graphql\": dial tcp: lookup api.github.com: no such host",
        "Post \"https://api.github.com/graphql\": net/http: TLS handshake timeout",
        "HTTP 502: Bad Gateway (https://api.github.com/graphql)",
        "GraphQL: Something went wrong while executing your query. Please include `ABCD:1234` when reporting this issue.",
    ] {
        assert_eq!(merge_refusal(msg), None, "{msg:?}");
    }
}

#[test]
fn githubs_rate_limit_is_no_refusal() {
    // GitHub didn't look at the merge: it refused the call because the account (a shared one) made too many. The merge may
    // work an hour later with nothing changed by anyone, so it puts no card on hold.
    for msg in [
        "GraphQL: API rate limit already exceeded for user ID 1234567. (mergePullRequest)",
        "HTTP 403: API rate limit exceeded for user ID 1234567. (https://api.github.com/graphql)",
        "HTTP 403: You have exceeded a secondary rate limit. Please wait a few minutes before you try again.",
    ] {
        assert_eq!(merge_refusal(msg), None, "{msg:?}");
    }
}

#[test]
fn gh_failing_without_words_is_no_refusal() {
    // gh exited with an error and said nothing (run_gh gives "gh failed" then): there are no words of GitHub's to hold the
    // card with
    assert_eq!(merge_refusal("gh failed"), None);
}
