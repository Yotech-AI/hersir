// Tests for Release builds (GA-251): .github/workflows/release-builds.yml, which attaches ready-made builds to every
// release. The steps that decide something are taken from the workflow as it is and run here with bash, as GitHub runs
// a bash step (-eo pipefail), against stand-ins for gh, sudo, apt and the build: which commit or tag it builds, the
// archive's name, the system packages, the archive and its check (unpacked into a copy of the source, installed with
// the real install.sh --skip-build into a scratch folder), SHA256SUMS and the upload. The rest (when it runs, who may
// write, the contract's names, the docs) is read from the files. That the real builds work only CI shows, and the
// Windows steps (PowerShell) only run there.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  chmodSync,
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const WORKFLOW = ".github/workflows/release-builds.yml";
const unix = process.platform !== "win32";
const linux = process.platform === "linux";
const scratch = realpathSync(mkdtempSync(join(tmpdir(), "release-builds-")));
afterAll(() => rmSync(scratch, { recursive: true, force: true }));

const read = (path) => readFileSync(join(ROOT, path), "utf8");
const workflow = read(WORKFLOW);
// HT-124: the builds themselves (the jobs build, web and sums, and their steps) are in builds.yml, which Release builds
// and Install both call. A step or job is looked for in release-builds.yml first, then in builds.yml.
const BUILDS = ".github/workflows/builds.yml";
const builds = read(BUILDS);
const holding = (find) => (find(workflow.split("\n")) >= 0 ? workflow : builds);

// The script of a workflow's step, by its name: the block under its "run: |", without its indent.
function stepRun(name) {
  const lines = holding((ls) => ls.findIndex((l) => l.trim() === `- name: ${name}`)).split("\n");
  const at = lines.findIndex((l) => l.trim() === `- name: ${name}`);
  if (at < 0) throw new Error(`${WORKFLOW} and ${BUILDS} have no step named ${name}`);
  const keys = " ".repeat(lines[at].indexOf("-") + 2);
  let i = at + 1;
  while (i < lines.length && lines[i] !== `${keys}run: |`) {
    if (lines[i].startsWith(`${keys.slice(2)}- `)) throw new Error(`${WORKFLOW}'s step ${name} has no run: | block`);
    i++;
  }
  const body = [];
  for (i++; i < lines.length && (lines[i].trim() === "" || lines[i].search(/\S/) > keys.length); i++) body.push(lines[i]);
  const pad = Math.min(...body.filter((l) => l.trim()).map((l) => l.search(/\S/)));
  return `${body.map((l) => l.slice(pad)).join("\n").trimEnd()}\n`;
}

// A job's lines, from its "  <id>:" to the next job.
function job(id) {
  const lines = holding((ls) => ls.indexOf(`  ${id}:`)).split("\n");
  const start = lines.indexOf(`  ${id}:`);
  if (start < 0) throw new Error(`${WORKFLOW} and ${BUILDS} have no job ${id}`);
  const end = lines.findIndex((l, i) => i > start && /^ {2}\S/.test(l));
  return lines.slice(start, end < 0 ? lines.length : end).join("\n");
}
const JOBS = [...workflow.split("\njobs:\n")[1].matchAll(/^ {2}([\w-]+):$/gm)].map((m) => m[1]);
const BUILD_JOBS = [...builds.split("\njobs:\n")[1].matchAll(/^ {2}([\w-]+):$/gm)].map((m) => m[1]);
const jobName = (id) => job(id).match(/^ {4}name: (.*)$/m)[1];

// Writes an executable stand-in.
function tool(dir, name, script) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, name), script);
  chmodSync(join(dir, name), 0o755);
}

// A stand-in that writes its name and its arguments, each in [], to $RAN, and exits with $FAIL_<NAME> (or 0).
const RECORDS = `#!/bin/sh
name="\${0##*/}"
{ printf '%s' "$name"; for a in "$@"; do printf ' [%s]' "$a"; done; echo; } >> "$RAN"
var="FAIL_$(printf '%s' "$name" | tr 'a-z-' 'A-Z_')"
eval "exit \\"\\\${$var:-0}\\""
`;

// A step's script, run in dir as GitHub runs shell: bash, with $GITHUB_OUTPUT. Returns its exit status, what it printed,
// what the stand-ins ran and what it wrote to $GITHUB_OUTPUT.
function runStep(script, dir, env) {
  writeFileSync(join(dir, "step.sh"), script);
  const output = join(dir, "github-output.txt");
  rmSync(output, { force: true });
  const run = spawnSync("bash", ["--noprofile", "--norc", "-eo", "pipefail", join(dir, "step.sh")], {
    cwd: dir,
    encoding: "utf8",
    env: {
      ...process.env,
      PATH: `${join(dir, "bin")}:${process.env.PATH}`,
      RAN: join(dir, "ran.txt"),
      GITHUB_OUTPUT: output,
      GITHUB_REPOSITORY: "Yotech-AI/hersir",
      ...env,
    },
  });
  const lines = (file) => (existsSync(file) ? readFileSync(file, "utf8").replace(/\n$/, "").split("\n") : []);
  const outputs = Object.fromEntries(lines(output).filter(Boolean).map((l) => [l.split("=")[0], l.slice(l.indexOf("=") + 1)]));
  return { status: run.status, out: `${run.stdout}${run.stderr}`, ran: lines(join(dir, "ran.txt")), outputs };
}

const folder = (name) => mkdtempSync(join(scratch, `${name}-`));
const sha256 = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");

describe("Release builds: when it runs, and who may write to a release", () => {
  const on = workflow.split("\njobs:")[0];

  // HT-124: Install builds a pull request that changes an installer or builds.yml (the release's among them) with
  // builds.yml, once; Release builds runs on a pull request into main only for this workflow and the PWA's packing.
  it("runs on a published release, by hand with a release's tag, and on a pull request into main that changes it or the PWA's packing", () => {
    expect(on).toContain("  release:\n    types: [published]\n");
    expect(on).toContain("  workflow_dispatch:\n    inputs:\n      tag:\n");
    expect(on).toMatch(/ {6}tag:\n(?: {8}.*\n)*? {8}required: true\n/);
    expect(on).toContain(
      "  pull_request:\n    branches: [main]\n    paths:\n      - .github/workflows/release-builds.yml\n      - scripts/web-release.mjs\n\n",
    );
    expect(read(".github/workflows/install.yml").split("\njobs:")[0]).toMatch(/ {6}- install\.sh\n {6}- install\.ps1\n[\s\S]* {6}- \.github\/workflows\/builds\.yml\n/);
    expect(on).not.toMatch(/^ {2}(push|schedule|pull_request_target|workflow_run):/m);
  });

  it("reads with its token everywhere, and only 'upload to the release' may write, never on a pull request", () => {
    expect(on).toContain("\npermissions:\n  contents: read\n");
    expect(JOBS).toEqual(["what", "builds", "upload"]);
    expect(BUILD_JOBS).toEqual(["build", "web", "sums"]);
    expect(workflow.split("contents: write")).toHaveLength(2);
    expect(builds).not.toContain("contents: write");
    // HT-124: What to build reads the pull request and its Install run's artifacts, and builds.yml downloads them
    expect(job("what")).toContain("    permissions:\n      contents: read\n      actions: read\n      pull-requests: read\n");
    expect(job("builds")).toContain("    permissions:\n      contents: read\n      actions: read\n");
    expect(builds).toContain("\npermissions:\n  contents: read\n  actions: read\n");
    for (const id of BUILD_JOBS) expect(job(id), id).not.toContain("permissions:");
    const upload = job("upload");
    expect(upload).toContain("    if: github.event_name != 'pull_request'\n");
    expect(upload).toContain("    permissions:\n      contents: write\n");
    expect(upload).toContain("    needs: [what, builds]\n");
  });

  it("uploads to a release only in that job, with the workflow's own token and no other secret", () => {
    expect(workflow.split("gh release upload").length - 1).toBe(2);
    expect(job("upload").split("gh release upload").length - 1).toBe(2);
    expect(builds).not.toContain("gh release upload");
    // HT-128: the only secrets are Hersir's macOS certificate's two, which Release builds passes to builds.yml by name
    // (never secrets: inherit), and which only builds.yml's signing step reads
    const secretLines = (t) => t.split("\n").filter((l) => /\$\{\{[^}]*\bsecrets\./.test(l)).map((l) => l.trim());
    expect(secretLines(workflow)).toEqual([
      "MACOS_SIGNING_P12: ${{ secrets.MACOS_SIGNING_P12 }}",
      "MACOS_SIGNING_PASSWORD: ${{ secrets.MACOS_SIGNING_PASSWORD }}",
    ]);
    expect(job("builds")).toContain(
      "    secrets:\n      MACOS_SIGNING_P12: ${{ secrets.MACOS_SIGNING_P12 }}\n      MACOS_SIGNING_PASSWORD: ${{ secrets.MACOS_SIGNING_PASSWORD }}\n",
    );
    expect(job("upload")).not.toContain("secrets");
    expect(secretLines(builds)).toEqual(["P12: ${{ secrets.MACOS_SIGNING_P12 }}", "P12_PASSWORD: ${{ secrets.MACOS_SIGNING_PASSWORD }}"]);
    for (const t of [workflow, builds]) expect(t).not.toMatch(/^\s*secrets: inherit/m);
    const tokens = (t) => [...t.matchAll(/^\s*(GH_TOKEN|GITHUB_TOKEN|token):\s*(.*)$/gm)].map((m) => `${m[1]}: ${m[2]}`);
    // What to build's two steps (HT-124: the second finds the pull request's builds), the upload, and in builds.yml the
    // download of those builds
    expect(tokens(workflow)).toEqual(Array(3).fill("GH_TOKEN: ${{ github.token }}"));
    expect(tokens(builds)).toEqual(["GH_TOKEN: ${{ github.token }}"]);
    // the builds' checkouts keep no token for the build's own scripts
    expect(job("build")).toContain("          persist-credentials: false\n");
    expect(job("web")).toContain("          persist-credentials: false\n");
  });

  it("takes the pull request's last commit, the published release's tag and the typed tag from the event", () => {
    const what = job("what");
    expect(what).toContain("          RELEASE_TAG: ${{ github.event.release.tag_name }}\n");
    expect(what).toContain("          INPUT_TAG: ${{ inputs.tag }}\n");
    // not github.sha, which on a pull request is the merge with its base
    expect(what).toContain("          HEAD_SHA: ${{ github.event.pull_request.head.sha }}\n");
    expect(what).toContain("    outputs:\n      ref: ${{ steps.what.outputs.ref }}\n      tag: ${{ steps.what.outputs.tag }}\n");
  });

  it("cancels only a pull request's older run, never a release's: two runs for one release wait for each other", () => {
    expect(on).toContain(
      [
        "concurrency:",
        "  group: release-builds-${{ github.event.release.tag_name || inputs.tag || github.ref }}",
        "  cancel-in-progress: ${{ github.event_name == 'pull_request' }}",
        "",
      ].join("\n"),
    );
  });

  it("uploads nothing when a build fails: SHA256SUMS waits for all three builds and the PWA's (GA-401), and the upload for SHA256SUMS", () => {
    expect(job("build")).toContain("      fail-fast: false\n");
    expect(job("web")).not.toContain("needs:");
    expect(job("sums")).toContain("    needs: [build, web]\n");
    expect(job("builds")).toContain("    needs: what\n");
    expect(job("upload")).toContain("    needs: [what, builds]\n");
    // nothing runs a job after a failure anyway: only the step that deletes the signing keychain runs after a failed
    // step (HT-128), and it uploads nothing
    const AFTER_FAILURE = /always\(\)|failure\(\)|cancelled\(\)|continue-on-error/;
    expect(workflow).not.toMatch(AFTER_FAILURE);
    expect(builds.split("\n").filter((l) => AFTER_FAILURE.test(l)).map((l) => l.trim())).toEqual([
      "if: always() && steps.sign.outputs.keychain != ''",
    ]);
    expect(builds).toContain("      - name: Delete the signing keychain (macOS)\n        if: always() && steps.sign.outputs.keychain != ''\n");
  });

  it("names its checks as RELEASING.md does: What to build, build <system>, build web, SHA256SUMS and upload to the release", () => {
    expect(JOBS.map(jobName)).toEqual(["What to build", "builds", "upload to the release"]);
    expect(BUILD_JOBS.map(jobName)).toEqual(["build ${{ matrix.system }}", "build web", "SHA256SUMS"]);
    const releasing = read("docs/RELEASING.md");
    for (const check of [
      "What to build",
      "build linux-x86_64",
      "build macos-arm64",
      "build windows-x86_64",
      "build web",
      "SHA256SUMS",
      "upload to the release",
    ]) {
      expect(releasing).toContain(`\`${check}\``);
    }
    expect(releasing).toContain("`upload to the release`, which a pull request skips: `COMPLETED SKIPPED`");
    // HT-124: GitHub names a called workflow's checks under the calling job: builds / build linux-x86_64, and in Install
    // ready-made / build linux-x86_64
    expect(releasing).toContain("from `builds.yml`, under `builds /`, `build linux-x86_64`");
    expect(releasing).toContain("`ready-made / build linux-x86_64`");
  });
});

describe("Release builds: the three systems and their archives (the contract)", () => {
  const build = job("build");

  it("builds linux-x86_64 on ubuntu-22.04, macos-arm64 on macos-15 and windows-x86_64 on windows-latest", () => {
    expect(build).toContain(
      [
        "          - system: linux-x86_64",
        "            runner: ubuntu-22.04",
        "            arch: X64",
        "            ext: tar.gz",
        "          - system: macos-arm64",
        "            runner: macos-15",
        "            arch: ARM64",
        "            ext: tar.gz",
        "          - system: windows-x86_64",
        "            runner: windows-latest",
        "            arch: X64",
        "            ext: zip",
      ].join("\n"),
    );
    // HT-124: a job that builds nothing (a version bump) or takes another run's archive runs on a light Linux runner
    expect(build).toContain("    runs-on: ${{ (inputs.skip || inputs.reuse != '') && 'ubuntu-24.04' || matrix.runner }}\n");
    for (const t of [workflow, builds]) {
      expect(t).not.toContain("macos-latest");
      expect(t).not.toContain("ubuntu-latest");
    }
  });

  it("checks out what 'What to build' chose, and builds it with that commit's own installer, as people do", () => {
    expect(job("builds")).toContain("      ref: ${{ needs.what.outputs.ref }}\n");
    expect(build).toContain("          ref: ${{ inputs.ref }}\n");
    expect(build).toContain("        run: /bin/bash ./install.sh --build-only\n");
    expect(build).toContain("        shell: powershell\n        run: |\n          powershell -NoProfile -ExecutionPolicy Bypass -File .\\install.ps1 -BuildOnly\n");
    // no caches: each build starts clean
    for (const t of [workflow, builds]) expect(t).not.toMatch(/actions\/cache|Swatinem\/rust-cache|cache: /);
  });

  it("packs exactly the files --skip-build installs, at the paths the build leaves them", () => {
    const pack = stepRun("Pack (Linux, macOS)");
    expect(pack).toContain("target/release/hersir target/release/hersir-mcp target/release/bundle/macos/Hersir.app\n");
    expect(pack).toContain("-czf \"$out\" target/release/hersir target/release/hersir-mcp\n");
    const zip = stepRun("Pack (Windows)");
    expect(zip).toContain("foreach ($p in @('hersir.exe', 'hersir-mcp.exe'))");
    expect(zip).toContain('"target/release/$p"');
  });

  it("neither builds, packs nor checks hersir-tui, the terminal app of 0.23.0 and 0.24.0 (HT-1)", () => {
    for (const t of [workflow, builds]) expect(t).not.toMatch(/hersir-tui|terminal app/i);
  });

  // HT-128: Hersir.app is signed with Hersir's own self-signed certificate, in builds.yml's macOS signing step, and the
  // archive's check reads that signature. Nothing else signs: no signtool, no notarization, no Apple signing of Tauri's.
  it("signs only Hersir.app on macOS, with Hersir's own certificate: no signtool, notarization or Tauri's Apple signing", () => {
    expect(workflow).not.toMatch(/codesign|signtool|notarytool|APPLE_|\.p12/i);
    const code = (t) => t.split("\n").filter((l) => !/^\s*#/.test(l));
    expect(code(builds).join("\n")).not.toMatch(/signtool|notarytool|APPLE_|--options[= ]runtime|--timestamp(?!=none)/i);
    const codesign = (lines) => lines.filter((l) => /codesign/.test(l)).length;
    const sign = stepRun("Sign Hersir.app with Hersir's certificate (macOS)");
    const check = stepRun("Check the archive (Linux, macOS)");
    expect(codesign(code(builds))).toBe(codesign(code(sign)) + codesign(code(check)));
    expect(builds).toContain("      - name: Sign Hersir.app with Hersir's certificate (macOS)\n        id: sign\n        if: steps.mode.outputs.mode == 'build' && runner.os == 'macOS'\n");
  });

  it("packs the macOS build with macOS's own tar, without extended attributes or the ._ files that would carry them", () => {
    expect(stepRun("Pack (Linux, macOS)")).toContain(
      'if [ "$RUNNER_OS" = macOS ]; then\n  COPYFILE_DISABLE=1 /usr/bin/tar --no-xattrs -czf "$out" \\\n',
    );
  });

  it("checks each archive in scratch folders under the runner's temp folder, never the runner's own install", () => {
    const env = (name) => build.split(`- name: ${name}\n`)[1].split("        run: |")[0];
    expect(env("Check the archive (Linux, macOS)")).toContain(
      [
        "          HERSIR_PREFIX: ${{ runner.temp }}/scratch",
        "          XDG_DATA_HOME: ${{ runner.temp }}/scratch/share",
        "          HERSIR_DATA_DIR: ${{ runner.temp }}/scratch/share/hersir",
        "",
      ].join("\n"),
    );
    expect(env("Check the archive (Windows)")).toContain(
      "          HERSIR_PREFIX: ${{ runner.temp }}\\scratch\n          HERSIR_DATA_DIR: ${{ runner.temp }}\\scratch-data\n",
    );
    // the check unpacks into a fresh checkout of the same commit, without the build's target or node_modules
    expect(build).toContain(
      "      - name: A fresh checkout of the same commit\n        if: steps.mode.outputs.mode == 'build'\n        shell: bash\n        run: git worktree add --detach \"$RUNNER_TEMP/fresh\" HEAD\n",
    );
  });

  it("on Windows reads the version from hersir-installed.txt, which install.ps1 -SkipBuild writes from the installed hersir.exe (GA-248)", () => {
    expect(stepRun("Check the archive (Windows)")).toContain(
      "$got = Get-Content -LiteralPath (Join-Path $env:HERSIR_PREFIX 'hersir-installed.txt')\n",
    );
    const ps1 = read("install.ps1");
    expect(ps1).toContain("$Marker = Join-Path $Prefix 'hersir-installed.txt'\n");
    expect(ps1).toContain("$installed = Invoke-Hersir $Exe @('--version')\n");
    expect(ps1).toContain("Set-Content -LiteralPath $Marker -Value $version -Encoding Ascii\n");
  });

  it("keeps each archive as an artifact named like the file, replaced when the run runs again", () => {
    const upload = (name) => builds.match(new RegExp(`- uses: actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02 # v4\\.6\\.2\\n(?: {8}if: .*\\n)? {8}with:\\n {10}name: ${name}\\n(?: {10}.*\\n)*`))?.[0];
    // HT-124: a built archive, or one taken from the run that built the same tree, by the same name
    expect(upload("\\$\\{\\{ steps\\.version\\.outputs\\.archive \\|\\| steps\\.reused\\.outputs\\.archive \\}\\}")).toContain("overwrite: true");
    expect(upload("SHA256SUMS")).toContain("overwrite: true");
  });
});

// The "What to build" step, with a stand-in gh that has the release, or not ($FAIL_GH).
describe.runIf(unix)("Release builds: what it builds", () => {
  const script = stepRun("The release's tag, or the pull request's commit");
  const step = (env) => {
    const dir = folder("what");
    tool(join(dir, "bin"), "gh", RECORDS);
    return runStep(script, dir, { RELEASE_TAG: "", INPUT_TAG: "", HEAD_SHA: "", ...env });
  };

  it("is a script with no expressions in it, so what runs here is what runs in CI", () => {
    expect(script).not.toContain("${{");
  });

  it("on a pull request: the pull request's last commit, no tag, and no question to GitHub", () => {
    const r = step({ GITHUB_EVENT_NAME: "pull_request", HEAD_SHA: "0123456789abcdef0123456789abcdef01234567" });
    expect(r.status, r.out).toBe(0);
    expect(r.outputs).toEqual({ ref: "0123456789abcdef0123456789abcdef01234567" });
    expect(r.ran).toEqual([]);
  });

  it.each([
    ["release", { RELEASE_TAG: "v0.16.0" }],
    ["workflow_dispatch", { INPUT_TAG: "v0.16.0" }],
  ])("on %s: the release's tag, once GitHub says the release is there", (event, env) => {
    const r = step({ GITHUB_EVENT_NAME: event, ...env });
    expect(r.status, r.out).toBe(0);
    expect(r.outputs).toEqual({ tag: "v0.16.0", ref: "refs/tags/v0.16.0" });
    expect(r.ran).toEqual(["gh [release] [view] [v0.16.0] [--repo] [Yotech-AI/hersir] [--json] [tagName]"]);
  });

  it.each(["", "0.16.0", "v0.16", "v0.16.0-beta.1", "production", "v0.16.0; echo hi"])(
    "by hand with the tag '%s', which isn't a version like v1.2.3: fails, and asks GitHub nothing",
    (tag) => {
      const r = step({ GITHUB_EVENT_NAME: "workflow_dispatch", INPUT_TAG: tag });
      expect(r.status).toBe(1);
      expect(r.out).toContain("isn't a version like v1.2.3, so there is no release to build.");
      expect(r.outputs).toEqual({});
      expect(r.ran).toEqual([]);
    },
  );

  it("by hand with a version that has no release: fails, and says so", () => {
    const r = step({ GITHUB_EVENT_NAME: "workflow_dispatch", INPUT_TAG: "v9.9.9", FAIL_GH: "1" });
    expect(r.status).toBe(1);
    expect(r.out).toContain("Yotech-AI/hersir has no release v9.9.9.");
    expect(r.outputs).toEqual({});
  });
});

// The "The version" step, in a folder with a tauri.conf.json and a stand-in git.
describe.runIf(unix)("Release builds: the version and the archive's name", () => {
  const script = stepRun("The version");
  const step = (env) => {
    const dir = folder("version");
    mkdirSync(join(dir, "src-tauri"));
    writeFileSync(join(dir, "src-tauri", "tauri.conf.json"), JSON.stringify({ productName: "Hersir", version: "1.2.3" }));
    tool(join(dir, "bin"), "git", "#!/bin/sh\necho 0123456789abcdef\n");
    return runStep(script, dir, { TAG: "", SYSTEM: "linux-x86_64", ARCH: "X64", EXT: "tar.gz", RUNNER_ARCH: "X64", ...env });
  };

  it("names the archive after the version in src-tauri/tauri.conf.json and the system", () => {
    expect(step({}).outputs).toEqual({ version: "1.2.3", archive: "hersir-1.2.3-linux-x86_64.tar.gz" });
    const mac = step({ SYSTEM: "macos-arm64", ARCH: "ARM64", RUNNER_ARCH: "ARM64" });
    expect(mac.outputs.archive).toBe("hersir-1.2.3-macos-arm64.tar.gz");
    const windows = step({ SYSTEM: "windows-x86_64", EXT: "zip" });
    expect(windows.outputs.archive).toBe("hersir-1.2.3-windows-x86_64.zip");
  });

  it("for a release: passes when the tag is that version, fails when it isn't", () => {
    expect(step({ TAG: "v1.2.3" }).status).toBe(0);
    const r = step({ TAG: "v1.2.4" });
    expect(r.status).toBe(1);
    expect(r.out).toContain("The release is v1.2.4, but its src-tauri/tauri.conf.json says version 1.2.3.");
    expect(r.outputs).toEqual({});
  });

  it("fails when the runner isn't the system the name says", () => {
    const r = step({ SYSTEM: "macos-arm64", ARCH: "ARM64", RUNNER_ARCH: "X64" });
    expect(r.status).toBe(1);
    expect(r.out).toContain("This runner is X64, not ARM64, so its build isn't macos-arm64.");
  });
});

// install.sh from where it reads /etc/os-release to where it prints the package line, with that os-release file
// instead: the check as it prints on a system missing WebKitGTK, then exit 1, as install.sh --check does.
function checkPrinting(osRelease) {
  const lines = read("install.sh").split("\n");
  const from = lines.indexOf('distro=""');
  // the build's line; with --skip-build, the line to run a ready-made build (GA-252)
  const to = lines.indexOf('  if [ "$SKIP_BUILD" = 1 ]; then say "  $(run_deps_command)"; else say "  $(deps_command)"; fi');
  expect(from).toBeGreaterThan(0);
  expect(lines[to + 1]).toBe("fi");
  return [
    "#!/usr/bin/env bash",
    lines.find((l) => l.startsWith("say() {")),
    "SKIP_BUILD=0 missing_cmds=() missing_libs=(webkit2gtk-4.1)",
    ...lines.slice(from, to + 2).map((l) => l.replaceAll("/etc/os-release", osRelease)),
    "exit 1",
    "",
  ].join("\n");
}

describe.runIf(linux)("Release builds: the system packages on ubuntu-22.04, as install.sh --check names them", () => {
  const script = stepRun("System packages, as install.sh --check names them");
  const step = (installSh) => {
    const dir = folder("packages");
    writeFileSync(join(dir, "os-release"), 'ID=ubuntu\nID_LIKE=debian\nVERSION_ID="22.04"\n');
    writeFileSync(join(dir, "install.sh"), installSh ?? checkPrinting(join(dir, "os-release")));
    for (const name of ["sudo", "apt", "apt-get"]) tool(join(dir, "bin"), name, RECORDS);
    return runStep(script, dir, {});
  };

  it("is a script with no expressions in it, and runs the release's own install.sh --check", () => {
    expect(script).toContain("bash ./install.sh --check");
    expect(script).not.toContain("${{");
  });

  it("runs exactly the line install.sh --check prints for Ubuntu, with apt -y, after apt-get update", () => {
    const r = step();
    expect(r.status, r.out).toBe(0);
    expect(r.ran).toEqual([
      "sudo [apt-get] [update]",
      "sudo [apt] [install] [-y] [libwebkit2gtk-4.1-dev] [build-essential] [curl] [wget] [file] [libxdo-dev] [libssl-dev] [libayatana-appindicator3-dev] [librsvg2-dev] [pkg-config] [git]",
    ]);
  });

  it("installs nothing when install.sh --check names no packages", () => {
    const r = step('#!/bin/sh\necho "Everything Hersir needs to build is here."\n');
    expect(r.status, r.out).toBe(0);
    expect(r.out).toContain("install.sh --check names no system packages to install.");
    expect(r.ran).toEqual([]);
  });
});

// Pack (Linux, macOS), then the check: the archive unpacked into a copy of the source (install.sh, tauri.conf.json and
// the icons), installed with the real install.sh --skip-build into a scratch prefix, home and data folder. The build is
// a stand-in: a hersir that says its version (GA-248: the programs are hersir and hersir-mcp).
describe.runIf(linux)("Release builds: the Linux archive, and its check with install.sh --skip-build", () => {
  const pack = stepRun("Pack (Linux, macOS)");
  const check = stepRun("Check the archive (Linux, macOS)");
  const ARCHIVE = "hersir-1.2.3-linux-x86_64.tar.gz";

  // A build in target/release whose hersir says hersir <says>, packed; and a fresh copy of the source to unpack it into.
  function packed({ says = "1.2.3", files = ["hersir", "hersir-mcp"] } = {}) {
    const dir = folder("archive");
    const build = join(dir, "build");
    for (const f of files) {
      tool(join(build, "target", "release"), f, `#!/bin/sh\n[ "$1" = --version ] && echo "${f} ${says}"\nexit 0\n`);
    }
    writeFileSync(join(build, "target", "release", "hersir.d"), "not in the archive\n");
    const temp = join(dir, "runner-temp");
    mkdirSync(temp);
    const r = runStep(pack, build, { RUNNER_OS: "Linux", RUNNER_TEMP: temp, ARCHIVE });
    const fresh = join(temp, "fresh");
    mkdirSync(join(fresh, "src-tauri"), { recursive: true });
    cpSync(join(ROOT, "install.sh"), join(fresh, "install.sh"));
    cpSync(join(ROOT, "src-tauri", "tauri.conf.json"), join(fresh, "src-tauri", "tauri.conf.json"));
    cpSync(join(ROOT, "src-tauri", "icons"), join(fresh, "src-tauri", "icons"), { recursive: true });
    return { dir, temp, fresh, pack: r, archive: join(temp, "builds", ARCHIVE) };
  }
  const checked = ({ dir, temp }, version = "1.2.3") =>
    runStep(check, dir, {
      ARCHIVE,
      VERSION: version,
      RUNNER_TEMP: temp,
      HOME: join(temp, "home"),
      HERSIR_PREFIX: join(temp, "scratch"),
      XDG_DATA_HOME: join(temp, "scratch", "share"),
      HERSIR_DATA_DIR: join(temp, "scratch", "share", "hersir"),
    });

  // HT-1: also when the build folder still has a hersir-tui that an earlier build of 0.23.0 or 0.24.0 left there
  it.each([[["hersir", "hersir-mcp"]], [["hersir", "hersir-mcp", "hersir-tui"]]])("holds target/release/hersir and target/release/hersir-mcp and nothing else, owned by root, from a build with %j", (files) => {
    const { pack: r, archive } = packed({ files });
    expect(r.status, r.out).toBe(0);
    const list = spawnSync("tar", ["--numeric-owner", "-tzvf", archive], { encoding: "utf8" }).stdout.trim().split("\n");
    expect(list.map((l) => l.split(/\s+/).at(-1))).toEqual(["target/release/hersir", "target/release/hersir-mcp"]);
    for (const line of list) expect(line).toMatch(/^-rwx\S+ 0\/0 /);
  });

  it("unpacked into the source, installs with install.sh --skip-build into the scratch prefix and says the version", () => {
    const build = packed();
    const r = checked(build);
    expect(r.status, r.out).toBe(0);
    expect(r.out).toContain("hersir --version: hersir 1.2.3\n");
    expect(r.out).not.toContain("hersir-tui");
    const prefix = join(build.temp, "scratch");
    expect(readdirSync(join(prefix, "lib", "hersir")).sort()).toEqual(["hersir", "hersir-launch", "hersir-mcp"]);
    expect(existsSync(join(prefix, "bin", "hersir"))).toBe(true);
    expect(existsSync(join(prefix, "share", "applications", "hersir.desktop"))).toBe(true);
    expect(existsSync(join(prefix, "lib", "gizai")) || existsSync(join(prefix, "bin", "gizai"))).toBe(false);
    // nothing outside the scratch folders: the home it was given stays empty
    expect(readdirSync(build.temp).sort()).toEqual(["builds", "fresh", "scratch"]);
  });

  it("fails when the installed hersir says another version", () => {
    const r = checked(packed({ says: "1.2.2" }));
    expect(r.status).toBe(1);
    expect(r.out).toContain("The installed hersir says hersir 1.2.2, not hersir 1.2.3.");
  });

  it("fails when the build has no hersir-mcp: the pack can't find it", () => {
    const r = packed({ files: ["hersir"] }).pack;
    expect(r.status).not.toBe(0);
    expect(r.out).toContain("target/release/hersir-mcp");
  });
});

// Write SHA256SUMS, in a folder with the downloaded archives (each holding its own name).
describe.runIf(linux)("Release builds: SHA256SUMS", () => {
  const script = stepRun("Write SHA256SUMS");
  // GA-401: the PWA's zip is the last line
  const NAMES = [
    "hersir-1.2.3-linux-x86_64.tar.gz",
    "hersir-1.2.3-macos-arm64.tar.gz",
    "hersir-1.2.3-windows-x86_64.zip",
    "hersir-web-1.2.3.zip",
  ];
  const step = (names, env = {}) => {
    const dir = folder("sums");
    for (const name of names) writeFileSync(join(dir, name), `${name}\n`);
    return { dir, ...runStep(script, dir, { TAG: "", ...env }) };
  };

  it("lists the three archives and the PWA's zip last, one line each as sha256sum writes it, and sha256sum -c passes", () => {
    const r = step(NAMES, { TAG: "v1.2.3" });
    expect(r.status, r.out).toBe(0);
    const sums = readFileSync(join(r.dir, "SHA256SUMS"), "utf8");
    expect(sums).toBe(NAMES.map((n) => `${sha256(join(r.dir, n))}  ${n}\n`).join(""));
    expect(r.out).toContain(NAMES.map((n) => `${n}: OK`).join("\n"));
    const again = spawnSync("sha256sum", ["-c", "SHA256SUMS"], { cwd: r.dir, encoding: "utf8" });
    expect(again.status, again.stdout).toBe(0);
  });

  it("on a pull request, with no tag: the same", () => {
    expect(step(NAMES).status).toBe(0);
  });

  it.each([
    ["one archive is missing", [NAMES[0], NAMES[2], NAMES[3]]],
    ["the PWA's zip is missing", NAMES.slice(0, 3)],
    ["one is another version", [NAMES[0], "hersir-1.2.4-macos-arm64.tar.gz", NAMES[2], NAMES[3]]],
    ["the PWA's zip is another version", [...NAMES.slice(0, 3), "hersir-web-1.2.4.zip"]],
    ["there is one too many", [...NAMES, "hersir-1.2.3-linux-arm64.tar.gz"]],
  ])("fails when %s", (_, names) => {
    const r = step(names);
    expect(r.status).toBe(1);
    expect(r.out).toContain(`, not ${NAMES.join(" ")}.`);
    expect(existsSync(join(r.dir, "SHA256SUMS"))).toBe(false);
  });

  it("fails when the archives aren't the release's version", () => {
    const r = step(NAMES, { TAG: "v1.2.4" });
    expect(r.status).toBe(1);
    expect(r.out).toContain("The archives are version 1.2.3, not the release's, v1.2.4.");
  });
});

// Upload to the release, in a folder with what the run kept, with a stand-in gh whose release lists $ASSETS.
describe.runIf(linux)("Release builds: the upload", () => {
  const script = stepRun("Upload to the release");
  const NAMES = [
    "hersir-1.2.3-linux-x86_64.tar.gz",
    "hersir-1.2.3-macos-arm64.tar.gz",
    "hersir-1.2.3-windows-x86_64.zip",
    "hersir-web-1.2.3.zip",
  ];
  const ALL = [...NAMES, "SHA256SUMS"];
  const GH = `#!/bin/sh
{ printf 'gh'; for a in "$@"; do printf ' [%s]' "$a"; done; echo; } >> "$RAN"
[ "$2" = view ] && printf '%s\\n' "$ASSETS"
exit 0
`;
  const step = ({ assets = ALL, change } = {}) => {
    const dir = folder("upload");
    for (const name of NAMES) writeFileSync(join(dir, name), `${name}\n`);
    writeFileSync(join(dir, "SHA256SUMS"), NAMES.map((n) => `${sha256(join(dir, n))}  ${n}\n`).join(""));
    if (change) writeFileSync(join(dir, change), "changed after SHA256SUMS\n");
    tool(join(dir, "bin"), "gh", GH);
    return runStep(script, dir, { TAG: "v1.2.3", GH_TOKEN: "stand-in", ASSETS: assets.join("\n") });
  };

  it("is a script with no expressions in it", () => {
    expect(script).not.toContain("${{");
  });

  it("uploads the three archives and the PWA's zip, then SHA256SUMS, replacing any, and checks the release lists the five", () => {
    const r = step({ assets: ["hersir-1.2.2-linux-x86_64.tar.gz", ...ALL] });
    expect(r.status, r.out).toBe(0);
    expect(r.ran).toEqual([
      `gh [release] [upload] [v1.2.3] ${NAMES.map((n) => `[${n}]`).join(" ")} [--clobber] [--repo] [Yotech-AI/hersir]`,
      "gh [release] [upload] [v1.2.3] [SHA256SUMS] [--clobber] [--repo] [Yotech-AI/hersir]",
      "gh [release] [view] [v1.2.3] [--repo] [Yotech-AI/hersir] [--json] [assets] [--jq] [.assets[].name]",
    ]);
  });

  it.each(ALL)("fails when the release doesn't list %s afterwards", (missing) => {
    const r = step({ assets: ALL.filter((a) => a !== missing) });
    expect(r.status).toBe(1);
    expect(r.out).toContain(`The release v1.2.3 has no ${missing}.`);
  });

  it("uploads nothing when an archive doesn't match SHA256SUMS", () => {
    const r = step({ change: NAMES[1] });
    expect(r.status).not.toBe(0);
    expect(r.ran).toEqual([]);
  });
});

describe("Release builds: the docs", () => {
  const releasing = read("docs/RELEASING.md");
  const platforms = read("docs/PLATFORMS.md");

  it("RELEASING.md's check of a release names its four files and how to list them", () => {
    expect(releasing).toContain("gh release view vX.Y.Z --json assets");
    for (const file of [
      "hersir-X.Y.Z-linux-x86_64.tar.gz",
      "hersir-X.Y.Z-macos-arm64.tar.gz",
      "hersir-X.Y.Z-windows-x86_64.zip",
      "SHA256SUMS",
    ]) {
      expect(releasing).toContain(`\`${file}\``);
    }
    expect(releasing).toContain("`<sha256>  <file name>`, as `sha256sum` writes it");
    expect(releasing).toContain("gh workflow run release-builds.yml -f tag=vX.Y.Z");
  });

  it("RELEASING.md's rule: nothing signed beyond the build's own signature, never an account or a certificate", () => {
    const rule = releasing.split("\n").find((l) => l.startsWith("- **Nothing signed beyond"));
    expect(rule).toContain("on macOS, the ad-hoc signature every Apple silicon build has");
    expect(rule).toContain("never set up an account or buy a certificate");
    expect(releasing).not.toContain("No binaries attached yet");
  });

  // GA-422 QA: the PWA's one-time setup, by the variables' names as Jeffrey sets them, word for word.
  it("RELEASING.md's one-time setup lists HERSIR_WEB_R2, HERSIR_WEB_CLIENT_ID and HERSIR_WEB_VAPID_PUBLIC_KEY, with where they come from and where to set them", () => {
    const sections = releasing.split(/\n(?=## )/);
    const setup = sections.find((s) => s.startsWith("## The PWA's one-time setup\n"));
    expect(setup).toBeDefined();
    // before Making a release, which needs it, with the macOS certificate's one-time setup between them (HT-128)
    const making = sections.findIndex((s) => s.startsWith("## Making a release\n"));
    expect(sections.indexOf(setup)).toBe(making - 2);
    expect(sections[making - 1]).toMatch(/^## The macOS certificate\n/);
    expect(setup).toContain("Settings → Secrets and variables → Actions → Variables");
    const item = (name) => setup.split("\n").find((l) => l.startsWith(`- \`${name}\`: `));
    expect(item("HERSIR_WEB_R2")).toContain("`https://<account id>.eu.r2.cloudflarestorage.com`");
    const client = item("HERSIR_WEB_CLIENT_ID");
    expect(client).toContain("Hersir Cloud's RUNBOOK, step 8");
    expect(client).toContain('`php artisan passport:client --public --name="Hersir web" --redirect_uri=https://app.hersir.dev/callback`');
    expect(client).toContain("a UUID in lowercase hex");
    expect(client).toContain("`VITE_HERSIR_WEB_CLIENT_ID`");
    const vapid = item("HERSIR_WEB_VAPID_PUBLIC_KEY");
    expect(vapid).toContain("Hersir Cloud's RUNBOOK, step 9");
    expect(vapid).toContain("the `VAPID_PUBLIC_KEY` that `php artisan webpush:vapid --show` prints");
    expect(vapid).toContain("87 base64url characters starting with `B`");
    expect(vapid).toContain("`VITE_VAPID_PUBLIC_KEY`");
    expect(vapid).toContain("Never its `VAPID_PRIVATE_KEY`");
    expect(setup).toContain("A pull request without them builds with a stand-in for each, and a warning");
    expect(setup).toContain("`scripts/web-release.mjs settings`");
    // the zip's item in Making a release links to it, by the anchor GitHub gives the heading
    const anchor = "the-pwas-one-time-setup";
    expect("The PWA's one-time setup".toLowerCase().replace(/[^a-z0-9 -]/g, "").replace(/ /g, "-")).toBe(anchor);
    const zip = releasing.split("\n").find((l) => l.trim().startsWith("- `hersir-web-X.Y.Z.zip`: "));
    expect(zip).toContain(`(#${anchor})`);
    for (const name of ["HERSIR_WEB_R2", "HERSIR_WEB_CLIENT_ID", "HERSIR_WEB_VAPID_PUBLIC_KEY"]) expect(zip).toContain(`\`${name}\``);
  });

  it("remote.md says a release sets the VAPID key and the client id from the two variables, with the PWA's own sentences", () => {
    const remote = read("docs/remote.md").replace(/\n/g, " ");
    expect(remote).toContain(
      "A release sets the VAPID key from the repository's variable `HERSIR_WEB_VAPID_PUBLIC_KEY` and the client id from `HERSIR_WEB_CLIENT_ID`",
    );
    expect(remote).toContain('a build without it says "This build of Hersir has no Hersir Cloud client id (VITE_HERSIR_WEB_CLIENT_ID)." at sign-in');
    expect(read("src/web/signin.ts")).toContain('"This build of Hersir has no Hersir Cloud client id (VITE_HERSIR_WEB_CLIENT_ID)."');
    expect(remote).toContain(`A build without it says "Notifications can't be turned on in this version of Hersir." at Allow notifications.`);
    expect(read("src/web/notify.ts")).toContain(`export const NO_KEY = "Notifications can't be turned on in this version of Hersir.";`);
  });

  it("PLATFORMS.md says the same: the workflow, the three archives, and no binaries line left", () => {
    expect(platforms).toContain("`.github/workflows/release-builds.yml` attaches ready-made builds to every release");
    for (const file of ["hersir-X.Y.Z-linux-x86_64.tar.gz", "hersir-X.Y.Z-macos-arm64.tar.gz", "hersir-X.Y.Z-windows-x86_64.zip"]) {
      expect(platforms).toContain(`\`${file}\``);
    }
    expect(platforms).not.toContain("no binaries in releases");
    expect(platforms).not.toContain("Releases stay as they are: no binaries attached.");
  });
});

// ---- HT-124: a published release takes its pull request's builds when the tree is the same ----

// A stand-in gh for both steps: gh api repos/<repo>/<path> [--jq <expr>] answers from $GH_DIR/<path, with / ? & = as _>.json
// through jq, as gh's own --jq; gh run download <id> --repo <repo> --name <name> --dir <dir> copies
// $GH_DIR/runs/<id>/<name>. Anything else, or a file that isn't there, is GitHub's 404. Each call goes to $RAN.
const GH_API = `#!/bin/sh
{ printf 'gh'; for a in "$@"; do printf ' [%s]' "$a"; done; echo; } >> "$RAN"
case "$1 $2" in
  "run download")
    name="" dir="" prev=""
    for a in "$@"; do case "$prev" in --name) name="$a" ;; --dir) dir="$a" ;; esac; prev="$a"; done
    [ -f "$GH_DIR/runs/$3/$name" ] || { echo "no artifact matches any of the names or patterns provided" >&2; exit 1; }
    cp "$GH_DIR/runs/$3/$name" "$dir/$name" ;;
  api\\ repos/*)
    key="$(printf '%s' "\${2#repos/$GITHUB_REPOSITORY/}" | tr '/?&=' '____')"
    [ -f "$GH_DIR/$key.json" ] || { echo "HTTP 404: Not Found" >&2; exit 1; }
    if [ "$3" = --jq ]; then jq -r "$4" "$GH_DIR/$key.json"; else cat "$GH_DIR/$key.json"; fi ;;
  *) echo "HTTP 404: Not Found" >&2; exit 1 ;;
esac
`;
const key = (path) => path.replace(/[/?&=]/g, "_");

describe.runIf(unix)("Release builds: a published release takes the archives its pull request's Install run built of the same tree (HT-124)", () => {
  const script = stepRun("The pull request's builds of the same tree");
  const TAG = "v9.9.9";
  const MERGE = "a".repeat(40);
  const HEAD = "b".repeat(40);
  const ARCHIVES = ["hersir-9.9.9-linux-x86_64.tar.gz", "hersir-9.9.9-macos-arm64.tar.gz", "hersir-9.9.9-windows-x86_64.zip"];
  const PULLS = key("pulls?state=closed&base=production&sort=updated&direction=desc&per_page=30");
  const INSTALL_RUNS = key(`actions/workflows/install.yml/runs?event=pull_request&head_sha=${HEAD}&per_page=20`);

  // GitHub as it is after the release's pull request #516 merged with a merge commit of the same tree, and its Install
  // run 900 passed with the three archives, the PWA's zip and SHA256SUMS. `o` replaces an answer (null: none).
  function decide(o = {}) {
    const dir = folder("reuse");
    tool(join(dir, "bin"), "gh", GH_API);
    const answers = {
      [key(`commits/${TAG}`)]: { sha: MERGE },
      [PULLS]: [
        { number: 515, merge_commit_sha: "c".repeat(40), head: { sha: "d".repeat(40) } },
        { number: 516, merge_commit_sha: MERGE, head: { sha: HEAD } },
      ],
      [key(`git/commits/${MERGE}`)]: { tree: { sha: "t".repeat(40) } },
      [key(`git/commits/${HEAD}`)]: { tree: { sha: "t".repeat(40) } },
      [INSTALL_RUNS]: {
        workflow_runs: [
          // As GitHub lists them once #516 is merged: pull_requests is empty, as GitHub fills it only with open pull
          // requests (QA, 17 Dec 2026: #516's real Install run 50014652226 says pull_requests: [] now).
          { id: 880, head_sha: HEAD, head_branch: "main", event: "pull_request", status: "completed", conclusion: "failure", pull_requests: [] },
          { id: 900, head_sha: HEAD, head_branch: "main", event: "pull_request", status: "completed", conclusion: "success", pull_requests: [] },
        ],
      },
      [key("actions/runs/900/artifacts?per_page=100")]: {
        artifacts: [...ARCHIVES, "hersir-web-9.9.9.zip", "SHA256SUMS", "fake-release"].map((name) => ({ name, expired: false })),
      },
      ...o,
    };
    for (const [k, v] of Object.entries(answers)) if (v !== null) writeFileSync(join(dir, `${k}.json`), JSON.stringify(v));
    const r = runStep(script, dir, { GH_DIR: dir, TAG, GITHUB_SERVER_URL: "https://github.com" });
    return { ...r, gh: r.ran.filter((l) => l.startsWith("gh")) };
  }
  const built = (r, why) => {
    expect(r.status, r.out).toBe(0);
    expect(r.outputs).toEqual({});
    expect(r.out).toContain(`Built here: ${why}`);
  };

  it("is a script with no expressions in it, and runs only for a published release", () => {
    expect(script).not.toContain("${{");
    expect(workflow).toContain("      - name: The pull request's builds of the same tree\n        id: reuse\n        if: github.event_name == 'release'\n");
    expect(job("what")).toContain("      reuse: ${{ steps.reuse.outputs.run }}\n");
    expect(job("builds")).toContain("      reuse: ${{ needs.what.outputs.reuse }}\n");
  });

  it("takes Install run 900 of #516 when the release's commit is #516's merge with its head's tree, and that run passed with the archives (as GitHub lists it after the merge)", () => {
    const r = decide();
    expect(r.status, r.out).toBe(0);
    expect(r.outputs).toEqual({ run: "900" });
    expect(r.out).toContain(`Taken from Install run 900 of #516 (https://github.com/Yotech-AI/hersir/actions/runs/900): ${MERGE} has the tree of its head ${HEAD}.`);
    expect(r.out).not.toContain("Built here");
  });

  it("builds when the release's commit isn't the merge of a pull request into production", () => {
    built(decide({ [key(`commits/${TAG}`)]: { sha: "e".repeat(40) } }), `${"e".repeat(40)} isn't the merge of a pull request into production.`);
  });

  it("builds when the release's tree isn't the pull request's head's tree (production had another change)", () => {
    built(decide({ [key(`git/commits/${MERGE}`)]: { tree: { sha: "u".repeat(40) } } }), `${MERGE}'s tree (${"u".repeat(40)}) isn't the tree of #516's head ${HEAD} (${"t".repeat(40)}).`);
  });

  it.each([
    ["no Install run of that head", { workflow_runs: [] }, "#516 has no Install run of"],
    ["only a run of another commit", { workflow_runs: [{ id: 900, head_sha: "f".repeat(40), head_branch: "main", event: "pull_request", status: "completed", conclusion: "success", pull_requests: [] }] }, "#516 has no Install run of"],
    ["its newest run failed", { workflow_runs: [{ id: 900, head_sha: HEAD, head_branch: "main", event: "pull_request", status: "completed", conclusion: "success", pull_requests: [] }, { id: 950, head_sha: HEAD, head_branch: "main", event: "pull_request", status: "completed", conclusion: "failure", pull_requests: [] }] }, "#516's newest Install run, 950, is completed failure, not completed success."],
    ["its newest run still runs", { workflow_runs: [{ id: 960, head_sha: HEAD, head_branch: "main", event: "pull_request", status: "in_progress", conclusion: null, pull_requests: [] }] }, "#516's newest Install run, 960, is in_progress null, not completed success."],
  ])("builds when #516 has %s", (_, runs, why) => {
    built(decide({ [INSTALL_RUNS]: runs }), why);
  });

  it.each(["hersir-9.9.9-macos-arm64.tar.gz", "SHA256SUMS"])("builds when Install run 900 has no %s any more (expired)", (name) => {
    const artifacts = [...ARCHIVES, "hersir-web-9.9.9.zip", "SHA256SUMS"].map((n) => ({ name: n, expired: n === name }));
    built(decide({ [key("actions/runs/900/artifacts?per_page=100")]: { artifacts } }), `Install run 900 has no ${name} (any more).`);
  });

  it("builds when GitHub can't be read, at any of the questions", () => {
    built(decide({ [key(`commits/${TAG}`)]: null }), `couldn't read the commit of ${TAG}.`);
    built(decide({ [PULLS]: null }), "couldn't read the pull request that made");
    built(decide({ [key(`git/commits/${HEAD}`)]: null }), `couldn't read the trees of ${MERGE} and ${HEAD}.`);
    built(decide({ [INSTALL_RUNS]: null }), "couldn't read #516's Install runs.");
    built(decide({ [key("actions/runs/900/artifacts?per_page=100")]: null }), "couldn't read the artifacts of Install run 900.");
  });
});

describe.runIf(unix)("builds.yml: an archive taken from the run that built the same tree must match that run's SHA256SUMS (HT-124)", () => {
  const script = stepRun("The archive of the run that built the same tree");
  const ARCHIVE = "hersir-9.9.9-linux-x86_64.tar.gz";

  // Run 900's artifacts: the archive and SHA256SUMS (with `sums` instead, or without the archive).
  function take({ tag = "v9.9.9", data = "the build\n", sums, archive = true } = {}) {
    const dir = folder("take");
    tool(join(dir, "bin"), "gh", GH_API);
    mkdirSync(join(dir, "runs/900"), { recursive: true });
    mkdirSync(join(dir, "temp"));
    if (archive) writeFileSync(join(dir, "runs/900", ARCHIVE), data);
    const sum = createHash("sha256").update("the build\n").digest("hex");
    writeFileSync(join(dir, "runs/900/SHA256SUMS"), sums ?? `${"0".repeat(64)}  hersir-9.9.9-macos-arm64.tar.gz\n${sum}  ${ARCHIVE}\n`);
    const r = runStep(script, dir, { GH_DIR: dir, RUN: "900", TAG: tag, SYSTEM: "linux-x86_64", EXT: "tar.gz", RUNNER_TEMP: join(dir, "temp") });
    return { ...r, dir };
  }

  it("is a script with no expressions in it, and runs only when the job takes another run's archive", () => {
    expect(script).not.toContain("${{");
    expect(builds).toContain("      - name: The archive of the run that built the same tree\n        id: reused\n        if: steps.mode.outputs.mode == 'reuse'\n");
  });

  it("downloads run 900's archive and SHA256SUMS, checks the archive against its line, and names it", () => {
    const r = take();
    expect(r.status, r.out).toBe(0);
    expect(r.outputs).toEqual({ archive: ARCHIVE });
    expect(readFileSync(join(r.dir, "temp/builds", ARCHIVE), "utf8")).toBe("the build\n");
    expect(r.ran).toContain(`gh [run] [download] [900] [--repo] [Yotech-AI/hersir] [--name] [${ARCHIVE}] [--dir] [${join(r.dir, "temp/builds")}]`);
    expect(r.ran).toContain(`gh [run] [download] [900] [--repo] [Yotech-AI/hersir] [--name] [SHA256SUMS] [--dir] [${join(r.dir, "temp/reused")}]`);
  });

  it("fails when the archive doesn't match its line in that run's SHA256SUMS", () => {
    const r = take({ data: "another build\n" });
    expect(r.status).not.toBe(0);
    expect(r.out).toContain(`${ARCHIVE} of run 900 doesn't match its SHA256SUMS.`);
    expect(r.outputs).toEqual({});
  });

  it("fails when that SHA256SUMS has no line for the archive, or two", () => {
    expect(take({ sums: `${"0".repeat(64)}  hersir-9.9.9-macos-arm64.tar.gz\n` }).out).toContain(`The SHA256SUMS of run 900 has no line for ${ARCHIVE}.`);
    const twice = take({ sums: `${"0".repeat(64)}  ${ARCHIVE}\n${"1".repeat(64)}  ${ARCHIVE}\n` });
    expect(twice.status).not.toBe(0);
    expect(twice.out).toContain(`The SHA256SUMS of run 900 has no line for ${ARCHIVE}.`);
  });

  it("fails, with the command that builds the release again, when the archive can't be downloaded", () => {
    const r = take({ archive: false });
    expect(r.status).not.toBe(0);
    expect(r.out).toContain(`Couldn't download ${ARCHIVE} from run 900: build the release again by hand (gh workflow run release-builds.yml -f tag=v9.9.9 --ref v9.9.9).`);
  });

  it("takes nothing without a release's tag", () => {
    const r = take({ tag: "" });
    expect(r.status).not.toBe(0);
    expect(r.out).toContain("Taking run 900's archive needs a release's tag, not (none).");
    expect(r.ran.filter((l) => l.startsWith("gh"))).toEqual([]);
  });
});
