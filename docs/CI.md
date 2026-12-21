# CI runner

CI's Linux build and tests (the `ubuntu-24.04` check of `.github/workflows/ci.yml`) run on a self-hosted GitHub Actions runner on Jefsev's computer: one of `yotech-ci`, `yotech-ci-2` and `yotech-ci-3`, the Yotech-AI organisation's three runners, each with the label `yotech-ci`, in the organisation's runner group `Default` (HT-159). A job takes whichever of them is free. The team's rule (Jefsev, 19 Dec 2026): every private Yotech-AI repository runs its CI job there, with `runs-on: [self-hosted, linux, yotech-ci]`, in a Docker container limited to 4 CPUs and 6 GB, as Hersir Cloud's `tests.yml` does (HC-21), and a public one keeps GitHub's free runners. Yotech-AI/hersir is public, and runs there anyway, on purpose: Jefsev opened the runner group to public repositories for it on 19 Dec 2026, after every public Yotech-AI repository was set to hold a fork's run for approval (Safety). Before that, Hersir had a runner of its own, `hersir`, with 8 GB (HT-144). GitHub's own runners cost a public repository no minutes: the runner makes CI faster and keeps GitHub's queue lighter. Windows, macOS, the releases and everything that has a secret stay on GitHub's runners.

## Where each job runs

| Workflow | Job (its check) | Runs on |
|---|---|---|
| CI (`ci.yml`) | `ubuntu-24.04`: `npm ci`, `npm run build`, `npm test`, `cargo build`, `cargo test`, the install scripts' checks | **One of the runners with the label `yotech-ci`**, in a Docker container: on a push to `main` and on a pull request from a branch in this repository. A fork's pull request, and the release's pull request when it takes main's result (Tested on main), run it on GitHub's `ubuntu-24.04`. |
| CI | `macos-15`, `windows-latest` | GitHub's `macos-15` and `windows-latest` |
| CI | `What to test`, `AUR package changed?`, `Homebrew formula changed?`, `Scoop package changed?`, `CI result` | GitHub's `ubuntu-24.04`: they take seconds, and on the runners they would wait behind a long build |
| CI | `Arch Linux (hersir-bin)` | GitHub's `ubuntu-24.04`, in `archlinux:latest`, only when `packaging/`, `install.sh` or `ci.yml` change |
| CI | `macOS (Homebrew formula)`, `Windows (Scoop)` | GitHub's `macos-15` and `windows-latest` |
| Install (`install.yml`) | every job, with the ready-made builds of `builds.yml` | GitHub's runners: the Linux build needs Ubuntu 22.04's older glibc, and the macOS signing secrets go through the same workflow |
| Release builds (`release-builds.yml`) | `What to build`, `builds` (`builds.yml`), `upload to the release` | GitHub's runners, with the macOS signing secrets as before |
| Deploy the PWA (`deploy-web.yml`) | `deploy-web` | GitHub's `ubuntu-24.04`, in the `pwa` environment, with its Cloudflare secrets as before |
| One-line install (`one-line.yml`) | `one line on …` | GitHub's `ubuntu-24.04`, `macos-15` and `windows-latest` |

Every action in the workflows is pinned by its commit's 40-character SHA, with its version in a comment.

## What a run on the runner does

- **The container:** `ubuntu:24.04`, pinned by its digest, limited to 4 CPUs and 6 GB of memory (`--cpus 4 --memory 6g`), with `--init`, which ends the processes a test leaves behind as systemd does on GitHub's runner. `CARGO_BUILD_JOBS` is 4: building everything from scratch with 4 jobs (`cargo build --workspace`, then the tests' build) needed at most 3.6 GB the kernel couldn't drop, measured on this computer (HT-159).
- **Its first step** installs what the job needs and GitHub's `ubuntu-24.04` has: git from the git-core PPA (Ubuntu's own 2.43 says nothing when another process holds `index.lock`, and a test checks that Hersir names the lock), Tauri's Linux packages (webkit2gtk and the others `install.sh` names), and the programs the tests start (python3, zip, unzip, ssh-keygen, openssl, jq, ps, curl). A test that needs another program GitHub's runner has gets it in that step's `apt-get install` line.
- **The tests' user:** the container runs as root, and root may write in a folder without write access, which some tests check is refused. So npm and cargo run as `ci`, a user with the uid and gid of the runner's own user. The steps before them run git as root in a checkout that, from the second run on, belongs to the runner's user, and git refuses another user's repository (*dubious ownership*). So the first step marks the checkout and its `.git` safe for root (`safe.directory`): git checks the `.git` when another repository fetches from the checkout, as `Check get.sh` does.
- **The cache:** `~/actions-runner/hersir/cache`, mounted at `/cache`. It is the old runner `hersir`'s folder, and it stayed there when the job moved to `yotech-ci`, which runs as the same user on the same computer (the runners' own folders are `~/actions-runners/yotech-ci`, `yotech-ci-2` and `yotech-ci-3`): Hersir Cloud's `tests.yml` keeps no folder on the computer, so it shows no place for one under `yotech-ci`. The three runners share it. It keeps from run to run:
  - `rustup/` and `cargo/`: Rust stable, and cargo's registry and git downloads;
  - `target-<runner name>/`: each runner's own build, such as `/cache/target-yotech-ci-2`. The checkout's own `target/` is a link to its runner's folder, so cargo builds there and the tests find the build where they look for it (`target/debug/hersir-mcp`). No `CARGO_TARGET_DIR`, and no mount at the checkout's `target/`: the next run's checkout cleans the checkout (`git clean -ffdx`), which would empty a mount but removes only the link;
  - `npm/`: npm's downloads;
  - `apt/`: the packages' downloads.

  Nothing of it goes to GitHub's Actions cache. A second run on a runner downloads only what changed and builds only the crates that changed.
- **A build folder per runner (HT-163):** before, the three runners built in one `/cache/target`. Every checkout is `/__w/hersir/hersir` in its container, so cargo can't tell two runners' builds apart: when main's run (on `yotech-ci-2`) and pull request #557's (on `yotech-ci`) built at the same time, #557's cargo took main's newer `gizai-core` and `gizai-cloud-client` as fresh and failed with `cannot find type CardConflict in module cloud_share`, though its own commit had it. A green run could as well have tested another commit's code. A runner runs one job at a time, so its own folder is never built in by two jobs at once. The steps that act on the build (the link, the chown to `ci`, the cap) name only their own runner's folder, never another's, which may be building at that moment.
- **At most 30 GB:** a last step, also after a failed or cancelled run, measures the whole cache, every runner's folder in it, and over 30 GB it empties its own runner's `target-<runner name>/`, never another runner's. Rust and the downloads stay; that runner's next run builds everything again. The old shared `/cache/target` goes in that step once nothing in it changed for an hour, so a run that still had the old `ci.yml` finishes first.
- **The memory peak:** a last step, `The container's memory peak`, prints three things:
  - `Memory peak`: the container's `memory.peak`. It counts the page cache too, the files the kernel keeps in memory and drops first when the container reaches its cap, so in a run this size it says the cap (HT-144's runs: 8192 of 8192 MB, with nothing killed and no swap).
  - `Peak of what the kernel couldn't drop`: the processes' own memory, tmpfs and the kernel's, which `Watch the container's memory` adds up every second from `npm ci` on, with the time and the five biggest processes then. This one must stay under 6 GB.
  - `Swap peak`, and `oom` and `oom_kill` from `memory.events`: how often the kernel found nothing more to drop, and how often it ended a process for it. Both must be 0. When they aren't, or swap is above 0, lower `CARGO_BUILD_JOBS` first and say so with those numbers; `--memory 6g` is the team's rule.
- **Root's files go back:** the last step gives everything in the runner's work folder (`~/actions-runners/<runner name>/_work`) and the cache, with every runner's build folder, back to the runners' user, also after a failed or cancelled run, so nothing there is owned by root.
- **One run at a time per branch:** a newer push to a pull request, or a newer merge into `main`, cancels the run that is still going (`concurrency` in `ci.yml`). Each runner takes one job at a time, for every Yotech-AI repository, so at most three jobs run at once: Hersir's job waits while all three run other jobs, Hersir's own or another repository's.
- **At most 45 minutes:** a run takes about 16, one that builds everything again about 20. A stuck `ubuntu-24.04` job stops after 45 minutes, so it doesn't hold a runner every repository shares for long. `macos-15` and `windows-latest` keep 90 minutes.

## Setting it up (Jefsev, once)

The runners `yotech-ci`, `yotech-ci-2` and `yotech-ci-3` are the organisation's, set up once for every Yotech-AI repository (each in `~/actions-runners/<runner name>`, as the service `actions.runner.Yotech-AI.<runner name>.service`), as your user. Hersir needs this of its own, in fish, one line at a time:

```fish
gh api -X PUT repos/Yotech-AI/hersir/actions/permissions/fork-pr-contributor-approval -f approval_policy=all_external_contributors
for r in scoop-bucket homebrew-tap hersir-slim Twill-AI-Assistant llmpress-skill Twill-cms-redirects Twill-cms-seo-suite; gh api -X PUT repos/Yotech-AI/$r/actions/permissions/fork-pr-contributor-approval -f approval_policy=all_external_contributors; end
gh api -X PATCH orgs/Yotech-AI/actions/runner-groups/1 -F allows_public_repositories=true
gh api orgs/Yotech-AI/actions/runner-groups --jq '.runner_groups[] | {name, visibility, allows_public_repositories}'
gh api orgs/Yotech-AI/actions/runners --jq '.runners[] | {name, status, labels: [.labels[].name]}'
```

- The first line holds every fork's run on Hersir until one of you approves it (Safety). It was already set for the runner `hersir`.
- The second does the same for Yotech-AI's other public repositories, which had GitHub's default (only a first-time contributor's run waits). Add a new public repository to it.
- The third lets the runner group `Default` (id 1), where the three runners are, take a public repository's jobs. GitHub's default is no, and Yotech-AI/hersir is public: without it the `ubuntu-24.04` job waits, *Queued*, and no runner takes it. It does that for every public Yotech-AI repository, hence the line before it (Safety).
- The fourth should show `Default` with `"allows_public_repositories": true`, and the last `yotech-ci`, `yotech-ci-2` and `yotech-ci-3`, `online`, each with the labels `self-hosted`, `Linux`, `X64` and `yotech-ci`.

Your user must be in the `docker` group (`groups | grep docker`), as for every runner here. The cache folder, `~/actions-runner/hersir/cache`, is there from the runner `hersir`. Without it Docker makes it as root, and the first run's last step gives it to you.

## What it costs this computer

- **CPU and memory:** during a run at most 4 of the 12 cores and 6 GB of the 61 GB, as every Yotech-AI job on these runners; with a job on each of the three, at most all 12 cores and 18 GB. With swap on, Docker lets the container swap as much again before the kernel kills a process; nothing else on the computer is touched. Between runs each runner is one service that waits and uses next to no CPU.
- **Disk:** for Hersir at most about 36 GB, on `/home` (btrfs):
  - the cache, at most 30 GB: mostly the runners' build folders (the shared one was about 12 GB on 21 Dec 2026), plus Rust (about 600 MB), cargo's downloads (about 500 MB), npm's (about 60 MB) and apt's (about 270 MB). Three full build folders may not fit under 30 GB: then a run that ends over the cap empties its own runner's folder, and that runner's next run builds everything again (about 20 minutes instead of 16);
  - Hersir's checkout in each runner's work folder (`~/actions-runners/<runner name>/_work/hersir`), with `node_modules`, and Node 22 (about 2 GB each);
  - the image (about 120 MB). An old image stays until you remove it (Updating, below).
- **Network:** the first run downloads the image, the packages (about 250 MB), Rust, Node, the crates and npm's packages. After that a run fetches the new commits, Rust only when a new stable is out, and the packages and crates that changed.
- **Time:** the first run builds everything, as GitHub's runner did. The next ones install the packages from the cache (a minute or two) and build only what changed.

## While the computer is off

CI waits while the computer is off or asleep, and while all three runners run other jobs: the `ubuntu-24.04` check shows *Queued*, "Waiting for a runner to pick up this job", and starts by itself when a runner is free and online. Until then the pull request has no green `CI result`. GitHub keeps a job in its queue for at most 24 hours; then it fails. *Re-run jobs*, or a new push, starts it again. A run that was busy when the computer went to sleep or shut down fails too: re-run it.

## The runner's state

- On GitHub: the Yotech-AI organisation → Settings → Actions → Runners. Each of `yotech-ci`, `yotech-ci-2` and `yotech-ci-3` is *Idle* (waiting for work), *Active* (running a job, maybe another repository's) or *Offline*.
- On the computer: `systemctl status actions.runner.Yotech-AI.yotech-ci.service`, and the same with `yotech-ci-2` and `yotech-ci-3`. A log: `journalctl -u actions.runner.Yotech-AI.yotech-ci.service -f`, and the runner's own logs in `~/actions-runners/yotech-ci/_diag/` (and in `yotech-ci-2`'s and `yotech-ci-3`'s folders).
- During a run: `docker ps` shows the job's container, and `docker stats` its CPU and memory.
- The cache, with each runner's build folder: `du -sh ~/actions-runner/hersir/cache/*`.
- A run: the repository's *Actions* tab. The `ubuntu-24.04` job's *Set up job* step names the runner that took it.

## Safety

A self-hosted runner runs whatever a workflow tells it, and what runs there can reach the whole computer: the runner runs as your user, who is in the `docker` group (as good as root), and the job's container gets Docker's socket. Yotech-AI/hersir is public, so anyone can open a pull request. So:

- **Never a fork's code.** In `ci.yml` the `ubuntu-24.04` job takes the runner only when the repository is Yotech-AI/hersir and the run is a push, or a pull request whose `github.event.pull_request.head.repo.full_name` is `github.repository`: a branch in this repository, which only people with write access can push. Its `container:` has the same condition. A fork's pull request runs the same checks on GitHub's `ubuntu-24.04`, so its `CI result` works as before.
- **Approve a fork's run only after reading it.** A pull request's workflows come from its own commit, so a fork could change `ci.yml` to take the runner anyway. GitHub's setting *Require approval for all external contributors* (Settings → Actions → General → Approval for running fork pull request workflows, `approval_policy=all_external_contributors`, set in the steps above) holds every fork's run until one of you approves it. Read what the pull request changes under `.github/` first, and never approve one that puts a job on `self-hosted`.
- **No `pull_request_target` or `workflow_run`** in a workflow that can reach the runner: they run with this repository's rights on code a fork chose.
- **No secret on the runner.** No self-hosted job uses `secrets.`; the release signing, the macOS certificate and Cloudflare's token stay in workflows that run on GitHub's runners. The checkout keeps no token (`persist-credentials: false`), and `What runs here` gets the workflow's token only on GitHub's runner, to read main's run.
- **The organisation's runners, open to its public repositories.** The three are registered on the organisation, so every Yotech-AI repository's workflows can reach them, and with `allows_public_repositories` (Setting it up) the public ones' too: hersir, and also the Homebrew tap, the Scoop bucket, hersir-slim, llmpress-skill and the Twill packages. A fork's pull request to any of them could add a workflow that takes a runner with the label `yotech-ci`. So each public repository needs the same approval for fork pull requests as this one (Setting it up), or Actions turned off when it has no workflow (Settings → Actions → General). The other way: a runner group of its own for the public repositories, with only the ones you choose (a runner is in one group, so that takes a runner of its own). Besides each runner's own registration in its folder, nothing secret is kept on the computer for them. Another repository's job may use its own secrets on these runners: never on the same runner at the same time as Hersir's, but on one of the other two it can be.
- **Every action pinned by its SHA**, so a moved tag can't change what runs.

## Updating the image and the actions

The image is pinned by its digest, so it changes only when the digest in `ci.yml` changes, for example for an Ubuntu security update. The newest digest for Linux x86_64:

```sh
docker buildx imagetools inspect ubuntu:24.04
```

Put the `sha256:…` of `Platform: linux/amd64` after the `@` in `ci.yml`, in a pull request: its own `ubuntu-24.04` check then runs on the new image. Afterwards remove the old image: `docker images --digests ubuntu` lists them, and `docker image rm` with the old one's IMAGE ID removes it.

An action's SHA for a tag (the same for another action):

```sh
gh api repos/actions/checkout/commits/v4 --jq .sha
```

## Removing the old runner `hersir`

Once a run on `yotech-ci` has passed on `main`, no job asks for the runner `hersir` any more. Jefsev removes it by hand, in fish:

1. Stop the service: `cd ~/actions-runner/hersir && sudo ./svc.sh stop && sudo ./svc.sh uninstall`.
2. Unregister it, in that folder: `./config.sh remove --token (gh api -X POST repos/Yotech-AI/hersir/actions/runners/remove-token --jq .token)`. (On GitHub, Yotech-AI/hersir → Settings → Actions → Runners → `hersir` → *Force remove this runner* removes it without the computer.)
3. Delete the runner's files, and keep `cache/`: `find ~/actions-runner/hersir -mindepth 1 -maxdepth 1 ! -name cache -exec rm -rf {} +`. Without the cache the next run builds everything again. If `rm` says *Permission denied*, a run that was stopped halfway left files as root: the same line with `sudo` first.
4. Keep the image: `yotech-ci` runs in the same one.

To move the cache under `yotech-ci`'s own folder later, change the volume line in `ci.yml` (`/home/jefsev/actions-runner/hersir/cache:/cache`) in a pull request, and move the folder once that is merged.

## Leaving `yotech-ci`

Hersir's job leaves `yotech-ci` by going back to GitHub's runners (below). Remove nothing on the computer for it: the runners are the organisation's. Only the cache, `~/actions-runner/hersir/cache`, is Hersir's alone: `rm -rf ~/actions-runner/hersir/cache`, with `sudo` first if a run stopped halfway left files as root.

## Back to GitHub's runners

In `.github/workflows/ci.yml`, in the `test` job:

- `runs-on` becomes `${{ needs.plan.outputs.main != '' && 'ubuntu-24.04' || matrix.os }}` again: `ubuntu-24.04` on GitHub's runner;
- the `container:` line goes, and the matrix's `include` with the container may go too.

The rest works there as it is: the steps only for the runner check `runner.environment == 'self-hosted'` and skip, and the ones for GitHub's runners (`Linux packages`, npm's and Rust's cache in GitHub's cache) run again.
