#!/bin/bash
# Makes a release of Hersir, from the release card's start to Jeffrey's one command, in one go (HT-124):
#
#   scripts/release.sh X.Y.Z --notes <notes.md>
#
# What the DevOps Agent runs for a release card (docs/RELEASING.md, Making a release and The release card), in its
# card's worktree, on its card's branch, with nothing of its own on it yet. Each step first checks whether it is done
# already, so after a stop (a red check, a run that ended) the same command goes on from where it stopped:
#   1. The bump: the five version files at X.Y.Z (scripts/bump-version.mjs), checked with scripts/version-only.mjs
#      against main, committed as "Bump version to X.Y.Z" on this branch, and pushed.
#   2. Its pull request into main, opened, its checks waited for (gh run watch --exit-status) and merged with a merge
#      commit. It runs npm test (CI's Version only), so a test pinned to the version fails here.
#   3. The release's pull request, main into production, without a label (the repository has no release label), its
#      checks waited for, and merged with a merge commit. CI takes "Tested on main" from the commit before the bump.
#   4. The release vX.Y.Z on production, with the notes file above GitHub's list of the merged pull requests
#      (--generate-notes), and in Discussions → Announcements when the repository has Discussions on.
#   5. Release builds' run for the release, waited for, and its five files on the release.
#   6. Jeffrey's one command, printed: scripts/sign-release.sh vX.Y.Z. The card ends with needs_decision and it.
#   7. Once the release is signed (run it again then): One-line install's run, Linux and Windows green; macOS is
#      reported, not waited for. And how the deploy of app.hersir.dev stands.
# A red check stops it, with the workflow, the job and its first failing test (or its first error), and what to do.
# A job is re-run once (gh run rerun --failed), and then watched again, only when every test it failed is on AGENTS.md's
# "Fail by chance" list, or when GitHub cancelled it as no runner took it ("not acquired by Runner"). Nothing waits in
# a tight loop: gh run watch, or a look every HERSIR_RELEASE_POLL seconds.
# It never signs, approves a deploy or publishes a package: that is Jeffrey's, with scripts/sign-release.sh.
#
# It needs gh, logged in to GitHub, git and node. It works in the git repository of the folder it runs in, whose remote
# is origin, and asks GitHub about Yotech-AI/hersir. For tests, which run it with a fake gh first on PATH and a scratch
# repository whose origin is a local one, never the real GitHub:
#   HERSIR_RELEASE_REPO     the repository gh is asked about (default Yotech-AI/hersir)
#   HERSIR_RELEASE_REMOTE   the git remote (default origin)
#   HERSIR_RELEASE_POLL     seconds between two looks, and gh run watch's interval (default 30)
#   HERSIR_RELEASE_FIND     seconds to wait for a run to show up (default 300)
#   HERSIR_RELEASE_CHECK    seconds the last check waits for One-line install's Linux and Windows jobs (default 1800)
# The gh commands it uses: auth status; repo view --json hasDiscussionsEnabled; pr list, pr create, pr view --json
# headRefOid, pr merge --merge; run list (--commit, --event, --workflow), run watch --exit-status, run view --json and
# --log-failed, run rerun --failed; release view, release create; api repos/<repo>/check-runs/<id>/annotations.
# A bash script for Linux and macOS, also for macOS's own bash 3.2.

set -euo pipefail

ROOT="$(cd -P "$(dirname "$0")/.." && pwd)"
REPO="${HERSIR_RELEASE_REPO:-Yotech-AI/hersir}"
REMOTE="${HERSIR_RELEASE_REMOTE:-origin}"
POLL="${HERSIR_RELEASE_POLL:-30}"
FIND="${HERSIR_RELEASE_FIND:-300}"
CHECK="${HERSIR_RELEASE_CHECK:-1800}"
FILES=(Cargo.toml Cargo.lock package.json package-lock.json src-tauri/tauri.conf.json)

say() { printf '%s\n' "$*"; }
step() { printf '\n== %s\n' "$*"; }
# One line that says why it stopped, to stderr. Run it again once that is fixed: it goes on from there.
fail() { printf 'Stopped: %s\n' "$*" >&2; exit 1; }

usage() {
  cat <<'USAGE'
Makes Hersir's release X.Y.Z, from the version bump to Jeffrey's one command (docs/RELEASING.md, The release card):
  scripts/release.sh X.Y.Z --notes <notes.md>
It bumps the five version files on this branch, opens and merges the bump's pull request into main once its checks
pass, opens and merges the release's pull request from main into production once its checks pass, creates the release
vX.Y.Z with the notes, waits for Release builds' files and prints the command Jeffrey runs: scripts/sign-release.sh
vX.Y.Z. Run again, it goes on from where it stopped; once the release is signed, it checks One-line install.
A red check stops it with the job and its first failing test. It re-runs a job once only for a test on AGENTS.md's
"Fail by chance" list, or a job no runner took ("not acquired by Runner").
It needs gh (logged in), git and node, and runs in this repository's worktree, on a branch with nothing of its own.
USAGE
}

# ---------- arguments ----------

version="" notes=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    -h|--help) usage; exit 0 ;;
    --notes) [ "$#" -ge 2 ] || fail "--notes needs a file."; notes="$2"; shift ;;
    --notes=*) notes="${1#--notes=}" ;;
    -*) fail "$1 isn't an option of release.sh (see --help)." ;;
    *) [ -z "$version" ] || fail "Give one version, not $version and $1."; version="${1#v}" ;;
  esac
  shift
done
[ -n "$version" ] || fail "Give the version, like 1.2.3: scripts/release.sh X.Y.Z --notes <notes.md> (see --help)."
VERSION_RE='^[0-9]+\.[0-9]+\.[0-9]+$'
[[ $version =~ $VERSION_RE ]] || fail "$version isn't a version like 1.2.3."
tag="v$version"
if [ -n "$notes" ]; then
  [ -f "$notes" ] && [ -s "$notes" ] || fail "The notes file $notes isn't there or is empty."
  notes="$(cd "$(dirname "$notes")" && pwd)/$(basename "$notes")"
fi

for tool in gh git node; do command -v "$tool" >/dev/null || fail "$tool isn't installed."; done
gh auth status --hostname github.com >/dev/null 2>&1 </dev/null || fail "gh isn't logged in to GitHub: run gh auth login."
top="$(git rev-parse --show-toplevel 2>/dev/null)" || fail "Run it in a checkout of Hersir's repository."
cd "$top"

tmp="$(mktemp -d "${TMPDIR:-/tmp}/hersir-release.XXXXXX")" || fail "Couldn't make a temp folder."
trap 'rm -rf "$tmp"' EXIT

# gh about the release's repository, reading nothing from the terminal, with what it says on a failure kept for why.
github() { gh "$@" </dev/null 2>"$tmp/error"; }
why() {
  local line
  line="$(head -n 1 "$tmp/error" 2>/dev/null || true)"
  bare "${line:-gh said nothing more}"
}
# $1 without the spaces and full stops it ends with, as a stop's text puts its own full stop after it.
bare() {
  local text="$1"
  printf '%s' "${text%"${text##*[![:space:].]}"}"
}

# The version in Cargo.toml's [workspace.package] at a commit, or nothing.
version_at() {
  git show "$1:Cargo.toml" 2>/dev/null |
    awk '/^[[:space:]]*\[/ { t = $0; gsub(/[[:space:]]/, "", t) } t == "[workspace.package]" && /^[[:space:]]*version[[:space:]]*=/ { sub(/^[^"]*"/, ""); sub(/".*$/, ""); print; exit }'
}
# Whether version $1 is newer than $2 (both MAJOR.MINOR.PATCH).
newer() {
  local a b c x y z
  IFS=. read -r a b c <<< "$1"
  IFS=. read -r x y z <<< "$2"
  [ "$a" -gt "$x" ] || { [ "$a" = "$x" ] && { [ "$b" -gt "$y" ] || { [ "$b" = "$y" ] && [ "$c" -gt "$z" ]; }; }; }
}
fetch() { git fetch --quiet "$REMOTE" main production 2>"$tmp/error" || fail "Couldn't fetch main and production from $REMOTE: $(head -n 1 "$tmp/error")"; }

# ---------- watching checks ----------

# The tests AGENTS.md says fail by chance on CI: its line "- Fail by chance", each code span with ::, as a glob ("…"
# stands for any text).
chance_globs() {
  local line span
  line="$(grep -m 1 '^- Fail by chance' "$ROOT/AGENTS.md" 2>/dev/null || true)"
  printf '%s\n' "$line" | grep -o '`[^`]*`' | tr -d '`' | grep '::' | while IFS= read -r span; do
    printf '*%s*\n' "${span//…/*}"
  done
}

# The failed steps' log of a run (job, step and line, tab-separated), fetched once per look.
failed_log() { github run view "$1" --repo "$REPO" --log-failed > "$tmp/log-$1" || : > "$tmp/log-$1"; }

# A job's lines of that log, without their time stamps.
job_lines() {
  awk -F '\t' -v job="$2" '$1 == job { sub(/^[^\t]*\t[^\t]*\t/, ""); print }' "$tmp/log-$1" |
    sed -E 's/^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:.]+Z ?//'
}

# The tests a job failed: cargo's "test <name> ... FAILED" lines, in the log's order, each once.
failed_tests() { job_lines "$1" "$2" | sed -n -E 's/^test ([^ ]+) \.\.\. FAILED$/\1/p' | awk '!seen[$0]++'; }

# Whether test $1 is on AGENTS.md's list, given as the globs in $2 (chance_globs).
on_chance_list() {
  local glob
  while IFS= read -r glob; do
    # shellcheck disable=SC2053 # the glob matches as a pattern
    if [ -n "$glob" ] && [[ $1 == $glob ]]; then return 0; fi
  done <<< "$2"
  return 1
}

# The job's first failing test, else its first error: what the stop says. A test that fails by chance comes last, so
# the stop names the failure that kept the job from its re-run.
first_failure() {
  local lines tests test globs n first=""
  lines="$(job_lines "$1" "$2")"
  tests="$(failed_tests "$1" "$2")"
  if [ -n "$tests" ]; then
    globs="$(chance_globs)"
    while IFS= read -r test; do
      if ! on_chance_list "$test" "$globs"; then first="test $test failed"; break; fi
    done <<< "$tests"
    [ -n "$first" ] || first="test $(printf '%s\n' "$tests" | head -n 1) failed"
    n="$(printf '%s\n' "$tests" | grep -c '')"
    [ "$n" -le 1 ] || first="$first, and $((n - 1)) more"
  fi
  [ -n "$first" ] || first="$(printf '%s\n' "$lines" | grep -m 1 -E '^ *(FAIL|×|✗) ' | sed -E 's/^ +//' || true)"
  [ -n "$first" ] || first="$(printf '%s\n' "$lines" | grep -m 1 -E '^not ok ' || true)"
  [ -n "$first" ] || first="$(printf '%s\n' "$lines" | grep -m 1 -E '##\[error\]' | sed -E 's/.*##\[error\]//' || true)"
  [ -n "$first" ] || first="$(printf '%s\n' "$lines" | grep -v '^[[:space:]]*$' | tail -n 1 || true)"
  bare "$(printf '%s' "${first:-its log says nothing more (gh run view $1 --repo $REPO --log-failed)}" | cut -c 1-300)"
}

# Whether a job that didn't pass may be re-run once: GitHub cancelled it as no runner took it, or every test it failed
# is on AGENTS.md's list. Prints why when it may.
by_chance() { # <run id> <job id> <job name> <conclusion>
  local tests test globs
  if [ "$4" = cancelled ] || [ "$4" = failure ]; then
    if github api "repos/$REPO/check-runs/$2/annotations" --jq '.[].message' 2>/dev/null | grep -q 'not acquired by Runner'; then
      printf 'GitHub cancelled it: no runner took it (not acquired by Runner)'
      return 0
    fi
  fi
  [ "$4" = failure ] || return 1
  tests="$(failed_tests "$1" "$3")"
  [ -n "$tests" ] || return 1
  globs="$(chance_globs)"
  [ -n "$globs" ] || return 1
  while IFS= read -r test; do
    on_chance_list "$test" "$globs" || return 1
  done <<< "$tests"
  printf '%s fails by chance (AGENTS.md)' "$(printf '%s\n' "$tests" | paste -sd ' ' -)"
}

# Watches a run to its end with gh run watch --exit-status. Green: on. Red: re-run its failed jobs once when they
# failed by chance, else stop with the job and its first failing test.
watch_run() { # <run id> <workflow> <what for>
  local id="$1" name="$2" label="$3" info status conclusion attempt url bad job_id job_conclusion job_name reason rerun why_chance
  while :; do
    say "Waiting for $name ($label): $(github run view "$id" --repo "$REPO" --json url --jq .url 2>/dev/null || echo "run $id")"
    github run watch "$id" --repo "$REPO" --exit-status --interval "$POLL" > "$tmp/watch-$id" 2>&1 || true
    info="$(github run view "$id" --repo "$REPO" --json status,conclusion,attempt,url \
      --jq '"\(.status) \(.conclusion) \(.attempt) \(.url)"')" || fail "Couldn't read $name's run $id: $(why)"
    read -r status conclusion attempt url <<< "$info"
    if [ "$status" != completed ]; then
      say "$name ($label) is $status: watching it again."
      sleep "$POLL"
      continue
    fi
    if [ "$conclusion" = success ]; then
      say "$name passed ($label): $url"
      return 0
    fi
    bad="$(github run view "$id" --repo "$REPO" --json jobs \
      --jq '.jobs[] | select(.conclusion == "failure" or .conclusion == "cancelled" or .conclusion == "timed_out" or .conclusion == "startup_failure") | "\(.databaseId)\t\(.conclusion)\t\(.name)"')" ||
      fail "$name ($label) ended $conclusion, and its jobs couldn't be read: $(why). See $url"
    [ -n "$bad" ] || fail "$name ($label) ended $conclusion with no failed job: see $url"
    failed_log "$id"
    rerun=1 reason=""
    while IFS=$'\t' read -r job_id job_conclusion job_name; do
      if [ "$attempt" = 1 ] && why_chance="$(by_chance "$id" "$job_id" "$job_name" "$job_conclusion")"; then
        reason="${reason:+$reason; }$job_name: $why_chance"
      else
        rerun=0
        break
      fi
    done <<< "$bad"
    if [ "$rerun" = 1 ]; then
      say "Re-running $name's failed jobs once ($label): $reason."
      github run rerun "$id" --repo "$REPO" --failed || fail "Couldn't re-run $name's run $id: $(why). See $url"
      sleep "$POLL"
      continue
    fi
    local again=""
    [ "$attempt" = 1 ] || again=" (attempt $attempt: it was re-run already)"
    fail "$name / $job_name $job_conclusion$again ($label): $(first_failure "$id" "$job_name"). See $url. Once it is fixed or re-run (gh run rerun $id --repo $REPO --failed), run scripts/release.sh $version again."
  done
}

# Waits for the runs of these workflows on a commit (a pull request's head) to show up, then watches each, newest first.
watch_checks() { # <commit> <what for> <workflow>...
  local sha="$1" label="$2" runs missing w id deadline=$((SECONDS + FIND))
  shift 2
  while :; do
    runs="$(github run list --repo "$REPO" --commit "$sha" --event pull_request --limit 50 \
      --json databaseId,workflowName --jq '.[] | "\(.databaseId)\t\(.workflowName)"')" ||
      fail "Couldn't read the runs of $sha: $(why)"
    missing=""
    for w in "$@"; do
      printf '%s\n' "$runs" | awk -F '\t' -v w="$w" '$2 == w { found = 1 } END { exit !found }' || missing="${missing:+$missing, }$w"
    done
    [ -n "$missing" ] || break
    [ "$SECONDS" -lt "$deadline" ] || fail "$label has no run of $missing after $FIND seconds: see its checks (gh pr checks)."
    sleep "$POLL"
  done
  for w in "$@"; do
    id="$(printf '%s\n' "$runs" | awk -F '\t' -v w="$w" '$2 == w { print $1 }' | sort -n | tail -n 1)"
    watch_run "$id" "$w" "$label"
  done
}

# ---------- where it stands ----------

fetch
main_version="$(version_at "$REMOTE/main")"
production_version="$(version_at "$REMOTE/production")"
[ -n "$main_version" ] || fail "Couldn't read the version on $REMOTE/main."
release_assets=""
release_exists=0
if release_assets="$(github release view "$tag" --repo "$REPO" --json assets --jq '.assets[].name')"; then
  release_exists=1
elif ! grep -qi 'not found' "$tmp/error"; then
  fail "Couldn't read the release $tag: $(why)"
fi
if [ "$release_exists" = 0 ] && [ "$main_version" != "$version" ] && [ "$production_version" != "$version" ]; then
  newer "$version" "$main_version" || fail "$version isn't newer than main's version, $main_version."
fi
say "Release $tag: main is at ${main_version}, production at ${production_version:-?}$([ "$release_exists" = 1 ] && echo ", and the release exists")."

# ---------- 1 and 2: the bump and its pull request into main ----------

if [ "$release_exists" = 0 ] && [ "$production_version" != "$version" ] && [ "$main_version" != "$version" ]; then
  step "1. The version bump to $version"
  branch="$(git symbolic-ref --quiet --short HEAD)" || fail "This checkout isn't on a branch: run it on the card's branch."
  case "$branch" in main|production) fail "This checkout is on $branch: run it on the card's own branch." ;; esac
  if [ "$(version_at HEAD)" = "$version" ]; then
    say "This branch has the bump to $version already."
  else
    [ -z "$(git status --porcelain --untracked-files=no)" ] || fail "This checkout has uncommitted changes: commit or remove them first."
    git merge-base --is-ancestor HEAD "$REMOTE/main" ||
      fail "$branch has commits main doesn't have: the bump goes on a branch with nothing else (version-only.mjs would refuse it)."
    git merge --quiet --ff-only "$REMOTE/main" || fail "Couldn't bring $branch to main."
    node "$ROOT/scripts/bump-version.mjs" "$version" || fail "The version files couldn't be bumped (above)."
    git add -- "${FILES[@]}"
    git commit --quiet -m "Bump version to $version" || fail "Couldn't commit the bump."
    say "Committed: Bump version to $version ($(git rev-parse --short HEAD))."
  fi
  node "$ROOT/scripts/version-only.mjs" "$REMOTE/main" HEAD || fail "The bump isn't version only (above): it must change the five version files and nothing else."
  if ! GIT_TERMINAL_PROMPT=0 git push --quiet -u "$REMOTE" HEAD 2>"$tmp/error"; then
    case "$(git remote get-url "$REMOTE")" in
      https://github.com/*)
        say "git push over HTTPS failed ($(head -n 1 "$tmp/error")): pushing over SSH."
        git -c url.git@github.com:.insteadOf=https://github.com/ push --quiet -u "$REMOTE" HEAD 2>"$tmp/error" ||
          fail "Couldn't push $branch: $(head -n 1 "$tmp/error")" ;;
      *) fail "Couldn't push $branch: $(head -n 1 "$tmp/error")" ;;
    esac
  fi
  head="$(git rev-parse HEAD)"

  step "2. The bump's pull request into main"
  pr="$(github pr list --repo "$REPO" --head "$branch" --base main --state all --json number,state,title \
    --jq '.[] | select(.title == "Bump version to '"$version"'") | "\(.number) \(.state)"' | head -n 1)" ||
    fail "Couldn't read the pull requests of $branch: $(why)"
  number="${pr%% *}" state="${pr#* }"
  if [ -z "$pr" ] || [ "$state" = CLOSED ]; then
    url="$(github pr create --repo "$REPO" --base main --head "$branch" --title "Bump version to $version" \
      --body "Hersir's version, in its five files.")" || fail "Couldn't open the bump's pull request: $(why)"
    number="${url##*/}" state=OPEN
    say "Opened $url"
  fi
  if [ "$state" != MERGED ]; then
    pr_head="$(github pr view "$number" --repo "$REPO" --json headRefOid --jq .headRefOid)" ||
      fail "Couldn't read pull request #$number: $(why)"
    [ "$pr_head" = "$head" ] || fail "Pull request #$number's head is $pr_head, not this branch's $head: push it, then run this again."
    watch_checks "$head" "the bump's pull request #$number" CI Install
    github pr merge "$number" --repo "$REPO" --merge >/dev/null || fail "Couldn't merge the bump's pull request #$number: $(why)"
    say "Merged #$number into main."
  else
    say "The bump's pull request #$number is merged."
  fi
  fetch
  main_version="$(version_at "$REMOTE/main")"
  [ "$main_version" = "$version" ] || fail "main is at $main_version, not $version, after the bump's merge."
fi

# ---------- 3: the release's pull request, main into production ----------

if [ "$release_exists" = 0 ] && [ "$production_version" != "$version" ]; then
  step "3. The release's pull request, main into production"
  number="$(github pr list --repo "$REPO" --base production --head main --state open --json number --jq '.[0].number // empty')" ||
    fail "Couldn't read the pull requests into production: $(why)"
  if [ -z "$number" ]; then
    body="Hersir $version."
    if [ -n "$notes" ]; then body="$(grep -v '^[[:space:]]*$' "$notes" | head -n 1)"; fi
    # No label: the repository has no label release, and gh refuses one it doesn't have.
    url="$(github pr create --repo "$REPO" --base production --head main --title "Release $tag" --body "$body")" ||
      fail "Couldn't open the release's pull request: $(why)"
    number="${url##*/}"
    say "Opened $url"
  fi
  head="$(github pr view "$number" --repo "$REPO" --json headRefOid --jq .headRefOid)" || fail "Couldn't read pull request #$number: $(why)"
  git cat-file -e "$head^{commit}" 2>/dev/null || fetch
  [ "$(version_at "$head")" = "$version" ] || fail "The release's pull request #$number has $head, which isn't at $version."
  watch_checks "$head" "the release's pull request #$number" CI Install
  github pr merge "$number" --repo "$REPO" --merge >/dev/null || fail "Couldn't merge the release's pull request #$number: $(why)"
  say "Merged #$number into production, with a merge commit."
  fetch
  production_version="$(version_at "$REMOTE/production")"
  [ "$production_version" = "$version" ] || fail "production is at $production_version, not $version, after the merge."
fi

# ---------- 4: the release ----------

if [ "$release_exists" = 0 ]; then
  step "4. The release $tag on production"
  [ -n "$notes" ] || fail "Give the release's notes to create it: scripts/release.sh $version --notes <notes.md> (docs/RELEASING.md, Release notes)."
  discussion=()
  if [ "$(github repo view "$REPO" --json hasDiscussionsEnabled --jq .hasDiscussionsEnabled 2>/dev/null || true)" = true ]; then
    discussion=(--discussion-category Announcements)
  else
    say "The repository has no Discussions, so the release isn't posted in Announcements."
  fi
  github release create "$tag" --repo "$REPO" --target production --title "$tag" --notes-file "$notes" --generate-notes \
    ${discussion[@]+"${discussion[@]}"} >/dev/null || fail "Couldn't create the release $tag: $(why)"
  say "Created the release $tag."
  release_assets=""
fi

# ---------- 5: Release builds' files ----------

archives=("hersir-$version-linux-x86_64.tar.gz" "hersir-$version-macos-arm64.tar.gz" "hersir-$version-windows-x86_64.zip"
  "hersir-web-$version.zip" SHA256SUMS)
has_all() {
  local file
  for file in "${archives[@]}"; do
    printf '%s\n' "$release_assets" | grep -qxF "$file" || return 1
  done
}
if ! has_all; then
  step "5. Release builds for $tag"
  deadline=$((SECONDS + FIND))
  while :; do
    run="$(github run list --repo "$REPO" --workflow release-builds.yml --event release --limit 20 \
      --json databaseId,headBranch --jq '.[] | select(.headBranch == "'"$tag"'") | .databaseId' | head -n 1)" ||
      fail "Couldn't read Release builds' runs: $(why)"
    [ -z "$run" ] || break
    [ "$SECONDS" -lt "$deadline" ] || fail "Release builds has no run for $tag after $FIND seconds: gh run list --workflow release-builds.yml --repo $REPO."
    sleep "$POLL"
  done
  watch_run "$run" "Release builds" "the release $tag"
  release_assets="$(github release view "$tag" --repo "$REPO" --json assets --jq '.assets[].name')" ||
    fail "Couldn't read the release $tag: $(why)"
  has_all || fail "Release builds passed, but the release $tag misses some of ${archives[*]}: see gh release view $tag --repo $REPO."
fi
say "The release $tag has its five files: ${archives[*]}."

# ---------- 6: Jeffrey's one command, or 7: the check after it ----------

sig="hersir-$version.sig"
if ! printf '%s\n' "$release_assets" | grep -qxF "$sig"; then
  step "6. Jeffrey's one command"
  say "$tag is built and waits for its signature. On Jeffrey's own computer, in a checkout of this repository:"
  say ""
  say "  scripts/sign-release.sh $tag"
  say ""
  say "It signs (one y, then the release key's passphrase), approves the deploy of app.hersir.dev and publishes Homebrew"
  say "and Scoop. Then scripts/release.sh $version again checks One-line install."
  exit 0
fi

step "7. The check: One-line install of the signed $tag"
signed_at="$(github release view "$tag" --repo "$REPO" --json assets --jq '.assets[] | select(.name == "'"$sig"'") | .updatedAt')" ||
  fail "Couldn't read the release $tag: $(why)"
deadline=$((SECONDS + FIND))
while :; do
  run="$(github run list --repo "$REPO" --workflow one-line.yml --event workflow_dispatch --limit 10 --json databaseId,createdAt \
    --jq '.[] | select(.createdAt >= "'"$signed_at"'") | .databaseId' | tail -n 1)" || fail "Couldn't read One-line install's runs: $(why)"
  [ -z "$run" ] || break
  [ "$SECONDS" -lt "$deadline" ] ||
    fail "One-line install has no run since $tag was signed: start it with gh workflow run one-line.yml --repo $REPO, then run this again."
  sleep "$POLL"
done
url="$(github run view "$run" --repo "$REPO" --json url --jq .url 2>/dev/null || echo "run $run")"
say "One-line install: $url"
# Linux and Windows are waited for; macOS is reported as it stands (GitHub has few macOS runners).
deadline=$((SECONDS + CHECK))
while :; do
  jobs="$(github run view "$run" --repo "$REPO" --json jobs --jq '.jobs[] | "\(.name)\t\(.status)\t\(.conclusion)"')" ||
    fail "Couldn't read One-line install's jobs: $(why)"
  job_state() { printf '%s\n' "$jobs" | awk -F '\t' -v s="$1" 'index($1, s) { print $2 " " $3; exit }'; }
  linux="$(job_state ubuntu)" windows="$(job_state windows)" macos="$(job_state macos)"
  case "$linux $windows" in completed*completed*) break ;; esac
  [ "$SECONDS" -lt "$deadline" ] || fail "One-line install's Linux or Windows job still runs after $CHECK seconds: $url"
  sleep "$POLL"
done
ok=1
for system in Linux Windows macOS; do
  case "$system" in Linux) s="$linux" ;; Windows) s="$windows" ;; macOS) s="$macos" ;; esac
  case "$s" in
    "completed success") say "  $system: installed $tag with the one line." ;;
    completed*) say "  $system: ${s#completed } ($url)"; [ "$system" = macOS ] || ok=0 ;;
    "") say "  $system: no job"; [ "$system" = macOS ] || ok=0 ;;
    *) say "  $system: still ${s%% *}; it reports when done (gh run watch $run --repo $REPO)." ;;
  esac
done
deploy="$(github run list --repo "$REPO" --workflow deploy-web.yml --limit 20 --json displayTitle,status,conclusion,url \
  --jq '.[] | select(.displayTitle == "Deploy app.hersir.dev '"$tag"'") | "\(.status) \(.conclusion) \(.url)"' 2>/dev/null | head -n 1 || true)"
say "  app.hersir.dev: ${deploy:-no run of Deploy app.hersir.dev $tag}"
[ "$ok" = 1 ] || fail "One-line install didn't install $tag on Linux or Windows (above): a needs_decision with what its log says (gh run view $run --repo $REPO --log-failed)."
say "Done: $tag is released, signed and installs with the one line on Linux and Windows."
