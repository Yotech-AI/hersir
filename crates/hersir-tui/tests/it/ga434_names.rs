//! GA-434 QA: hersir-tui shows a link to a Hersir item as `hersir:task/GA-12`, also one an older Hersir wrote as
//! `gizai:task/GA-12`; any other link keeps its address as written.
use hersir_tui::markdown;
use hersir_tui::theme::{Colors, Mode, Theme};

fn shown(md: &str) -> String {
    let theme = Theme::new(Mode::Dark, Colors::Off);
    markdown::render(md, 200, 0, &theme)
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_hersir_link_to_a_card_shows_its_text_and_hersir_address() {
    let text = shown("See [GA-12 - Fix the login](hersir:task/GA-12) first.");
    assert!(text.contains("GA-12 - Fix the login"), "{text}");
    assert!(text.contains("hersir:task/GA-12"), "{text}");
    assert!(!text.to_lowercase().contains("gizai"), "{text}");
}

#[test]
fn an_older_gizai_link_shows_as_its_hersir_address_for_every_kind() {
    for kind in ["task", "project", "client", "agent", "person", "doc"] {
        let text = shown(&format!("Open [the item](gizai:{kind}/K-1) now."));
        assert!(text.contains("the item"), "{kind}: {text}");
        assert!(text.contains(&format!("hersir:{kind}/K-1")), "{kind}: {text}");
        assert!(!text.to_lowercase().contains("gizai"), "{kind}: {text}");
    }
}

#[test]
fn other_links_keep_their_address_as_written() {
    // a gizai: that names no item kind, a web address with gizai in it, and a hersir: one that names no item kind
    for (md, address) in [("[x](gizai:board/1)", "gizai:board/1"), ("[site](https://gizai.example/a)", "https://gizai.example/a"),
                          ("[y](hersir:board/2)", "hersir:board/2"), ("[z](gizai:taskx/3)", "gizai:taskx/3")] {
        let text = shown(md);
        assert!(text.contains(address), "{md}: {text}");
    }
}
