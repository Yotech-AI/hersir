//! HT-88 QA: a repository's AGENTS.md (`gizai_agents::agents_md`), the contract HT-89 and HT-90 count on, word for word.
//! - `LIMIT` is 10,000, and `own_chars` counts the characters outside a `<laravel-boost-guidelines>` block.
//! - `read` gives a folder's AGENTS.md, and nothing when there is none or it can't be read.
//! - The run line, the Coordinator's heading and the over-limit line, word for word, with a thousands separator.
//! - The over-limit line shows at 10,001 characters of own text, and not when the extra is a Laravel Boost block.
use gizai_agents::agents_md::{self, AgentsMd, LIMIT, OVER_LIMIT, own_chars};

const OPEN: &str = "<laravel-boost-guidelines>";
const CLOSE: &str = "</laravel-boost-guidelines>";

/// A file of exactly `n` characters of its own (ASCII lines, no Boost block).
fn own_text(n: usize) -> String {
    let line = "- Run `source scripts/env.sh` before any cargo or npm command.\n";
    let mut s = String::from("# Project\n\n");
    while s.len() + line.len() <= n {
        s.push_str(line);
    }
    while s.len() < n {
        s.push('x');
    }
    assert_eq!(s.chars().count(), n);
    s
}

#[test]
fn the_limit_is_10000_as_the_contract_says() {
    let limit: usize = LIMIT;
    assert_eq!(limit, 10_000);
}

#[test]
fn own_chars_counts_characters_not_bytes_and_a_text_without_a_boost_block_whole() {
    assert_eq!(own_chars(""), 0);
    assert_eq!(own_chars("# Rules\n"), 8);
    // characters, not bytes: é, ü and an emoji are one each
    assert_eq!(own_chars("é ü 🚀"), 5);
    // a Windows line end counts as one, so a checkout on Windows is as long as one on Linux
    assert_eq!(own_chars("a\r\nb\r\n"), own_chars("a\nb\n"));
    assert_eq!(own_chars("a\r\nb\r\n"), 4);
}

#[test]
fn own_chars_leaves_out_a_laravel_boost_block_tags_and_all() {
    let own = "# Project\n\nOur own rules.\n\n";
    let boost = format!("{OPEN}\n=== foundation rules ===\n\n# Laravel Boost Guidelines\n{}\n{CLOSE}", "- a generated line\n".repeat(400));
    let with = format!("{own}{boost}\n");
    assert_eq!(own_chars(&with), own_chars(own) + 1, "only the text around the block counts: {}", own_chars(&with));
    // the block anywhere: at the start, in the middle, twice
    assert_eq!(own_chars(&format!("{boost}after")), 5);
    assert_eq!(own_chars(&format!("before{boost}after")), 11);
    assert_eq!(own_chars(&format!("a{boost}b{boost}c")), 3);
    // an empty block counts nothing either
    assert_eq!(own_chars(&format!("x{OPEN}{CLOSE}y")), 2);
    // an opening tag without its closing one isn't a block: all of it counts
    let open_only = format!("x{OPEN}generated");
    assert_eq!(own_chars(&open_only), open_only.chars().count());
    // a closing tag alone counts as text too
    let close_only = format!("x{CLOSE}y");
    assert_eq!(own_chars(&close_only), close_only.chars().count());
}

#[test]
fn read_gives_a_folders_agents_md_and_nothing_when_there_is_none_or_it_cant_be_read() {
    let tmp = tempfile::tempdir().unwrap();
    // none
    assert_eq!(agents_md::read(tmp.path()), None);
    // a file: its text and its own characters
    let text = format!("# Rules\n\n- Test first.\n\n{OPEN}\ngenerated\n{CLOSE}\n");
    std::fs::write(tmp.path().join("AGENTS.md"), &text).unwrap();
    let md = agents_md::read(tmp.path()).expect("the file");
    assert_eq!(md, AgentsMd { text: text.clone(), own: own_chars(&text) });
    assert_eq!(md.own, "# Rules\n\n- Test first.\n\n\n".chars().count());
    assert!(!md.over());
    // blank: nothing
    std::fs::write(tmp.path().join("AGENTS.md"), " \n\t\n").unwrap();
    assert_eq!(agents_md::read(tmp.path()), None);
    // not UTF-8: nothing
    std::fs::write(tmp.path().join("AGENTS.md"), [0xff, 0xfe, b'#', 0x80]).unwrap();
    assert_eq!(agents_md::read(tmp.path()), None);
    // a folder of that name: nothing
    std::fs::remove_file(tmp.path().join("AGENTS.md")).unwrap();
    std::fs::create_dir(tmp.path().join("AGENTS.md")).unwrap();
    assert_eq!(agents_md::read(tmp.path()), None);
    // a folder that isn't there: nothing
    assert_eq!(agents_md::read(&tmp.path().join("gone")), None);
    // only the file at the root counts
    let sub = tmp.path().join("sub");
    std::fs::create_dir_all(sub.join("docs")).unwrap();
    std::fs::write(sub.join("docs/AGENTS.md"), "# Nested\n").unwrap();
    assert_eq!(agents_md::read(&sub), None);
}

#[test]
fn numbers_are_written_with_a_thousands_separator() {
    for (n, want) in [(0, "0"), (7, "7"), (999, "999"), (1_000, "1,000"), (7_412, "7,412"), (10_000, "10,000"), (10_001, "10,001"),
                      (123_456, "123,456"), (1_234_567, "1,234,567")] {
        assert_eq!(agents_md::thousands(n), want, "{n}");
    }
}

#[test]
fn the_run_line_the_heading_and_the_over_limit_line_are_the_contracts_word_for_word() {
    assert_eq!(agents_md::run_line(7_412), "This repository's AGENTS.md has its rules for every coding agent (7,412 of 10,000 characters of its own \
text). Read it first if your CLI didn't load it. What the next agent here needs to know (a command, a convention, a gotcha) goes in it, in \
this pull request, in its section and within its limit; never a secret.");
    assert!(agents_md::run_line(812).contains("(812 of 10,000 characters of its own text)"));
    assert!(agents_md::run_line(12_345).contains("(12,345 of 10,000 characters of its own text)"));
    assert_eq!(agents_md::heading(7_412), "## AGENTS.md (7,412 of 10,000 characters)");
    assert_eq!(agents_md::heading(10_001), "## AGENTS.md (10,001 of 10,000 characters)");
    assert_eq!(OVER_LIMIT, "(AGENTS.md is over its limit of 10,000 characters: plan a card that makes it shorter.)");
}

#[test]
fn the_coordinators_part_is_the_heading_then_the_file() {
    let text = "# Rules\n\n- Test first.\n".to_string();
    let md = AgentsMd::from_text(text.clone());
    assert_eq!(agents_md::coordinator_part(&md), format!("## AGENTS.md ({} of 10,000 characters)\n\n# Rules\n\n- Test first.", own_chars(&text)));
}

#[test]
fn the_over_limit_line_shows_at_10001_characters_of_own_text_and_not_when_the_extra_is_a_boost_block() {
    // 10,000 of its own: at its limit, not over
    let at = AgentsMd::from_text(own_text(10_000));
    assert_eq!(at.own, 10_000);
    assert!(!at.over());
    let part = agents_md::coordinator_part(&at);
    assert!(part.starts_with("## AGENTS.md (10,000 of 10,000 characters)\n\n# Project\n"), "{}", &part[..80]);
    assert!(!part.contains(OVER_LIMIT));

    // 10,001 of its own: over, and the line comes after the file
    let over = AgentsMd::from_text(own_text(10_001));
    assert_eq!(over.own, 10_001);
    assert!(over.over());
    let part = agents_md::coordinator_part(&over);
    assert!(part.starts_with("## AGENTS.md (10,001 of 10,000 characters)\n\n"), "{}", &part[..80]);
    assert!(part.ends_with(&format!("\n\n{OVER_LIMIT}")), "the line after the file: {}", &part[part.len() - 200..]);
    assert_eq!(part.matches(OVER_LIMIT).count(), 1);
    assert!(part.find(OVER_LIMIT).unwrap() > part.find("# Project").unwrap());

    // 10,000 of its own and a Laravel Boost block of 5,000 more: not over, its heading counts its own text only
    // (9,999 characters and the line break before the block are its own 10,000)
    let boost = format!("{OPEN}\n{}{CLOSE}", "b".repeat(5_000));
    let with_boost = AgentsMd::from_text(format!("{}\n{boost}", own_text(9_999)));
    assert!(with_boost.text.chars().count() > 15_000);
    assert_eq!(with_boost.own, 10_000);
    assert!(!with_boost.over());
    let part = agents_md::coordinator_part(&with_boost);
    assert!(part.starts_with("## AGENTS.md (10,000 of 10,000 characters)") && part.contains(OPEN), "the file whole, Boost block too");
    assert!(!part.contains(OVER_LIMIT));

    // the same over Windows line ends: the size doesn't change
    let crlf = AgentsMd::from_text(own_text(10_000).replace('\n', "\r\n"));
    assert_eq!(crlf.own, 10_000);
    assert!(!crlf.over());
}

#[test]
fn the_fingerprint_changes_with_the_file_and_only_then() {
    let a = AgentsMd::from_text("# Rules\n".into());
    let b = AgentsMd::from_text("# Rules\n".into());
    let c = AgentsMd::from_text("# Rules!\n".into());
    assert_eq!(agents_md::fingerprint(&a), agents_md::fingerprint(&b));
    assert_ne!(agents_md::fingerprint(&a), agents_md::fingerprint(&c));
    // hex, so it never holds a line break (`told_memory`'s column keeps it after one)
    let f = agents_md::fingerprint(&a);
    assert!(!f.is_empty() && f.chars().all(|ch| ch.is_ascii_hexdigit()), "{f}");
}
