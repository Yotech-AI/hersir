#!/bin/bash
# Signs one of Hersir's releases, on Jeffrey's own computer:   scripts/sign-release.sh vX.Y.Z [--again] [--no-deploy]
#   [--no-packages]
# Run it once Release builds (.github/workflows/release-builds.yml) has uploaded the release's three archives, the PWA's
# zip (hersir-web-X.Y.Z.zip, from GA-401 on) and SHA256SUMS (docs/RELEASING.md, step 5). It signs this message, byte
# for byte, with Hersir's release key: the line "hersir vX.Y.Z <commit>" and a newline, where <commit> is the
# 40-character id of the commit the tag points to, followed by the release's SHA256SUMS exactly as uploaded. The
# signature becomes the release's asset hersir-X.Y.Z.sig, which the one-line install and Update check against the keys
# of release-signers, built into them, before anything of the release runs, and which Deploy app.hersir.dev
# (.github/workflows/deploy-web.yml) checks before it deploys the PWA. Then it starts One-line install
# (.github/workflows/one-line.yml) again.
# The same y then does the rest of the release that is Jeffrey's, in one go (HT-124):
# - it approves the run of Deploy app.hersir.dev for this tag that waits in the environment pwa, with your own gh
#   login (POST actions/runs/<id>/pending_deployments), for a release with the PWA's zip; --no-deploy leaves it out;
# - it publishes the Homebrew formula and the Scoop package, as scripts/packages.sh vX.Y.Z homebrew scoop does (it runs
#   that, with --yes); --no-packages leaves it out.
# A part that fails says so with the command to run by hand, and the rest goes on; the script then ends with 1.
#
# - It signs only the builds Release builds made for production's latest commit: whoever can write the release (a
#   collaborator, an agent's gh login, a run of a changed workflow on another branch) could swap its archives and
#   SHA256SUMS before they are signed. So, before it shows anything to sign: the commit must be production's latest
#   commit; a run of release-builds.yml whose headSha is that commit, for the release or by hand, must have succeeded,
#   with no such run still going; the SHA256SUMS that run made, its artifact, must be the release's, byte for byte; and
#   each of the release's three archives and its PWA's zip, downloaded, must match its line of it (sha256sum -c). A
#   release from before GA-401 has no zip and three lines. --again checks the same.
# - It shows what it signs (the version, the commit with its subject, production, the run and SHA256SUMS) and signs only
#   after y. Before that it stops, with one line that says why, for a version that isn't vX.Y.Z, for a release without
#   SHA256SUMS or one of its archives, or with hersir-X.Y.Z.sig already (--again signs it again and replaces it), and
#   when one of the checks above fails.
# - The key is HERSIR_RELEASE_KEY, by default ~/.ssh/hersir-release. ssh-keygen asks for its passphrase on the
#   terminal: a key without one is refused, and ssh-agent is never used. The private keys never go to GitHub, CI or an
#   agent, and nothing in CI signs.
# - The new signature must check against release-signers before it is uploaded. HERSIR_RELEASE_SIGNERS, a file in the
#   allowed-signers format, replaces release-signers, as it does for the one-line install and Update: for tests, which
#   sign fake releases with a throwaway key, never with Hersir's.
# A bash script for Linux and macOS, also for macOS's own bash 3.2. It needs gh, logged in to GitHub, ssh-keygen, cmp and
# sha256sum (on macOS shasum).

set -euo pipefail

# Every program this script runs (ssh-keygen and gh above all; it needs no git) comes from /usr/bin, on macOS also from
# /opt/homebrew/bin, when it is there, before the other folders on PATH: a program of the same name that something put
# in a folder earlier on PATH (~/.local/bin, say) never sees the release, the key or its passphrase. bash itself is
# /bin/bash, by the first line, for the same reason.
case "$OSTYPE" in
  darwin*) PATH="/usr/bin:/opt/homebrew/bin:$PATH" ;;
  *) PATH="/usr/bin:$PATH" ;;
esac
export PATH
# Never ssh-agent, and never an askpass program: the passphrase goes to ssh-keygen itself, on the terminal. Everything
# from GitHub comes from github.com. Your ssh-agent comes back only for packages.sh's git pushes, after the signing.
agent="${SSH_AUTH_SOCK:-}"
unset SSH_AUTH_SOCK SSH_ASKPASS GH_HOST CDPATH
export SSH_ASKPASS_REQUIRE=never

REPO=Yotech-AI/hersir
NAMESPACE=hersir-release
ROOT="$(cd -P "$(dirname "$0")/.." && pwd)"
NL=$'\n'

say() { printf '%s\n' "$*"; }
# One line that says why, to stderr. Nothing is signed or uploaded after it.
fail() { printf '%s\n' "$*" >&2; exit 1; }

usage() {
  cat <<'USAGE'
Signs Hersir's release vX.Y.Z with Hersir's release key, once Release builds has uploaded its archives and SHA256SUMS.
It signs only production's latest commit, and only the builds a successful Release builds run of that commit made:
  scripts/sign-release.sh vX.Y.Z           shows what it signs, signs after y, uploads hersir-X.Y.Z.sig to the release
                                           and starts One-line install; then approves the release's deploy of
                                           app.hersir.dev (the environment pwa) and publishes Homebrew and Scoop
                                           (scripts/packages.sh vX.Y.Z homebrew scoop)
  scripts/sign-release.sh vX.Y.Z --again   signs it again and replaces the release's hersir-X.Y.Z.sig
  --no-deploy                              doesn't approve the deploy of app.hersir.dev
  --no-packages                            doesn't publish Homebrew and Scoop
Environment: HERSIR_RELEASE_KEY, the private key's file (default ~/.ssh/hersir-release), which must have a passphrase;
HERSIR_RELEASE_SIGNERS, an allowed-signers file instead of release-signers, for tests with a throwaway key.
It needs gh, logged in to GitHub (gh auth login), ssh-keygen, cmp and sha256sum (on macOS shasum).
docs/RELEASING.md, step 5, says when to run it and what it checks.
USAGE
}

no_version="Give the release's version, like v1.2.3: scripts/sign-release.sh vX.Y.Z (see --help)."
[ "$#" -gt 0 ] || fail "$no_version"
tag="" again=0 deploy=1 packages=1
for arg in "$@"; do
  case "$arg" in
    --again) again=1 ;;
    --no-deploy) deploy=0 ;;
    --no-packages) packages=0 ;;
    -h|--help) usage; exit 0 ;;
    -*) fail "$arg isn't an option of sign-release.sh (see --help)." ;;
    *) [ -z "$tag" ] || fail "Give one version, not $tag and $arg."; tag="$arg" ;;
  esac
done
[ -n "$tag" ] || fail "$no_version"
VERSION_RE='^v[0-9]+\.[0-9]+\.[0-9]+$'
[[ $tag =~ $VERSION_RE ]] || fail "$tag isn't a version like v1.2.3, so there is nothing to sign."

version="${tag#v}"
sig="hersir-$version.sig"
archives=("hersir-$version-linux-x86_64.tar.gz" "hersir-$version-macos-arm64.tar.gz" "hersir-$version-windows-x86_64.zip")
web="hersir-web-$version.zip"

command -v ssh-keygen >/dev/null || fail "ssh-keygen isn't installed: it comes with OpenSSH."
command -v cmp >/dev/null || fail "cmp isn't installed: it comes with diffutils."
# sha256sum -c checks the files a sums file names, in the folder it runs in; on macOS shasum -a 256 -c, which reads the
# same lines.
case "$OSTYPE" in
  darwin*) checksum=shasum; check_sums() { shasum -a 256 -c "$1"; } ;;
  *) checksum=sha256sum; check_sums() { sha256sum -c "$1"; } ;;
esac
command -v "$checksum" >/dev/null ||
  fail "$checksum isn't installed, so the release's archives can't be checked against SHA256SUMS."
command -v gh >/dev/null || fail "gh isn't installed: get it from https://cli.github.com, then run gh auth login."
gh auth status --hostname github.com >/dev/null 2>&1 </dev/null ||
  fail "gh isn't logged in to GitHub: run gh auth login, then this again."

# The key: a private key's file with a passphrase. A key that loads with an empty passphrase has none, so anything that
# can read the file could sign with it. (ssh-keygen -Y sign takes a .pub file too, and then signs with the private key
# next to it, which this check wouldn't have seen.)
key="${HERSIR_RELEASE_KEY:-$HOME/.ssh/hersir-release}"
case "$key" in
  *.pub) fail "$key is a public key: HERSIR_RELEASE_KEY names the private key's file." ;;
esac
[ -f "$key" ] || fail "There is no release key at $key: set HERSIR_RELEASE_KEY to its file."
if ssh-keygen -y -P '' -f "$key" >/dev/null 2>&1 </dev/null; then
  fail "The key $key has no passphrase, so it signs nothing: give it one with ssh-keygen -p -f $key."
fi

signers="${HERSIR_RELEASE_SIGNERS:-$ROOT/release-signers}"
[ -f "$signers" ] || fail "There is no $signers to check the signature against."

tmp="$(mktemp -d "${TMPDIR:-/tmp}/hersir-sign.XXXXXX")" || fail "Couldn't make a temp folder."
trap 'rm -rf "$tmp"' EXIT

# gh, which reads nothing from the terminal (the answer and the passphrase are yours), with what it says on a failure
# kept for why. Each call names the release's repository.
github() { gh "$@" </dev/null 2>"$tmp/error"; }
why() {
  local line
  line="$(head -n 1 "$tmp/error" 2>/dev/null || true)"
  printf '%s' "${line:-gh said nothing more}"
}

# The release's assets: its three archives and SHA256SUMS, and its signature only with --again.
assets="$(github release view "$tag" --repo "$REPO" --json assets --jq '.assets[].name')" ||
  fail "Couldn't read the release $tag of $REPO: $(why)"
listed() { case "$NL$assets$NL" in *"$NL$1$NL"*) return 0 ;; esac; return 1; }
for file in "${archives[@]}" SHA256SUMS; do
  listed "$file" ||
    fail "The release $tag has no $file yet: sign it once Release builds has uploaded its builds (gh run list --workflow release-builds.yml)."
done
if listed "$sig" && [ "$again" = 0 ]; then
  fail "The release $tag is signed already ($sig): --again signs it again and replaces it."
fi

# The commit the tag points to, peeled: a release's own tag points to it straight away, an annotated tag through a tag
# object (or a few).
ref="$(github api "repos/$REPO/git/ref/tags/$tag" --jq '.object.type + " " + .object.sha')" ||
  fail "Couldn't read the tag $tag of $REPO: $(why)"
peeled=0
while [ "${ref%% *}" = tag ] && [ "$peeled" -lt 5 ]; do
  peeled=$((peeled + 1))
  ref="$(github api "repos/$REPO/git/tags/${ref#* }" --jq '.object.type + " " + .object.sha')" ||
    fail "Couldn't read the tag $tag of $REPO: $(why)"
done
commit="${ref#* }"
SHA_RE='^[0-9a-f]{40}$'
if [ "${ref%% *}" != commit ] || ! [[ $commit =~ $SHA_RE ]]; then
  fail "The tag $tag doesn't lead to a commit, so there is nothing to sign."
fi
# Its subject, without control characters: an escape sequence in it could make the terminal show something else.
subject="$(github api "repos/$REPO/git/commits/$commit" --jq '.message | split("\n")[0]')" ||
  fail "Couldn't read the commit $commit: $(why)"
subject="$(printf '%s' "$subject" | LC_ALL=C tr -d '\000-\037\177')"
production="$(github api "repos/$REPO/git/ref/heads/production" --jq '.object.sha')" ||
  fail "Couldn't read production's latest commit: $(why)"
[[ $production =~ $SHA_RE ]] || fail "Couldn't read production's latest commit: GitHub gave no commit id."
# Only production's latest commit is signed: a release is a tag on it (docs/RELEASING.md).
[ "$commit" = "$production" ] ||
  fail "The tag $tag is on $commit, not on production's latest commit ($production), so it isn't signed."

github release download "$tag" --repo "$REPO" --pattern SHA256SUMS --dir "$tmp" ||
  fail "Couldn't download the SHA256SUMS of $tag: $(why)"
sums="$tmp/SHA256SUMS"
[ -f "$sums" ] || fail "gh downloaded no SHA256SUMS of $tag."
# SHA256SUMS as Release builds writes it: "<sha256>  <file name>" for each archive, in its order, and nothing else.
# So what the terminal shows below is what gets signed: no other line, and no character a terminal acts on rather than
# shows.
# Since GA-401 a fourth line, the PWA's zip, follows the three archives: it is signed with them, so Deploy app.hersir.dev
# deploys it and every computer checks app.hersir.dev against it. A release from before it has three lines.
bad_sums="The SHA256SUMS of $tag isn't one line per archive, as Release builds writes it, so it isn't signed."
SUM_RE='^[0-9a-f]{64}  (.+)$'
files=("${archives[@]}" "$web")
n=0
while IFS= read -r line || [ -n "$line" ]; do
  if [ "$n" -ge 4 ] || ! [[ $line =~ $SUM_RE ]] || [ "${BASH_REMATCH[1]}" != "${files[$n]}" ]; then
    fail "$bad_sums"
  fi
  sum_lines[$n]="$line"
  n=$((n + 1))
done < "$sums"
[ "$n" = 3 ] || [ "$n" = 4 ] || fail "$bad_sums"
# The files SHA256SUMS names, which the release must have: the three archives, and the PWA's zip when it has its line.
files=("${files[@]:0:$n}")
for file in "${files[@]}"; do
  listed "$file" || fail "The release $tag has no $file, which its SHA256SUMS names, so it isn't signed."
done

# The Release builds run that made these builds: the newest successful run of release-builds.yml whose headSha is the
# commit, started by the release (release) or by hand (workflow_dispatch). Such a run is the commit's own workflow, so a
# run of a changed workflow on another branch doesn't count, nor does a pull request's (its workflow is the merge's with
# its base, whatever its headSha). A run of the commit that is still going replaces the release's builds when it is
# done, so it is signed after that.
runs="$(github run list --workflow release-builds.yml --repo "$REPO" --commit "$commit" --limit 100 \
  --json databaseId,headSha,event,status,conclusion \
  --jq '.[] | select(.headSha == "'"$commit"'" and (.event == "release" or .event == "workflow_dispatch")) | "\(.databaseId) \(.status) \(.conclusion)"')" ||
  fail "Couldn't read the Release builds runs of $commit: $(why)"
run=""
RUN_RE='^([0-9]+) ([a-z_]+) ([a-z_]*)$'
while IFS= read -r line; do
  [ -n "$line" ] || continue
  [[ $line =~ $RUN_RE ]] || fail "Couldn't read the Release builds runs of $commit: GitHub gave something else."
  if [ "${BASH_REMATCH[2]}" != completed ]; then
    fail "Release builds run ${BASH_REMATCH[1]} of $commit, the commit of $tag, is still going: sign $tag once it is done (gh run watch ${BASH_REMATCH[1]} --repo $REPO)."
  fi
  if [ -z "$run" ] && [ "${BASH_REMATCH[3]}" = success ]; then run="${BASH_REMATCH[1]}"; fi
done <<< "$runs"
# Builds on the release without such a run come from somewhere else: a run by hand from main, say. A run on the tag
# replaces them with its own.
[ -n "$run" ] ||
  fail "No Release builds run of $commit, the commit of $tag, succeeded, so $tag isn't signed: gh workflow run release-builds.yml -f tag=$tag --ref $tag builds it on that commit."

# The SHA256SUMS that run made, its artifact, which only the run itself writes, must be the release's, byte for byte:
# the release's could have been replaced since.
mkdir "$tmp/run" "$tmp/release" || fail "Couldn't make a temp folder."
github run download "$run" --repo "$REPO" --name SHA256SUMS --dir "$tmp/run" ||
  fail "Couldn't download the SHA256SUMS of Release builds run $run: $(why)"
[ -f "$tmp/run/SHA256SUMS" ] || fail "gh downloaded no SHA256SUMS of Release builds run $run."
cmp -s "$tmp/run/SHA256SUMS" "$sums" ||
  fail "The SHA256SUMS of $tag isn't the one Release builds run $run made for $commit, so $tag isn't signed."

# And each of the release's archives (and the PWA's zip) must be the one its line names: downloaded, and checked with
# sha256sum -c one line at a time, so that a failure names its archive.
say "Downloading the archives of $tag, to check them against SHA256SUMS."
for file in "${files[@]}"; do
  github release download "$tag" --repo "$REPO" --pattern "$file" --dir "$tmp/release" ||
    fail "Couldn't download $file of $tag: $(why)"
  [ -f "$tmp/release/$file" ] || fail "gh downloaded no $file of $tag."
done
i=0
while [ "$i" -lt "$n" ]; do
  printf '%s\n' "${sum_lines[$i]}" > "$tmp/sum"
  (cd "$tmp/release" && check_sums "$tmp/sum") >/dev/null 2>&1 ||
    fail "The release's ${files[$i]} doesn't match its sum in SHA256SUMS, so $tag isn't signed."
  i=$((i + 1))
done

# The message, byte for byte as the one-line install and Update rebuild it. ssh-keygen writes its signature next to it,
# as hersir-X.Y.Z.sig, the asset's name.
message="$tmp/hersir-$version"
{ printf 'hersir %s %s\n' "$tag" "$commit"; cat "$sums"; } > "$message"

say ""
say "Hersir's release $tag ($REPO)"
say "  Version     $tag"
say "  Commit      $commit ${subject:-(no subject)}"
say "  Production  its latest commit is this one"
say "  Builds      Release builds run $run made SHA256SUMS for this commit, and the archives match it"
say "  SHA256SUMS  ${sum_lines[0]}"
say "              ${sum_lines[1]}"
say "              ${sum_lines[2]}"
if [ "$n" = 4 ]; then
  say "              ${sum_lines[3]}"
  say "  PWA         $web: Deploy app.hersir.dev deploys it once this is signed and you approve it"
fi
say "  Key         $key"
if [ -n "${HERSIR_RELEASE_SIGNERS:-}" ]; then
  say "  Checked by  $signers (HERSIR_RELEASE_SIGNERS), not release-signers"
fi
if listed "$sig"; then
  say "  Replaces    the release's $sig (--again)"
fi
then_do=""
if [ "$deploy" = 1 ] && [ "$n" = 4 ]; then then_do="approves its deploy of app.hersir.dev (pwa)"; fi
if [ "$packages" = 1 ]; then then_do="${then_do:+$then_do, then }publishes Homebrew and Scoop"; fi
if [ -n "$then_do" ]; then
  say "  Then        $then_do"
fi
printf 'Sign %s? [y/N] ' "$tag"
answer=""
read -r answer || true
[ "$answer" = y ] || fail "Nothing is signed: the answer wasn't y."

# ssh-keygen asks for the key's passphrase itself (SSH_AUTH_SOCK is unset above, so ssh-agent is out).
ssh-keygen -Y sign -f "$key" -n "$NAMESPACE" "$message" ||
  fail "ssh-keygen didn't sign $tag with $key (a wrong passphrase?), so nothing is uploaded."
ssh-keygen -Y verify -f "$signers" -I "$NAMESPACE" -n "$NAMESPACE" -s "$message.sig" <"$message" >/dev/null 2>&1 ||
  fail "The new signature doesn't check against $signers, so it isn't uploaded: is $key one of its keys?"

clobber=""
if [ "$again" = 1 ]; then clobber=--clobber; fi
github release upload "$tag" "$message.sig" --repo "$REPO" ${clobber:+"$clobber"} ||
  fail "Couldn't upload $sig to the release $tag: $(why)"
assets="$(github release view "$tag" --repo "$REPO" --json assets --jq '.assets[].name')" ||
  fail "Uploaded $sig, but couldn't read the release $tag again: $(why)"
listed "$sig" || fail "Uploaded $sig, but the release $tag doesn't list it: see gh release view $tag --repo $REPO."

# From here each part that fails says why and the command to run by hand, and the rest goes on: the release is signed.
failed=0
# One-line install installs the latest release with hersir.dev's own lines: now with its signature.
if github workflow run one-line.yml --repo "$REPO"; then
  say "Signed $tag: the release has $sig, and One-line install runs (gh run list --workflow one-line.yml --repo $REPO)."
else
  printf '%s\n' "Signed $tag, but One-line install didn't start: $(why). Start it with gh workflow run one-line.yml --repo $REPO." >&2
  failed=1
fi

# The deploy of app.hersir.dev: the run of Deploy app.hersir.dev for this tag that waits in the environment pwa (a
# release from before the PWA has none), approved with your own gh login. Its job checks the signature first.
approve_by_hand() { # <why> <the command that approves it>, or <why> "" <what to do instead>
  if [ -n "$2" ]; then
    printf '%s\n' "The deploy of app.hersir.dev isn't approved: $1. Approve it by hand: $2" >&2
  else
    printf '%s\n' "The deploy of app.hersir.dev isn't approved: $1. $3" >&2
  fi
  failed=1
}
if [ "$n" = 4 ] && [ "$deploy" = 0 ]; then
  say "The deploy of app.hersir.dev isn't approved (--no-deploy): approve the run Deploy app.hersir.dev $tag in Actions → Review deployments → pwa."
elif [ "$n" = 4 ]; then
  by_hand="gh run list --workflow deploy-web.yml --repo $REPO, then gh api --method POST repos/$REPO/actions/runs/<id>/pending_deployments -F 'environment_ids[]=<the id of pwa>' -f state=approved -f comment='Signed $tag'"
  if ! deploys="$(github run list --workflow deploy-web.yml --repo "$REPO" --limit 30 --json databaseId,displayTitle,status \
    --jq '.[] | select(.displayTitle == "Deploy app.hersir.dev '"$tag"'" and .status == "waiting") | .databaseId')"; then
    approve_by_hand "couldn't read the runs of Deploy app.hersir.dev ($(why))" "$by_hand"
  elif [ -z "$deploys" ]; then
    approve_by_hand "no run of Deploy app.hersir.dev $tag waits for an approval (gh run list --workflow deploy-web.yml --repo $REPO)" "" \
      "Once its run waits, approve it in Actions → Review deployments → pwa. With no run at all, gh workflow run deploy-web.yml --repo $REPO --ref $tag -f tag=$tag starts one, which waits for it too."
  else
    deploy_run="$(printf '%s\n' "$deploys" | head -n 1)"
    by_hand="gh api --method POST repos/$REPO/actions/runs/$deploy_run/pending_deployments -F 'environment_ids[]=<the id of pwa>' -f state=approved -f comment='Signed $tag' (gh api repos/$REPO/actions/runs/$deploy_run/pending_deployments names it)"
    if ! pending="$(github api "repos/$REPO/actions/runs/$deploy_run/pending_deployments" \
      --jq '.[] | select(.environment.name == "pwa") | "\(.environment.id) \(.current_user_can_approve)"')"; then
      approve_by_hand "couldn't read what run $deploy_run waits for ($(why))" "$by_hand"
    elif [ -z "$pending" ]; then
      approve_by_hand "run $deploy_run doesn't wait for the environment pwa" "$by_hand"
    else
      env_id="${pending%% *}" can="${pending#* }"
      by_hand="gh api --method POST repos/$REPO/actions/runs/$deploy_run/pending_deployments -F 'environment_ids[]=$env_id' -f state=approved -f comment='Signed $tag'"
      if [ "$can" != true ]; then
        approve_by_hand "your gh login may not approve the environment pwa" "$by_hand"
      elif github api --method POST "repos/$REPO/actions/runs/$deploy_run/pending_deployments" -F "environment_ids[]=$env_id" \
        -f state=approved -f comment="Signed $tag with scripts/sign-release.sh" >/dev/null; then
        say "Approved the deploy of app.hersir.dev: run $deploy_run deploys $tag now (gh run watch $deploy_run --repo $REPO)."
      else
        approve_by_hand "GitHub refused the approval ($(why))" "$by_hand"
      fi
    fi
  fi
fi

# The packages: Homebrew and Scoop, as scripts/packages.sh publishes them, with this y (--yes). It checks the signature
# itself, shows what changes and publishes only what isn't there yet. Your ssh-agent is back for its pushes.
if [ "$packages" = 0 ]; then
  say "Homebrew and Scoop aren't published (--no-packages): scripts/packages.sh $tag homebrew scoop publishes them."
else
  say ""
  if [ -n "$agent" ]; then export SSH_AUTH_SOCK="$agent"; fi
  if ! /bin/bash "$ROOT/scripts/packages.sh" "$tag" homebrew scoop --yes; then
    printf '%s\n' "Homebrew and Scoop aren't all published (above). Publish them by hand: scripts/packages.sh $tag homebrew scoop" >&2
    failed=1
  fi
  unset SSH_AUTH_SOCK
fi
exit "$failed"
