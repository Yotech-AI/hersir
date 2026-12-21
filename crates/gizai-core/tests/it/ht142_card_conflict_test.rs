// HT-142 QA: a shared card's description conflict on the core's side (`cloud_share::card_conflict`, research 3.3). When
// Hersir Cloud refuses a change of a card's description or acceptance criteria with `409 version` (someone changed it
// while you wrote), the card page shows both versions with Keep theirs and Use mine: `card_conflict` gives the refused
// change's id, which field, your text and Hersir Cloud's sentence. Nothing for a card without such a refusal: a change
// that is still waiting, sent, refused for another reason, a title-only change, another card's, or one dropped.
use gizai_core::cloud_share::{self, CardConflict, OpenWorkspace, Refusal};
use gizai_core::db::Db;
use gizai_core::model::*;
use gizai_core::sharing::SharingSchema;
use gizai_core::{projects, seed, tasks};

const WS: &str = "ws-yotech";
const SENTENCE: &str = "Ana Ruiz changed this while you wrote. Yours is kept.";

struct S {
    db: Db,
    you: String,
    kade: String,
}

fn setup() -> S {
    let db = Db::open_in_memory().unwrap();
    let s = seed::ensure_seed(&db, "Jeffrey").unwrap();
    let kade = projects::create(&db, &s.you_id, ProjectInput { name: "Kade portal".into(), key: "KADE".into(), ..Default::default() }).unwrap();
    cloud_share::open_workspace(&db, &OpenWorkspace {
        id: WS.into(), name: "Yotech".into(), role: "member".into(), member_id: "m-you".into(), opened_at: 1, last_seq: 0,
        sharing_version: SharingSchema::load().unwrap().version as i64,
    }).unwrap();
    cloud_share::share_begin(&db, &kade, WS).unwrap();
    let st = S { db, you: s.you_id, kade };
    st.sent_all();
    st
}

impl S {
    fn card(&self, title: &str) -> String {
        let id = tasks::create(&self.db, &self.you, TaskInput { project_id: self.kade.clone(), title: title.into(), ..Default::default() }).unwrap();
        self.sent_all();
        id
    }
    fn sent_all(&self) {
        let ids: Vec<String> = cloud_share::waiting(&self.db, WS, 10_000).unwrap().into_iter().map(|c| c.id).collect();
        cloud_share::sent(&self.db, &ids, 1).unwrap();
    }
    fn edit(&self, card: &str, patch: TaskPatch) -> String {
        tasks::update(&self.db, &self.you, card, patch).unwrap();
        let w = cloud_share::waiting(&self.db, WS, 100).unwrap();
        w.into_iter().rfind(|c| c.tbl == "tasks" && c.row_id == card).expect("the edit waits to be sent").id
    }
    fn refuse(&self, change: &str, error: &str, message: &str) {
        cloud_share::refuse(&self.db, change, &Refusal { error: error.into(), message: message.into() }).unwrap();
    }
}

#[test]
fn a_description_refused_for_its_version_is_the_cards_conflict_with_your_text_and_the_sentence() {
    let s = setup();
    let card = s.card("Sign-in page");
    let change = s.edit(&card, TaskPatch { description_md: Some("Mine: the form first.".into()), ..Default::default() });
    // waiting: no conflict yet
    assert_eq!(cloud_share::card_conflict(&s.db, &card).unwrap(), None);
    s.refuse(&change, "version", SENTENCE);
    assert_eq!(cloud_share::card_conflict(&s.db, &card).unwrap(), Some(CardConflict {
        id: change.clone(), field: "descriptionMd".into(), mine: "Mine: the form first.".into(), message: SENTENCE.into(),
    }));
    // the window gets it in camelCase, as src/types.ts's CardConflict
    let json = serde_json::to_value(cloud_share::card_conflict(&s.db, &card).unwrap().unwrap()).unwrap();
    assert_eq!(json, serde_json::json!({ "id": change, "field": "descriptionMd", "mine": "Mine: the form first.", "message": SENTENCE }));
    // Keep theirs (Drop): no conflict any more
    cloud_share::drop_change(&s.db, &change).unwrap();
    assert_eq!(cloud_share::card_conflict(&s.db, &card).unwrap(), None);
}

#[test]
fn acceptance_criteria_refused_for_their_version_are_the_acceptance_field() {
    let s = setup();
    let card = s.card("Sign-in page");
    let change = s.edit(&card, TaskPatch { acceptance_md: Some("- [ ] Mine".into()), ..Default::default() });
    s.refuse(&change, "version", SENTENCE);
    let c = cloud_share::card_conflict(&s.db, &card).unwrap().expect("a conflict");
    assert_eq!((c.field.as_str(), c.mine.as_str()), ("acceptanceMd", "- [ ] Mine"));
}

#[test]
fn no_conflict_for_another_refusal_a_title_another_card_a_sent_change_or_try_again() {
    let s = setup();
    let card = s.card("Sign-in page");
    let other = s.card("Board");
    // a description refused for the role isn't a conflict
    let role = s.edit(&card, TaskPatch { description_md: Some("By a viewer".into()), ..Default::default() });
    s.refuse(&role, "role", "Your role in Yotech can't do this.");
    assert_eq!(cloud_share::card_conflict(&s.db, &card).unwrap(), None);
    cloud_share::drop_change(&s.db, &role).unwrap();
    // a title refused for its version: no long text, no conflict
    let title = s.edit(&card, TaskPatch { title: Some("Sign-in page, mine".into()), ..Default::default() });
    s.refuse(&title, "version", SENTENCE);
    assert_eq!(cloud_share::card_conflict(&s.db, &card).unwrap(), None);
    cloud_share::drop_change(&s.db, &title).unwrap();
    // another card's conflict isn't this card's
    let theirs = s.edit(&other, TaskPatch { description_md: Some("Other text".into()), ..Default::default() });
    s.refuse(&theirs, "version", SENTENCE);
    assert_eq!(cloud_share::card_conflict(&s.db, &card).unwrap(), None);
    assert_eq!(cloud_share::card_conflict(&s.db, &other).unwrap().map(|c| c.mine), Some("Other text".into()));
    // Try again: it waits again, so no conflict shows; once sent, none either
    cloud_share::retry(&s.db, &theirs).unwrap();
    assert_eq!(cloud_share::card_conflict(&s.db, &other).unwrap(), None);
    s.sent_all();
    assert_eq!(cloud_share::card_conflict(&s.db, &other).unwrap(), None);
}

#[test]
fn of_two_refused_texts_the_oldest_shows_first() {
    let s = setup();
    let card = s.card("Sign-in page");
    let first = s.edit(&card, TaskPatch { description_md: Some("First".into()), ..Default::default() });
    s.refuse(&first, "version", SENTENCE);
    let second = s.edit(&card, TaskPatch { acceptance_md: Some("Second".into()), ..Default::default() });
    s.refuse(&second, "version", "Ben Smit changed this while you wrote. Yours is kept.");
    assert_eq!(cloud_share::card_conflict(&s.db, &card).unwrap().map(|c| (c.id, c.mine)), Some((first.clone(), "First".into())));
    cloud_share::drop_change(&s.db, &first).unwrap();
    let next = cloud_share::card_conflict(&s.db, &card).unwrap().unwrap();
    assert_eq!((next.id, next.field.as_str(), next.message.as_str()), (second, "acceptanceMd", "Ben Smit changed this while you wrote. Yours is kept."));
}
