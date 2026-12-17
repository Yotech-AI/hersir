//! Prepares a copy of the demo data for the UI test of a batch on the board (HT-112): the project Shop (SHOP), linked to
//! https://github.com/demo/shop, with the batch Checkout of SHOP-1 "Cart page", SHOP-2 "Pay with iDEAL" and SHOP-3 "Order
//! mail in Dutch and English", in that order, and two cards in no batch, SHOP-4 "Footer links" and SHOP-5 "Product photos".
//! All five are in Review, in the board's order SHOP-5, SHOP-3, SHOP-4, SHOP-1, SHOP-2, so the batch's cards are apart there
//! and out of its order. Each batch card has its branch and its pull request into the feature branch; SHOP-1's is merged
//! (the PR check's `pulls::merged`), so the batch reads "1 of 3 merged into the feature branch". Agents are paused and
//! Claude Code points at the fake.
//! gh is a fake this writes into the data folder (`fake-gh`, saved as gh's path): `gh pr list --head <branch>` answers
//! SHOP-2's and SHOP-3's pull requests merged into the feature branch, as GitHub would once a person merged them there;
//! anything else fails, so the PR check's own round (one `gh pr list` of the whole repository) changes nothing, and only
//! the self-test's check of one card (check_pull_request) merges it. Shop's repository is an empty folder there (`shop`).
//! Prints Shop's id.
//! usage: cargo run -p gizai-core --example prep_batch -- <data dir> <fake claude>
use gizai_core::{batches, db::Db, model::*, projects, pulls, seed::ensure_seed, settings, tasks, team};

/// What `gh pr list --repo demo/shop --head <branch> --state all …` answers for SHOP-2 (#12) and SHOP-3 (#13): merged.
const FAKE_GH: &str = r#"#!/bin/sh
# HT-112's fake gh for scripts/ui-test.sh: SHOP-2's and SHOP-3's pull requests into the batch's feature branch, merged.
case "$*" in
  "pr list --repo demo/shop --head hersir/shop-2-ideal "*)
    echo '[{"number":12,"url":"https://github.com/demo/shop/pull/12","state":"MERGED","isDraft":false,"headRefName":"hersir/shop-2-ideal","headRefOid":"2222222222222222222222222222222222222222"}]'; exit 0;;
  "pr list --repo demo/shop --head hersir/shop-3-order-mail "*)
    echo '[{"number":13,"url":"https://github.com/demo/shop/pull/13","state":"MERGED","isDraft":false,"headRefName":"hersir/shop-3-order-mail","headRefOid":"3333333333333333333333333333333333333333"}]'; exit 0;;
esac
echo "fake gh: no answer for $*" >&2
exit 1
"#;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    // the paths saved below (gh's, Shop's repository) are absolute: Hersir runs gh in the repository's folder
    let dir = &std::env::current_dir().unwrap().join(&a[1]);
    let fake = &a[2];
    let db = Db::open(&dir.join("gizai.db")).unwrap();
    let s = ensure_seed(&db, "Jeffrey").unwrap();
    let you = s.you_id.clone();
    settings::set(&db, "claude_bin", fake).unwrap();
    settings::set(&db, "agents_paused", &true).unwrap();
    settings::set(&db, "watch_boards", &false).unwrap();
    let gh = dir.join("fake-gh");
    std::fs::write(&gh, FAKE_GH).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    settings::set(&db, "gh_bin", &gh.display().to_string()).unwrap();

    let repo = dir.join("shop");
    std::fs::create_dir_all(&repo).unwrap();
    let shop = projects::create(&db, &you, ProjectInput { name: "Shop".into(), key: "SHOP".into(), color: Some("#5b8def".into()),
        repo_path: Some(repo.display().to_string()), repo_url: Some("https://github.com/demo/shop".into()),
        default_branch: Some("main".into()), ..Default::default() }).unwrap();
    let cols = team::get(&db, &s.team_id).unwrap().states;
    let col = |n: &str| cols.iter().find(|x| x.name == n).unwrap().id.clone();

    // SHOP-1 to SHOP-5, in To do: a batch takes only cards that aren't built yet
    let titles = ["Cart page", "Pay with iDEAL", "Order mail in Dutch and English", "Footer links", "Product photos"];
    let ids: Vec<String> = titles.iter().map(|t| {
        tasks::create(&db, &you, TaskInput { project_id: shop.clone(), title: (*t).into(), state_id: Some(col("To do")), ..Default::default() }).unwrap()
    }).collect();
    let plan = batches::plan(&db, &shop, "Checkout", &ids[..3]).unwrap();
    batches::create(&db, &you, &plan).unwrap();

    // built and in Review, each at the end of the lane in this order: SHOP-5, SHOP-3, SHOP-4, SHOP-1, SHOP-2
    for i in [4, 2, 3, 0, 1] {
        tasks::move_to(&db, &you, &ids[i], &col("Review"), "").unwrap();
    }
    for (i, (branch, number)) in [("hersir/shop-1-cart", 11), ("hersir/shop-2-ideal", 12), ("hersir/shop-3-order-mail", 13)].into_iter().enumerate() {
        db.write(None, |w| {
            w.conn().execute("UPDATE tasks SET pr_url=?2, pr_state='open', branch=?3 WHERE id=?1",
                             rusqlite::params![ids[i], format!("https://github.com/demo/shop/pull/{number}"), branch])?;
            Ok(())
        }).unwrap();
    }
    // SHOP-1 is merged into the feature branch: it stays in Review and moves on with the batch
    pulls::merged(&db, &you, &ids[0], "https://github.com/demo/shop/pull/11").unwrap();
    println!("{shop}");
}
