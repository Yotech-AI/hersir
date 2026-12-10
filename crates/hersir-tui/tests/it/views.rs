//! The view list: each view is one module under src/views/ and one name in `views![…]`, opened by name; nothing outside
//! src/views/ names a view's module, so adding one touches nothing else.
use crate::support::{NOW, no_color};
use hersir_tui::app::Data;
use hersir_tui::demo::DemoSource;
use hersir_tui::views::{self, Ctx, Route, VIEWS};
use std::path::Path;

fn src() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))
}

/// The modules in src/views/ (not mod.rs), by name.
fn modules() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(src().join("views")).unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs") && p.file_stem().unwrap() != "mod")
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn every_module_in_src_views_is_in_the_view_list_by_its_name() {
    let mut listed: Vec<String> = VIEWS.iter().map(|v| v.name.to_string()).collect();
    listed.sort();
    assert_eq!(listed, modules(), "each module under src/views/ is a view in VIEWS, named as its file");
    let mut dedup = listed.clone();
    dedup.dedup();
    assert_eq!(dedup, listed, "names are unique");

    // the list is the one line views![…] in views/mod.rs
    let module = std::fs::read_to_string(src().join("views/mod.rs")).unwrap();
    let line = module.lines().find(|l| l.starts_with("views![")).expect("the views![…] line");
    let mut in_line: Vec<String> = line.trim_start_matches("views![").trim_end_matches("];").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    in_line.sort();
    assert_eq!(in_line, modules());
}

#[test]
fn every_view_opens_by_its_name_and_draws() {
    let source = DemoSource::at(NOW);
    let mut data = Data::load(&source);
    data.now = NOW;
    let theme = no_color();
    let ctx = Ctx { source: &source, data: &data, theme: &theme, focused: true };
    for info in VIEWS {
        let route = if info.name == "card" {
            let id = data.tasks.iter().find(|t| t.identifier == "GFW-1").unwrap().id.clone();
            Route::item(info.name, id)
        } else {
            Route::to(info.name)
        };
        let mut view = views::open(&route, &ctx).unwrap_or_else(|| panic!("{} opens", info.name));
        assert_eq!(view.info().name, info.name);
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        term.draw(|f| view.draw(f, f.area(), &ctx)).unwrap();
    }
    assert!(views::open(&Route::to("no-such-view"), &ctx).is_none());
}

/// Outside src/views/ nothing names a view's module or type: the app, the layout and the program reach views through
/// the list (a pane that starts with a view names it in PANES, by name). A module of the crate's own with a view's name
/// (src/inbox.rs, the window's inbox.ts ported, beside the Inbox view: GA-410) may be named as `crate::inbox::`; comments
/// may name another crate's module (gizai-core's `chat::ChatThread`), and a longer name that ends in a view's is another
/// module (`gizai_core::screenshots::` is not the view `shots`: GA-411), and so is gizai-core's module of a view's name
/// (`gizai_core::chat::ITEM_LINK_SCHEMES` is not the view `chat`: GA-434).
#[test]
fn nothing_outside_src_views_names_a_views_module() {
    for entry in std::fs::read_dir(src()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let code: Vec<&str> = text.lines().map(|l| l.split("//").next().unwrap()).collect();
        for name in modules() {
            let own = src().join(format!("{name}.rs")).exists();
            for line in &code {
                let needle = format!("views::{name}");
                assert!(!names(line, &needle), "{} names {needle}: {line}", path.display());
                let bare = format!("{name}::");
                // `crate::inbox::` is the crate's own module when src/inbox.rs is there; any other `inbox::` may be the view's
                let rest = if own { line.replace(&format!("crate::{bare}"), "") } else { line.to_string() };
                // gizai-core's module of that name is another crate's
                let rest = rest.replace(&format!("gizai_core::{bare}"), "");
                assert!(!names(&rest, &bare), "{} names {bare}: {line}", path.display());
            }
        }
    }
    // the check still catches a view named outside src/views/
    assert!("use crate::views::inbox::Inbox;".contains("views::inbox"));
}

/// Whether `text` has `needle` as a whole name: not the end of a longer one (`shots::` in `gizai_core::screenshots::`
/// is another module).
fn names(text: &str, needle: &str) -> bool {
    text.match_indices(needle).any(|(i, _)| !text[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_'))
}

#[test]
fn a_name_is_whole() {
    assert!(names("use crate::views::shots::Shots;", "shots::"));
    assert!(names("shots::open()", "shots::"));
    assert!(!names("use gizai_core::screenshots::ScreenshotSet;", "shots::"));
    assert!(!names("my_shots::x", "shots::"));
}
