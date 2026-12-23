# Releasing Hersir

This is how a new version of Hersir reaches the people who use it. It is for people and for agents (the DevOps Agent releases when a card asks for it and names the version).

In short: a release is a GitHub Release with a version tag, `vX.Y.Z`, on the `production` branch, which Jeffrey signs on their own computer with Hersir's release key ([step 5](#making-a-release)). The DevOps Agent makes it with one script, `scripts/release.sh X.Y.Z`, and Jeffrey ends it with one command, `scripts/sign-release.sh vX.Y.Z` ([The release card](#the-release-card)). Every installed Hersir asks GitHub for the latest release. When it finds a newer one that is signed, the sidebar's foot shows **Update to X.Y.Z** above Usage. Hersir updates from Releases only, never from `main`: a merge into `main` reaches people with the next release.

## Branches

| Branch | What it holds | How it changes |
|---|---|---|
| `main` | Development. Cards' branches start here, and their pull requests merge here. | Pull requests, merged on GitHub |
| `production` | The released version: what `install.sh` (Linux and macOS) and `install.ps1` (Windows) install, where release tags point, and where the one-line installs read `scripts/get.sh` and `scripts/get.ps1` from. | Only a pull request from `main`. It is protected: no direct pushes, no force pushes, no deleting. |

## When to release

- When `main` has something worth giving to the people who use Hersir: a finished card or a fix.
- Only when `main` passes everything in CLAUDE.md (`cargo test --workspace`, `npm test`, `npm run build`, `scripts/ui-test.sh`) and builds with `npm run tauri build -- --no-bundle`. A release that doesn't build fails for everyone who presses Update. Their installed Hersir keeps working, but they're stuck on it.
- Only when CI passes on Linux, macOS and Windows. Hersir runs on all three, and each one builds the release from source. CI (`.github/workflows/ci.yml`) runs on every pull request and every push to `main`, and its last check, `CI result`, is the one to read: it is green only when every other check passed, or was skipped as its files didn't change. Its checks show on the pull request:
  - `What to test`, which decides what the systems' checks run (`scripts/docs-only.mjs`, `scripts/tested-on-main.mjs`);
  - `ubuntu-24.04`, `macos-15` and `windows-latest`, which build and test Hersir. The Linux check runs on Jefsev's computer, on `yotech-ci`, the Yotech-AI organisation's self-hosted runner, in a Docker container with 4 CPUs and 6 GB, except for a fork's pull request; while that computer is off, or all three runners with the label `yotech-ci` run other jobs, it waits in GitHub's queue, at most 24 hours ([CI runner](CI.md)). A card's pull request into `main` has no `macos-15`: macOS runs once the merge reaches `main`, and on the release's pull request into `production`. A red `macos-15` on `main` is a red `main`, and becomes a card. A pull request that changes only docs (`docs/`, `design/`, `site/`, Markdown outside `crates/` and `src-tauri/`, and `scripts/*.test.mjs`), none of which a Rust test reads, runs `npm run build` and `npm test`, and skips `cargo build` and `cargo test`;
  - `AUR package changed?`, then `Arch Linux (hersir-bin)`, which builds and installs the AUR package when the pull request changes `packaging/`, `install.sh` or `ci.yml`, and is skipped otherwise, and `Homebrew formula changed?`, then `macOS (Homebrew formula)`, which installs the Homebrew formula from a test build when the pull request changes `packaging/homebrew`, `install.sh` or `ci.yml`, and is skipped otherwise. Likewise `Scoop package changed?`, then `Windows (Scoop)`, which builds Hersir as Release builds does and installs it with Scoop from a local bucket when the pull request changes `packaging/scoop/`, `install.ps1`, `crates/gizai-mcp/Cargo.toml` or `ci.yml`;
  - `CI result`, last.
- Jeffrey decides when to release. An agent releases only when a card asks for it and names the version.

## Choosing the version

Versions are `MAJOR.MINOR.PATCH` and the tag is `v` plus the version: `v0.1.6`. Hersir offers nothing else: no `v0.2.0-beta.1`, no drafts, no pre-releases.

- **PATCH** (0.1.5 → 0.1.6): fixes and small changes.
- **MINOR** (0.1.6 → 0.2.0): new features, and always a change to the database schema (`SCHEMA_VERSION` in `crates/gizai-core/src/db.rs`). The new version upgrades the data, and an older build refuses it afterwards.
- **MAJOR**: when Jeffrey says so.

The new version must be higher than the last release (`gh release list`). Hersir only offers a release that is newer than itself.

## The PWA's one-time setup

Release builds makes the PWA's zip, `hersir-web-X.Y.Z.zip` (step 4), with three of the repository's variables, which Jeffrey sets once, by hand, in GitHub: Settings → Secrets and variables → Actions → Variables. None of them is a secret: each is in the built PWA anyway.

- `HERSIR_WEB_R2`: Hersir Cloud's own R2 endpoint, `https://<account id>.eu.r2.cloudflarestorage.com`, with the id of the Cloudflare account that has Hersir Cloud's R2 storage. The PWA's page connects only to Hersir Cloud and this endpoint.
- `HERSIR_WEB_CLIENT_ID`: the Client ID of Hersir Cloud's Passport client *Hersir web*, which the PWA signs in with: a UUID in lowercase hex. It comes from Hersir Cloud's RUNBOOK, step 8, where `php artisan passport:client --public --name="Hersir web" --redirect_uri=https://app.hersir.dev/callback` makes the client and prints it. `npm run build:web` builds it in as `VITE_HERSIR_WEB_CLIENT_ID`.
- `HERSIR_WEB_VAPID_PUBLIC_KEY`: Hersir Cloud's VAPID public key, which Allow notifications and the PWA's service worker subscribe with: 87 base64url characters starting with `B`. It comes from Hersir Cloud's RUNBOOK, step 9: the `VAPID_PUBLIC_KEY` that `php artisan webpush:vapid --show` prints. Never its `VAPID_PRIVATE_KEY`, which it prints too: only Hersir Cloud's environment has that one. `npm run build:web` builds it in as `VITE_VAPID_PUBLIC_KEY`.

Without one of them, or with one of another form, a release's `build web` stops with one line that names it, its form and where to set it. Once it is set, `gh workflow run release-builds.yml -f tag=vX.Y.Z --ref vX.Y.Z` builds the release again (step 4). A pull request without them builds with a stand-in for each, and a warning: its zip is only for QA, and is never released. After `npm run build:web`, `build web` checks that the page connects only to Hersir Cloud and that R2 endpoint (`scripts/web-release.mjs csp`), and that the client id and the VAPID key are in the build: the page's scripts hold both, and its service worker, `sw.js`, the VAPID key (`scripts/web-release.mjs settings`). So a build that leaves them out can't be released.

A fourth variable is for Teams, and a release builds without it, with a warning:

- `HERSIR_WEB_AUDIT_KEY`: the public key Hersir Cloud signs each workspace's audit log with, base64 of 32 bytes. Hersir Cloud's `php artisan hersir:audit-key` makes the pair and prints it as *Public key for Hersir*; `php artisan hersir:audit-key --show` prints it again on the server. Never the `HERSIR_AUDIT_KEY` it prints too: that private seed looks the same, and what is in this variable ends up in the page. `npm run build:web` builds it in as `VITE_HERSIR_AUDIT_KEY`. Without it the audit page still checks the log's chain, and says that Hersir Cloud's signature can't be checked yet. Set it before Teams is turned on.

## The macOS certificate

Since HT-128 (Jeffrey, 17 Dec 2026) the macOS build is signed with Hersir's own self-signed certificate, not ad hoc. macOS ties a keychain item's **Always Allow** to the app's designated requirement. An ad-hoc signature changes with every build, so after each update Hersir asked for the keychain password again. With one certificate for every build the requirement stays the same, `identifier "dev.hersir.app" and certificate leaf = H"…"`, and Always Allow holds from one update to the next. Only the first update to a signed build asks once more. It is no Apple signature: Gatekeeper knows nothing of it, and there is still no Apple Developer account and no notarization ([Never](#never)).

Jeffrey makes it once, on their own computer (Linux or macOS, with `openssl`), in this order:

1. `scripts/make-macos-signing-cert.sh <folder>`, with a folder outside every repository (it refuses one inside a git checkout). It makes the certificate (common name `Hersir`, code signing, valid 10 years) and writes `hersir-macos-signing.p12`, the same in base64 (`.p12.base64`), its random password (`hersir-macos-signing.password`) and the certificate alone (`.crt`) there, each mode 0600. It never replaces a `.p12` that is there. It writes the requirement every build must have into `macos-signing-requirement`, at the repository's root beside `release-signers`, and prints the commands below, each on a line of its own that works in fish too.
2. The two secrets, which only Release builds and Install read:

   ```sh
   gh secret set MACOS_SIGNING_P12 --repo Yotech-AI/hersir < '<folder>/hersir-macos-signing.p12.base64'
   gh secret set MACOS_SIGNING_PASSWORD --repo Yotech-AI/hersir < '<folder>/hersir-macos-signing.password'
   ```

3. Commit `macos-signing-requirement` and push it.

Keep the folder safe, like the release key: on Jeffrey's computer and in their password manager, never in a repository, on GitHub but for the two secrets, in CI or with an agent.

What the builds do with it (`.github/workflows/builds.yml`, the macOS job, for Release builds and for Install): after `install.sh --build-only` they import the `.p12` into a keychain of the job's own, deleted once the app is signed, also when signing fails. They sign `hersir-mcp` and put it into `Hersir.app` (`target/release/hersir-mcp` is that signed copy), then `hersir` in it and the app, as `dev.hersir.app`, the bundle id in `tauri.conf.json`, without a timestamp or the hardened runtime. Then `codesign --verify --strict`, and the designated requirement, `codesign -d -r-`, which the log shows, must be the one in `macos-signing-requirement`: a build signed with another certificate fails the job. The archive then installs with `install.sh --skip-build`, which keeps a signed `Hersir.app` as it is, and the installed app must still have that requirement.

- **Without the secrets** (a pull request from a fork, or before they are set) the app keeps the ad-hoc signature of its build, and one line in the log says so. A release's builds, and those of the release's pull request into `production` (which the release takes, step 4), stop without them.
- **Not Tauri's own signing** (`APPLE_CERTIFICATE`, `APPLE_SIGNING_IDENTITY`): it signs only what the bundle holds, while `hersir-mcp` goes into the app after the build; it turns on the hardened runtime; and it would sign inside `install.sh --build-only`, which people run themselves too.
- **Still ad hoc:** a build of your own (`install.sh` without a ready-made build, the one line's `--from-source`, an update that builds because there is no build for the system) and the Homebrew formula, which signs the app ad hoc again. Those installs ask for the keychain password after each of their updates.
- **Lost or leaked:** run the script again with a new folder, set both secrets again and commit the new `macos-signing-requirement`. After the next update every Mac asks for the keychain password once more, then Always Allow holds again. A leaked key can sign a program that those Macs let into Hersir's keychain items, so replace it at once and release. The certificate is valid for 10 years: replace it the same way before then.

## Making a release

Replace `X.Y.Z` with the new version.

**In one go (HT-124).** `scripts/release.sh X.Y.Z --notes <notes.md>` does steps 1 to 4 and waits for Release builds' files, then prints Jeffrey's one command, `scripts/sign-release.sh vX.Y.Z`, which does steps 5 and 6. [The release card](#the-release-card) says how the DevOps Agent runs it. The steps below say what each one does, and how to do it by hand.

- It bumps the five version files on the card's branch with `scripts/bump-version.mjs` (no cargo or npm needed), checks them with `scripts/version-only.mjs`, pushes, opens the bump's pull request into `main`, waits for its checks and merges it with a merge commit; then the same for the release's pull request from `main` into `production`; then it creates the release with the notes, waits for Release builds' run, and checks that the release has its five files.
- It waits with `gh run watch --exit-status`, never in a tight loop. A red check stops it with the workflow, the job and its first failing test (or its first error), and the run's address.
- It re-runs a job once (`gh run rerun <id> --failed`), and then watches it again, only when every test the job failed is on the "Fail by chance" list in [AGENTS.md](../AGENTS.md#ci), or when GitHub cancelled the job as no runner took it (`not acquired by Runner`). Anything else stops it.
- Each step first checks whether it is done already, so run after a stop, the same command goes on from where it stopped. Run once the release is signed, it does the last check: One-line install's Linux and Windows jobs must pass; it reports macOS as it stands, without waiting for it, and how the deploy of app.hersir.dev stands.
- Its tests run it with a fake `gh` first on `PATH` and a scratch repository whose `origin` is a local one, never the real GitHub (`HERSIR_RELEASE_REPO`, `HERSIR_RELEASE_REMOTE`, `HERSIR_RELEASE_POLL`, `HERSIR_RELEASE_FIND` and `HERSIR_RELEASE_CHECK`, in its header).

What each step takes when nothing is red: v0.30.0 (HT-119, measured from its runs on 16 and 17 December 2026), and now (HT-124, from those runs' job times):

| Step | v0.30.0 | Now |
|---|---|---|
| 1. The bump's pull request: checks and merge | 7 min, no tests | about 5 min: `npm test` on `ubuntu-24.04` (Version only) |
| A test pinned to the version | red on the release's pull request: a fix card, QA, CI and a merge, 1 h 10 and a night | red on the bump's own pull request, before anything else |
| 2. The release's pull request: CI | 46 min: CI twice on the same commit, `main`'s push run (32 min) and the pull request's | about 2 min: Tested on main takes the green run of the commit before the bump at once |
| 2. The release's pull request: Install | 35 min: its own three builds (11.5 min), then the installs (23 min on macOS) | about 35 min: Release builds' own builds (`builds.yml`), then the installs; the long pole |
| 2. Release builds on the release's pull request | 12 min: the same three builds again | none: Install's builds are Release builds' |
| 4. Release builds on the release | 15 min: the three builds a third time | about 3 min: the pull request's three archives, checked against its `SHA256SUMS`, and the PWA's zip |
| The DevOps Agent | 4 runs, 83 min, 11 M tokens, waiting between steps | 1 run of `scripts/release.sh`, which waits with `gh run watch` |
| 5 and 6. Jeffrey: sign, approve the deploy, publish the packages | two commands and a click in GitHub, missed for 50 min | one command: `scripts/sign-release.sh vX.Y.Z`, one `y` and the key's passphrase |
| One-line install after the signature | Linux and Windows under 1 min, macOS 23 min (waiting for GitHub's API limit) | about 1 min on each: no wait for the limit; the card's check waits for Linux and Windows only |
| From the card's start to Jeffrey's command | several hours | about 45 min: 5 + 1 + 35 + 1 + 3 |

The same tree was built 9 times for v0.30.0 (Install's three ready-made builds, Release builds on the pull request, Release builds on the release) and tested by CI 3 times; now it is built 3 times (Install's, once per system), and tested by CI once in full, by `main`'s push run of the commit before the bump.

**Gotchas:**

- **No `release` label.** The repository has no label `release`, and gh refuses to open a pull request with a label it doesn't have, so neither pull request gets one. GitHub's list under All changes then names the bump and the release's pull request too (`.github/release.yml` leaves out only labelled ones), until Jeffrey makes the label by hand.
- **The deploy approval is in `sign-release.sh` now.** Nobody clicks Review deployments: right after the signature, `sign-release.sh` approves the run of Deploy app.hersir.dev that waits in the environment `pwa`, with Jeffrey's own gh login ([step 5](#making-a-release)). `--no-deploy` leaves it out.
- **The bump goes on a branch with nothing else.** `release.sh` brings the card's branch to `main` first and refuses a branch with commits of its own: `version-only.mjs` would refuse them, and CI and Install would run in full.
- **Tested on main counts the bump's earlier commit only when that commit's push run is green on all three systems.** A merge into `main` cancels `main`'s push run that still runs, so a bump merged right after another card makes CI wait for the bump's own push run, about 30 minutes, as before.
- **The published release takes the pull request's builds only for the same tree.** Another merge into `production`, an Install run that didn't pass, or artifacts older than 90 days: Release builds builds in full, about 15 minutes, and its `What to build` says why.
- **An agent can't push `.github/workflows` over HTTPS** (its login has no workflow scope): a card that changes a workflow says so, with the push over SSH below.

1. **Bump the version** on a branch from `main` with nothing else on it, in all three places (`release.sh` runs `node scripts/bump-version.mjs X.Y.Z`, which changes the five files below exactly as the commands do):
   - `Cargo.toml`: `version` under `[workspace.package]`;
   - `package.json`: `version`;
   - `src-tauri/tauri.conf.json`: `version`.

   Then update the lock files, which carry it too:

   ```sh
   source scripts/env.sh
   cargo update --workspace --offline                        # Cargo.lock: gizai, gizai-agents, gizai-core, gizai-mcp
   npm install --package-lock-only --ignore-scripts --offline # package-lock.json, in two places
   git grep -n 'X.Y.Z' -- Cargo.toml package.json src-tauri/tauri.conf.json Cargo.lock package-lock.json
   ```

   Commit it as `Bump version to X.Y.Z`, push the branch, and open its pull request into `main`, without a label (the repository has no `release` label, and gh refuses one it doesn't have):

   ```sh
   gh pr create --base main --title "Bump version to X.Y.Z" --body "Hersir's version, in its five files."
   ```

   A pull request that changes nothing but the version skips the Rust build and its tests, and runs `npm run build` and `npm test` on `ubuntu-24.04` alone, so a test pinned to the version fails here, on the bump, and not on the release (HT-121). Its checks pass in about 5 minutes: from CI `What to test`, which says Version only, `ubuntu-24.04` (`npm test`) and `windows-latest` (which skips its steps), `AUR package changed?`, `Homebrew formula changed?` and `Scoop package changed?` (and `Arch Linux (hersir-bin)`, `macOS (Homebrew formula)` and `Windows (Scoop)`, skipped) and `CI result`, and from Install `Version only?`, the ready-made builds (`ready-made / build linux-x86_64` and the others, whose steps skip), `signed test release`, the six installs and the three updates from 0.16.0 (step 2 names them), which the bump starts as it changes `src-tauri/tauri.conf.json`. The only Rust test that reads the version files, `version_test`'s `every_version_file_says_the_workspace_version`, checks what `version-only.mjs` checks: the five files say one version. The other Rust tests that read the version compile it in (`env!("CARGO_PKG_VERSION")`) and compare it with what Hersir says, so a bump can't break them: `version_test`'s `the_binary_reports_the_workspace_version`, `ht1_start_test`, `logs_start_test`, `cloud_flow_test`, `ga399_push_test`, `ga401_web_check_test` and `ga386_device_names_test` (which needs 0.22.0 or later) in `src-tauri`, `update_test` in `gizai-agents`, `backups_test` and `templates_test` in `gizai-core`, and `desktop_test` in `gizai-mcp`. Merge it as soon as they report, with a merge commit:

   ```sh
   gh pr view <number> --json statusCheckRollup --jq '.statusCheckRollup[] | "\(.name): \(.status) \(.conclusion)"'
   ```

   Each must say `COMPLETED SUCCESS`, or `COMPLETED SKIPPED` for the skipped ones. The merge starts CI's push run on `main`, which builds and tests the bump in full on `ubuntu-24.04`, `macos-15` and `windows-latest` (about 30 minutes). The release's pull request (step 2) doesn't wait for it: as the bump changes only the version, it takes the green push run of the commit before it on `main`. So open it right away.

   `scripts/version-only.mjs` decides, in CI's `What to test` and in Install's `Version only?` job: only these five files may change (the three above and the two lock files), and in them only Hersir's version, from one old version to one new version everywhere (in `Cargo.lock`, the versions of Hersir's own crates). Before you push, `node scripts/version-only.mjs origin/main HEAD` says the same, or what else changes. A pull request that changes anything else, a dependency in `Cargo.lock` say, gets CI's and Install's full checks, up to about an hour: wait until they all say `COMPLETED SUCCESS` (the Windows install is the slowest). On a failure, don't release: the card goes back to whoever can fix it.

   Hersir checks the bump. An update installs nothing when the release's `Cargo.toml` says another version, and it checks `hersir --version` after installing. A forgotten bump would otherwise offer the same update forever.

2. **Merge `main` into `production`** with a pull request and a merge commit (never squash or rebase), without a label. This pull request is the release's full check: Install builds and installs exactly what goes to production on Linux, macOS and Windows, with Release builds' own builds, and CI takes the result of a push run on `main` that built and tested the same tree on all three (Tested on main), instead of running it all again. Wait for all of it before you merge (`release.sh` watches its runs with `gh run watch --exit-status`):

   ```sh
   gh pr create --base production --head main --title "Release vX.Y.Z" --body "What's in it, in a few lines."
   gh pr view <number> --json statusCheckRollup --jq '.statusCheckRollup[] | "\(.name): \(.status) \(.conclusion)"'
   gh pr merge <number> --merge
   ```

   That's twenty-seven checks:
   - from CI: `What to test`, which finds the push run on `main` to take. When the release's commit only bumps the version over the commit before it on `main` (`scripts/version-only.mjs`), the bump's pull request passed CI, and that earlier commit's push run passed on all three systems, it takes that run at once (`scripts/tested-on-main.mjs bump`). Otherwise it waits until CI's push run on `main` for the release's commit has ended (it started with the last merge into `main`, step 1's), at most 80 minutes; then `ubuntu-24.04`, `macos-15` and `windows-latest`, each of which takes its own job's result in that run, on a Linux runner, so the release never waits for a macOS one: passed, and it says Tested on main and skips its build and tests; failed, cancelled or running again, and it fails and says what to re-run. When `main` has no such run, or the release's merge commit has another tree than `main`, they build and test here in full, about 30 minutes. Then `AUR package changed?` with `Arch Linux (hersir-bin)`, which builds and installs the AUR package when the release changes `packaging/`, `install.sh` or `ci.yml`, and `Homebrew formula changed?` with `macOS (Homebrew formula)`, which builds a test build and installs the Homebrew formula for it (about 25 minutes) when the release changes `packaging/homebrew`, `install.sh` or `ci.yml`, and `Scoop package changed?` with `Windows (Scoop)`, which builds Hersir in full and installs it with Scoop, so it takes longer, when the release changes `packaging/scoop/`, `install.ps1`, `crates/gizai-mcp/Cargo.toml` or `ci.yml`; and `CI result`, green when all of these passed or were skipped as their files didn't change;
   - from Install, which runs as the release changes `src-tauri/tauri.conf.json`: `Version only?`; the release's ready-made builds, which are Release builds' own (`.github/workflows/builds.yml`), of the pull request's head, `main`'s commit: `ready-made / build linux-x86_64`, `ready-made / build macos-arm64`, `ready-made / build windows-x86_64`, `ready-made / build web` and `ready-made / SHA256SUMS`, kept as the run's artifacts (the published release takes the three archives, step 4); and `signed test release`, which signs them with a throwaway key; then six installs through the one line, `install on ubuntu-24.04`, `install on fedora`, `install on archlinux`, `install on opensuse/tumbleweed`, `install on macos-15` and `install on windows-latest`; and three updates, `update from 0.16.0 on ubuntu-24.04`, `update from 0.16.0 on macos-15` and `update from 0.16.0 on windows-latest`, which install Hersir 0.16.0 with its own installer and update it with the release's source as 0.16.0's own update does. Each install takes the ready-made build first, in about a minute, checks that releases whose signature doesn't check install nothing, then builds Hersir in full from source, and again as an update: 25 to 45 minutes in all (the Windows install is the slowest).

   Release builds doesn't run on this pull request any more (HT-124): Install's ready-made builds are its builds, made once. It runs on a pull request into `main` that changes `.github/workflows/release-builds.yml` or `scripts/web-release.mjs`, builds the archives of step 4 there and uploads nothing, with seven checks: `What to build`; from `builds.yml`, under `builds /`, `build linux-x86_64`, `build macos-arm64`, `build windows-x86_64`, `build web` and `SHA256SUMS`; and `upload to the release`, which a pull request skips: `COMPLETED SKIPPED`.

   One-line install doesn't run on this pull request: it would install the published release with production's `get.sh`, nothing of the release; signing it (step 5) starts it.

   Each must say `COMPLETED SUCCESS`, except the package checks, which say `COMPLETED SKIPPED` when the release doesn't change their package: `Arch Linux (hersir-bin)` (the AUR package), `macOS (Homebrew formula)` (the formula) and `Windows (Scoop)` (the Scoop package). `CI result` sums up CI's checks: when it says `COMPLETED SUCCESS`, so did the others, or they were skipped on purpose. A check that is still `IN_PROGRESS` needs a few more minutes; `What to test` waits as long as CI's push run on `main` runs. When a system's check says its job failed or was cancelled on `main`, re-run that run's failed jobs (`gh run rerun <id> --failed`, with the id the check names), and once they pass, this pull request's (`gh run rerun <id> --failed` with its run's id). On a failure, don't release: the card goes back to whoever can fix it.

3. **Create the release** on `production`, with the release card's notes ([Release notes](#release-notes)) above GitHub's list of the merged pull requests:

   ```sh
   gh release create vX.Y.Z --target production --title "vX.Y.Z" --notes-file <notes.md> --generate-notes --discussion-category "Announcements"
   ```

   `release.sh` does this with its `--notes` file once the release's pull request is merged, and leaves `--discussion-category` out while the repository has no Discussions.

   - `<notes.md>` is a file with the card's notes that isn't in git: in a Hersir run, put it in the card's temp folder (`$TMPDIR`, which git leaves out). Never commit it.
   - `--generate-notes` adds GitHub's list of the merged pull requests under the notes, without the ones labelled `release` (`.github/release.yml`); while the repository has no such label, the bump and the release's pull request are in it too.
   - `--discussion-category "Announcements"` also posts the release in the repository's Discussions, under Announcements. It only works once Jeffrey has turned Discussions on (by hand, with that category): until `gh repo view --json hasDiscussionsEnabled --jq .hasDiscussionsEnabled` says `true`, leave `--discussion-category "Announcements"` out.

   Don't add `--draft` or `--prerelease`. Hersir reads GitHub's "latest release", which skips both. Its notes show in Settings → Updates under "What's new in X.Y.Z".

4. **Check it:**

   ```sh
   gh release view vX.Y.Z                                     # not a draft, not a pre-release
   git ls-remote origin refs/tags/vX.Y.Z refs/heads/production # the tag is production's latest commit
   curl -s https://api.github.com/repos/Yotech-AI/hersir/releases/latest | grep '"tag_name"'   # what Hersir reads: vX.Y.Z
   ```

   Publishing the release doesn't start One-line install (`.github/workflows/one-line.yml`) any more: the one line installs only a signed release, so signing it (step 5) starts it. Then hersir.dev's own lines install the new release's ready-made build on Ubuntu 24.04, macOS 15 and Windows, then uninstall it, in a few minutes. A red run is a `needs_decision` with what its log says (`gh run view <id> --log-failed`), not a new release.

   Publishing the release starts Release builds (`.github/workflows/release-builds.yml`) too. Its builds are `.github/workflows/builds.yml`, which Install ran on the release's pull request (step 2). When the release's commit is the merge of that pull request and has the same tree as its head, and that pull request's newest Install run passed and still has its artifacts, `What to build` says so and Release builds takes that run's three archives, each checked against that run's `SHA256SUMS` (HT-124): the app carries no commit id (`src-tauri/build.rs`, `tauri.conf.json` and `hersir --version` have none), so a build of the same tree is the same build. That takes about 3 minutes. Otherwise, and always when it is run by hand, it builds the release's tag with the release's own `install.sh --build-only` on Ubuntu 22.04 (x86_64) and macOS (Apple silicon), and `install.ps1 -BuildOnly` on Windows (x86_64), and checks that each build installs with `--skip-build` (`-SkipBuild`) and says the version: about 15 minutes. Either way it builds the PWA (`npm run build:web`, GA-401) here, as its list names the release's commit, writes a new `SHA256SUMS`, then attaches the five files to the release with the workflow's own token, from a run on the release's own commit, which `sign-release.sh` looks for (step 5). Then its run must be green, and the release must have the five; once Jeffrey has signed it (step 5), it has six:

   ```sh
   gh run list --workflow release-builds.yml --event release --limit 1 --json headBranch,status,conclusion,url   # vX.Y.Z, completed, success
   gh release view vX.Y.Z --json assets --jq '.assets[].name'
   ```

   - `hersir-X.Y.Z-linux-x86_64.tar.gz`, `hersir-X.Y.Z-macos-arm64.tar.gz` and `hersir-X.Y.Z-windows-x86_64.zip`: each holds the files `install.sh --skip-build` (`install.ps1 -SkipBuild`) installs from a build, at the paths the build leaves them: `target/release/hersir` and `target/release/hersir-mcp`, on macOS also `target/release/bundle/macos/Hersir.app`, signed with Hersir's own certificate with `hersir-mcp` in it ([The macOS certificate](#the-macos-certificate)), on Windows the two `.exe` files. Unpacked into the release's source, `--skip-build` installs them as if they had been built there.
   - `hersir-web-X.Y.Z.zip`: the PWA for app.hersir.dev (GA-401), what `npm run build:web` makes, at the zip's root, with `hersir-web.json`, the list of every file it serves with its sha256 (`scripts/web-release.mjs`). Its page connects only to Hersir Cloud and Hersir Cloud's own R2 endpoint, the repository's variable `HERSIR_WEB_R2`, and it signs in and turns notifications on with Hersir Cloud's client id and VAPID public key, the variables `HERSIR_WEB_CLIENT_ID` and `HERSIR_WEB_VAPID_PUBLIC_KEY` ([the PWA's one-time setup](#the-pwas-one-time-setup)): without any of them the release's `build web` stops, and `gh workflow run release-builds.yml -f tag=vX.Y.Z --ref vX.Y.Z` builds it again once it is set. Deploy app.hersir.dev deploys it after step 5.
   - `SHA256SUMS`: one line per archive, `<sha256>  <file name>`, as `sha256sum` writes it, the PWA's zip last. `sha256sum -c SHA256SUMS` checks the four. The signature of step 5 is over it, so it covers the PWA too.
   - `hersir-X.Y.Z.sig`: the release's signature, which step 5 adds.

   The one-line install and Update install this system's build once the release is signed (step 5): they check the signature first, then the build against `SHA256SUMS` ([How Hersir updates itself](#how-hersir-updates-itself)). Without a build for the system, or with one that doesn't match, they build the release's source, as before. A red run is a `needs_decision` with what its log says, not a new release. Without its builds the release has no `SHA256SUMS`, so it can't be signed (step 5): no Hersir offers it, and the one line doesn't install it. Once the cause is fixed, `gh workflow run release-builds.yml -f tag=vX.Y.Z --ref vX.Y.Z` builds the release's tag again, with the release's own workflow, and attaches the five, replacing any it has. Keep `--ref vX.Y.Z`: step 5 signs only the builds of a run on the release's own commit, and a run from `main` (without it) replaces the release's builds with ones step 5 doesn't sign. A release from before this workflow has no workflow of its own to run, so it gets no builds that step 5 signs. New builds make a new `SHA256SUMS`, so a release that was signed already needs signing again, once that run is done: `scripts/sign-release.sh vX.Y.Z --again` (step 5).

   The DevOps Agent's part ends when the builds are uploaded: it asks Jeffrey to sign the release with `needs_decision` and one command, `scripts/sign-release.sh vX.Y.Z`, which also approves its deploy of app.hersir.dev (step 5) and publishes its packages (step 6). It never signs a release, approves a deploy or publishes a package itself.

5. **Sign it.** Jeffrey signs the release on their own computer, in a checkout of this repository, once Release builds has uploaded the five files of step 4. Until then no Hersir offers or installs the release.

   ```sh
   scripts/sign-release.sh vX.Y.Z
   ```

   - It reads the release from GitHub: its assets, the commit its tag points to and `production`'s latest commit. It stops, and says why, when the release has no `SHA256SUMS` or misses one of its three archives, or has `hersir-X.Y.Z.sig` already: `--again` signs it again and replaces it.
   - It signs only the builds Release builds made for `production`'s latest commit: anyone who can write the release (a collaborator, an agent's `gh` login, a run of a changed workflow on another branch) could swap its archives and `SHA256SUMS` before it is signed. So before it shows anything to sign, it checks all of this, and when one fails it stops with one line that says why and signs nothing:
     - The tag's commit is `production`'s latest commit.
     - A run of Release builds whose `headSha` is that commit, started by the release or by hand, succeeded, and no such run is still going. Such a run is the commit's own workflow; a pull request's run doesn't count. A run by hand counts only on the tag, `--ref vX.Y.Z` (step 4).
     - The `SHA256SUMS` the newest of those runs made, its artifact, is the release's `SHA256SUMS`, byte for byte.
     - Each of the release's three archives, and its PWA's zip, `hersir-web-X.Y.Z.zip`, downloaded, matches its line of that `SHA256SUMS`, with `sha256sum -c` (on macOS `shasum -a 256 -c`). The zip's line comes last; a release from before GA-401 has none, and signs with the three.

     `--again` checks the same. A run's artifacts expire, after 90 days by default: to sign a release again after that, run Release builds on its tag again first (step 4).
   - It shows what it signs: the version, the commit with its subject, that it is `production`'s latest commit, the Release builds run, and `SHA256SUMS`. Then it asks `Sign vX.Y.Z? [y/N]`, and after `y` ssh-keygen asks for the release key's passphrase.
   - What it signs, with `ssh-keygen -Y sign -n hersir-release` and the key in `HERSIR_RELEASE_KEY` (default `~/.ssh/hersir-release`), is this message, byte for byte: the line `hersir vX.Y.Z <commit>` and a newline, where `<commit>` is the 40-character id of the commit the tag points to, followed by the release's `SHA256SUMS` exactly as uploaded.
   - Before `Sign vX.Y.Z? [y/N]` it says what the same `y` does next: it approves the deploy of app.hersir.dev (below) and publishes Homebrew and Scoop (step 6). `--no-deploy` and `--no-packages` leave one out. From the signature on, a part that fails says so with the command to run by hand, the rest goes on, and the script ends with 1.
   - It checks the new signature against `release-signers`, uploads it as the release's sixth asset, `hersir-X.Y.Z.sig`, checks that the release lists it, and starts One-line install, which must then be green on Linux and Windows; macOS is reported when it is done (`scripts/release.sh X.Y.Z` run again checks it):

     ```sh
     gh run list --workflow one-line.yml --event workflow_dispatch --limit 1 --json headBranch,status,conclusion,url   # main, completed, success
     ```

   The keys are in [`release-signers`](../release-signers), at the repository's root, in OpenSSH's allowed-signers format: Jeffrey's release key, which signs every release, and a spare, kept offline, which signs only when the first is lost or leaked. The one-line install and Update carry the same two lines built in, and never take keys from a release. Before anything of a release runs (its `install.sh` or `install.ps1`, a build or a downloaded archive), they check `hersir-X.Y.Z.sig` against those keys, over that message with the commit of the tag as they fetched it. No signature, one that doesn't check, another key or another commit: nothing is installed, one line says why, and an installed Hersir stays as it is. Only then is an archive checked against `SHA256SUMS`. Update doesn't offer a release without its signature, and the one-line install says `vX.Y.Z isn't signed yet: try again in a few minutes.` For tests, `HERSIR_RELEASE_SIGNERS`, a file in the same format, replaces the built-in keys (and `release-signers` in `scripts/sign-release.sh`): CI and QA sign fake releases with a throwaway key, never with Jeffrey's.

   Once it is signed, every installed Hersir sees the release within six hours, or at once with Settings → Updates → Check now.

   **Then approve the deploy of app.hersir.dev**, the PWA (GA-401), for a release with `hersir-web-X.Y.Z.zip`: `sign-release.sh` does it right after the signature (HT-124). Publishing the release started Deploy app.hersir.dev (`.github/workflows/deploy-web.yml`): its job `deploy-web` waits for Jeffrey in the GitHub environment `pwa`. `sign-release.sh` finds the run `Deploy app.hersir.dev vX.Y.Z` that waits, and approves its pending deployment for `pwa` with Jeffrey's own gh login, only once the release is signed:

   ```sh
   gh api --method POST repos/Yotech-AI/hersir/actions/runs/<id>/pending_deployments -F 'environment_ids[]=<the id of pwa>' -f state=approved -f comment='Signed vX.Y.Z'
   ```

   With `--no-deploy`, or when it can't (no such run waits yet, or the login may not approve `pwa`), it says so with that command, and Jeffrey approves it by hand: that command, or Actions → Deploy app.hersir.dev → the run `Deploy app.hersir.dev vX.Y.Z` → Review deployments → `pwa` → Approve and deploy. Nothing else deploys app.hersir.dev, and no agent approves it.

   ```sh
   gh run list --workflow deploy-web.yml --limit 1 --json displayTitle,status,conclusion,url   # Deploy app.hersir.dev vX.Y.Z: waiting, then completed, success
   ```

   - Before it deploys anything, it checks the release's signature against `release-signers` at the tag's commit, with `ssh-keygen -Y verify -I hersir-release -n hersir-release` over the message above; that the signed `SHA256SUMS` has one line for `hersir-web-X.Y.Z.zip`, which the zip matches; and that the zip, unpacked, holds exactly the files its list, `hersir-web.json`, names, each with its sha256, of this version and commit (`scripts/web-release.mjs`). When one fails it deploys nothing and one line says why. Approved before the signature, it says `vX.Y.Z isn't signed yet`: once it is, run the job again (Re-run jobs, which asks for the approval again).
   - Then it deploys those files as Workers static assets, with no Worker code, to the Worker `hersir-web` on `app.hersir.dev` (`scripts/deploy-web/wrangler.jsonc`, with wrangler pinned by its `package-lock.json`), with the environment's secrets `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`, and checks that `https://app.hersir.dev/hersir-web.json` and the page at `/` are this release's. A red run is a `needs_decision` with what its log says, not a new release.
   - By hand, for a release that has its zip: `gh workflow run deploy-web.yml --ref vX.Y.Z -f tag=vX.Y.Z`, which waits for the approval too; with `-f dry_run=true` it checks everything and stops before Cloudflare. Deploying an older release puts app.hersir.dev back to it.
   - Every computer with *Use from other devices* on checks once a day that app.hersir.dev serves exactly the files of the signed release its list names (`src-tauri/src/remote/check_web.rs`). When it doesn't, Settings → Hersir Cloud says `app.hersir.dev serves files that aren't in Hersir X.Y.Z's signed release. Remove your phones until this is explained.` So a release whose builds are made again after it is signed and deployed (step 4) makes those computers say so until it is signed again (`--again`) and deployed again.

6. **Publish the packages.** Right after signing, `sign-release.sh` publishes the release's packages, on Jeffrey's own computer, in the same checkout of this repository: it runs `scripts/packages.sh vX.Y.Z homebrew scoop --yes`, as its own `y` covers them (`--yes` still shows what changes first). By hand, after `--no-packages` or a part that failed, Jeffrey runs the same without `--yes`. Today that is the formula `hersir` in the Homebrew tap `yotech-ai/tap`, for Macs with Apple silicon, and `hersir` in the Scoop bucket `Yotech-AI/scoop-bucket`, for Windows ([`packaging/`](../packaging/README.md)). `hersir-bin` on the AUR, for Arch Linux and Omarchy, isn't published yet: the AUR has paused new accounts, so there is no AUR account to publish it with.

   ```sh
   scripts/packages.sh vX.Y.Z homebrew scoop
   ```

   Until there is an AUR account, name the packages, as here. Without package names, the run stops at the AUR's clone and publishes nothing: it says `Couldn't clone ssh://aur@aur.archlinux.org/hersir-bin.git, so nothing is published:` and why. Once there is an account, `scripts/packages.sh vX.Y.Z` publishes all three.

   - It reads the release from GitHub and checks `hersir-X.Y.Z.sig` with `ssh-keygen -Y verify -f release-signers -I hersir-release -n hersir-release`, over the message of step 5 with the commit the tag points to now. No `hersir-X.Y.Z.sig`, a signature by another key, a changed `SHA256SUMS`, the tag on another commit, or a draft: nothing is published, and one line says why.
   - It takes each archive's sha256 only from that signed `SHA256SUMS`, and fills the version, the sha256 and the commit into each package: for the AUR, `hersir-bin`'s `PKGBUILD` and `.SRCINFO`; for Homebrew, the formula's `url` (the release's `hersir-X.Y.Z-macos-arm64.tar.gz`) and `sha256`. The AUR package's launcher, desktop entry and icons come from that commit, by its id, with their sha256s from git.
   - It shows what changes against each package's repository, asks `Publish vX.Y.Z? [y/N]`, and after `y` pushes `hersir-bin` to `ssh://aur@aur.archlinux.org/hersir-bin.git` with Jeffrey's own AUR key, and the formula, as `Formula/hersir.rb` with the tap's `README.md` and `LICENSE`, to `main` of `https://github.com/Yotech-AI/homebrew-tap.git` with Jeffrey's own git login for GitHub, the one `git push` uses. Any other answer publishes nothing. Run again for the same release, it publishes nothing; with other packaging files, it publishes the release as the package's next `pkgrel`, or the formula's next `revision`.
   - Then https://github.com/Yotech-AI/homebrew-tap shows the formula, and `brew update && brew upgrade hersir` updates it. Once the AUR package is published, https://aur.archlinux.org/packages/hersir-bin shows its version, and `yay -Syu` updates it. If a push fails, the release still stands: run the script again, which publishes only what isn't there yet. `scripts/packages.sh vX.Y.Z aur`, `homebrew` or `scoop` publishes that one alone.
   - For Scoop, it writes the version, the address of `hersir-X.Y.Z-windows-x86_64.zip` and the zip's sha256 into `packaging/scoop/hersir.json`, and puts that into a copy of the bucket's `main`, fetched from `https://github.com/Yotech-AI/scoop-bucket.git`, as `bucket/hersir.json`, with `scripts/hersir-shortcut.ps1`, the bucket's README and the licence, and nothing else. After `y` it pushes the bucket's `main` with gh's GitHub login. Then `scoop update; scoop update hersir` updates it. A bucket at a newer version publishes nothing, and run again for the same release, with the same files, it publishes nothing.

   There is no AUR account yet: the AUR has paused new accounts (its registration page says it is temporarily closed), with no date. Once it takes them again, the AUR account and its SSH key are to be Jeffrey's own, made by hand once: the key with a passphrase, only on their computer, and in `~/.ssh/config` as the key for `Host aur.archlinux.org`. Nothing reserves `hersir-bin` until the first push, which the script makes for any release from 0.17.0 on. The tap is a public repository Jeffrey made by hand once, `Yotech-AI/homebrew-tap`, with `main` protected against force pushes and no Actions secrets; the script's first push puts the formula in it. Tests run the script with a throwaway key in `HERSIR_RELEASE_SIGNERS` and local repositories in `HERSIR_AUR_REPO`, `HERSIR_TAP_REPO` and `HERSIR_SOURCE_REPO`, never against the AUR or the tap, or with Jeffrey's keys.

   The bucket, `Yotech-AI/scoop-bucket`, is Jeffrey's to make by hand once: a public repository, `main` protected against force pushes, no Actions secrets. The script's first run for a release puts the manifest there; until the bucket exists, a run for all the packages stops before it publishes anything, and `scripts/packages.sh vX.Y.Z aur homebrew` publishes the AUR and the tap alone. Don't publish 0.18.1 or an earlier release to the bucket: their `hersir-mcp.exe` needs the Visual C++ Redistributable's `VCRUNTIME140.dll`, and only later builds carry their C runtime. Tests put a local repository in `HERSIR_SCOOP_REPO`, never the bucket.

If `git push` asks for a username (the remote is an https address and git has no login for it), push over SSH with your keys:

```sh
git -c url.git@github.com:.insteadOf=https://github.com/ push -u origin HEAD
```

## The release card

A release card names the version, and has the release's notes in its description ([Release notes](#release-notes)). Jeffrey starts the DevOps Agent on it, which is the OK to release. The card's text for the DevOps Agent:

> Release Hersir X.Y.Z (docs/RELEASING.md, The release card).
>
> 1. Copy the card's notes into `$TMPDIR/notes.md`, with the Update line and the All changes heading when they're missing ([Release notes](#release-notes)). When the card has no "What's new", write one from the merged pull requests and end with `needs_decision` instead, so no notes go out unread.
> 2. In the card's worktree, on the card's branch, with nothing else on it: `source scripts/env.sh`, then `scripts/release.sh X.Y.Z --notes "$TMPDIR/notes.md"`. It bumps, opens and merges both pull requests, creates the release and waits for its builds. When it stops on a red check, it names the job and the first failing test: a fix that is this card's, make it and run the same command again, which goes on from where it stopped; anything else, end with `needs_decision` and what it said.
> 3. When it prints Jeffrey's one command, end with `needs_decision`, and that command in `run_for_me`: `cd <this worktree's full path> && scripts/sign-release.sh vX.Y.Z`. It signs (one `y` and the release key's passphrase), approves the deploy of app.hersir.dev and publishes Homebrew and Scoop.
> 4. When Jeffrey continues the run, the check: `scripts/release.sh X.Y.Z` again. It waits for One-line install's Linux and Windows jobs, which must be green, and reports macOS as it stands, and the deploy of app.hersir.dev. Done when Linux and Windows are green; a red one is a `needs_decision` with what its log says (`gh run view <id> --log-failed`), not a new release.

## Release notes

A release's notes say what's new for the people who use Hersir. They show on the release's page, in Discussions → Announcements, and in Settings → Updates under "What's new in X.Y.Z", which shows their first 20,000 characters: so the notes come first, and GitHub's list after them.

**The format,** in this order:

1. **A share line:** one sentence with Hersir, the version and what matters most in it, which reads well on its own when someone shares the release.
2. **What's new:** at most six bullets, each starting with a few words in bold, about what changed for the person using Hersir. Fixes go together in a last bullet, **Fixed:**.
3. **Update:** one line on how to update.
4. **All changes:** a heading, with GitHub's list of the merged pull requests under it, which `--generate-notes` adds.

**A sample,** written from v0.11.0's pull requests:

```markdown
Hersir 0.11.0 installs with one line on Linux, macOS and Windows, and is now open source under the Apache License 2.0.

## What's new

- **Install with one line.** `curl -fsSL https://hersir.dev/install.sh | sh` on Linux and macOS, or `irm https://hersir.dev/install.ps1 | iex` in PowerShell on Windows 11. Run it again to update.
- **Apache-2.0.** Hersir's licence is now the Apache License 2.0. Releases before it stay under MIT.
- **The Chief can update a linked folder with uncommitted changes:** after your yes, it puts them in git's stash first.
- **The chat says when an answer is done** after your last Approve or Discard.
- **Fixed:** long card titles no longer run over the rows in the folder picker and the sidebar's Editor list, a folder you open again keeps its place, and the sidebar's + and caret are centred.

**Update:** press Update to 0.11.0 above Company in the sidebar, or Settings → Updates → Check now.

## All changes
```

**Who writes them:**

1. **The Chief drafts** the share line and "What's new" in the release card's description, from the cards in Done since the last release. It knows the board and writes for people.
2. **Jeffrey edits them, or leaves them as they are, and starts the DevOps Agent.** Starting it is his OK to release, as always.
3. **The DevOps Agent** copies the notes from the card into `<notes.md>` (step 3), outside the repository's files, adds the format's Update line and All changes heading when they're missing, and publishes with `scripts/release.sh X.Y.Z --notes <notes.md>` ([The release card](#the-release-card)). When the card has no "What's new", it writes one from the merged pull requests and stops with `needs_decision`, so no notes go out unread.

**A release that takes something away** says where to find it now, in a section after What's new. The first release after 0.24.0 takes the Inbox, New task, the list of chats, Hersir's own MCP servers and tool rules, and the terminal app away (the plan "Hersir, trimmed"): its notes get the section **What left Hersir, and where to find it now**, with the table in [docs/install.md](install.md#what-left-hersir-and-where-to-find-it-now).

## Never

- **Never move or delete a released tag, and never reuse a version.** An installed Hersir may have fetched it already. A mistake gets fixed with the next patch version.
- **Never push to `production` directly or force a push.** Only the pull request from `main` changes it.
- **Never tag `main` or a card's branch.** Release tags point at `production`.
- **Nothing signed beyond Hersir's own release key, the build's own signature and Hersir's own macOS certificate, and never an account or a bought certificate.** Every release is signed with Hersir's release key, on Jeffrey's computer (step 5), and the one-line install and Update check that signature. Release builds (`.github/workflows/release-builds.yml`) attaches ready-made builds to every release: the release's own installers build them on GitHub's runners (step 4). On macOS, `Hersir.app` is signed with Hersir's own self-signed certificate, so the keychain's Always Allow holds across updates ([The macOS certificate](#the-macos-certificate)). Nothing else in them is signed beyond what the build does itself, and a build without that certificate's secrets has only that: on macOS, the ad-hoc signature every Apple silicon build has. No Apple or Microsoft signature: there is no Apple Developer account and no Windows certificate, so never set up an account or buy a certificate for it. Never offer the builds as browser downloads either: a browser marks what it downloads, and Gatekeeper and SmartScreen stop an app with that mark that Apple or Microsoft hasn't signed. Installers and Apple's and Microsoft's signatures come later, when Hersir has paid features.
- **Packages only from `scripts/packages.sh`, run by Jeffrey after signing.** Never CI and never an agent: the AUR key stays on Jeffrey's computer, and no publishing key goes to GitHub or CI. Nothing else writes a release into a package, no `brew bump-formula-pr` and no workflow in the tap either, and an unsigned release never reaches one. So the Scoop manifest has no `checkver` or `autoupdate`, and no Excavator or other bot runs on the bucket.
- **The release keys stay on Jeffrey's computer.** The private keys of `release-signers` are on Jeffrey's computer and in their password manager, never on GitHub, in CI, in Hersir's data or with an agent, and they are never loaded into ssh-agent. Nothing in CI signs, and no agent signs a release. A lost or leaked key: the next release is signed with the spare, and its Hersir carries a new `release-signers`, without that key.

## How Hersir updates itself

Every release must keep this working, because the Hersir that updates runs the **new** release's installer: `install.sh` on Linux and macOS, `install.ps1` on Windows.

- **The check.**
  - It runs 20 seconds after Hersir starts (when it is due), then every six hours while Settings → Updates → "Check for new releases automatically" is on. A check that didn't work tries again after an hour. Check now asks at any time.
  - It reads `https://api.github.com/repos/Yotech-AI/hersir/releases/latest` with curl, without a login. GitHub allows 60 such requests an hour per network, which is plenty.
  - GitHub's answer lists the files attached to the release (`assets`, each with its `name` and `browser_download_url`). Only a release that has its signature, `hersir-X.Y.Z.sig`, is offered. One without it isn't, and Settings → Updates says `vX.Y.Z is out, but not signed yet.` until Jeffrey has signed it ([Making a release](#making-a-release), step 5) and a check finds it signed.
  - Nothing about the person or their work is sent.
- **The notice.** When the latest release is newer than the Hersir that runs, and signed, the sidebar's foot shows "Update to X.Y.Z" above Usage. Settings → Updates shows the same, with the release notes.
- **The update.** Pressing it runs these steps. Every command's output, and each check, goes to `<data folder>/update/update.log`.
  1. **Get the source:** a shallow fetch of the tag `vX.Y.Z` only, into `<data folder>/update/source`. git works only in that folder's own repository. The folder is kept with its `target/`, so a later build from source is faster.
  2. **Check the signature,** before anything of the release runs: its installer, a build or its ready-made build. Hersir downloads `hersir-X.Y.Z.sig` and `SHA256SUMS` with curl into `<data folder>/update/`, and checks in Hersir itself (the `ssh-key` crate, never a program from PATH) that one of the keys built into Hersir from `release-signers` signed the release's message ([Making a release](#making-a-release), step 5): the line `hersir vX.Y.Z <commit>` and a newline, then `SHA256SUMS`, where `<commit>` is the commit of the tag as fetched (`refs/tags/vX.Y.Z^{commit}`, which the source must be at). No `.sig`, a signature that doesn't check (a changed `SHA256SUMS`, a tag on another commit) or one by another key: nothing builds or installs, the installed Hersir stays as it is, and Settings → Updates says why in one line.
  3. **Check the version:** the source's `Cargo.toml` must say `X.Y.Z`.
  4. **Download the build:** when the release has this system's archive (`hersir-X.Y.Z-linux-x86_64.tar.gz`, `hersir-X.Y.Z-macos-arm64.tar.gz` or `hersir-X.Y.Z-windows-x86_64.zip`), Hersir downloads it with curl into `<data folder>/update/` and checks its sha256 against the signed `SHA256SUMS`. It unpacks it in Hersir itself, only files under `target/release`, into `<data folder>/update/source`, where each one replaces the one of its name, and the unpacked `target/release/hersir --version` must say `hersir X.Y.Z`. No `cargo` or `npm` runs. The progress says Downloading X.Y.Z, and Stop ends it.
  5. **Or build:** when the release has no archive for this system (an Intel Mac, Linux on arm64, a release without builds), the download fails, the checksum is wrong or the unpacked build doesn't run here, Hersir builds the checked source as before, and Settings → Updates says why. The build is the release's own `./install.sh --build-only`, at low CPU priority, and Hersir stays usable meanwhile. On Windows: `.\install.ps1 -BuildOnly`, run with Windows PowerShell (`-ExecutionPolicy Bypass`, as the script isn't signed with a certificate), at below-normal priority.
  6. **Back up the data:** `<data folder>/backups/hersir-before-update-<time>.db`.
  7. **Install:** the release's own `./install.sh --skip-build`, with the prefix the running Hersir was installed into (usually `~/.local`) in `HERSIR_PREFIX` and `GIZAI_PREFIX` (its name before 0.17.0), and `XDG_DATA_HOME` set to `<prefix>/share`. So the desktop entry and icons go with the install: `~/.local/share` for the usual one, and never over yours for a test's scratch prefix. The installer backs up the data folder there again with the new build, then replaces the programs with a rename. That is the folder Hersir uses ([Your data](install.md#your-data)): `<prefix>/share/hersir`, or `<prefix>/share/gizai` of an install from before 0.17.0 when it holds `gizai.db` and there is no hersir folder. The installer gets neither `HERSIR_DATA_DIR` nor `GIZAI_DATA_DIR`.
     - macOS: the same `install.sh`. It backs up `~/Library/Application Support/Hersir`, or `~/Library/Application Support/Gizai` by the same rule, and replaces `Hersir.app` in `<prefix>/lib/hersir` with a rename.
     - Windows: `.\install.ps1 -SkipBuild` with the prefix (usually `%LOCALAPPDATA%\Programs\Hersir`). It backs up `%APPDATA%\Hersir`, or `%APPDATA%\Gizai` by the same rule. Windows can't overwrite a program that runs, so it renames the running `hersir.exe` and `hersir-mcp.exe` aside (`.hersir.exe.old.<pid>`), moves the new ones in, and removes the old ones at the next install.
     - An install from before 0.17.0 is updated where it is, in `<prefix>/lib/gizai` (Windows: `%LOCALAPPDATA%\Programs\Gizai`), and keeps its gizai names as links to the new programs (copies on Windows): [PLATFORMS.md](PLATFORMS.md#install-update-and-ci) says how.
  8. **Check:** `hersir --version` of the installed program must say `hersir X.Y.Z`; an update reads the second word (0.16.0's own update reads `gizai --version`, which says `hersir X.Y.Z` too from 0.17.0 on). Then the notice offers **Restart to use X.Y.Z**. Restart quits Hersir the usual way (agents at work are stopped first) and starts the installed one: `hersir-launch`, on Windows `hersir.exe`.
- **When a step fails,** nothing installed changes: the notice says the update failed, and Settings → Updates says why, with the end of the output, the log and Try again.
  - The installed version decides. When the installer fails after the new programs are in place (the icons, say), the update counts as installed, with what the installer said.
  - Only an install that stopped between its renames (seconds) can leave a mix. Settings → Updates then says to try again or to run `./install.sh`.
- **Stop** ends the update while it gets the source, checks the signature, downloads or builds. Quitting Hersir does that too. A download that stopped is removed; the source and a build so far are kept.
- **So `install.sh` must keep these working:** `--build-only`, `--skip-build` (also from a release's archive unpacked into its source, as Release builds checks), `HERSIR_PREFIX`, `GIZAI_PREFIX` (what 0.16.0 and older set) and `XDG_DATA_HOME`, with macOS's own bash 3.2 and BSD tools too. **And `install.ps1`:** `-BuildOnly`, `-SkipBuild`, `HERSIR_PREFIX` and `GIZAI_PREFIX`, with Windows PowerShell 5.1 (what an update runs) and PowerShell 7. And for 0.16.0's own update, which can't change any more: after an install into its prefix, `<prefix>/lib/gizai/gizai --version` (`<prefix>\gizai.exe --version`) says the new version as its second word, and `<prefix>/lib/gizai/gizai-launch` starts the new Hersir. CI checks that both scripts parse and that their checks (`--check`, `-Check`) pass, and Install's update from 0.16.0 job runs that update on each system.
- **The one-line installs run the release's installer too.** `scripts/get.sh` (`curl -fsSL https://hersir.dev/install.sh | sh`) and `scripts/get.ps1` (`irm https://hersir.dev/install.ps1 | iex`) are read from `production`: hersir.dev sends its two addresses on to them there, so they must keep their names and place. What they get themselves comes from GitHub, never from the website. They get the same tag as an update, shallow, into `~/.local/share/hersir-src` (`%LOCALAPPDATA%\hersir-src` on Windows; the `gizai-src` from before 0.17.0 becomes it), never into the data folder.
  - **The signature first** (step 5): they download `hersir-X.Y.Z.sig` and `SHA256SUMS` and check them with `ssh-keygen -Y verify` against the keys built into them, the lines of `release-signers` (a test checks that they are the same), over `hersir vX.Y.Z <commit>` with the commit of the tag as fetched (`git rev-parse "refs/tags/vX.Y.Z^{commit}"`). Only then is the tag checked out, as that commit. get.ps1 takes Windows' own `ssh-keygen.exe`, else Git for Windows', and writes the message to a file as bytes, redirected into it. Without ssh-keygen they say so in one line and stop.
  - **Then the ready-made build:** this system's archive, checked against `SHA256SUMS` and unpacked into the source folder, then its `install.sh --check --skip-build` and `install.sh --skip-build` (`install.ps1 -Check -SkipBuild` and `install.ps1 -SkipBuild`), with the flags they were given. Without an archive for the system, after a failed download or a wrong checksum, and with `--from-source` (`-FromSource`), one line says why and they run `install.sh --check` and `install.sh` (`install.ps1 -Check` and `install.ps1`), which build the checked source. With `--skip-build` (what is built in the source folder already), `--build-only` or `--uninstall` they download no build.
  - So `--check` and `-Check` must keep working, and with `--skip-build` (`-SkipBuild`) name only what Hersir needs to run: git, ssh-keygen, on Linux WebKitGTK 4.1's library, on Windows WebView2. CI checks that both scripts parse and runs their checks against the pull request's own commit, and Install runs the whole line on six systems with a release signed with a test key.
- **Only an installed Hersir updates itself.** That is a Hersir that runs as `<prefix>/lib/hersir/hersir` (on macOS also `<prefix>/lib/hersir/Hersir.app/Contents/MacOS/hersir`, when it starts from the Dock), or on Windows as a `hersir.exe` with `install.ps1`'s `hersir-installed.txt` next to it; in an install from before 0.17.0 the same in `<prefix>/lib/gizai`, or a `gizai.exe` or `hersir.exe` beside `gizai-installed.txt`. A dev build (`scripts/run.sh`) or a test build says why it doesn't, and never installs anything.
- **The one-line installs run the release's installer too.** `scripts/get.sh` (`curl -fsSL https://hersir.dev/install.sh | sh`) and `scripts/get.ps1` (`irm https://hersir.dev/install.ps1 | iex`) are read from `production`: hersir.dev sends its two addresses on to them there, so they must keep their names and place. What they get themselves comes from GitHub, never from the website. They get the same tag as an update, shallow, into `~/.local/share/hersir-src` (`%LOCALAPPDATA%\hersir-src` on Windows; the `gizai-src` from before 0.17.0 becomes it), never into the data folder. Then they run its `install.sh --check` and `install.sh` (`install.ps1 -Check` and `install.ps1`), with the flags they were given. So `--check` and `-Check` must keep working too. CI checks that both scripts parse and runs their checks against the pull request's own commit.
- **Only an installed Hersir updates itself.** That is a Hersir that runs as `<prefix>/lib/hersir/hersir` (on macOS also `<prefix>/lib/hersir/Hersir.app/Contents/MacOS/hersir`, when it starts from the Dock), or on Windows as a `hersir.exe` with `install.ps1`'s `hersir-installed.txt` next to it; in an install from before 0.17.0 the same in `<prefix>/lib/gizai`, or a `gizai.exe` or `hersir.exe` beside `gizai-installed.txt`. A dev build (`scripts/run.sh`) or a test build says why it doesn't, and never installs anything. A Hersir from a package (the AUR, Homebrew or Scoop) never updates itself: its package manager does. Hersir knows it by hersir-package.txt beside the program, or on macOS by running from Homebrew's Cellar or Caskroom.
- **From a terminal** it works as before: `git pull` in a checkout of `production`, then `./install.sh` (on Windows `.\install.ps1`).
- **Headless test and screenshot runs** (`HERSIR_SELFTEST` or `HERSIR_ROUTE` set, or their `GIZAI_` names) skip the automatic check, unless `HERSIR_RELEASES_URL` is set too.
- **Settings for tests and forks** (their names from before 0.17.0, `GIZAI_REPO`, `GIZAI_RELEASES_URL` and `GIZAI_REF`, still work; a `HERSIR_` one wins):
  - `HERSIR_REPO`: the repository the tag is fetched from. Default `https://github.com/Yotech-AI/hersir.git`.
  - `HERSIR_RELEASES_URL`: what the check reads. Default: GitHub's latest release of `HERSIR_REPO`. It also takes `http://` and `file://` addresses, and so do the addresses of its assets.
  - `HERSIR_RELEASE_SIGNERS`: a file in the allowed-signers format whose keys the update and the one-line installs check a release's signature with, instead of the keys built into them. Only for tests, which sign fake releases with a throwaway key (below), never with Jeffrey's. It has no `GIZAI_` name.
  - The one-line installs read `HERSIR_REPO` and `HERSIR_RELEASES_URL` too, and:
    - `HERSIR_REF`: a branch or commit to get instead of the latest release. It isn't a release, so the line checks no signature (it says so in one line) and builds it from source.
    - `HERSIR_BUILDS_URL` (`GIZAI_BUILDS_URL` is read too): where the release's `hersir-X.Y.Z.sig`, `SHA256SUMS` and archives are, as `<address>/<file name>`. Default: the release's downloads on GitHub, `https://github.com/Yotech-AI/hersir/releases/download/vX.Y.Z`. It also takes `http://` and `file://` addresses, so CI and QA can install Release builds' artifacts.

## Testing an update without touching a real Hersir

Never test against the Hersir Jeffrey uses: not `./install.sh`, not `~/.local/lib/gizai` or `~/.local/lib/hersir`, not `~/.local/share/gizai`. Everything goes in one scratch folder, `$T` below. And never sign a fake release with Jeffrey's release keys: a throwaway key signs it, and `HERSIR_RELEASE_SIGNERS` makes the scratch Hersir check with that key instead of its own.

1. **A fake release.**
   - A git repository with a tag, for example `v9.9.9`. Its `Cargo.toml` must say `version = "9.9.9"` under `[workspace.package]`.
   - It needs an `install.sh` that takes `--build-only` and `--skip-build`. For a quick test, use a stub:
     - `--build-only` writes `target/release/hersir` (a script that prints `hersir 9.9.9` for `--version` and a path for `--backup`) and `target/release/hersir-mcp`;
     - `--skip-build` copies them to `$HERSIR_PREFIX/lib/hersir/`.

     For a real test, use a copy of this repository with the version bumped; its build takes minutes.
   - Its assets, in `$T/assets`: the ready-made build for this system, with the two files the stub's `--build-only` writes (`target/release/hersir` saying `hersir 9.9.9`, and `target/release/hersir-mcp`), `SHA256SUMS`, and the signature, by a throwaway key:

     ```sh
     tar -czf "$T/assets/hersir-9.9.9-linux-x86_64.tar.gz" -C "$T/build" target/release/hersir target/release/hersir-mcp
     (cd "$T/assets" && sha256sum hersir-9.9.9-linux-x86_64.tar.gz > SHA256SUMS)
     ssh-keygen -q -t ed25519 -N '' -C 'throwaway release key' -f "$T/key"
     printf 'hersir-release namespaces="hersir-release" %s\n' "$(cat "$T/key.pub")" > "$T/signers"
     commit="$(git -C "$T/fake-repo" rev-parse 'v9.9.9^{commit}')"
     { printf 'hersir v9.9.9 %s\n' "$commit"; cat "$T/assets/SHA256SUMS"; } > "$T/assets/hersir-9.9.9"
     ssh-keygen -Y sign -f "$T/key" -n hersir-release "$T/assets/hersir-9.9.9"   # writes hersir-9.9.9.sig
     ```

   - A file shaped like GitHub's answer, `$T/latest.json`, with each asset's `file://` address (`$T` written out):

     ```json
     {"tag_name": "v9.9.9", "name": "v9.9.9", "html_url": "https://github.com/Yotech-AI/hersir/releases/tag/v9.9.9", "draft": false, "prerelease": false, "body": "- What changed",
      "assets": [{"name": "hersir-9.9.9-linux-x86_64.tar.gz", "browser_download_url": "file://$T/assets/hersir-9.9.9-linux-x86_64.tar.gz"},
                 {"name": "SHA256SUMS", "browser_download_url": "file://$T/assets/SHA256SUMS"},
                 {"name": "hersir-9.9.9.sig", "browser_download_url": "file://$T/assets/hersir-9.9.9.sig"}]}
     ```

2. **A scratch install of this branch's build:**

   ```sh
   env -i HOME="$T/home" PATH="$PATH" ./install.sh --skip-build
   ```

   This is what `scripts/test-install.sh` does. It puts the programs in `$T/home/.local/lib/hersir/`.

3. **Start that Hersir headless,** in `cage` the way `scripts/shot-cage.sh` starts one, but with these settings:

   ```sh
   HOME="$T/home" XDG_DATA_HOME="$T/home/.local/share" HERSIR_DATA_DIR="$T/data" \
     HERSIR_REPO="$T/fake-repo" HERSIR_RELEASES_URL="file://$T/latest.json" HERSIR_RELEASE_SIGNERS="$T/signers" \
     HERSIR_SKIP_ONBOARDING=1 "$T/home/.local/lib/hersir/hersir"
   ```

   To test the update of an install from before 0.17.0, install 0.16.0 into `$T/home/.local` first (`env -i HOME="$T/home" PATH="$PATH" ./install.sh` in a checkout of the `v0.16.0` tag), then update it the way 0.16.0 does: `./install.sh --build-only`, then `GIZAI_PREFIX="$T/home/.local" XDG_DATA_HOME="$T/home/.local/share" ./install.sh --skip-build` in this branch's checkout. CI's Install workflow does this on each system (its update from 0.16.0 job).

   - Hersir installs an update into the prefix it runs from: here `$T/home/.local`. The installer's desktop entry and icons go to `$T/home/.local/share`.
   - `$T/data` is new, so `HERSIR_SKIP_ONBOARDING=1` skips the first start's onboarding ([docs/install.md](install.md#first-start)).
   - Keep `HOME` and `XDG_DATA_HOME` in the scratch folder anyway: other tools write there too.
   - A Hersir that runs from `target/release` never installs; it says why in Settings → Updates.

   Make the stub's `install.sh` fail to see the failure path: the old programs must stay in place, and Settings → Updates must say why.

   Each path of the update, from that release (Check now after each change):
   - **The ready-made build:** as above. `update.log` shows the signature check, the download and its sha256, and no `--build-only`.
   - **Not signed yet:** leave `hersir-9.9.9.sig` out of `latest.json`. Nothing is offered, and Settings → Updates says `v9.9.9 is out, but not signed yet.`
   - **Nothing builds or installs:** sign with another throwaway key that isn't in `$T/signers`, change a byte of `SHA256SUMS` after signing, or move the tag to another commit (`git tag -f v9.9.9 <commit>` in the fake repository). Settings → Updates says why, in one line.
   - **It builds from source:** change a byte of the archive after `SHA256SUMS` is written, or leave the archive out of `latest.json`. Settings → Updates says why it builds.

This is a Linux test, as the headless `cage` runs are. On macOS and Windows an update takes the same steps, with that system's archive (`hersir-9.9.9-macos-arm64.tar.gz`, `hersir-9.9.9-windows-x86_64.zip`) and installer. CI builds and tests Hersir there on every pull request, and an update on a real Mac and Windows PC is part of the check list in `docs/PLATFORMS.md`.

### Testing the one line with a fake signed release

The one line installs only a release whose signature checks, so a test signs its fake release itself, with a throwaway key, never with Jeffrey's. Install (`.github/workflows/install.yml`) does this on every system; by hand, in `$T` as above:

1. **A key and its allowed-signers file:** `$T/key` and `$T/signers`, made as in step 1 above.
2. **The release's downloads,** in a folder, `$T/builds`: the archives (a Release builds run's artifacts, or archives packed the same way from a build of this branch), `SHA256SUMS` (`sha256sum <the three archives> > SHA256SUMS`), and the signature over the message: `{ printf 'hersir v9.9.9 %s\n' "<the tag's commit>"; cat SHA256SUMS; } > "$T/message"`, `ssh-keygen -Y sign -f "$T/key" -n hersir-release "$T/message"`, and `$T/message.sig` moved to `$T/builds/hersir-9.9.9.sig`.
3. **A repository with the tag,** on that commit, and GitHub's answer as a file (step 1 above), `$T/latest.json`.
4. **The line,** with `HOME`, `XDG_DATA_HOME` and `HERSIR_PREFIX` in `$T`:

   ```sh
   env -i HOME="$T/home" PATH="$PATH" HERSIR_PREFIX="$T/home/.local" HERSIR_REPO="$T/fake-repo" \
     HERSIR_RELEASES_URL="file://$T/latest.json" HERSIR_BUILDS_URL="file://$T/builds" HERSIR_RELEASE_SIGNERS="$T/signers" \
     sh scripts/get.sh
   ```

   Leave the signature out, sign with another key, change `SHA256SUMS` or move the tag to see each refusal; change an archive to see the build from source after a wrong checksum.
