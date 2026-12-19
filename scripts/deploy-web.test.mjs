// GA-401 QA: Deploy app.hersir.dev (.github/workflows/deploy-web.yml). Its one job, deploy-web, runs here step by
// step as GitHub runs it (each run: step with bash -e, its env: from the workflow with the expressions filled in, its
// if: on inputs.dry_run), in a scratch checkout of a fake release v9.9.9 (a git repository with its tag, release-signers
// holding a throwaway key, scripts/web-release.mjs and wrangler.jsonc), against stand-ins for gh (the release's assets
// in a folder), npm, wrangler, curl and sleep. The release is signed with that throwaway key by ssh-keygen -Y sign,
// never with Hersir's own keys, and the zip is packed with zip -X -D as Release builds packs it.
// - A signed release passes every check; with dry_run it stops before Cloudflare (no npm, wrangler or curl), without
//   it wrangler deploys with the two secrets, which reach that step only.
// - Refused, with one line that says why and nothing deployed: a tag that isn't a version, a draft or pre-release, no
//   SHA256SUMS, no zip, no signature, a signature by another key or over another commit or SHA256SUMS, a zip that
//   doesn't match the signed SHA256SUMS or has no one line there, and a zip whose files aren't its list's.
// - The approval itself (the environment pwa with Jeffrey as its reviewer) is GitHub's: read from the file here.
// Linux only: bash, ssh-keygen, sha256sum, zip and unzip as on GitHub's ubuntu-24.04.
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
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, beforeAll, describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const FILE = ".github/workflows/deploy-web.yml";
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const workflow = read(FILE);
const linux = process.platform === "linux";
const has = (tool, ...args) => spawnSync(tool, args).status === 0;
const tools = linux && has("zip", "-v") && has("unzip", "-v") && has("sha256sum", "--version") && !spawnSync("ssh-keygen", ["-?"]).error;
const sha256 = (data) => createHash("sha256").update(data).digest("hex");

const TAG = "v9.9.9";
const ZIP = "hersir-web-9.9.9.zip";
const SIG = "hersir-9.9.9.sig";
const SECRETS = { CLOUDFLARE_API_TOKEN: "stand-in-cloudflare-token", CLOUDFLARE_ACCOUNT_ID: "stand-in-account-id" };

// ---------- the workflow's job, as steps ----------

// The job's steps: name, id, if, uses, run, env (name → value with its expressions) and working-directory.
function steps() {
  const lines = workflow.split("\n");
  const start = lines.indexOf("    steps:");
  const blocks = [];
  for (const line of lines.slice(start + 1)) {
    if (/^ {6}- /.test(line)) blocks.push([line.replace(/^ {6}- /, "        ")]);
    else if (blocks.length && (line.startsWith("        ") || line.trim() === "")) blocks.at(-1).push(line);
    else if (blocks.length && /^\S|^ {0,5}\S/.test(line)) break;
  }
  return blocks.map((b) => {
    const step = { env: {} };
    for (let i = 0; i < b.length; i++) {
      const m = b[i].match(/^ {8}([\w-]+):(?: (.*))?$/);
      if (!m) continue;
      const [, key, value = ""] = m;
      if (key === "env") {
        for (i++; i < b.length && /^ {10}\S/.test(b[i]); i++) {
          const [, k, v] = b[i].match(/^ {10}(\w+): (.*)$/);
          step.env[k] = v.replace(/^"(.*)"$/, "$1");
        }
        i--;
      } else if (key === "run" && value === "|") {
        const body = [];
        for (i++; i < b.length && (b[i].trim() === "" || /^ {10}/.test(b[i])); i++) body.push(b[i].slice(10));
        i--;
        step.run = `${body.join("\n").trimEnd()}\n`;
      } else if (key === "with") {
        step.with = {};
        for (i++; i < b.length && /^ {10}\S/.test(b[i]); i++) {
          const [, k, v] = b[i].match(/^ {10}([\w-]+): (.*)$/);
          step.with[k] = v;
        }
        i--;
      } else step[key] = value;
    }
    return step;
  });
}
const STEPS = steps();
const step = (name) => STEPS.find((s) => s.name === name) ?? (() => { throw new Error(`no step ${name}`); })();

// ---------- a fake release, and the job run against it ----------

const scratch = realpathSync(mkdtempSync(join(tmpdir(), "deploy-web-")));
afterAll(() => rmSync(scratch, { recursive: true, force: true }));
const folder = (name) => mkdtempSync(join(scratch, `${name}-`));
const run = (cmd, args, opts = {}) => {
  const r = spawnSync(cmd, args, { encoding: "utf8", ...opts });
  if (r.status !== 0) throw new Error(`${cmd} ${args.join(" ")}: ${r.stderr}${r.stdout}`);
  return r.stdout.trim();
};

// gh, as a stand-in: writes its arguments to $RAN; release view answers "<isDraft> <isPrerelease>" and the names of
// the assets in $RELEASE, release download copies the patterns into --dir.
const GH = `#!/bin/sh
{ printf 'gh'; for a in "$@"; do printf ' [%s]' "$a"; done; echo; } >> "$RAN"
case "$1 $2" in
  "release view")
    [ "$3" = "$FAKE_TAG" ] || { echo "release not found" >&2; exit 1; }
    echo "\${FAKE_STATE:-false false}"
    ls "$RELEASE" ;;
  "release download")
    dir="" prev="" patterns=""
    for a in "$@"; do
      case "$prev" in --dir) dir="$a" ;; --pattern) patterns="$patterns $a" ;; esac
      prev="$a"
    done
    mkdir -p "$dir"
    for p in $patterns; do [ -f "$RELEASE/$p" ] && cp "$RELEASE/$p" "$dir/$p"; done ;;
  *) echo "HTTP 404: Not Found ($*)" >&2; exit 1 ;;
esac
`;
// npm, curl and sleep: write how they ran (npm with whether it saw a Cloudflare secret) to $RAN. npm ci --prefix X puts
// a stand-in wrangler in X/node_modules/.bin; curl -o FILE URL serves what $SERVED/<path> holds.
const RECORD = `{ printf '%s' "\${0##*/}"; for a in "$@"; do printf ' [%s]' "$a"; done; echo; } >> "$RAN"`;
const NPM = `#!/bin/sh
${RECORD}
echo "npm saw token=\${CLOUDFLARE_API_TOKEN:-none} account=\${CLOUDFLARE_ACCOUNT_ID:-none}" >> "$RAN"
prefix="" prev=""
for a in "$@"; do [ "$prev" = --prefix ] && prefix="$a"; prev="$a"; done
mkdir -p "$prefix/node_modules/.bin"
cat > "$prefix/node_modules/.bin/wrangler" <<'W'
#!/bin/sh
{ printf 'wrangler'; for a in "$@"; do printf ' [%s]' "$a"; done; echo; } >> "$RAN"
echo "wrangler saw token=$CLOUDFLARE_API_TOKEN account=$CLOUDFLARE_ACCOUNT_ID metrics=$WRANGLER_SEND_METRICS" >> "$RAN"
mkdir -p "$SERVED" && cp -R scripts/deploy-web/site/. "$SERVED/"
exit "\${FAIL_WRANGLER:-0}"
W
chmod 755 "$prefix/node_modules/.bin/wrangler"
`;
const CURL = `#!/bin/sh
${RECORD}
out="" prev="" url=""
for a in "$@"; do [ "$prev" = -o ] && out="$a"; url="$a"; prev="$a"; done
path="\${url#https://app.hersir.dev/}"
[ -n "$path" ] && [ "$path" != "$url" ] || path=index.html
[ -f "$SERVED/$path" ] || { echo "curl: (22) The requested URL returned error: 404" >&2; exit 22; }
cp "$SERVED/$path" "$out"
`;
const SLEEP = `#!/bin/sh\n${RECORD}\n`;

const BUILD = {
  "index.html": "<!doctype html><script type=\"module\" src=\"/assets/web.js\"></script>\n",
  "assets/web.js": "console.log('the Chief');\n",
  "manifest.webmanifest": '{"name":"Hersir"}\n',
};

let keys;
beforeAll(() => {
  if (!tools) return;
  keys = folder("keys");
  for (const name of ["release", "other"]) run("ssh-keygen", ["-q", "-t", "ed25519", "-N", "", "-C", `throwaway ${name}`, "-f", join(keys, name)]);
});

// A checkout of the release's tag (the job's actions/checkout) and the release's assets on GitHub, signed by `key`.
// `files` is what the zip holds (the list is written for BUILD unless `list` says otherwise); `sumsLine` the zip's line
// in SHA256SUMS (null: none); `signedSums` what the signature is over (by default SHA256SUMS); `signedCommit` the commit
// it names; `assets` which of SHA256SUMS, the sig and the zip the release has.
function fake({
  key = "release",
  files = BUILD,
  zipChange,
  sumsLine,
  signedSums,
  signedCommit,
  assets = ["SHA256SUMS", SIG, ZIP],
} = {}) {
  const dir = folder("run");
  const workspace = join(dir, "workspace");
  mkdirSync(join(workspace, "scripts/deploy-web"), { recursive: true });
  cpSync(join(ROOT, "scripts/web-release.mjs"), join(workspace, "scripts/web-release.mjs"));
  cpSync(join(ROOT, "scripts/deploy-web/wrangler.jsonc"), join(workspace, "scripts/deploy-web/wrangler.jsonc"));
  const pub = readFileSync(join(keys, "release.pub"), "utf8").split(" ").slice(0, 2).join(" ");
  writeFileSync(join(workspace, "release-signers"), `hersir-release namespaces="hersir-release" ${pub} throwaway QA key\n`);
  const git = (...a) => run("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...a], { cwd: workspace });
  git("init", "-q", "-b", "production");
  git("add", "-A");
  git("commit", "-q", "-m", "Release 9.9.9");
  git("tag", "-a", "-m", TAG, TAG);
  const commit = git("rev-parse", `${TAG}^{commit}`);

  // the PWA as Release builds packs it
  const site = join(dir, "dist-web");
  for (const [path, text] of Object.entries(BUILD)) {
    mkdirSync(dirname(join(site, path)), { recursive: true });
    writeFileSync(join(site, path), text);
  }
  run("node", [join(ROOT, "scripts/web-release.mjs"), "list", site, "9.9.9", commit]);
  for (const [path, text] of Object.entries(files)) {
    if (BUILD[path] === text) continue;
    mkdirSync(dirname(join(site, path)), { recursive: true });
    writeFileSync(join(site, path), text);
  }
  const release = join(dir, "release");
  mkdirSync(release);
  // never with $ZIP in zip's environment: Info-ZIP's zip takes it as its options
  const env = { ...process.env };
  delete env.ZIP;
  run("zip", ["-q", "-X", "-D", "-r", join(release, ZIP), "."], { cwd: site, env });
  const zipSum = sha256(readFileSync(join(release, ZIP)));
  if (zipChange) writeFileSync(join(release, ZIP), Buffer.concat([readFileSync(join(release, ZIP)), Buffer.from(zipChange)]));
  const sums = `${"a".repeat(64)}  hersir-9.9.9-linux-x86_64.tar.gz\n${"b".repeat(64)}  hersir-9.9.9-macos-arm64.tar.gz\n${"c".repeat(64)}  hersir-9.9.9-windows-x86_64.zip\n${sumsLine === undefined ? `${zipSum}  ${ZIP}\n` : (sumsLine ?? "")}`;
  writeFileSync(join(release, "SHA256SUMS"), sums);
  writeFileSync(join(dir, "message"), `hersir ${TAG} ${signedCommit ?? commit}\n${signedSums ?? sums}`);
  run("ssh-keygen", ["-q", "-Y", "sign", "-n", "hersir-release", "-f", join(keys, key), join(dir, "message")]);
  cpSync(join(dir, "message.sig"), join(release, SIG));
  for (const a of ["SHA256SUMS", SIG, ZIP]) if (!assets.includes(a)) rmSync(join(release, a));

  const bin = join(dir, "bin");
  mkdirSync(bin);
  for (const [name, script] of [["gh", GH], ["npm", NPM], ["curl", CURL], ["sleep", SLEEP]]) {
    writeFileSync(join(bin, name), script);
    chmodSync(join(bin, name), 0o755);
  }
  return { dir, workspace, release, commit, bin };
}

// Runs the job against `f` as GitHub would for `event`: "release" (published) or "dispatch" with `inputs`. Returns
// each step that ran with its status and output, what the stand-ins ran, and whether the job passed.
function deploy(f, { event = "dispatch", inputs = { tag: TAG, dry_run: false }, secrets = SECRETS, state } = {}) {
  const temp = join(f.dir, "runner-temp");
  mkdirSync(temp, { recursive: true });
  const ran = join(f.dir, "ran.txt");
  const served = join(f.dir, "served");
  const outputs = {};
  const value = (expr) => {
    expr = expr.trim();
    if (expr === "github.event.release.tag_name") return event === "release" ? TAG : "";
    if (expr === "inputs.tag") return event === "dispatch" ? inputs.tag : "";
    if (expr === "inputs.dry_run") return event === "dispatch" && inputs.dry_run ? "true" : "";
    if (expr === "github.token") return "stand-in-github-token";
    if (expr === "github.workspace") return f.workspace;
    if (expr === "runner.temp") return temp;
    let m = expr.match(/^steps\.(\w+)\.outputs\.(\w+)$/);
    if (m) return outputs[m[1]]?.[m[2]] ?? "";
    m = expr.match(/^secrets\.(\w+)$/);
    if (m) return secrets[m[1]] ?? "";
    throw new Error(`no value for \${{ ${expr} }}`);
  };
  const fill = (text) => text.replace(/\$\{\{(.*?)\}\}/g, (_, e) => value(e));
  const dry = event === "dispatch" && inputs.dry_run === true;
  const result = { steps: [], passed: true };
  for (const s of STEPS) {
    if (s.if) {
      if (s.if === "${{ inputs.dry_run }}") { if (!dry) continue; }
      else if (s.if === "${{ !inputs.dry_run }}") { if (dry) continue; }
      else throw new Error(`no if like ${s.if}`);
    }
    if (s.uses) {
      if (s.uses.startsWith("actions/checkout@")) run("git", ["checkout", "-q", fill(s.with.ref)], { cwd: f.workspace });
      else if (!s.uses.startsWith("actions/setup-node@")) throw new Error(`no stand-in for ${s.uses}`);
      continue;
    }
    const env = Object.fromEntries(Object.entries(s.env).map(([k, v]) => [k, fill(v)]));
    const output = join(temp, "github-output.txt");
    rmSync(output, { force: true });
    const script = join(f.dir, "step.sh");
    writeFileSync(script, s.run.endsWith("\n") ? s.run : `${s.run}\n`);
    const r = spawnSync("bash", ["-e", script], {
      cwd: s["working-directory"] ? fill(s["working-directory"]) : f.workspace,
      encoding: "utf8",
      env: {
        PATH: `${f.bin}:${process.env.PATH}`,
        HOME: f.dir,
        LC_ALL: "C",
        RAN: ran,
        SERVED: served,
        RELEASE: f.release,
        FAKE_TAG: TAG,
        FAKE_STATE: state ?? "false false",
        GITHUB_OUTPUT: output,
        GITHUB_REPOSITORY: "Yotech-AI/hersir",
        GITHUB_WORKSPACE: f.workspace,
        RUNNER_TEMP: temp,
        ...env,
      },
    });
    if (s.id && existsSync(output)) {
      outputs[s.id] = Object.fromEntries(readFileSync(output, "utf8").split("\n").filter(Boolean).map((l) => [l.split("=")[0], l.slice(l.indexOf("=") + 1)]));
    }
    result.steps.push({ name: s.name, status: r.status, out: `${r.stdout}${r.stderr}` });
    if (r.status !== 0) {
      result.passed = false;
      break;
    }
  }
  result.ran = existsSync(ran) ? readFileSync(ran, "utf8").trimEnd().split("\n") : [];
  result.last = result.steps.at(-1);
  result.site = join(f.workspace, "scripts/deploy-web/site");
  return result;
}

const CHECKS = [
  "The release's tag",
  "The tag's commit",
  "Download the release's signature, SHA256SUMS and hersir-web-X.Y.Z.zip",
  "Check the signature (release-signers)",
  "Check hersir-web-X.Y.Z.zip against the signed SHA256SUMS",
  "Unpack it and check its files against its list",
];
const CLOUDFLARE = ["Install wrangler (scripts/deploy-web/package-lock.json)", "Deploy to app.hersir.dev (wrangler deploy)", "app.hersir.dev serves it"];
const touchedCloudflare = (r) => r.ran.filter((l) => /^(npm|wrangler|curl)\b/.test(l));

// ---------- the file ----------

describe("Deploy app.hersir.dev: when it runs and what it may do", () => {
  const on = workflow.split("\njobs:")[0];

  it("starts on a published release and by hand with a tag and dry_run, never on a push or a pull request", () => {
    expect(on).toContain("  release:\n    types: [published]\n");
    expect(on).toMatch(/ {6}tag:\n(?: {8}.*\n)*? {8}required: true\n(?: {8}.*\n)*? {8}type: string\n/);
    expect(on).toMatch(/ {6}dry_run:\n(?: {8}.*\n)*? {8}type: boolean\n {8}default: false\n/);
    expect(on).not.toMatch(/^ {2}(push|pull_request|pull_request_target|schedule|workflow_run):/m);
  });

  it("its one job deploy-web waits in the environment pwa, reads with its token, one deploy at a time", () => {
    expect(on).toContain("\npermissions:\n  contents: read\n");
    expect(on).toContain("concurrency:\n  group: deploy-web\n  cancel-in-progress: false\n");
    const jobs = [...workflow.split("\njobs:\n")[1].matchAll(/^ {2}([\w-]+):$/gm)].map((m) => m[1]);
    expect(jobs).toEqual(["deploy-web"]);
    expect(workflow).toContain("  deploy-web:\n    name: deploy-web\n    runs-on: ubuntu-24.04\n    timeout-minutes: 30\n    environment:\n      name: pwa\n      url: https://app.hersir.dev\n");
    expect(workflow).not.toMatch(/contents: write|id-token|pull_request_target/);
  });

  it("the two secrets reach the deploy step only, by name, and wrangler installs in a step without them", () => {
    const withSecrets = STEPS.filter((s) => Object.values(s.env).some((v) => v.includes("secrets.")));
    expect(withSecrets.map((s) => s.name)).toEqual(["Deploy to app.hersir.dev (wrangler deploy)"]);
    expect(step("Deploy to app.hersir.dev (wrangler deploy)").env).toEqual({
      CLOUDFLARE_API_TOKEN: "${{ secrets.CLOUDFLARE_API_TOKEN }}",
      CLOUDFLARE_ACCOUNT_ID: "${{ secrets.CLOUDFLARE_ACCOUNT_ID }}",
      WRANGLER_SEND_METRICS: "false",
    });
    expect(step("Install wrangler (scripts/deploy-web/package-lock.json)").run.trim()).toBe("npm ci --prefix scripts/deploy-web --no-audit --no-fund");
    expect([...workflow.matchAll(/secrets\.(\w+)/g)].map((m) => m[1])).toEqual(["CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID"]);
  });

  it("every check comes before the dry run, and only Cloudflare's steps come after it, each skipped by dry_run", () => {
    const names = STEPS.filter((s) => s.name).map((s) => s.name);
    expect(names).toEqual([...CHECKS, "Dry run", ...CLOUDFLARE]);
    const dryAt = STEPS.findIndex((s) => s.name === "Dry run");
    expect(STEPS[dryAt].if).toBe("${{ inputs.dry_run }}");
    for (const s of STEPS.slice(dryAt + 1)) expect(s.if, s.name).toBe("${{ !inputs.dry_run }}");
    for (const s of STEPS.slice(0, dryAt)) expect(s.if, s.name).toBeUndefined();
    for (const s of STEPS.slice(0, dryAt)) expect(s.run ?? "", s.name).not.toMatch(/wrangler|curl|cloudflare\.com/i);
  });

  it("checks out the tag without keeping a token, and uses only checkout and setup-node", () => {
    const uses = STEPS.filter((s) => s.uses).map((s) => s.uses);
    expect(uses).toEqual(["actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4.4.0", "actions/setup-node@49933ea5288caeca8642d1e84afbd3f7d6820020 # v4.4.0"]);
    expect(STEPS.find((s) => s.uses === "actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4.4.0").with).toEqual({ ref: "refs/tags/${{ steps.tag.outputs.tag }}", "persist-credentials": "false" });
  });

  it("no other workflow deploys app.hersir.dev or holds Cloudflare's secrets", () => {
    const dir = join(ROOT, ".github/workflows");
    for (const file of readdirSync(dir).filter((f) => f !== "deploy-web.yml")) {
      const code = readFileSync(join(dir, file), "utf8").split("\n").filter((l) => !l.trim().startsWith("#")).join("\n");
      expect(code, file).not.toMatch(/wrangler|CLOUDFLARE_API_TOKEN|CLOUDFLARE_ACCOUNT_ID/);
    }
  });

  it("wrangler.jsonc: Workers static assets from ./site with no Worker code, on app.hersir.dev only", () => {
    const config = JSON.parse(read("scripts/deploy-web/wrangler.jsonc").replace(/^\s*\/\/.*$/gm, ""));
    expect(config).toEqual({
      name: "hersir-web",
      compatibility_date: expect.stringMatching(/^\d{4}-\d{2}-\d{2}$/),
      assets: { directory: "./site", html_handling: "none", not_found_handling: "single-page-application" },
      routes: [{ pattern: "app.hersir.dev", custom_domain: true }],
      workers_dev: false,
      preview_urls: false,
    });
    expect(config.main).toBeUndefined();
    expect(read(".gitignore")).toContain("scripts/deploy-web/site/\n");
  });

  it("wrangler is pinned to one version by its lock file", () => {
    const pkg = JSON.parse(read("scripts/deploy-web/package.json"));
    expect(pkg.dependencies).toEqual({ wrangler: expect.stringMatching(/^\d+\.\d+\.\d+$/) });
    const lock = JSON.parse(read("scripts/deploy-web/package-lock.json"));
    expect(lock.packages["node_modules/wrangler"].version).toBe(pkg.dependencies.wrangler);
    expect(lock.packages["node_modules/wrangler"].integrity).toMatch(/^sha512-/);
  });
});

// ---------- every workflow: YAML that GitHub reads (GA-426) ----------

// One-line plain values (not quoted, not a | or > block, not { } or [ ]) that hold ": ", or end in ":". YAML reads
// that as a new key and GitHub refuses the whole file: deploy-web.yml's run: echo "Dry run: ..." did so from GA-401 to
// GA-426, and the workflow never ran. The lines of | and > blocks are skipped, and so is a comment after a value. The
// repository has no YAML parser, so this reads the lines.
function plainValuesWithColon(text) {
  const found = [];
  let block = -1; // the column of the key whose | or > block the lines are in, or -1
  text.split("\n").forEach((line, i) => {
    const indent = line.search(/\S/);
    if (block >= 0) {
      if (indent === -1 || indent > block) return;
      block = -1;
    }
    const m = line.match(/^( *(?:- +)?)[\w.-]+: +(.*)$/);
    if (!m) return;
    const value = m[2].split(/\s#/)[0].trim();
    if (/^[|>][-+0-9]*$/.test(value)) block = m[1].length;
    else if (!/^["'{[|>]/.test(value) && /:(\s|$)/.test(value)) found.push(`line ${i + 1}: ${line.trim()}`);
  });
  return found;
}

describe("Every workflow: YAML that GitHub reads (GA-426)", () => {
  const SENTENCE = "Dry run: $TAG is signed and its PWA checks, so it could be deployed. app.hersir.dev wasn't changed.";
  const dryRun = (run) => ["      - name: Dry run", "        if: ${{ inputs.dry_run }}", "        env:", "          TAG: ${{ steps.tag.outputs.tag }}", ...run, ""].join("\n");

  it("no file in .github/workflows has a one-line plain value with ': ' in it", () => {
    const dir = join(ROOT, ".github/workflows");
    const files = readdirSync(dir).filter((f) => /\.ya?ml$/.test(f));
    expect(files).toContain("deploy-web.yml");
    for (const file of files) expect(plainValuesWithColon(readFileSync(join(dir, file), "utf8")), file).toEqual([]);
  });

  it("the Dry run step's run: is a | block that echoes the same sentence", () => {
    expect(workflow).toContain(`        run: |\n          echo "${SENTENCE}"\n\n`);
    expect(step("Dry run").run).toBe(`echo "${SENTENCE}"\n`);
  });

  it("the check finds deploy-web.yml's line 165 as it was, and passes it as a block, quoted, or with ': ' only in a comment", () => {
    expect(plainValuesWithColon(dryRun([`        run: echo "${SENTENCE}"`]))).toEqual([`line 5: run: echo "${SENTENCE}"`]);
    expect(plainValuesWithColon(dryRun([`        run: |`, `          echo "${SENTENCE}"`]))).toEqual([]);
    expect(plainValuesWithColon(dryRun([`        run: >-`, `          echo "${SENTENCE}"`, `          key: it: is in the block`]))).toEqual([]);
    expect(plainValuesWithColon(dryRun([`        run: 'echo "${SENTENCE.replace("'", "''")}"'`]))).toEqual([]);
    expect(plainValuesWithColon("      - run: echo ready # it says: ready\n          node-version: 22 # Vite 8 needs: 20.19\n")).toEqual([]);
    expect(plainValuesWithColon("      - run: echo a: b\n      - name: Dry run:\n")).toEqual(["line 1: - run: echo a: b", "line 2: - name: Dry run:"]);
    // a line after a block, back at the key's column, is read again
    expect(plainValuesWithColon("        run: |\n          echo a: b\n        env: x: y\n")).toEqual(["line 3: env: x: y"]);
  });
});

// ---------- the job, run ----------

describe.runIf(tools)("Deploy app.hersir.dev: deploy-web against a fake signed release", () => {
  it("a dry run of a signed release: every check passes and it stops before Cloudflare, with no npm, wrangler or curl", () => {
    const f = fake();
    const r = deploy(f, { inputs: { tag: TAG, dry_run: true } });
    expect(r.passed, JSON.stringify(r.last)).toBe(true);
    expect(r.steps.map((s) => s.name)).toEqual([...CHECKS, "Dry run"]);
    expect(r.last.out).toBe("Dry run: v9.9.9 is signed and its PWA checks, so it could be deployed. app.hersir.dev wasn't changed.\n");
    expect(touchedCloudflare(r)).toEqual([]);
    expect(r.steps[3].out).toContain('Good "hersir-release" signature for hersir-release');
    expect(r.steps[5].out).toContain(`holds exactly the 3 files its hersir-web.json names, of Hersir 9.9.9 (${f.commit}), each with its sha256.`);
    // it downloaded only the signature, SHA256SUMS and the zip
    expect(r.ran.filter((l) => l.startsWith("gh [release] [download]"))).toEqual([
      expect.stringMatching(/^gh \[release\] \[download\] \[v9\.9\.9\] \[--repo\] \[Yotech-AI\/hersir\] \[--dir\] \[.*\/release\] \[--pattern\] \[SHA256SUMS\] \[--pattern\] \[hersir-9\.9\.9\.sig\] \[--pattern\] \[hersir-web-9\.9\.9\.zip\]$/),
    ]);
    // what it would deploy: exactly the zip's files
    expect(readdirSync(r.site, { recursive: true }).filter((p) => !p.endsWith("assets")).sort()).toEqual([...Object.keys(BUILD), "hersir-web.json"].sort());
  });

  it("a published release, approved: wrangler deploys ./site with the two secrets, which npm never sees, then app.hersir.dev serves its list and page", () => {
    const f = fake();
    const r = deploy(f, { event: "release" });
    expect(r.passed, JSON.stringify(r.last)).toBe(true);
    expect(r.steps.map((s) => s.name)).toEqual([...CHECKS, ...CLOUDFLARE]);
    expect(touchedCloudflare(r)).toEqual([
      "npm [ci] [--prefix] [scripts/deploy-web] [--no-audit] [--no-fund]",
      "npm saw token=none account=none",
      "wrangler [deploy] [--config] [scripts/deploy-web/wrangler.jsonc]",
      "wrangler saw token=stand-in-cloudflare-token account=stand-in-account-id metrics=false",
      expect.stringMatching(/^curl \[-q\] \[-fsS\] \[--max-time\] \[20\] \[-o\] \[.*served\.json\] \[https:\/\/app\.hersir\.dev\/hersir-web\.json\]$/),
      expect.stringMatching(/^curl \[-q\] \[-fsS\] \[--max-time\] \[20\] \[-o\] \[.*served\.html\] \[https:\/\/app\.hersir\.dev\/\]$/),
    ]);
    expect(r.last.out).toBe("app.hersir.dev serves this release's hersir-web.json, and its index.html at /.\n");
  });

  it("without the environment's secrets it deploys nothing, and says where to add them", () => {
    const r = deploy(fake(), { secrets: {} });
    expect(r.passed).toBe(false);
    expect(r.last.name).toBe("Deploy to app.hersir.dev (wrangler deploy)");
    expect(r.last.out).toBe("The environment pwa has no CLOUDFLARE_API_TOKEN or no CLOUDFLARE_ACCOUNT_ID (Settings → Environments → pwa → Environment secrets), so nothing is deployed.\n");
    expect(r.ran.filter((l) => l.startsWith("wrangler"))).toEqual([]);
  });

  it("after a deploy that app.hersir.dev doesn't serve, it says so after its tries", () => {
    const f = fake();
    // wrangler "deploys", but the site serves another list
    const r = deploy(f, { event: "release", secrets: SECRETS });
    expect(r.passed).toBe(true);
    writeFileSync(join(f.dir, "served/hersir-web.json"), "{}\n");
    rmSync(join(f.dir, "ran.txt"));
    const s = step("app.hersir.dev serves it");
    const again = spawnSync("bash", ["-e", "-c", s.run], {
      cwd: f.workspace,
      encoding: "utf8",
      env: { PATH: `${f.bin}:${process.env.PATH}`, RAN: join(f.dir, "ran.txt"), SERVED: join(f.dir, "served"), RUNNER_TEMP: join(f.dir, "runner-temp") },
    });
    expect(again.status).toBe(1);
    expect(again.stdout).toContain("app.hersir.dev doesn't serve this release's hersir-web.json and index.html after 5 minutes");
    expect(readFileSync(join(f.dir, "ran.txt"), "utf8").match(/^sleep \[15\]$/gm)).toHaveLength(20);
  });

  // Each refusal: the job stops at `at` with `why`, deploys nothing, also as a dry run.
  const refused = (r, at, why) => {
    expect(r.passed).toBe(false);
    expect(r.last.name).toBe(at);
    // the step's own line, on stdout (ssh-keygen and sha256sum say theirs on stderr)
    if (typeof why === "string") expect(r.last.out.split("\n")).toContain(why);
    else expect(r.last.out).toMatch(why);
    expect(touchedCloudflare(r)).toEqual([]);
    expect(r.steps.map((s) => s.name)).not.toContain("Dry run");
  };
  const both = (f, at, why, opts = {}) => {
    refused(deploy(f, opts), at, why);
    refused(deploy(f, { ...opts, inputs: { ...(opts.inputs ?? { tag: TAG }), dry_run: true } }), at, why);
  };

  it.each(["main", "v1.2", "1.2.3", "v1.2.3-rc.1", "v1.2.3; echo evil", ""])("refuses the tag %j: no release to deploy", (tag) => {
    const r = deploy(fake(), { inputs: { tag, dry_run: true } });
    refused(r, "The release's tag", `The tag ${tag || "(none)"} isn't a version like v1.2.3, so there is no release to deploy.`);
    expect(r.ran).toEqual([]);
  });

  it.each([["true false"], ["false true"]])("refuses a draft or a pre-release (%s)", (state) => {
    both(fake(), CHECKS[2], "v9.9.9 is a draft or a pre-release, so it isn't deployed.", { state });
  });

  it("refuses a release that isn't signed yet", () => {
    both(fake({ assets: ["SHA256SUMS", ZIP] }), CHECKS[2],
      "v9.9.9 isn't signed yet (hersir-9.9.9.sig): sign it with scripts/sign-release.sh v9.9.9, then run this again (docs/RELEASING.md, step 5).");
  });

  it("refuses a release without SHA256SUMS or without the PWA's zip", () => {
    both(fake({ assets: [SIG, ZIP] }), CHECKS[2], "v9.9.9 has no SHA256SUMS yet: Release builds uploads it (gh run list --workflow release-builds.yml).");
    both(fake({ assets: ["SHA256SUMS", SIG] }), CHECKS[2], "v9.9.9 has no hersir-web-9.9.9.zip: a release from before the PWA, or Release builds hasn't uploaded it yet.");
  });

  const BAD_SIG = (commit) =>
    `The signature of v9.9.9 doesn't check against release-signers, over ${commit} and its SHA256SUMS: this isn't the release that was signed, so nothing is deployed.`;

  it("refuses a signature by a key that isn't in release-signers", () => {
    const f = fake({ key: "other" });
    both(f, CHECKS[3], BAD_SIG(f.commit));
  });

  it("refuses a signature over another SHA256SUMS: the zip's line changed after signing", () => {
    // the release's zip and SHA256SUMS were swapped after Jeffrey signed the ones Release builds made
    const f = fake({ signedSums: `${"a".repeat(64)}  hersir-9.9.9-linux-x86_64.tar.gz\n${"b".repeat(64)}  hersir-9.9.9-macos-arm64.tar.gz\n${"c".repeat(64)}  hersir-9.9.9-windows-x86_64.zip\n${"d".repeat(64)}  ${ZIP}\n` });
    both(f, CHECKS[3], BAD_SIG(f.commit));
  });

  it("refuses a signature over another commit than the tag's", () => {
    const f = fake({ signedCommit: "0123456789abcdef0123456789abcdef01234567" });
    both(f, CHECKS[3], BAD_SIG(f.commit));
  });

  it("refuses a zip whose sha256 isn't the one in the signed SHA256SUMS", () => {
    both(fake({ zipChange: "one more byte" }), CHECKS[4], "hersir-web-9.9.9.zip doesn't match its sha256 in the signed SHA256SUMS, so nothing is deployed.");
  });

  it("refuses a signed SHA256SUMS without one line for the zip: none, or two", () => {
    both(fake({ sumsLine: null }), CHECKS[4], "The signed SHA256SUMS has 0 lines for hersir-web-9.9.9.zip, not one, so nothing is deployed.");
    const twice = fake({ sumsLine: `${"e".repeat(64)}  ${ZIP}\n${"e".repeat(64)}  ${ZIP}\n` });
    both(twice, CHECKS[4], "The signed SHA256SUMS has 2 lines for hersir-web-9.9.9.zip, not one, so nothing is deployed.");
  });

  it("refuses a signed zip whose files aren't exactly its list's", () => {
    both(fake({ files: { ...BUILD, "assets/web.js": "steal()\n" } }), CHECKS[5], "assets/web.js doesn't match its sha256 in hersir-web.json.");
    const extra = fake({ files: { ...BUILD, "evil.js": "steal()\n" } });
    both(extra, CHECKS[5], /has evil\.js, which hersir-web\.json doesn't name\.\n$/);
  });

  it("a site folder left from an earlier run is emptied first: only this zip's files are deployed", () => {
    const f = fake();
    mkdirSync(join(f.workspace, "scripts/deploy-web/site"), { recursive: true });
    writeFileSync(join(f.workspace, "scripts/deploy-web/site/old.js"), "from before\n");
    const r = deploy(f, { inputs: { tag: TAG, dry_run: true } });
    expect(r.passed, JSON.stringify(r.last)).toBe(true);
    expect(existsSync(join(r.site, "old.js"))).toBe(false);
  });
});

describe("Deploy app.hersir.dev: the docs", () => {
  const releasing = read("docs/RELEASING.md");

  it("RELEASING.md's step 5: after signing, approve the deploy in the environment pwa; nothing else deploys, and no agent approves", () => {
    const sign = releasing.slice(releasing.indexOf("5. **Sign it.**"), releasing.indexOf("6. **Publish the packages.**"));
    expect(sign).toContain("**Then approve the deploy of app.hersir.dev**");
    expect(sign).toContain("its job `deploy-web` waits for Jeffrey in the GitHub environment `pwa`");
    expect(sign).toContain("Nothing else deploys app.hersir.dev, and no agent approves it.");
    expect(sign).toContain("with `-f dry_run=true` it checks everything and stops before Cloudflare");
    expect(sign).toContain(
      "`app.hersir.dev serves files that aren't in Hersir X.Y.Z's signed release. Remove your phones until this is explained.`",
    );
    expect(sign.indexOf("scripts/sign-release.sh vX.Y.Z")).toBeLessThan(sign.indexOf("**Then approve the deploy of app.hersir.dev**"));
  });

  // HT-124: sign-release.sh approves it itself, with Jeffrey's gh login, after the signature (sign-release.test.mjs runs it).
  it("sign-release.sh approves the waiting pwa deploy itself once it has signed a release with the PWA, and says how by hand when it can't", () => {
    const script = read("scripts/sign-release.sh");
    expect(script).toContain('select(.displayTitle == "Deploy app.hersir.dev \'"$tag"\'" and .status == "waiting")');
    expect(script).toContain('github api --method POST "repos/$REPO/actions/runs/$deploy_run/pending_deployments" -F "environment_ids[]=$env_id"');
    expect(script).toContain("The deploy of app.hersir.dev isn't approved: $1. Approve it by hand: $2");
    expect(script.indexOf("ssh-keygen -Y sign -f")).toBeLessThan(script.indexOf("github api --method POST"));
    expect(releasing).toContain("- **The deploy approval is in `sign-release.sh` now.**");
  });

  it("the sentence on this computer is the card's, word for word", () => {
    expect(read("src-tauri/src/remote/check_web.rs")).toContain(
      'format!("app.hersir.dev serves files that aren\'t in Hersir {version}\'s signed release. Remove your phones until this is explained.")',
    );
  });
});
