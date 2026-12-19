# CI runner

CI's Linux build and tests (the `ubuntu-24.04` check of `.github/workflows/ci.yml`) run on a self-hosted GitHub Actions runner on Jefsev's computer: the runner `hersir`, with the label `hersir`, registered on Yotech-AI/hersir only (HT-144). Yotech-AI/hersir is public, so GitHub's own runners cost it no minutes: the runner makes CI faster and keeps GitHub's queue lighter. Windows, macOS, the releases and everything that has a secret stay on GitHub's runners.

## Where each job runs

| Workflow | Job (its check) | Runs on |
|---|---|---|
| CI (`ci.yml`) | `ubuntu-24.04`: `npm ci`, `npm run build`, `npm test`, `cargo build`, `cargo test`, the install scripts' checks | **The runner `hersir`**, in a Docker container: on a push to `main` and on a pull request from a branch in this repository. A fork's pull request, and the release's pull request when it takes main's result (Tested on main), run it on GitHub's `ubuntu-24.04`. |
| CI | `macos-15`, `windows-latest` | GitHub's `macos-15` and `windows-latest` |
| CI | `What to test`, `AUR package changed?`, `Homebrew formula changed?`, `Scoop package changed?`, `CI result` | GitHub's `ubuntu-24.04`: they take seconds, and on the one runner they would wait behind a long build |
| CI | `Arch Linux (hersir-bin)` | GitHub's `ubuntu-24.04`, in `archlinux:latest`, only when `packaging/`, `install.sh` or `ci.yml` change |
| CI | `macOS (Homebrew formula)`, `Windows (Scoop)` | GitHub's `macos-15` and `windows-latest` |
| Install (`install.yml`) | every job, with the ready-made builds of `builds.yml` | GitHub's runners: the Linux build needs Ubuntu 22.04's older glibc, and the macOS signing secrets go through the same workflow |
| Release builds (`release-builds.yml`) | `What to build`, `builds` (`builds.yml`), `upload to the release` | GitHub's runners, with the macOS signing secrets as before |
| Deploy the PWA (`deploy-web.yml`) | `deploy-web` | GitHub's `ubuntu-24.04`, in the `pwa` environment, with its Cloudflare secrets as before |
| One-line install (`one-line.yml`) | `one line on …` | GitHub's `ubuntu-24.04`, `macos-15` and `windows-latest` |

Every action in the workflows is pinned by its commit's 40-character SHA, with its version in a comment.

## What a run on the runner does

- **The container:** `ubuntu:24.04`, pinned by its digest, limited to 4 CPUs and 8 GB of memory (`--cpus 4 --memory 8g`), with `--init`, which ends the processes a test leaves behind as systemd does on GitHub's runner. `CARGO_BUILD_JOBS` is 4.
- **Its first step** installs what the job needs and GitHub's `ubuntu-24.04` has: git from the git-core PPA (Ubuntu's own 2.43 says nothing when another process holds `index.lock`, and a test checks that Hersir names the lock), Tauri's Linux packages (webkit2gtk and the others `install.sh` names), and the programs the tests start (python3, zip, unzip, ssh-keygen, openssl, jq, ps, curl). A test that needs another program GitHub's runner has gets it in that step's `apt-get install` line.
- **The tests' user:** the container runs as root, and root may write in a folder without write access, which some tests check is refused. So npm and cargo run as `ci`, a user with the uid and gid of the runner's own user. The steps before them run git as root in a checkout that, from the second run on, belongs to the runner's user, and git refuses another user's repository (*dubious ownership*). So the first step marks the checkout and its `.git` safe for root (`safe.directory`): git checks the `.git` when another repository fetches from the checkout, as `Check get.sh` does.
- **The cache:** `~/actions-runner/hersir/cache`, mounted at `/cache`, keeps from run to run:
  - `rustup/` and `cargo/`: Rust stable, and cargo's registry and git downloads;
  - `target/`: the build. The checkout's own `target/` is a link to it, so cargo builds there and the tests find the build where they look for it (`target/debug/hersir-mcp`). No `CARGO_TARGET_DIR`, and no mount at the checkout's `target/`: the next run's checkout cleans the checkout (`git clean -ffdx`), which would empty a mount but removes only the link;
  - `npm/`: npm's downloads;
  - `apt/`: the packages' downloads.

  Nothing of it goes to GitHub's Actions cache. A second run downloads only what changed and builds only the crates that changed.
- **At most 20 GB:** a last step, also after a failed or cancelled run, measures the cache, and over 20 GB it empties `target/`. Rust and the downloads stay; the next run builds everything again.
- **The memory peak:** a last step prints how much of its 8 GB the container used at most, and whether the kernel killed a process for memory (`oom_kill`). When that is above 0, a linker ran out: raise `--memory` in `ci.yml` and say so with that peak.
- **Root's files go back:** the last step gives everything in `~/actions-runner/hersir/_work` and the cache back to the runner's user, also after a failed or cancelled run, so nothing under `~/actions-runner/hersir` is owned by root.
- **One run at a time per branch:** a newer push to a pull request, or a newer merge into `main`, cancels the run that is still going (`concurrency` in `ci.yml`). The runner takes one job at a time; a second pull request's job waits for it.

## Setting it up (Jefsev, once)

In fish, one line at a time:

```fish
mkdir -p ~/actions-runner/hersir
cd ~/actions-runner/hersir
cp ~/actions-runner/hersir-cloud/actions-runner-linux-x64-2.338.2.tar.gz .
tar xzf actions-runner-linux-x64-2.338.2.tar.gz
./config.sh --url https://github.com/Yotech-AI/hersir --token (gh api -X POST repos/Yotech-AI/hersir/actions/runners/registration-token --jq .token) --name hersir --labels hersir --unattended
sudo ./svc.sh install jefsev
sudo ./svc.sh start
gh api -X PUT repos/Yotech-AI/hersir/actions/permissions/fork-pr-contributor-approval -f approval_policy=all_external_contributors
gh api repos/Yotech-AI/hersir/actions/runners --jq '.runners[] | {name, status, labels: [.labels[].name]}'
```

The last line should show `hersir`, `online`, with the labels `self-hosted`, `Linux`, `X64` and `hersir`. The token is fetched once by the command itself, and never goes in the repository or on a card. The runner updates itself when GitHub releases a new version.

Your user must be in the `docker` group (`groups | grep docker`), as for Hersir Cloud's runner. Make the cache folder once too, so it is yours from the start: `mkdir -p ~/actions-runner/hersir/cache`. Without it Docker makes it as root, and the first run's last step gives it to you.

## What it costs this computer

- **CPU and memory:** during a run at most 4 of the 12 cores and 8 GB of the 61 GB. With swap on, Docker lets the container swap as much again before the kernel kills a process; nothing else on the computer is touched. Between runs the runner is one service that waits and uses next to no CPU.
- **Disk:** at most about 25 GB, on `/home` (btrfs):
  - the cache, at most 20 GB: mostly `target/`, plus Rust (about 1 GB), cargo's and npm's downloads (about 1 GB) and apt's (about 250 MB);
  - the work folder `~/actions-runner/hersir/_work`: the checkout with `node_modules`, and Node 22 (about 2 GB);
  - the runner itself (about 900 MB, of which its `.tar.gz` is 230 MB and can go once it is set up) and the image (about 120 MB). An old image stays until you remove it (Updating, below).
- **Network:** the first run downloads the image, the packages (about 250 MB), Rust, Node, the crates and npm's packages. After that a run fetches the new commits, Rust only when a new stable is out, and the packages and crates that changed.
- **Time:** the first run builds everything, as GitHub's runner did. The next ones install the packages from the cache (a minute or two) and build only what changed.

## While the computer is off

CI waits while the computer is off or asleep: the `ubuntu-24.04` check shows *Queued*, "Waiting for a runner to pick up this job", and starts by itself when the runner is back online. Until then the pull request has no green `CI result`. GitHub keeps a job in its queue for at most 24 hours; then it fails. *Re-run jobs*, or a new push, starts it again. A run that was busy when the computer went to sleep or shut down fails too: re-run it.

## The runner's state

- On GitHub: Yotech-AI/hersir → Settings → Actions → Runners. `hersir` is *Idle* (waiting for work), *Active* (running a job) or *Offline*.
- On the computer: `systemctl status actions.runner.Yotech-AI-hersir.hersir.service`. Its log: `journalctl -u actions.runner.Yotech-AI-hersir.hersir.service -f`, and the runner's own logs in `~/actions-runner/hersir/_diag/`.
- During a run: `docker ps` shows the job's container, and `docker stats` its CPU and memory.
- The cache: `du -sh ~/actions-runner/hersir/cache/*`.
- A run: the repository's *Actions* tab. The `ubuntu-24.04` job's *Set up job* step names the runner, `hersir`.

## Safety

A self-hosted runner runs whatever a workflow tells it, and what runs there can reach the whole computer: the runner runs as your user, who is in the `docker` group (as good as root), and the job's container gets Docker's socket. Yotech-AI/hersir is public, so anyone can open a pull request. So:

- **Never a fork's code.** In `ci.yml` the `ubuntu-24.04` job takes the runner only when the repository is Yotech-AI/hersir and the run is a push, or a pull request whose `github.event.pull_request.head.repo.full_name` is `github.repository`: a branch in this repository, which only people with write access can push. Its `container:` has the same condition. A fork's pull request runs the same checks on GitHub's `ubuntu-24.04`, so its `CI result` works as before.
- **Approve a fork's run only after reading it.** A pull request's workflows come from its own commit, so a fork could change `ci.yml` to take the runner anyway. GitHub's setting *Require approval for all external contributors* (Settings → Actions → General → Approval for running fork pull request workflows, `approval_policy=all_external_contributors`, set in the steps above) holds every fork's run until one of you approves it. Read what the pull request changes under `.github/` first, and never approve one that puts a job on `self-hosted`.
- **No `pull_request_target` or `workflow_run`** in a workflow that can reach the runner: they run with this repository's rights on code a fork chose.
- **No secret on the runner.** No self-hosted job uses `secrets.`; the release signing, the macOS certificate and Cloudflare's token stay in workflows that run on GitHub's runners. The checkout keeps no token (`persist-credentials: false`), and `What runs here` gets the workflow's token only on GitHub's runner, to read main's run.
- **Registered on this repository only**, not on the organisation, so no other repository's workflow can reach it. Besides the runner's own registration in its folder, nothing secret is kept on the computer for it.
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

## Removing it

1. First go back to GitHub's runners (below), or every Linux run waits 24 hours and then fails.
2. Stop the service: `cd ~/actions-runner/hersir && sudo ./svc.sh stop && sudo ./svc.sh uninstall`.
3. On GitHub: Settings → Actions → Runners → `hersir` → *Remove runner*, and run the `./config.sh remove --token …` line it shows in `~/actions-runner/hersir`. (*Force remove this runner* removes it without the computer.)
4. Delete the folder, with the cache: `rm -rf ~/actions-runner/hersir`. If `rm` says *Permission denied*, a run that was stopped halfway left files as root: `sudo rm -rf ~/actions-runner/hersir`.
5. Remove the image: `docker images --digests ubuntu`, then `docker image rm` with its IMAGE ID.

## Back to GitHub's runners

In `.github/workflows/ci.yml`, in the `test` job:

- `runs-on` becomes `${{ needs.plan.outputs.main != '' && 'ubuntu-24.04' || matrix.os }}` again: `ubuntu-24.04` on GitHub's runner;
- the `container:` line goes, and the matrix's `include` with the container may go too.

The rest works there as it is: the steps only for the runner check `runner.environment == 'self-hosted'` and skip, and the ones for GitHub's runners (`Linux packages`, npm's and Rust's cache in GitHub's cache) run again.
