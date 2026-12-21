//! Review on GitHub or Bitbucket. Open pull request (a card in Review) pushes the card's branch and opens its pull
//! request: on GitHub over SSH with your keys, or over HTTPS with gh's login (Settings → GitHub → Push over), with your
//! GitHub CLI (gh); on Bitbucket over SSH with your keys, with Bitbucket's API and your login (Settings → Bitbucket).
//! When a QA run ends with qa_pass and the card is in Review, Hersir does the same itself, with QA's summary as the pull
//! request's description, or gives the branch's open pull request that description (`open_after_qa`, GA-368): agents
//! need no GitHub login. The end of every run pushes the card's branch to the same place, the same way (`push_to`,
//! `push_over_for`), and an agent's own push in a run goes the same way too (`run_git_config`).
//! The PR check follows the pull requests of cards in Review, and of any open card whose pull request isn't merged yet.
//! Every two minutes it asks git (one `ls-remote` per repository), and GitHub or Bitbucket only when something moved
//! there, and at least every ten minutes: then one light gh call per GitHub repository (`check_all`). When a run moves a
//! card to Review, and when you open such a card, it asks GitHub or Bitbucket at once (`check`). Every gh call shares
//! GitHub's API limit (5,000 points an hour) with each agent's gh; one light call costs a point. A merge moves its card
//! to Deploy (Done for a team without a Deploy column), where nothing starts by itself, and removes its worktree; first
//! it saves the card's range for its Changes (`changes::save_at_merge`). Usable without a Tauri app (tests): the UI
//! hears about changes through `AppState::notify`.
//! HT-86: the same calls say whether a pull request conflicts with its base (gh's `mergeable` and `mergeStateStatus`; on
//! Bitbucket the diffstat of a card in Review). A card in Review whose open pull request conflicts goes on hold
//! `merge_conflict`, as after a refused merge, so its project's Coordinator sends it back to QA; that hold comes off once the
//! pull request can merge again (`conflict_hold`).
//! HT-110: for a card in Review with an open pull request on GitHub that its Coordinator may merge (QA passed it, its project lets
//! it merge: `board::may_merge_cards`), it follows how the pull request's checks stand (`follow_ci`, one `gh pr view`): every round
//! while they run, else when it asks GitHub about the repository anyway. The board check doesn't offer such a card to
//! its Coordinator while they run (`ci_states`); when they end (passed, failed or cancelled), the card's activity says so
//! (`pulls::note_checks`), which wakes its Coordinator once.
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gizai_agents::bitbucket::{self, Login};
use gizai_agents::connection::PushOver;
use gizai_agents::github::{self, CheckState, PullDetails, PullRequest};
use gizai_agents::{AgentError, worktree};
use gizai_core::board::{Ci, CiEnd};
use gizai_core::model::Task;
use gizai_core::pulls::{self, PrCard};
use gizai_core::{settings, tasks};
use serde::Serialize;

use crate::AppState;
use crate::runs::Note;

/// How often the PR check runs: it asks git every round, and GitHub and Bitbucket when git shows something moved.
pub const CHECK_EVERY: Duration = Duration::from_secs(120);

/// How often the PR check asks GitHub or Bitbucket about a repository at least, when git shows nothing moved there:
/// closing, reopening or marking a pull request ready moves no ref.
pub const ASK_AT_LEAST_EVERY: Duration = Duration::from_secs(10 * 60);

/// A round this much short of `ASK_AT_LEAST_EVERY` counts as on time: the rounds' own timing shifts a little.
const ON_TIME: Duration = Duration::from_secs(30);

/// How long the PR check's `git ls-remote` of a repository may take.
const ASK_GIT_LIMIT: Duration = Duration::from_secs(30);

/// GitHub's refs of its pull requests' latest commits: a new one is a pull request opened.
const PULL_REFS: &str = "refs/pull/*/head";

/// The longest text a pull request description takes before the card it comes from: QA's summary and the card's text
/// together (GitHub's limit is 65,536 characters; Bitbucket takes more).
const MAX_BODY: usize = 60_000;

/// How long Hersir waits after QA's pass while Open pull request or the PR check has the card (GA-368): each of their
/// gh calls may take a minute.
const WAIT_FOR_BUSY: Duration = Duration::from_secs(180);

/// What reaches a card's pull requests: your GitHub CLI, or Bitbucket's API with your login.
#[derive(Clone)]
enum Via {
    GitHub(PathBuf),
    Bitbucket(Login),
}

impl Via {
    /// The pull requests from the card's branch, in any state, newest first.
    fn pulls_for_branch(&self, card: &PrCard) -> Result<Vec<PullRequest>, String> {
        match self {
            Via::GitHub(gh) => github::pulls_for_branch(gh, Path::new(&card.repo_path), &card.repo, &card.branch),
            Via::Bitbucket(login) => bitbucket::pulls_for_branch(login, &card.repo, &card.branch),
        }
    }

    /// Opens a pull request from the card's branch into the project's main branch; returns its link.
    fn create_pull(&self, card: &PrCard, title: &str, body: &str) -> Result<String, String> {
        match self {
            Via::GitHub(gh) => github::create_pull(gh, Path::new(&card.repo_path), &card.repo, &card.branch, &card.default_branch, title, body),
            Via::Bitbucket(login) => bitbucket::create_pull(login, &card.repo, &card.branch, &card.default_branch, title, body),
        }
    }

    /// Gives the card's open pull request `pr` the description `body` (GA-368): `gh pr edit`, or a PUT on Bitbucket's
    /// pull request. Its title stays.
    fn edit_body(&self, card: &PrCard, pr: &PullRequest, body: &str) -> Result<(), String> {
        match self {
            Via::GitHub(gh) => github::edit_body(gh, Path::new(&card.repo_path), &card.repo, pr.number, body),
            Via::Bitbucket(login) => bitbucket::edit_description(login, &card.repo, pr.number, body),
        }
    }

    /// Whether merged pull request `pr` has `tip`, the branch's latest commit: when it is its latest commit, or this
    /// repository has its latest commit and `tip` comes before it (git). Only when this repository doesn't have that
    /// commit does GitHub list its commits (one `gh pr view <n> --json commits`). A merged Bitbucket pull request comes
    /// with its commits (`bitbucket::pulls_for_branch`).
    fn has_tip(&self, card: &PrCard, pr: &PullRequest, tip: &str) -> Result<bool, String> {
        let Via::GitHub(gh) = self else { return Ok(pr.contains(tip)) };
        if pr.contains(tip) {
            return Ok(true);
        }
        let repo = Path::new(&card.repo_path);
        if let Some(has) = worktree::is_ancestor(repo, tip, &pr.head_ref_oid) {
            return Ok(has);
        }
        let commits = github::pull_commits(gh, repo, &card.repo, pr.number)
            .map_err(|e| format!("gh couldn't list the commits of pull request #{}: {e}", pr.number))?;
        Ok(PullRequest { commits, ..pr.clone() }.contains(tip))
    }
}

/// What reaches `card`'s pull requests: gh for a GitHub card, your Bitbucket login for a Bitbucket one.
async fn via(st: &AppState, card: &PrCard) -> Result<Via, String> {
    match card.provider.as_str() {
        "bitbucket" => bitbucket_login(st).await.map(Via::Bitbucket),
        _ => gh(st).await.map(Via::GitHub),
    }
}

/// Your Bitbucket login from the keychain, off the async threads (the keychain may ask its service).
async fn bitbucket_login(st: &AppState) -> Result<Login, String> {
    let st = st.clone();
    tokio::task::spawn_blocking(move || crate::bitbucket::login(&st)).await.map_err(|e| e.to_string())?
}

#[derive(Default)]
pub struct PullChecks {
    /// Cards whose pull request is being opened or checked right now: one at a time per card.
    busy: Mutex<HashSet<String>>,
    /// The last problem per card ("" for gh itself, a repository's key for its own), so the log says each one once.
    errors: Mutex<HashMap<String, String>>,
    /// Per repository (`by_repository`'s key): what the PR check last asked GitHub or Bitbucket about it with. Kept in
    /// memory only: after a restart the first round asks.
    asked: Mutex<HashMap<String, Asked>>,
    /// HT-29: what gh (HT-83: or Bitbucket) last said about a pull request for the chat's rows, by its link, and when
    /// (`summary`).
    summaries: Mutex<HashMap<String, (Instant, Option<Summary>)>>,
    /// HT-86: per card, the pull request and latest commit ("<url> <commit>") whose conflict put it on hold `merge_conflict`
    /// (or found it on that hold), so a round puts that hold on once: taken off while the card is still in Review (by you, or
    /// by its Coordinator just before it moves the card to Testing), it doesn't come back for the same commit. Forgotten once
    /// the pull request can merge or the card is out of Review; kept in memory only.
    conflicted: Mutex<HashMap<String, String>>,
    /// HT-110: per card in Review with an open pull request on GitHub (by task id), how its checks stood at the PR check's last
    /// look (`follow_ci`). Kept in memory only: after a restart the card is offered as before until the first look.
    ci: Mutex<HashMap<String, CiSeen>>,
}

/// HT-110: how the checks on a card's open pull request stood at a look of the PR check (`follow_ci`).
#[derive(Debug, Clone)]
struct CiSeen {
    url: String,
    number: u64,
    /// When the PR check looked.
    at: Instant,
    stand: Stand,
    /// How they ended as the card's activity last said it (or the first look saw it), on which commit: an end is noted once.
    /// None again while they run (a re-run ends anew), and after a merge that had to wait (`merge_waited`).
    noted: Option<(String, CiEnd)>,
}

/// HT-110: how a pull request's checks stand.
#[derive(Debug, Clone, PartialEq)]
enum Stand {
    /// One of them still runs (or waits for a runner), since the PR check first saw them run: after
    /// `board::SAFETY_CHECK_MS` its project gets a safety check (`board::long_ci`).
    Running(Instant),
    /// Since when it has had no check yet, or every check passed but GitHub doesn't count them yet (it is still working out
    /// whether the pull request can merge, or says UNSTABLE): its card waits for `SETTLE_AT_MOST` at the most, so a repository
    /// without CI is offered as before.
    Settling(Instant),
    /// They ended, on commit `head`.
    Ended { head: String, end: CiEnd },
}

/// HT-110: how long a pull request without checks, or whose passed checks GitHub doesn't count yet, keeps its card from being
/// offered (`Stand::Settling`).
const SETTLE_AT_MOST: Duration = Duration::from_secs(10 * 60);

/// HT-110: how long the PR check's last look at a pull request's checks counts (`ci_states`): it looks every round while they
/// run, else at least every `ASK_AT_LEAST_EVERY`. An older look (gh failing, say) counts as none, so the card is offered as before.
const CI_FRESH_FOR: Duration = Duration::from_secs(30 * 60);

/// What a round of the PR check asked GitHub or Bitbucket about a repository with.
struct Asked {
    /// The round's time.
    at: Instant,
    /// What git's ls-remote said just before; None when it couldn't say.
    refs: Option<Vec<(String, String)>>,
    /// The cards the call covered: (task id, branch).
    cards: BTreeSet<(String, String)>,
}

/// A card's pull request, as the UI shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullInfo {
    pub url: String,
    pub number: Option<u64>,
    /// open, draft, merged or closed
    pub state: String,
    /// Something worth knowing (uncommitted changes left out, what a merge did to the worktree), else None.
    pub note: Option<String>,
}

/// What one PR check did with a card.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    pub task_id: String,
    pub pull: Option<PullInfo>,
    /// The column a merge moved the card to.
    pub moved_to: Option<String>,
    /// Whether anything on the card changed.
    pub changed: bool,
}

/// Held while Gizai opens or checks a card's pull request.
struct Busy {
    checks: Arc<PullChecks>,
    task_id: String,
}

impl Busy {
    fn take(st: &AppState, task_id: &str) -> Option<Busy> {
        st.pulls.busy.lock().unwrap().insert(task_id.to_string())
            .then(|| Busy { checks: st.pulls.clone(), task_id: task_id.to_string() })
    }

    /// `take`, waiting up to `limit` while Open pull request or the PR check has the card.
    async fn wait(st: &AppState, task_id: &str, limit: Duration) -> Option<Busy> {
        let until = Instant::now() + limit;
        loop {
            if let Some(busy) = Busy::take(st, task_id) {
                return Some(busy);
            }
            if Instant::now() >= until {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.checks.busy.lock().unwrap().remove(&self.task_id);
    }
}

/// A problem in the background, logged once until it changes or goes away. Hersir's log gets it without what looks like a
/// secret, such as a login in a remote's address in git's or gh's words (GA-281).
fn log_once(st: &AppState, key: &str, msg: &str) {
    let mut errors = st.pulls.errors.lock().unwrap();
    if errors.get(key).map(String::as_str) == Some(msg) {
        return;
    }
    errors.insert(key.to_string(), msg.to_string());
    // the line is made after the lock is let go, so nothing in it can poison the lock
    drop(errors);
    eprintln!("hersir: {}", gizai_agents::redact::hidden(msg));
}

fn forget_error(st: &AppState, key: &str) {
    st.pulls.errors.lock().unwrap().remove(key);
}

/// The problems the PR check said in the log that still hold, sorted: each one is said once, until it changes or goes
/// away (`log_once`).
pub fn problems(st: &AppState) -> Vec<String> {
    let mut said: Vec<String> = st.pulls.errors.lock().unwrap().values().cloned().collect();
    said.sort();
    said
}

/// git's own words, without the "git:" prefix.
pub(crate) fn plain(e: AgentError) -> String {
    match e {
        AgentError::Git(m) => m,
        other => other.to_string(),
    }
}

/// Where a card's branch is pushed: through the repository's remote for the project's link `link` (your own name for it,
/// origin first), the same place a run fetches main from; else to the link itself. Open pull request and Gizai's push
/// after every run (`runs`) both push there.
pub(crate) fn push_to(repo: &Path, link: &str) -> String {
    crate::git::remote_for(repo, link).unwrap_or_else(|| link.to_string())
}

/// How a push to a project linked to `provider` ("github", "bitbucket" or "git") goes now: to GitHub over SSH with your
/// keys or over HTTPS with gh's login, as Settings → GitHub → Push over says (the same as Open pull request); to
/// Bitbucket over SSH with your keys; to another git URL as its address says (SSH's rules rewrite only GitHub's
/// addresses). Over HTTPS it needs gh, and finding gh can start a login shell: blocking.
pub(crate) fn push_over_for(st: &AppState, provider: &str) -> Result<PushOver, String> {
    match provider {
        "bitbucket" => Ok(PushOver::Bitbucket),
        "github" if crate::github::push_over_name(st) == "https" => gh_bin(st).map(|gh| crate::github::push_over(st, &gh)),
        _ => Ok(PushOver::Ssh),
    }
}

/// The git settings of a task run of `project` (GA-92), whose worktree is `wt`: the agent's own `git push` to the
/// project's repository goes the way Gizai's push after the run goes (`push_over_for`), and on Bitbucket its fetches
/// and pushes of a remote that still names the old SSH host (git@bitbucket.org) go to ssh.bitbucket.org (GA-315);
/// nothing else changes (`PushOver::run_config`), and your own rewrites decide for the addresses they touch. The
/// repository goes by the project's link and by each of its remotes that is the same repository. None without a GitHub
/// or Bitbucket link: a push to another git URL goes as its address says. Err: Push over HTTPS without gh. Finding gh
/// can start a login shell: blocking.
pub(crate) fn run_git_config(st: &AppState, project: &gizai_core::model::Project, wt: &Path) -> Result<Vec<(String, String)>, String> {
    let Some(link) = project.repo_url.as_deref().and_then(|u| gizai_core::repo_url::normalize(u).ok().flatten()) else { return Ok(vec![]) };
    let Some(full_name) = link.full_name() else { return Ok(vec![]) };
    let over = push_over_for(st, &link.provider)?;
    let remotes = worktree::remote_urls(wt).into_iter().map(|(_, url)| url).filter(|url| gizai_core::repo_url::same_repo(url, &link.url));
    let addresses: Vec<String> = std::iter::once(link.url.clone()).chain(remotes).collect();
    Ok(over.run_config(&full_name, &addresses, &worktree::own_rewrites(wt)))
}

/// Finds `gh` and saves what it finds: on Linux and macOS the way a login shell would, then in the usual install places;
/// on Windows on PATH (`gh.exe`), then where its installer puts it.
pub fn detect_gh(st: &AppState) -> Option<String> {
    let found = if cfg!(windows) {
        let program_files = std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
        gizai_agents::os::find_in("gh", &std::env::var_os("PATH").unwrap_or_default())
            .or_else(|| Some(program_files.join("GitHub CLI").join("gh.exe")).filter(|p| crate::runs::executable(p)))
            .map(|p| p.display().to_string())
    } else {
        let from_shell = std::process::Command::new("bash").args(["-lc", "command -v gh"]).output().ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|p| !p.is_empty() && crate::runs::executable(Path::new(p)));
        let home = gizai_core::clis::home();
        from_shell.or_else(|| {
            [".local/bin/gh", ".local/share/mise/shims/gh", "bin/gh"].iter().map(|rel| format!("{home}/{rel}"))
                .chain(["/usr/local/bin/gh", "/usr/bin/gh", "/home/linuxbrew/.linuxbrew/bin/gh", "/snap/bin/gh"].map(String::from))
                .chain(cfg!(target_os = "macos").then(|| "/opt/homebrew/bin/gh".to_string()))
                .find(|p| crate::runs::executable(Path::new(p)))
        })
    };
    if let Some(p) = &found {
        let _ = settings::set(&st.db, "gh_bin", p);
    }
    found
}

/// The saved GitHub CLI; found (and saved) only when none was ever saved. A saved one that has gone missing is
/// reported, never silently replaced by another.
pub(crate) fn gh_bin(st: &AppState) -> Result<PathBuf, String> {
    let bin = match settings::get::<String>(&st.db, "gh_bin").ok().flatten() {
        Some(saved) => Some(saved),
        None => detect_gh(st),
    };
    match bin {
        Some(b) => crate::runs::program_at(&b).ok_or_else(|| format!("The GitHub CLI isn't at {b} any more: fix its path in Settings")),
        None => Err("The GitHub CLI (gh) isn't installed: install it from cli.github.com and log in with gh auth login, or set its path in Settings".into()),
    }
}

/// `gh_bin` off the async threads: finding gh can start a login shell.
async fn gh(st: &AppState) -> Result<PathBuf, String> {
    let st = st.clone();
    tokio::task::spawn_blocking(move || gh_bin(&st)).await.map_err(|e| e.to_string())?
}

/// The card's pull request as Gizai last saw it.
fn known(card: &PrCard) -> Option<PullInfo> {
    card.pr_url.clone().map(|url| PullInfo {
        number: github::pull_number(&url), state: card.pr_state.clone().unwrap_or_else(|| "open".into()), url, note: None,
    })
}

fn is_live(st: &AppState, task_id: &str) -> bool {
    crate::runs::live(st).iter().any(|r| r.task_id == task_id)
}

/// Open pull request, for a card in Review: pushes the card's branch (through your remote for the project's link, else
/// to the link itself), to GitHub over SSH with your keys or over HTTPS with gh's login as Settings → GitHub says, to
/// Bitbucket over SSH with your keys; then opens a pull request into the project's main branch (with gh, or Bitbucket's
/// API and your login), titled and described after the card. A branch that already has an open pull request (an agent
/// opened one) keeps it, and the push adds any new commits to it. A failed push records nothing.
pub async fn open(st: &AppState, task_id: &str) -> Result<PullInfo, String> {
    let card = pulls::card(&st.db, task_id).map_err(|e| e.to_string())?;
    if card.category != "review" {
        return Err(format!("{} isn't in Review: a pull request is opened from Review", card.identifier));
    }
    if is_live(st, task_id) {
        return Err(format!("An agent is working on {}: open the pull request when its run has ended", card.identifier));
    }
    let via = via(st, &card).await?;
    let task = tasks::get(&st.db, task_id).map_err(|e| e.to_string())?;
    let _busy = Busy::take(st, task_id).ok_or_else(|| format!("Hersir is already busy with {}'s pull request", card.identifier))?;
    let (title, body) = (format!("{}: {}", task.identifier, task.title), body(None, &task));
    let over = push_over_of(st, &via);
    let c = card.clone();
    let (info, opened) = tokio::task::spawn_blocking(move || open_blocking(&via, &c, &title, &body, &over, false)).await.map_err(|e| e.to_string())??;
    let created = opened == Opened::New;
    // one an agent opened earlier is noted as seen by Gizai, not as opened by you
    pulls::record(&st.db, created.then_some(st.you_id.as_str()), task_id, &info.url, &info.state, created).map_err(|e| e.to_string())?;
    (st.notify)(Note::RowsChanged("tasks"));
    Ok(info)
}

/// How a push to the card's pull requests' host goes: to GitHub as Settings → GitHub → Push over says, to Bitbucket over
/// SSH with your keys.
fn push_over_of(st: &AppState, via: &Via) -> PushOver {
    match via {
        Via::GitHub(gh) => crate::github::push_over(st, gh),
        Via::Bitbucket(_) => PushOver::Bitbucket,
    }
}

/// What `open_blocking` did with the branch's pull request.
#[derive(Debug, Clone, PartialEq)]
enum Opened {
    /// Opened a new one.
    New,
    /// Kept the open one as it was.
    Kept,
    /// Gave the open one the new description (after QA's pass, GA-368).
    Described,
    /// Kept the open one, but couldn't give it the new description: why.
    NotDescribed(String),
}

/// Pushes, then opens a pull request or keeps the open one the branch has; returns it, and what it did. With `describe`
/// (after QA's pass, GA-368) the open one gets `body` as its description; else it stays as it is.
fn open_blocking(via: &Via, card: &PrCard, title: &str, body: &str, over: &PushOver, describe: bool) -> Result<(PullInfo, Opened), String> {
    let repo = Path::new(&card.repo_path);
    if worktree::rev_parse(repo, &format!("refs/heads/{}", card.branch)).is_err() {
        return Err(format!("{}'s branch {} isn't in {} any more", card.identifier, card.branch, card.repo_path));
    }
    worktree::push_branch_over(repo, &push_to(repo, &card.repo_url), &card.branch, over).map_err(plain)?;
    let open = via.pulls_for_branch(card)?.into_iter().find(|p| p.state == "OPEN");
    let (url, state, opened) = match open {
        Some(p) => {
            let opened = if !describe {
                Opened::Kept
            } else {
                match via.edit_body(card, &p, body) {
                    Ok(()) => Opened::Described,
                    Err(why) => Opened::NotDescribed(why),
                }
            };
            (p.url.clone(), p.state().to_string(), opened)
        }
        None => (via.create_pull(card, title, body)?, "open".to_string(), Opened::New),
    };
    let left_out = worktree::safe_worktree_of(repo, &card.branch).ok().flatten()
        .and_then(|wt| worktree::uncommitted(&wt).ok())
        .filter(|n| *n > 0);
    let note = left_out.map(|n| format!("Its worktree has {n} uncommitted {}, which the pull request doesn't have",
                                        if n == 1 { "change" } else { "changes" }));
    Ok((PullInfo { number: github::pull_number(&url), url, state, note }, opened))
}

/// GA-368: a QA run ended with qa_pass and moved the card to Review, so Hersir opens its pull request itself, the way Open
/// pull request does (`open`), and agents need no GitHub login: it pushes the card's branch and opens a pull request into
/// the project's main branch, titled "<card id>: <card title>", with QA's `summary` first in its description and then the
/// card's description and acceptance criteria (`body`). When the branch has an open pull request already (after a second
/// QA round, or one an agent opened), that one gets the new description instead (its title stays), and no second one is
/// opened. The card's activity says what Hersir did, as Hersir, and the PR check follows the pull request from then on.
/// A card whose project has no GitHub or Bitbucket link (another host, or none) or no local repository, or that has no
/// branch, gets none, as before. When it can't (gh missing or not logged in, no Bitbucket login, a refused push), the card
/// stays in Review and its activity says why in one plain sentence; Open pull request works as before, and the PR check
/// asks at once, as after any run that ends in Review (`check_soon`), so one an agent opened still shows. It waits while
/// Open pull request or the PR check has the card (`WAIT_FOR_BUSY`), and does nothing once the card has left Review or an
/// agent works on it. Call it once the run has ended. Returns the pull request Hersir opened or described.
pub async fn open_after_qa(st: &AppState, task_id: &str, summary: &str) -> Option<PullInfo> {
    let card = pulls::card(&st.db, task_id).ok()?;
    if card.category != "review" || is_live(st, task_id) {
        return None;
    }
    let via = match via(st, &card).await {
        Ok(via) => via,
        Err(why) => {
            not_opened(st, &card, &why);
            return None;
        }
    };
    let done = {
        let Some(_busy) = Busy::wait(st, task_id, WAIT_FOR_BUSY).await else {
            not_opened(st, &card, &format!("Open pull request or the pull request check was busy with it for {} minutes",
                                           WAIT_FOR_BUSY.as_secs() / 60));
            return None;
        };
        // the card as it is now: it may have moved on, or an agent started on it, while Hersir waited
        let card = pulls::card(&st.db, task_id).ok().filter(|c| c.category == "review" && !is_live(st, task_id))?;
        let task = tasks::get(&st.db, task_id).ok()?;
        let (title, body) = (format!("{}: {}", task.identifier, task.title), body(Some(summary), &task));
        let over = push_over_of(st, &via);
        let done = tokio::task::spawn_blocking(move || open_blocking(&via, &card, &title, &body, &over, true)).await
            .map_err(|e| e.to_string()).and_then(|r| r);
        // as Hersir, not as you: one it opened now, or the open one it saw
        if let Ok((info, opened)) = &done
            && let Err(e) = pulls::record(&st.db, None, task_id, &info.url, &info.state, *opened == Opened::New)
        {
            eprintln!("hersir: recording the pull request of {} failed: {e}", task.identifier);
        }
        done
    };
    match done {
        Ok((info, opened)) => {
            forget_error(st, task_id);
            let host = gizai_core::repo_url::provider_name(&card.provider).unwrap_or("GitHub");
            let pr = info.number.map_or_else(|| "its pull request".to_string(), |n| format!("pull request #{n}"));
            let said = match opened {
                Opened::Described => Some(format!("updated the description of {pr} on {host} with QA's new summary")),
                Opened::NotDescribed(why) => {
                    let why = one_line(&why);
                    log_once(st, task_id, &format!("updating the description of {}'s pull request failed: {why}", card.identifier));
                    Some(format!("couldn't update the description of {pr} on {host} with QA's new summary: {why}"))
                }
                Opened::New | Opened::Kept => None,
            };
            if let Some(said) = said
                && let Err(e) = pulls::note_cleanup(&st.db, task_id, &said)
            {
                eprintln!("hersir: noting on {} what Hersir did with its pull request failed: {e}", card.identifier);
            }
            (st.notify)(Note::RowsChanged("tasks"));
            // HT-110: how its checks stand, at once, so its Coordinator isn't woken to merge while they run
            if gizai_core::board::may_merge_cards(&st.db).is_ok_and(|cards| cards.contains(task_id)) {
                check_soon(st, task_id);
            }
            Some(info)
        }
        Err(why) => {
            not_opened(st, &card, &why);
            // one an agent opened shows on the card at once all the same
            check_soon(st, task_id);
            None
        }
    }
}

/// Hersir couldn't open the card's pull request after QA's pass (GA-368): the card's activity says why, as Hersir, in one
/// plain sentence, and so does Hersir's log, once.
fn not_opened(st: &AppState, card: &PrCard, why: &str) {
    let why = one_line(why);
    let stop = if why.ends_with('.') { "" } else { "." };
    let said = format!("couldn't open its pull request after QA passed: {why}{stop} Open pull request tries again.");
    if let Err(e) = pulls::note_cleanup(&st.db, &card.task_id, &said) {
        eprintln!("hersir: noting on {} why Hersir couldn't open its pull request failed: {e}", card.identifier);
    }
    log_once(st, &card.task_id, &format!("opening the pull request of {} after QA passed failed: {why}", card.identifier));
    (st.notify)(Note::RowsChanged("tasks"));
}

/// `why` on one line, without what looks like a secret (a login in a remote's address in git's or gh's words, GA-281).
fn one_line(why: &str) -> String {
    gizai_agents::redact::hidden(why).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The pull request's description: `summary` first (QA's, after its pass: GA-368), then the card's description and
/// acceptance criteria, cut together to `MAX_BODY`, and the card it comes from.
fn body(summary: Option<&str>, t: &Task) -> String {
    let mut b = String::new();
    if let Some(s) = summary.map(str::trim).filter(|s| !s.is_empty()) {
        b.push_str(s);
        b.push_str("\n\n");
    }
    let description = t.description_md.trim();
    if !description.is_empty() {
        b.push_str(description);
        b.push_str("\n\n");
    }
    if let Some(a) = t.acceptance_md.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
        b.push_str("## Acceptance criteria\n\n");
        b.push_str(a);
        b.push_str("\n\n");
    }
    if b.chars().count() > MAX_BODY {
        b = b.chars().take(MAX_BODY).collect::<String>() + "…\n\n";
    }
    b.push_str(&format!("From Hersir card {}.", t.identifier));
    b
}

/// Check now (the page of a card the PR check follows): asks GitHub or Bitbucket about the card's pull request at once
/// (on GitHub one light call for its branch), without waiting for git, so one an agent opened shows straight away and a
/// merge moves the card. Returns the card's pull request, if it has one.
pub async fn check(st: &AppState, task_id: &str) -> Result<Option<PullInfo>, String> {
    let card = pulls::card(&st.db, task_id).map_err(|e| e.to_string())?;
    if !card.followed() || is_live(st, task_id) {
        return Ok(known(&card));
    }
    let via = via(st, &card).await?;
    let Some(_busy) = Busy::take(st, task_id) else { return Ok(known(&card)) };
    let (st2, c) = (st.clone(), card.clone());
    let checked = tokio::task::spawn_blocking(move || {
        let prs = via.pulls_for_branch(&c)?;
        check_blocking(&st2, &via, &c, &prs, Instant::now())
    }).await.map_err(|e| e.to_string())??;
    forget_error(st, task_id);
    if checked.changed {
        (st.notify)(Note::RowsChanged("tasks"));
    }
    // A merge moved the card on, as in a round of the check: on an Auto column its agents pick it up, and a card that
    // builds on it (GA-228) may start now.
    if checked.moved_to.is_some() {
        let st2 = st.clone();
        tokio::spawn(async move { crate::runs::pull(&st2).await; });
    }
    Ok(checked.pull)
}

/// Checks the card's pull request in the background (a run just moved the card to Review). Nothing for a card
/// without a GitHub or Bitbucket link, or without a branch.
pub fn check_soon(st: &AppState, task_id: &str) {
    if pulls::card(&st.db, task_id).is_err() {
        return;
    }
    let (st, id) = (st.clone(), task_id.to_string());
    tokio::spawn(async move {
        if let Err(e) = check(&st, &id).await {
            log_once(&st, &id, &format!("checking a pull request failed: {e}"));
        }
    });
}

/// One round of the PR check, now (see `check_all_at`).
pub async fn check_all(st: &AppState) -> Vec<Checked> {
    check_all_at(st, Instant::now()).await
}

/// One round of the PR check as at `now` (a test's round ten minutes on): every card it follows (`PrCard::followed`)
/// that no agent is working on, a repository at a time. git first: one `git ls-remote` of the repository, for its main
/// branch, each card's branch and GitHub's pull request refs, asked the way Gizai's push after a run goes. GitHub or
/// Bitbucket is asked only when that answer differs from the one at the repository's last call (a merge moved main, an
/// agent pushed, a pull request was opened), a card is followed there that the last call didn't cover, the last call is
/// `ASK_AT_LEAST_EVERY` old, or git couldn't answer (the log says why, once). Then GitHub gets one light call for the
/// repository's newest pull requests (`github::pulls_of_repo`), and a card its own only when the pull request it follows
/// isn't among them; Bitbucket gets each card's own call, as before. What a round asked with is kept in memory, so after
/// a restart the first round asks. Without such cards it never starts gh or asks Bitbucket. gh is found only for GitHub
/// cards and the Bitbucket login read only for Bitbucket ones, once a round; without it, that side's cards wait for the
/// next round (the log says why, once).
pub async fn check_all_at(st: &AppState, now: Instant) -> Vec<Checked> {
    let all = pulls::to_check(&st.db).unwrap_or_default();
    // HT-110: a card that left Review, or that its Coordinator may no longer merge, has no checks to follow any more
    let merge = gizai_core::board::may_merge_cards(&st.db).unwrap_or_default();
    st.pulls.ci.lock().unwrap().retain(|id, _| merge.contains(id) && all.iter().any(|c| c.task_id == *id && c.category == "review"));
    let cards: Vec<PrCard> = all.into_iter().filter(|c| !is_live(st, &c.task_id)).collect();
    if cards.is_empty() {
        return vec![];
    }
    // per provider: what reaches its pull requests this round (None: nothing does)
    let mut reach: HashMap<String, Option<Via>> = HashMap::new();
    let mut out = vec![];
    for (key, cards) in by_repository(cards) {
        let (provider, repo) = (cards[0].provider.clone(), cards[0].repo.clone());
        let via = match reach.get(&provider) {
            Some(via) => via.clone(),
            None => {
                let via = match provider.as_str() {
                    "bitbucket" => match bitbucket_login(st).await {
                        Ok(login) => { forget_error(st, "bitbucket"); Some(Via::Bitbucket(login)) }
                        Err(e) => { log_once(st, "bitbucket", &format!("the pull request check can't follow Bitbucket's pull requests: {e}")); None }
                    },
                    _ => match gh(st).await {
                        Ok(g) => { forget_error(st, ""); Some(Via::GitHub(g)) }
                        Err(e) => { log_once(st, "", &format!("the pull request check can't run: {e}")); None }
                    },
                };
                reach.insert(provider.clone(), via.clone());
                via
            }
        };
        let Some(via) = via else { continue };
        // git first
        let refs = ask_git(st, &cards).await;
        let git_key = format!("git {key}");
        match &refs {
            Ok(_) => forget_error(st, &git_key),
            Err(e) => {
                let host = gizai_core::repo_url::provider_name(&provider).unwrap_or("GitHub");
                log_once(st, &git_key, &format!("the pull request check can't ask git about {repo}, so it asks {host} every round: {e}"));
            }
        }
        let followed: BTreeSet<(String, String)> = cards.iter().map(|c| (c.task_id.clone(), c.branch.clone())).collect();
        if !due(st.pulls.asked.lock().unwrap().get(&key), &refs, &followed, now) {
            // HT-110: a CI run ending moves no ref: the checks that still run get their look all the same
            if let Via::GitHub(gh) = &via {
                follow_running(st, gh, &cards, now).await;
            }
            continue;
        }
        // GitHub: the repository's newest pull requests, in one light call
        let listed = match &via {
            Via::GitHub(gh) => {
                let (gh, dir, r) = (gh.clone(), PathBuf::from(&cards[0].repo_path), repo.clone());
                match tokio::task::spawn_blocking(move || github::pulls_of_repo(&gh, &dir, &r)).await.map_err(|e| e.to_string()).and_then(|l| l) {
                    Ok(list) => {
                        forget_error(st, &key);
                        Some(list)
                    }
                    Err(e) => {
                        log_once(st, &key, &format!("checking the pull requests of {repo} failed: {e}"));
                        continue;
                    }
                }
            }
            Via::Bitbucket(_) => None,
        };
        // the cards this call covers: those checked without a problem (one Open pull request or Check now holds is asked
        // about again next round)
        let mut covered = BTreeSet::new();
        for card in cards {
            let id = (card.task_id.clone(), card.branch.clone());
            let Some(_busy) = Busy::take(st, &card.task_id) else { continue };
            // its pull requests are those from its branch in the list, unless the one it follows is older than the list
            let (prs, own_call) = match &listed {
                Some(list) => (list.iter().filter(|p| p.head_ref_name == card.branch).cloned().collect(),
                               card.pr_url.as_deref().is_some_and(|u| !list.iter().any(|p| p.url == u))),
                None => (vec![], true),
            };
            let (st2, c, via) = (st.clone(), card.clone(), via.clone());
            let checked = tokio::task::spawn_blocking(move || {
                let prs = if own_call { via.pulls_for_branch(&c)? } else { prs };
                check_blocking(&st2, &via, &c, &prs, now)
            }).await.map_err(|e| e.to_string()).and_then(|c| c);
            match checked {
                Ok(checked) => {
                    covered.insert(id);
                    forget_error(st, &card.task_id);
                    if checked.changed {
                        (st.notify)(Note::RowsChanged("tasks"));
                    }
                    // A merge moved the card on: on an Auto column its agents pick it up (on a Manual one nothing starts),
                    // and a card that builds on it may start now (GA-228).
                    if checked.moved_to.is_some() {
                        let st2 = st.clone();
                        tokio::spawn(async move { crate::runs::pull(&st2).await; });
                    }
                    out.push(checked);
                }
                Err(e) => log_once(st, &card.task_id, &format!("checking the pull request of {} failed: {e}", card.identifier)),
            }
        }
        st.pulls.asked.lock().unwrap().insert(key, Asked { at: now, refs: refs.ok(), cards: covered });
    }
    out
}

/// The cards by repository, in the order they come: (key, cards), the key being the provider and "owner/name".
fn by_repository(cards: Vec<PrCard>) -> Vec<(String, Vec<PrCard>)> {
    let mut groups: Vec<(String, Vec<PrCard>)> = vec![];
    for card in cards {
        let key = format!("{}:{}", card.provider, card.repo.to_lowercase());
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, group)) => group.push(card),
            None => groups.push((key, vec![card])),
        }
    }
    groups
}

/// What git's `ls-remote` says of the repository of `cards` (they share it): its main branch, each card's branch and on
/// GitHub its pull request refs, as (ref, commit id) pairs. It asks the way Gizai's push after a run goes (`push_to`,
/// `push_over_for`), so a private repository answers too, and it never asks for anything.
async fn ask_git(st: &AppState, cards: &[PrCard]) -> Result<Vec<(String, String)>, String> {
    let (repo, link, provider) = (PathBuf::from(&cards[0].repo_path), cards[0].repo_url.clone(), cards[0].provider.clone());
    let mut refs: Vec<String> = cards.iter().flat_map(|c| [&c.default_branch, &c.branch]).map(|b| format!("refs/heads/{b}")).collect();
    // Bitbucket Cloud has no refs for its pull requests
    if provider == "github" {
        refs.push(PULL_REFS.to_string());
    }
    refs.sort();
    refs.dedup();
    let st = st.clone();
    tokio::task::spawn_blocking(move || {
        let over = push_over_for(&st, &provider)?;
        worktree::ls_remote(&repo, &push_to(&repo, &link), &refs, &over, ASK_GIT_LIMIT).map_err(plain)
    }).await.map_err(|e| e.to_string())?
}

/// Whether a round asks GitHub or Bitbucket about a repository, with git's answer `refs` and the cards it follows there
/// (`followed`): when it wasn't asked since Gizai started, git couldn't answer, git's answer differs from the one at its
/// last call, a card is followed that the last call didn't cover, or that call is `ASK_AT_LEAST_EVERY` old.
fn due(last: Option<&Asked>, refs: &Result<Vec<(String, String)>, String>, followed: &BTreeSet<(String, String)>, now: Instant) -> bool {
    let (Some(last), Ok(refs)) = (last, refs) else { return true };
    last.refs.as_ref() != Some(refs) || !followed.is_subset(&last.cards)
        || now.saturating_duration_since(last.at) + ON_TIME >= ASK_AT_LEAST_EVERY
}

/// Brings the card up to date with its pull requests `prs` (newest first, as GitHub or Bitbucket has them now) and the
/// one to show: an open one first, else the one Gizai follows, else the newest. A merge moves a Review card to Review's
/// next column (`pulls::merged`) and cleans up, once: when Gizai followed that pull request, or when it has the
/// branch's latest commit (so a card reopened after an earlier merge stays where it is). Whether it has that commit is
/// asked once (`Via::has_tip`), for the move, the card's Changes and the clean-up. HT-86: otherwise its hold follows
/// whether that pull request conflicts with its base (`conflict_hold`).
fn check_blocking(st: &AppState, via: &Via, card: &PrCard, prs: &[PullRequest], now: Instant) -> Result<Checked, String> {
    let repo = Path::new(&card.repo_path);
    let followed = card.pr_url.as_deref().and_then(|u| prs.iter().find(|p| p.url == u));
    let mut out = Checked { task_id: card.task_id.clone(), pull: known(card), moved_to: None, changed: false };
    let Some(pr) = prs.iter().find(|p| p.state == "OPEN").or(followed).or(prs.first()) else { return Ok(out) };
    let state = pr.state();
    let mut info = PullInfo { url: pr.url.clone(), number: Some(pr.number), state: state.to_string(), note: None };
    let seen = card.pr_url.as_deref() == Some(pr.url.as_str());
    if state == "merged" && !(seen && card.pr_state.as_deref() == Some("merged")) {
        let tip = worktree::rev_parse(repo, &format!("refs/heads/{}", card.branch)).ok();
        let tip_in = match tip.as_deref() {
            Some(t) => via.has_tip(card, pr, t)?,
            None => false,
        };
        if seen || tip_in {
            out.moved_to = pulls::merged(&st.db, &st.you_id, &card.task_id, &pr.url).map_err(|e| e.to_string())?;
            // HT-111: a batch's card merged into the batch's feature branch, not main: no line in the chat, and the batch's QA
            // card once every card is in (also after a person merged it on GitHub)
            if card.batch.is_none() {
                merged_line(st, card, pr);
            } else {
                crate::batches::qa_card_after(st, &card.task_id);
            }
            // the card's range, so its Changes still show the whole card once its worktree and branch are gone (GA-106)
            crate::changes::save_at_merge(st, card, pr, tip.as_deref().filter(|_| tip_in));
            let sentence = clean_up(st, card, tip.as_deref(), tip_in);
            if !sentence.is_empty() {
                let _ = pulls::note_cleanup(&st.db, &card.task_id, &sentence);
                info.note = Some(sentence);
            }
            out.changed = true;
            out.pull = Some(info);
            st.pulls.ci.lock().unwrap().remove(&card.task_id);
            return Ok(out);
        }
    }
    out.changed = pulls::record(&st.db, None, &card.task_id, &pr.url, state, false).map_err(|e| e.to_string())?;
    // HT-116: closed without a merge (and no other one open): its worktree goes, its branch stays, once when it closes
    if state == "closed" && card.pr_state.as_deref() != Some("closed") && crate::worktrees::after_close(st, &card.task_id).is_some() {
        out.changed = true;
    }
    // HT-111: a batch's card in Review whose open pull request into the feature branch wasn't merged yet (nothing answered when
    // its builder was done): Hersir tries its merge again, unless an agent works on it or a hold waits for a person.
    if card.batch.is_some() && card.category == "review" && state == "open" && !is_live(st, &card.task_id)
        && !gizai_core::batches::is_merged(&st.db, &card.task_id).unwrap_or(true)
        && tasks::get(&st.db, &card.task_id).is_ok_and(|t| t.hold.is_none())
        && let Ok(task) = tasks::get(&st.db, &card.task_id)
    {
        let (title, body) = (format!("{}: {}", task.identifier, task.title), body(None, &task));
        let done = merge_into_batch_blocking(via, card, &title, &body, &push_over_of(st, via));
        if let IntoBatch::Merged { .. } | IntoBatch::Held(_) = after_batch_merge(st, via, card, done) {
            out.changed = true;
            return Ok(out);
        }
    }
    let conflicts = conflicts(st, via, card, pr);
    if conflict_hold(st, card, pr, conflicts)? {
        out.changed = true;
    }
    // HT-110: how the checks stand on the open pull request of a card in Review that its Coordinator may merge
    let may_merge = || gizai_core::board::may_merge_cards(&st.db).is_ok_and(|cards| cards.contains(&card.task_id));
    match via {
        Via::GitHub(gh) if card.category == "review" && pr.state == "OPEN" && may_merge() => {
            if follow_ci(st, gh, card, pr.number, &pr.url, now) {
                out.changed = true;
            }
        }
        _ => {
            st.pulls.ci.lock().unwrap().remove(&card.task_id);
        }
    }
    out.pull = Some(info);
    Ok(out)
}

/// HT-110: looks at how the checks on `card`'s open pull request `url` (number `number`) stand at `now` (one `gh pr view`,
/// `github::pull_details`) and keeps it (`PullChecks::ci`). When they have ended in a way the card's activity hasn't said yet
/// (`CiSeen::noted`: after they ran, or after a merge that had to wait), it says how (`pulls::note_checks`), which makes the
/// card's findings new once. GitHub working out again whether the pull request can merge (after main moved) says nothing new.
/// Its first look after Hersir started notes nothing: it doesn't know what came before. Returns whether the card changed.
/// Blocking; what fails goes to the log, once, and keeps what the last look saw.
fn follow_ci(st: &AppState, gh: &Path, card: &PrCard, number: u64, url: &str, now: Instant) -> bool {
    let key = format!("ci {url}");
    let d = match github::pull_details(gh, Path::new(&card.repo_path), &card.repo, number) {
        Ok(d) => {
            forget_error(st, &key);
            d
        }
        Err(e) => {
            log_once(st, &key, &format!("gh couldn't say how the checks on pull request {url} stand: {e}"));
            return false;
        }
    };
    if d.state != "OPEN" {
        st.pulls.ci.lock().unwrap().remove(&card.task_id);
        return false;
    }
    let prev = st.pulls.ci.lock().unwrap().get(&card.task_id).filter(|p| p.url == url).cloned();
    let stand = stand_of(&d, prev.as_ref().map(|p| &p.stand), now);
    // while they run, the end to come is new
    let mut noted = prev.as_ref().and_then(|p| p.noted.clone()).filter(|_| !matches!(stand, Stand::Running(_)));
    let mut changed = false;
    if let Stand::Ended { head, end } = &stand {
        let ended = (head.clone(), end.clone());
        if prev.is_some() && noted.as_ref() != Some(&ended) {
            match pulls::note_checks(&st.db, &card.task_id, url, number, end) {
                Ok(()) => {
                    changed = true;
                    (st.notify)(Note::RowsChanged("tasks"));
                }
                Err(e) => eprintln!("hersir: noting on {} how the checks on its pull request ended failed: {e}", card.identifier),
            }
        }
        noted = Some(ended);
    }
    st.pulls.ci.lock().unwrap().insert(card.task_id.clone(), CiSeen { url: url.to_string(), number, at: now, stand, noted });
    changed
}

/// HT-110: merge_pull_request had to wait on the card `task_id`'s pull request `url` (number `number`): its checks still run or
/// haven't started, or GitHub is still working out whether it can merge. Nothing offers the card again at the next board check:
/// it waits (`Stand::Settling`, at most `SETTLE_AT_MOST`) until the PR check sees its checks ended, and then the card's activity
/// says how once more (`follow_ci`), which offers it to its Coordinator once.
pub(crate) fn merge_waited(st: &AppState, task_id: &str, url: &str, number: u64) {
    let now = Instant::now();
    let mut ci = st.pulls.ci.lock().unwrap();
    match ci.get_mut(task_id).filter(|s| s.url == url) {
        Some(s) => {
            s.noted = None;
            if matches!(s.stand, Stand::Ended { .. }) {
                s.stand = Stand::Settling(now);
                s.at = now;
            }
        }
        None => {
            ci.insert(task_id.to_string(), CiSeen { url: url.to_string(), number, at: now, stand: Stand::Settling(now), noted: None });
        }
    }
}

/// HT-110: how the checks on pull request `d` stand at `now`, after `prev` (the last look's): still running (since the last look's
/// running, else since now); settling (no check yet, or every check passed but GitHub doesn't count them yet: since the last
/// look's settling, else since now); or ended, with
/// how (`ci_end`). Failed checks end it, whatever GitHub says of a merge.
fn stand_of(d: &PullDetails, prev: Option<&Stand>, now: Instant) -> Stand {
    let checks = &d.status_check_rollup;
    let running = checks.iter().any(|c| c.standing() == CheckState::Running);
    let failed = checks.iter().any(|c| c.standing() == CheckState::Failed);
    let not_counted = d.mergeable == "UNKNOWN" || matches!(d.merge_state_status.as_str(), "UNKNOWN" | "UNSTABLE");
    if running {
        match prev {
            Some(Stand::Running(since)) => Stand::Running(*since),
            _ => Stand::Running(now),
        }
    } else if checks.is_empty() || (!failed && not_counted) {
        match prev {
            Some(Stand::Settling(since)) => Stand::Settling(*since),
            _ => Stand::Settling(now),
        }
    } else {
        Stand::Ended { head: d.head_ref_oid.clone(), end: ci_end(d) }
    }
}

/// HT-110: how the checks on pull request `d` ended: passed; cancelled when the only checks that didn't pass were cancelled (like a
/// job no runner picked up); else failed. With the names of those that didn't pass, sorted, a cancelled one marked when others
/// failed.
fn ci_end(d: &PullDetails) -> CiEnd {
    let bad: Vec<&github::CheckItem> = d.status_check_rollup.iter().filter(|c| c.standing() == CheckState::Failed).collect();
    let cancelled = !bad.is_empty() && bad.iter().all(|c| c.cancelled());
    let result = if bad.is_empty() { "passed" } else if cancelled { "cancelled" } else { "failed" };
    let mut checks: Vec<String> = bad.iter()
        .map(|c| if c.cancelled() && !cancelled { format!("{} (cancelled)", c.label()) } else { c.label() })
        .collect();
    checks.sort();
    checks.dedup();
    CiEnd { result: result.into(), checks }
}

/// HT-110: the cards whose pull request's checks the PR check follows, as the board check takes them (`board::Context::ci`): per
/// task id, whether they still run (or settle, for `SETTLE_AT_MOST`), since when they run, and how they ended. A look older than
/// `CI_FRESH_FOR` is left out, so its card is offered as before.
pub fn ci_states(st: &AppState) -> HashMap<String, Ci> {
    ci_states_at(st, Instant::now())
}

/// HT-110: `ci_states` as at `now` (a test's moment ten minutes on).
pub fn ci_states_at(st: &AppState, now: Instant) -> HashMap<String, Ci> {
    st.pulls.ci.lock().unwrap().iter()
        .filter(|(_, s)| now.saturating_duration_since(s.at) < CI_FRESH_FOR)
        .map(|(id, s)| {
            let (running, ended, running_since) = match &s.stand {
                Stand::Running(since) => (true, None, Some(unix_ms(*since))),
                Stand::Settling(since) => (now.saturating_duration_since(*since) < SETTLE_AT_MOST, None, None),
                Stand::Ended { end, .. } => (false, Some(end.clone()), None),
            };
            (id.clone(), Ci { number: s.number, running, ended, running_since })
        })
        .collect()
}

/// HT-110: the moment `at` in Unix ms, by the wall clock now (a moment the PR check was given may lie ahead, as in a test).
fn unix_ms(at: Instant) -> i64 {
    let now = Instant::now();
    let ms = |d: Duration| i64::try_from(d.as_millis()).unwrap_or(i64::MAX);
    if at >= now { gizai_core::ids::now_ms().saturating_add(ms(at - now)) } else { gizai_core::ids::now_ms().saturating_sub(ms(now - at)) }
}

/// HT-110: in a round that doesn't ask GitHub about the repository of `cards` (nothing moved there), the cards among them whose
/// pull request's checks still run or settle get their look all the same (`follow_ci`): a CI run ending moves no ref.
async fn follow_running(st: &AppState, gh: &Path, cards: &[PrCard], now: Instant) {
    for card in cards {
        let running = st.pulls.ci.lock().unwrap().get(&card.task_id)
            .filter(|s| card.category == "review" && card.pr_url.as_deref() == Some(s.url.as_str()))
            .filter(|s| matches!(s.stand, Stand::Running(_) | Stand::Settling(_)))
            .map(|s| (s.url.clone(), s.number));
        let Some((url, number)) = running else { continue };
        let Some(_busy) = Busy::take(st, &card.task_id) else { continue };
        let (st2, gh, c) = (st.clone(), gh.to_path_buf(), card.clone());
        let _ = tokio::task::spawn_blocking(move || follow_ci(&st2, &gh, &c, number, &url, now)).await;
    }
}

/// HT-86: whether `card`'s pull request `pr` conflicts with its base, as far as the PR check can say without another call to
/// GitHub: there from the list it asked for anyway (`PullRequest::conflicts`, with gh's `mergeable` and `mergeStateStatus`).
/// On Bitbucket, for a card in Review with an open pull request, from its diffstat (`bitbucket::pull_diffstat`, HT-83): one
/// more call, made only when the PR check asks Bitbucket about the card anyway. None when that isn't known (GitHub still
/// works it out, or Bitbucket couldn't say: the log says why, once).
fn conflicts(st: &AppState, via: &Via, card: &PrCard, pr: &PullRequest) -> Option<bool> {
    let login = match via {
        Via::GitHub(_) => return pr.conflicts(),
        Via::Bitbucket(login) => login,
    };
    if card.category != "review" || pr.state != "OPEN" {
        return None;
    }
    let key = format!("conflicts {}", pr.url);
    match bitbucket::pull_diffstat(login, &card.repo, pr.number) {
        Ok(stat) => {
            forget_error(st, &key);
            Some(stat.conflicts)
        }
        Err(e) => {
            log_once(st, &key, &format!("Bitbucket couldn't say whether pull request {} conflicts with {}: {e}", pr.url, card.default_branch));
            None
        }
    }
}

/// HT-86: the card's hold after what GitHub or Bitbucket says of its pull request `pr` (`conflicts`). A card in Review whose
/// open pull request conflicts goes on hold `merge_conflict` with "Pull request #463 conflicts with main: its Coordinator sends
/// it back to QA." (`tasks::hold_conflicting_pull`, the base being the project's main branch, where Hersir opens it), once
/// per pull request and latest commit (`PullChecks::conflicted`); a card already on hold keeps its hold. Once it can merge
/// again, the hold a conflict put on comes off (`tasks::release_conflict`); other holds stay. Not known (UNKNOWN), nothing
/// changes; a card in another column gets no hold. Returns whether the card changed.
fn conflict_hold(st: &AppState, card: &PrCard, pr: &PullRequest, conflicts: Option<bool>) -> Result<bool, String> {
    let in_review = card.category == "review";
    if !in_review {
        st.pulls.conflicted.lock().unwrap().remove(&card.task_id);
    }
    match conflicts {
        Some(false) => {
            st.pulls.conflicted.lock().unwrap().remove(&card.task_id);
            tasks::release_conflict(&st.db, &card.task_id).map_err(|e| e.to_string())
        }
        Some(true) if in_review && pr.state == "OPEN" => {
            let seen = format!("{} {}", pr.url, pr.head_ref_oid);
            if st.pulls.conflicted.lock().unwrap().get(&card.task_id) == Some(&seen) {
                return Ok(false);
            }
            let reason = format!("Pull request #{} conflicts with {}: its Coordinator sends it back to QA.", pr.number, card.default_branch);
            let held = tasks::hold_conflicting_pull(&st.db, &card.task_id, &reason).map_err(|e| e.to_string())?;
            // on that hold now, from this round or a refused merge: remembered; on another hold, asked about again next round
            if held || tasks::get(&st.db, &card.task_id).is_ok_and(|t| t.held_for_conflict()) {
                st.pulls.conflicted.lock().unwrap().insert(card.task_id.clone(), seen);
            }
            Ok(held)
        }
        _ => Ok(false),
    }
}

/// HT-83: the PR check saw `card`'s pull request `pr` merged: one line in the main chat says so, a note only you see (the
/// Chief's next turn doesn't hear it, as HT-12's "You merged API-41"). Merged by the Chief or a Coordinator
/// (`pulls::note_merged_by`): "HT Coordinator merged HT-61 · #459"; on GitHub or Bitbucket itself: "HT-61 was merged on
/// GitHub · #459". Merged by you in Hersir: no line here (HT-12's "You merged" says it). A merge gets one line, also
/// when a later round sees it again; without a main chat nothing is written. What fails here only goes to the log.
fn merged_line(st: &AppState, card: &PrCard, pr: &PullRequest) {
    let main = match gizai_core::chat::main_thread_id(&st.db) {
        Ok(Some(main)) => main,
        Ok(None) => return,
        Err(e) => return eprintln!("hersir: the merge of {} leaves no line in the chat: {e}", card.identifier),
    };
    let by = match pulls::merged_by(&st.db, &card.task_id, &pr.url) {
        Ok(by) => by,
        Err(e) => return eprintln!("hersir: the merge of {} leaves no line in the chat: {e}", card.identifier),
    };
    if by.as_ref().is_some_and(|(id, _)| *id == st.you_id) || pulls::has_merged_line(&st.db, &main, &pr.url).unwrap_or(true) {
        return;
    }
    let line = match &by {
        Some((_, name)) => format!("{name} merged {} · #{}", card.identifier, pr.number),
        None => {
            let host = gizai_core::repo_url::provider_name(&card.provider).unwrap_or("GitHub");
            format!("{} was merged on {host} · #{}", card.identifier, pr.number)
        }
    };
    crate::chat::note(st, &main, &line, serde_json::json!({
        "kind": pulls::MERGED_LINE, "card": card.task_id, "identifier": card.identifier, "number": pr.number, "url": pr.url,
        "provider": card.provider, "by": by.map(|(_, name)| name),
    }));
}

/// After a merge: removes the card's worktree with its runs' temp folder (`worktree::remove_card_worktree_within`: only
/// one of Gizai's, never by force, so one with uncommitted changes stays, and git is stopped after
/// `worktrees::REMOVE_LIMIT`) and deletes its branch when the pull request has its latest commit `tip` (`tip_in`).
/// HT-116: one whose branch has commits on neither main nor a remote stays, with its branch (`worktrees::unpushed_reason`).
/// HT-162: the project's copied paths (a .env) that the worktree changed are saved first (`worktrees::save_before_removal`),
/// with a line of their own in the card's activity. Returns what it did as one sentence for the card's activity ("" when
/// there was nothing to clean up).
fn clean_up(st: &AppState, card: &PrCard, tip: Option<&str>, tip_in: bool) -> String {
    // HT-116: the keep rules of every removal: commits on neither main nor a remote keep the worktree (and its branch).
    // With the branch's latest commit in the merged pull request, every commit is on GitHub's main.
    if !tip_in && let Some(why) = crate::worktrees::unpushed_reason(st, &card.task_id) {
        return format!("kept its worktree after the merge: {why}");
    }
    // HT-162: a copied path (.env) the worktree changed is saved before it goes; one that can't be saved keeps it
    let saved = match crate::worktrees::save_before_removal(st, &card.task_id) {
        Ok(saved) => saved,
        Err(why) => return format!("kept its worktree after the merge: {why}"),
    };
    let removal = worktree::remove_card_worktree_within(Path::new(&card.repo_path), &st.data_dir.join("worktrees"), &st.temp_base,
                                                        &card.branch, tip_in, Some(crate::worktrees::REMOVE_LIMIT));
    if let Some(saved) = &saved {
        saved.note(st, removal.removed.is_some());
    }
    let mut said = removal.phrases(&card.branch);
    if tip.is_some() && !tip_in && removal.kept.is_none() {
        said.push(format!("kept branch {}, which has commits the pull request doesn't", card.branch));
    }
    match said.len() {
        0 => String::new(),
        1 => format!("{} after the merge", said[0]),
        n => format!("{} and {} after the merge", said[..n - 1].join(", "), said[n - 1]),
    }
}

// ---- HT-111: a batch's card goes into the batch's feature branch ----

/// HT-111: how many times in a row Hersir tries to merge a batch's card into its feature branch, and how long it waits before
/// the next try (times the try): GitHub may still be working out whether a new pull request can merge.
const BATCH_TRIES: u32 = 3;
const BATCH_WAIT: Duration = Duration::from_secs(5);

/// HT-111: what became of a batch card's merge into the batch's feature branch.
#[derive(Debug, Clone, PartialEq)]
pub enum IntoBatch {
    /// Merged there: pull request #number, its link.
    Merged { number: u64, url: String },
    /// GitHub refused it, or it can't be done as it is: the card went on hold with why (`tasks::hold_refused_merge`).
    Held(String),
    /// Nothing answered (gh missing or not logged in, no connection, …): the PR check tries again (`check_blocking`).
    NotNow(String),
    /// Nothing to do: the card is in no batch, it isn't in Review, an agent works on it, or it is on hold.
    Nothing,
}

/// HT-111: a batch card's builder is done (its `ready_for_testing` moved it to Review, `workflow::apply_outcome`): Hersir pushes
/// its branch, opens its pull request into the batch's feature branch (or keeps the open one there) and merges it with a merge
/// commit, without QA and without waiting for CI (`merge_into_batch_blocking`). Then the card is merged into the feature branch
/// (`batches::mark_merged`) and cleaned up as after any merge (`check_blocking`: its worktree goes), and the batch's next card
/// may start. GitHub's refusal puts the card on hold with its words, of the kind a refused merge has, so it is a finding for
/// its project's Coordinator; when nothing answered, the PR check tries again. Waits while Open pull request or the PR check has
/// the card. Call it once the run has ended.
pub async fn merge_into_batch(st: &AppState, task_id: &str) -> IntoBatch {
    let card = match pulls::card(&st.db, task_id) {
        Ok(card) => card,
        Err(e) => {
            // no branch, no GitHub link: it can't go into the feature branch as it is
            let in_batch = gizai_core::batches::of_task(&st.db, task_id).ok().flatten().is_some_and(|(_, r)| r == gizai_core::batches::Role::Card);
            if !in_batch {
                return IntoBatch::Nothing;
            }
            let why = format!("Hersir couldn't merge it into the batch's feature branch: {e}");
            let _ = tasks::hold_refused_merge(&st.db, task_id, "blocked", &why);
            (st.notify)(Note::RowsChanged("tasks"));
            return IntoBatch::Held(why);
        }
    };
    if card.batch.is_none() || card.category != "review" || is_live(st, task_id) {
        return IntoBatch::Nothing;
    }
    let via = match via(st, &card).await {
        Ok(via) => via,
        Err(why) => {
            log_once(st, task_id, &format!("merging {} into its batch's feature branch waits: {why}", card.identifier));
            return IntoBatch::NotNow(why);
        }
    };
    let Some(_busy) = Busy::wait(st, task_id, WAIT_FOR_BUSY).await else {
        return IntoBatch::NotNow("Open pull request or the pull request check was busy with it".into());
    };
    // the card as it is now: it may have moved on, or an agent started on it, while Hersir waited
    let Some(card) = pulls::card(&st.db, task_id).ok().filter(|c| c.category == "review" && !is_live(st, task_id)) else { return IntoBatch::Nothing };
    let Ok(task) = tasks::get(&st.db, task_id) else { return IntoBatch::Nothing };
    if task.hold.is_some() {
        return IntoBatch::Nothing;
    }
    let (title, body) = (format!("{}: {}", task.identifier, task.title), body(None, &task));
    let over = push_over_of(st, &via);
    let st2 = st.clone();
    let done = tokio::task::spawn_blocking(move || {
        let done = merge_into_batch_blocking(&via, &card, &title, &body, &over);
        after_batch_merge(&st2, &via, &card, done)
    }).await;
    (st.notify)(Note::RowsChanged("tasks"));
    done.unwrap_or_else(|e| IntoBatch::NotNow(e.to_string()))
}

/// HT-111: the merge itself (blocking): pushes the card's branch and opens its pull request into the feature branch or keeps
/// the open one (`open_blocking`), checks that it goes into the feature branch, then merges it with a merge commit while its
/// latest commit is the one read (`github::merge_pull`), up to `BATCH_TRIES` times. Ok: its number and link. Err: the hold
/// GitHub's refusal puts on (`github::merge_refusal`; None when nothing answered) and why.
fn merge_into_batch_blocking(via: &Via, card: &PrCard, title: &str, body: &str, over: &PushOver) -> Result<(u64, String), (Option<&'static str>, String)> {
    let Via::GitHub(gh) = via else { return Err((Some("blocked"), "Hersir merges a batch's cards on GitHub only".into())) };
    let feature = card.batch.clone().unwrap_or_default();
    let repo = Path::new(&card.repo_path);
    let (info, _) = open_blocking(via, card, title, body, over, false).map_err(|e| (github::merge_refusal(&e), e))?;
    let n = info.number.ok_or_else(|| (Some("blocked"), format!("Hersir can't tell the number of pull request {}", info.url)))?;
    let mut last = String::new();
    for attempt in 0..BATCH_TRIES {
        if attempt > 0 {
            std::thread::sleep(BATCH_WAIT * attempt);
        }
        let d = match github::pull_details(gh, repo, &card.repo, n) {
            Ok(d) => d,
            Err(e) => {
                last = e;
                continue;
            }
        };
        if d.base_ref_name != feature {
            return Err((Some("blocked"), format!("pull request #{n} goes into {}, not the batch's feature branch {feature}: close it, and \
                                                  Hersir opens one into {feature}", d.base_ref_name)));
        }
        match d.state.as_str() {
            "MERGED" => return Ok((n, d.url)),
            "OPEN" => {}
            other => return Err((Some("blocked"), format!("pull request #{n} is {}", other.to_lowercase()))),
        }
        if d.mergeable == "CONFLICTING" || d.merge_state_status == "DIRTY" {
            return Err((Some("merge_conflict"), format!("pull request #{n} has merge conflicts with {feature}")));
        }
        match github::merge_pull(gh, repo, &card.repo, n, &d.head_ref_oid) {
            Ok(_) => return Ok((n, d.url)),
            Err(e) => last = e,
        }
    }
    Err((github::merge_refusal(&last), format!("GitHub didn't merge pull request #{n}: {last}")))
}

/// HT-111: after `merge_into_batch_blocking` (blocking): merged, the card is merged into the feature branch, its activity says so,
/// and the PR check's own steps for a merge follow (`check_blocking`: the card records the merge, and its worktree goes); refused,
/// the card goes on hold with GitHub's words and what its Coordinator does about it; nothing answered, the log says so once.
fn after_batch_merge(st: &AppState, via: &Via, card: &PrCard, done: Result<(u64, String), (Option<&'static str>, String)>) -> IntoBatch {
    let feature = card.batch.clone().unwrap_or_default();
    match done {
        Ok((number, url)) => {
            forget_error(st, &card.task_id);
            if let Err(e) = gizai_core::batches::mark_merged(&st.db, &card.task_id) {
                eprintln!("hersir: noting that {} is merged into {feature} failed: {e}", card.identifier);
            }
            crate::batches::qa_card_after(st, &card.task_id);
            let _ = pulls::note_cleanup(&st.db, &card.task_id, &format!("merged pull request #{number} into the batch's feature branch {feature}"));
            match via.pulls_for_branch(card) {
                Ok(prs) => {
                    if let Err(e) = check_blocking(st, via, card, &prs, Instant::now()) {
                        log_once(st, &card.task_id, &format!("cleaning up after {}'s merge into {feature} failed: {e}", card.identifier));
                    }
                }
                Err(e) => log_once(st, &card.task_id, &format!("cleaning up after {}'s merge into {feature} waits: {e}", card.identifier)),
            }
            IntoBatch::Merged { number, url }
        }
        Err((Some(hold), why)) => {
            let why = one_line(&why);
            let reason = format!("Hersir couldn't merge {} into the batch's feature branch {feature}: {why}. It goes back to its builder (In \
                                  progress, assigned to the agent that built it, the hold taken off) to merge {feature} into its branch and \
                                  resolve it; Hersir merges it again when its builder is done.", card.identifier);
            if let Err(e) = tasks::hold_refused_merge(&st.db, &card.task_id, hold, &reason) {
                eprintln!("hersir: {} couldn't go on hold after its merge into {feature} was refused: {e}", card.identifier);
            }
            IntoBatch::Held(reason)
        }
        Err((None, why)) => {
            let why = one_line(&why);
            log_once(st, &card.task_id, &format!("merging {} into {feature} waits: {why}", card.identifier));
            IntoBatch::NotNow(why)
        }
    }
}

// ---- HT-29: the chat's pull request rows ----

/// How long what gh said about an open pull request (or that it couldn't say) serves the chat's rows: every answer that
/// links the card asks again after each change to a card, and gh shares GitHub's API limit. While its checks run, a minute.
/// A merged or closed one is kept while Hersir runs: its lines and files don't change any more, and the PR check saves a
/// merge on the card, which the rows show at once.
const SUMMARY_FOR: Duration = Duration::from_secs(5 * 60);
const SUMMARY_WHILE_CHECKS_RUN: Duration = Duration::from_secs(60);

/// How many of the rows `rows_for` asks GitHub about: the chat shows five, then "and N more" (those show what Hersir knows).
pub const ROWS_ASKED: usize = 5;

/// HT-29: a card's pull request, as a row under a Chief answer that links the card. What only GitHub or Bitbucket knows
/// (the lines, files, checks and conflicts; on GitHub also the base) is None when it wasn't asked or couldn't say.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRow {
    pub task_id: String,
    pub identifier: String,
    /// The card's title.
    pub title: String,
    pub url: String,
    pub number: Option<u64>,
    /// HT-83: where it is: github or bitbucket.
    pub provider: String,
    /// The branch it comes from, and the one it goes into (the project's main branch when GitHub wasn't asked, and on
    /// Bitbucket).
    pub branch: String,
    pub base: String,
    /// open, draft, merged or closed
    pub state: String,
    /// Its checks together (on Bitbucket its statuses): running, failed or passed; None without checks or when GitHub or
    /// Bitbucket wasn't asked or couldn't say.
    pub checks: Option<String>,
    /// HT-83: whether it has conflicts with its base: on GitHub `mergeable` CONFLICTING or `mergeStateStatus` DIRTY, on
    /// Bitbucket a file its diffstat marks as a conflict. False when GitHub says MERGEABLE or Bitbucket's diffstat has no
    /// conflict; None when that isn't known (GitHub still works it out, Hersir didn't ask) and once merged or closed.
    pub conflicts: Option<bool>,
    /// QA's latest verdict on the card: passed or failed; None before QA's first.
    pub qa: Option<String>,
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
    pub files: Option<u64>,
}

/// HT-29 (HT-83): what GitHub or Bitbucket said about a pull request for the chat's rows (`summary`).
#[derive(Debug, Clone, PartialEq, Default)]
struct Summary {
    /// open, draft, merged or closed: as GitHub says it; on Bitbucket the state the PR check saved when it was asked.
    state: String,
    /// The branch it goes into; "" when not said (Bitbucket).
    base: String,
    checks: Option<CheckState>,
    additions: Option<u64>,
    deletions: Option<u64>,
    files: Option<u64>,
    conflicts: Option<bool>,
}

impl Summary {
    /// What gh's `pr view` said (`github::pull_summary`).
    fn of_github(d: &github::PullDetails) -> Summary {
        Summary {
            state: d.state().to_string(), base: d.base_ref_name.clone(), checks: d.checks(),
            additions: Some(d.additions), deletions: Some(d.deletions), files: Some(d.changed_files), conflicts: d.conflicts(),
        }
    }
}

/// What reaches the pull requests of the chat's rows: gh for GitHub's, your Bitbucket login for Bitbucket's (each None
/// when there is none).
struct Asker {
    gh: Option<PathBuf>,
    bitbucket: Option<Login>,
}

/// The card `r` (an identifier like GA-12, or a card's id), if there is one.
fn card_id(st: &AppState, r: &str) -> Option<String> {
    tasks::id_of(&st.db, r).ok().or_else(|| tasks::get(&st.db, r).ok().map(|t| t.id))
}

/// What GitHub or Bitbucket says about `card`'s pull request `number` now, from `summaries` while that is fresh; None
/// when it wasn't asked (nothing reaches it). On GitHub one light `gh pr view`; on Bitbucket its statuses and its
/// diffstat (`bitbucket::pull_checks`, `bitbucket::pull_diffstat`), each None in the summary when Bitbucket couldn't say.
fn summary(st: &AppState, asker: &Asker, card: &PrCard, url: &str, number: u64) -> Option<Summary> {
    if let Some((at, kept)) = st.pulls.summaries.lock().unwrap().get(url) {
        let done = kept.as_ref().is_some_and(|d| matches!(d.state.as_str(), "merged" | "closed"));
        let running = kept.as_ref().is_some_and(|d| d.checks == Some(CheckState::Running));
        if done || at.elapsed() < if running { SUMMARY_WHILE_CHECKS_RUN } else { SUMMARY_FOR } {
            return kept.clone();
        }
    }
    let got = match (card.provider.as_str(), &asker.gh, &asker.bitbucket) {
        ("bitbucket", _, Some(login)) => Some(bitbucket_summary(st, login, card, url, number)),
        ("bitbucket", _, None) => return None,
        (_, Some(gh), _) => {
            let got = github::pull_summary(gh, Path::new(&card.repo_path), &card.repo, number);
            if let Err(e) = &got {
                log_once(st, &format!("summary {url}"), &format!("gh couldn't say what pull request {url} holds: {e}"));
            }
            got.ok().map(|d| Summary::of_github(&d))
        }
        _ => return None,
    };
    st.pulls.summaries.lock().unwrap().insert(url.to_string(), (Instant::now(), got.clone()));
    got
}

/// HT-83: what Bitbucket says about `card`'s pull request `number`: its statuses together and its diffstat's lines, files
/// and conflicts. What Bitbucket couldn't say is None (the log says why, once).
fn bitbucket_summary(st: &AppState, login: &Login, card: &PrCard, url: &str, number: u64) -> Summary {
    let checks = bitbucket::pull_checks(login, &card.repo, number);
    if let Err(e) = &checks {
        log_once(st, &format!("statuses {url}"), &format!("Bitbucket couldn't say how the builds of pull request {url} stand: {e}"));
    }
    let stat = bitbucket::pull_diffstat(login, &card.repo, number);
    if let Err(e) = &stat {
        log_once(st, &format!("diffstat {url}"), &format!("Bitbucket couldn't say what pull request {url} holds: {e}"));
    }
    let stat = stat.ok();
    Summary {
        state: card.pr_state.clone().unwrap_or_else(|| "open".into()), base: String::new(), checks: checks.ok().flatten(),
        additions: stat.map(|d| d.additions), deletions: stat.map(|d| d.deletions), files: stat.map(|d| d.files),
        conflicts: stat.map(|d| d.conflicts),
    }
}

/// HT-29: the pull requests of `cards` (identifiers or ids, in the answer's order; each once), for the rows under a Chief
/// answer: only cards that have one. GitHub or Bitbucket is asked about the first `ROWS_ASKED` (on GitHub one light
/// `gh pr view` each; HT-83: on Bitbucket its statuses and diffstat, with your saved login), kept for five minutes
/// (`SUMMARY_FOR`), a minute while checks run; the state the PR check saved wins once it says merged or closed. Without gh
/// or a Bitbucket login those rows show what Hersir knows. Cards that are gone are left out.
pub async fn rows_for(st: &AppState, cards: &[String]) -> Result<Vec<PullRow>, String> {
    let mut seen = HashSet::new();
    let found: Vec<PrCard> = cards.iter()
        .filter_map(|r| card_id(st, r.trim()))
        .filter(|id| seen.insert(id.clone()))
        .filter_map(|id| pulls::card(&st.db, &id).ok())
        .filter(|c| c.pr_url.is_some())
        .collect();
    if found.is_empty() {
        return Ok(vec![]);
    }
    let asked = || found.iter().take(ROWS_ASKED);
    let gh = if asked().any(|c| c.provider == "github") { gh(st).await.ok() } else { None };
    let bitbucket = if asked().any(|c| c.provider == "bitbucket") { bitbucket_login(st).await.ok() } else { None };
    let asker = Asker { gh, bitbucket };
    let st = st.clone();
    tokio::task::spawn_blocking(move || {
        found.into_iter().enumerate().map(|(i, card)| {
            let url = card.pr_url.clone().unwrap_or_default();
            let number = github::pull_number(&url);
            let details = match number {
                Some(n) if i < ROWS_ASKED => summary(&st, &asker, &card, &url, n),
                _ => None,
            };
            let saved = card.pr_state.clone().unwrap_or_else(|| "open".into());
            let state = match (saved.as_str(), &details) {
                ("merged" | "closed", _) | (_, None) => saved,
                (_, Some(d)) => d.state.clone(),
            };
            let qa = gizai_core::runs::last_qa_verdict(&st.db, &card.task_id).ok().flatten()
                .map(|o| if o == "qa_pass" { "passed" } else { "failed" }.to_string());
            let checks = details.as_ref().and_then(|d| d.checks).map(|c| match c {
                CheckState::Passed => "passed",
                CheckState::Running => "running",
                CheckState::Failed => "failed",
            }.to_string());
            // a merged or closed pull request has no conflicts to speak of
            let conflicts = details.as_ref().and_then(|d| d.conflicts).filter(|_| !matches!(state.as_str(), "merged" | "closed"));
            PullRow {
                base: details.as_ref().map(|d| d.base.clone()).filter(|b| !b.is_empty()).unwrap_or_else(|| card.default_branch.clone()),
                additions: details.as_ref().and_then(|d| d.additions), deletions: details.as_ref().and_then(|d| d.deletions),
                files: details.as_ref().and_then(|d| d.files), checks, conflicts, qa, state, number, provider: card.provider,
                task_id: card.task_id, identifier: card.identifier, title: card.title, url, branch: card.branch,
            }
        }).collect()
    }).await.map_err(|e| e.to_string())
}
