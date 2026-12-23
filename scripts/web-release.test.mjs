// GA-401 QA: the PWA's files in a release. scripts/web-release.mjs (list, check, csp) as Release builds and Deploy
// app.hersir.dev run it, and the job build web of the builds Release builds and Install call (.github/workflows/builds.yml, HT-124): its steps taken from
// the workflow as they are and run here with bash, as GitHub runs a bash step (-eo pipefail): the version, Hersir Cloud's
// R2 endpoint (HERSIR_WEB_R2) and the zip, packed with zip -X -D and checked unpacked. npm run build:web itself runs in
// CI and by hand (the QA run built it with an R2 endpoint and checked its connect-src); here the page is a stand-in.
// GA-422 QA: scripts/web-release.mjs settings, the steps that check HERSIR_WEB_CLIENT_ID and HERSIR_WEB_VAPID_PUBLIC_KEY,
// and the real npm run build:web (vite build --mode web, into a scratch folder) with both, without one and without either.
import { spawnSync } from "node:child_process";
import { createHash, generateKeyPairSync, randomUUID } from "node:crypto";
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
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { CLIENT_ID, LIST, VAPID_KEY, WORKER, checkCsp, checkFolder, checkSettings, connectSrc, listText, makeList, plainPath } from "./web-release.mjs";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const SCRIPT = join(ROOT, "scripts/web-release.mjs");
// HT-124: the job build web, SHA256SUMS and their steps are in builds.yml, which Release builds (and Install) call.
const WORKFLOW = ".github/workflows/builds.yml";
const linux = process.platform === "linux";
const unix = process.platform !== "win32";
const scratch = realpathSync(mkdtempSync(join(tmpdir(), "web-release-")));
afterAll(() => rmSync(scratch, { recursive: true, force: true }));

const read = (path) => readFileSync(join(ROOT, path), "utf8");
const workflow = read(WORKFLOW);
const sha256 = (data) => createHash("sha256").update(data).digest("hex");
const folder = (name) => mkdtempSync(join(scratch, `${name}-`));

const VERSION = "1.2.3";
const COMMIT = "4f0c2a9e1b7d3c5a6e8f0b1d2c3e4f5a6b7c8d9e";
const R2 = "https://0123456789abcdef0123456789abcdef.eu.r2.cloudflarestorage.com";
const CSP = (connect) =>
  `<!doctype html><html><head><meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self'; connect-src ${connect}; object-src 'none'; base-uri 'none'"></head><body></body></html>\n`;

// A build as npm run build:web leaves it: index.html, assets in a folder, an icon.
const BUILD = {
  "index.html": CSP(`https://cloud.hersir.dev wss://cloud.hersir.dev ${R2}`),
  "assets/web-1a2b.js": "console.log('the Chief');\n",
  "assets/web-3c4d.css": "body { margin: 0 }\n",
  "icons/icon-192.png": "\x89PNG not really\n",
  "manifest.webmanifest": '{"name":"Hersir"}\n',
};
function build(files = BUILD, dir = folder("build")) {
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, path)), { recursive: true });
    writeFileSync(join(dir, path), text);
  }
  return dir;
}

const cli = (args, cwd = ROOT) => {
  const r = spawnSync("node", [SCRIPT, ...args], { cwd, encoding: "utf8" });
  return { status: r.status, out: r.stdout, err: r.stderr };
};

describe("scripts/web-release.mjs list: the list of every file app.hersir.dev serves", () => {
  it("writes hersir-web.json: app, version, commit and every file but itself with its sha256, sorted, as JSON.stringify(list, null, 2) and a newline", () => {
    const dir = build();
    const r = cli(["list", dir, VERSION, COMMIT]);
    expect(r.status, r.err).toBe(0);
    expect(r.out).toBe(`${join(dir, LIST)}: 5 files of Hersir ${VERSION} (${COMMIT}).\n`);
    const text = readFileSync(join(dir, LIST), "utf8");
    const list = JSON.parse(text);
    expect(list).toEqual({
      app: "hersir-web",
      version: VERSION,
      commit: COMMIT,
      files: Object.fromEntries(Object.keys(BUILD).sort().map((p) => [p, sha256(BUILD[p])])),
    });
    expect(Object.keys(list.files)).toEqual(Object.keys(BUILD).sort());
    expect(text).toBe(`${JSON.stringify(list, null, 2)}\n`);
    // written again over its own list, it is the same: the list never names itself
    expect(cli(["list", dir, VERSION, COMMIT]).status).toBe(0);
    expect(readFileSync(join(dir, LIST), "utf8")).toBe(text);
  });

  it.each([
    ["a file whose name starts with a dot", { ".DS_Store": "x" }, /^\.DS_Store isn't a plain path/],
    ["Cloudflare's own _headers", { _headers: "/*\n  X-Evil: 1\n" }, /^_headers isn't a plain path/],
    ["a space in a name", { "assets/a b.js": "x" }, /^assets\/a b\.js isn't a plain path/],
  ])("refuses %s: app.hersir.dev may not serve it at that address", (_, extra, why) => {
    const r = cli(["list", build({ ...BUILD, ...extra }), VERSION, COMMIT]);
    expect(r.status).toBe(1);
    expect(r.err).toMatch(why);
  });

  it("refuses a build without index.html, an empty folder, and a link", () => {
    const { "index.html": _, ...rest } = BUILD;
    const dir = build(rest);
    expect(cli(["list", dir, VERSION, COMMIT]).err).toBe(`${dir} has no index.html, the page app.hersir.dev opens with.\n`);
    const empty = folder("empty");
    expect(cli(["list", empty, VERSION, COMMIT]).err).toBe(`${empty} has no files to serve: run npm run build:web first.\n`);
    if (unix) {
      const linked = build();
      symlinkSync("/etc/hostname", join(linked, "assets/host.txt"));
      const r = cli(["list", linked, VERSION, COMMIT]);
      expect(r.status).toBe(1);
      expect(r.err).toContain("assets/host.txt in");
      expect(r.err).toContain("is neither a file nor a folder (a link?), so it isn't served.");
    }
  });

  it("refuses a version or commit that isn't one, with exit code 2", () => {
    const dir = build();
    expect(cli(["list", dir, "1.2", COMMIT])).toMatchObject({ status: 2, err: "1.2 isn't a version like 1.2.3.\n" });
    expect(cli(["list", dir, VERSION, "abc"])).toMatchObject({ status: 2, err: "abc isn't a 40-character commit id.\n" });
    expect(cli(["list", dir, VERSION])).toMatchObject({ status: 2 });
    expect(cli(["what"]).status).toBe(2);
    expect(existsSync(join(dir, LIST))).toBe(false);
  });

  it("plain paths: letters, digits, '.', '_' and '-', parts that don't start with '.' or '_', joined by /", () => {
    for (const p of ["index.html", "assets/web-1a2b.js", "a/b/c_d.e-f"]) expect(plainPath(p), p).toBe(true);
    for (const p of ["", "/index.html", "a//b", "../x", "./x", ".well-known/x", "_redirects", "a/_b", "a b", "ä.js", "a\\b", "x".repeat(513)]) {
      expect(plainPath(p), p).toBe(false);
    }
  });
});

describe("scripts/web-release.mjs check: a folder holds exactly the files its list names", () => {
  const listed = () => {
    const dir = build();
    expect(cli(["list", dir, VERSION, COMMIT]).status).toBe(0);
    return dir;
  };

  it("passes on the folder the list was written for, and says how many files", () => {
    const dir = listed();
    const r = cli(["check", dir, VERSION, COMMIT]);
    expect(r.status, r.err).toBe(0);
    expect(r.out).toBe(`${dir} holds exactly the 5 files its ${LIST} names, of Hersir ${VERSION} (${COMMIT}), each with its sha256.\n`);
  });

  it.each([
    ["a file that differs", (d) => writeFileSync(join(d, "assets/web-1a2b.js"), "steal()\n"), (d) => "assets/web-1a2b.js doesn't match its sha256 in hersir-web.json."],
    ["a file more", (d) => writeFileSync(join(d, "evil.js"), "steal()\n"), (d) => `${d} has evil.js, which hersir-web.json doesn't name.`],
    ["a file less", (d) => rmSync(join(d, "icons/icon-192.png")), (d) => `${d} has no icons/icon-192.png, which hersir-web.json names.`],
    ["no list", (d) => rmSync(join(d, LIST)), (d) => `${d} has no hersir-web.json, the list of the files it serves.`],
    ["a list that isn't JSON", (d) => writeFileSync(join(d, LIST), "nope"), () => /^hersir-web\.json isn't JSON: /],
  ])("fails on %s, with one line that says why", (_, change, why) => {
    const dir = listed();
    change(dir);
    const r = cli(["check", dir, VERSION, COMMIT]);
    expect(r.status).toBe(1);
    const want = why(dir);
    if (typeof want === "string") expect(r.err).toBe(`${want}\n`);
    else expect(r.err).toMatch(want);
  });

  it("fails on another version or commit than the release's", () => {
    const dir = listed();
    expect(cli(["check", dir, "1.2.4", COMMIT]).err).toBe("hersir-web.json is version 1.2.3, not 1.2.4.\n");
    expect(cli(["check", dir, VERSION, "e".repeat(40)]).err).toBe(`hersir-web.json is commit ${COMMIT}, not ${"e".repeat(40)}.\n`);
  });

  it("fails on a list not written as Release builds writes it: out of order, other spacing, another app, a path that isn't plain", () => {
    const dir = listed();
    const list = JSON.parse(readFileSync(join(dir, LIST), "utf8"));
    const write = (l, text = listText(l)) => writeFileSync(join(dir, LIST), text);

    write({ ...list, files: Object.fromEntries(Object.entries(list.files).reverse()) });
    expect(checkError(dir)).toBe("hersir-web.json's files aren't in order, as Release builds writes them.");
    write(list, JSON.stringify(list));
    expect(checkError(dir)).toBe("hersir-web.json isn't written as Release builds writes it.");
    write({ ...list, app: "other" });
    expect(checkError(dir)).toBe('hersir-web.json isn\'t the PWA\'s list: its app is "other", not "hersir-web".');
    write({ ...list, files: { "../index.html": list.files["index.html"], ...list.files } });
    expect(checkError(dir)).toMatch(/hersir-web\.json('s files aren't in order|.*names "\.\.\/index\.html", which isn't a plain path)/);
    write({ ...list, files: { ...list.files, "index.html": "not a sum" } });
    expect(checkError(dir)).toBe("hersir-web.json gives index.html no sha256.");
    write(list);
    expect(checkFolder(dir, VERSION, COMMIT)).toBe(5);
  });

  const checkError = (dir) => {
    try {
      checkFolder(dir, VERSION, COMMIT);
      return "it checks";
    } catch (e) {
      return e.message;
    }
  };

  it("makeList and checkFolder agree: what one writes the other checks", () => {
    const dir = build();
    writeFileSync(join(dir, LIST), listText(makeList(dir, VERSION, COMMIT)));
    expect(checkFolder(dir, VERSION, COMMIT)).toBe(5);
  });
});

describe("scripts/web-release.mjs csp: the page connects only to Hersir Cloud, its Reverb and the one R2 endpoint", () => {
  const page = (html) => {
    const dir = folder("csp");
    writeFileSync(join(dir, "index.html"), html);
    return join(dir, "index.html");
  };

  it("passes on exactly https://cloud.hersir.dev, wss://cloud.hersir.dev and the R2 endpoint", () => {
    const r = cli(["csp", page(BUILD["index.html"]), R2]);
    expect(r.status, r.err).toBe(0);
    expect(connectSrc(BUILD["index.html"])).toEqual(["https://cloud.hersir.dev", "wss://cloud.hersir.dev", R2]);
  });

  it.each([
    ["R2's wildcard, as a build without HERSIR_WEB_R2 has it", "https://cloud.hersir.dev wss://cloud.hersir.dev https://*.eu.r2.cloudflarestorage.com"],
    ["another R2 account", "https://cloud.hersir.dev wss://cloud.hersir.dev https://ffffffffffffffffffffffffffffffff.eu.r2.cloudflarestorage.com"],
    ["one source more", `https://cloud.hersir.dev wss://cloud.hersir.dev ${R2} https://evil.example`],
    ["the fake Hersir Cloud of a test build", `http://127.0.0.1:14398 ws://127.0.0.1:14398 ${R2}`],
  ])("fails on %s", (_, connect) => {
    const r = cli(["csp", page(CSP(connect)), R2]);
    expect(r.status).toBe(1);
    expect(r.err).toBe(`index.html's connect-src is "${connect}", not "https://cloud.hersir.dev wss://cloud.hersir.dev ${R2}".\n`);
  });

  it("fails on a page without a policy or without connect-src", () => {
    expect(() => checkCsp("<!doctype html><p>no policy</p>", R2)).toThrow("index.html has no Content-Security-Policy.");
    expect(() => checkCsp(`<meta http-equiv="Content-Security-Policy" content="default-src 'self'">`, R2)).toThrow(
      "index.html's Content-Security-Policy has no connect-src.",
    );
  });

  it("vite.config.ts takes HERSIR_WEB_R2 for R2's wildcard, which the check refuses", () => {
    const vite = read("vite.config.ts");
    expect(vite).toContain("process.env.HERSIR_WEB_R2 || R2");
    expect(vite).toContain('"https://*.eu.r2.cloudflarestorage.com"');
  });
});

// ---------- Release builds' job build web ----------

// The script of a workflow's step, by its name: the block under its "run: |", without its indent.
function stepRun(text, name) {
  const lines = text.split("\n");
  const at = lines.findIndex((l) => l.trim() === `- name: ${name}`);
  if (at < 0) throw new Error(`no step named ${name}`);
  const keys = " ".repeat(lines[at].indexOf("-") + 2);
  let i = at + 1;
  while (i < lines.length && lines[i] !== `${keys}run: |`) i++;
  const body = [];
  for (i++; i < lines.length && (lines[i].trim() === "" || lines[i].search(/\S/) > keys.length); i++) body.push(lines[i]);
  const pad = Math.min(...body.filter((l) => l.trim()).map((l) => l.search(/\S/)));
  return `${body.map((l) => l.slice(pad)).join("\n").trimEnd()}\n`;
}

// A step's own lines, from its "- name:" to the next step or the end of its steps.
function stepBlock(text, name) {
  const lines = text.split("\n");
  const at = lines.findIndex((l) => l.trim() === `- name: ${name}`);
  if (at < 0) throw new Error(`no step named ${name}`);
  const dash = lines[at].indexOf("-");
  let end = at + 1;
  while (end < lines.length && (lines[end].trim() === "" || lines[end].search(/\S/) > dash)) end++;
  return lines.slice(at, end);
}
// Every step's name, in order.
const stepNames = (text) => [...text.matchAll(/^ *- name: (.+)$/gm)].map((m) => m[1].trim());
// A step's script (its run: block) or null when it has none, and its env: as written.
function stepScript(text, name) {
  const block = stepBlock(text, name);
  const keys = block[0].indexOf("-") + 2;
  return block.some((l) => l === `${" ".repeat(keys)}run: |`) ? stepRun(text, name) : null;
}
function stepEnv(text, name) {
  const block = stepBlock(text, name);
  const keys = block[0].indexOf("-") + 2;
  const at = block.findIndex((l) => l === `${" ".repeat(keys)}env:`);
  const env = {};
  for (let i = at + 1; at >= 0 && i < block.length && block[i].search(/\S/) > keys; i++) {
    const m = block[i].match(/^\s*([A-Za-z_][A-Za-z0-9_]*):\s*(.*)$/);
    if (m) env[m[1]] = m[2];
  }
  return env;
}

// A job's lines, from its "  <id>:" to the next job.
function job(text, id) {
  const lines = text.split("\n");
  const start = lines.indexOf(`  ${id}:`);
  if (start < 0) throw new Error(`no job ${id}`);
  const end = lines.findIndex((l, i) => i > start && /^ {2}\S/.test(l));
  return lines.slice(start, end < 0 ? lines.length : end).join("\n");
}

// A step's script, run in dir as GitHub runs shell: bash, with $GITHUB_OUTPUT. Its status, what it printed and its outputs.
function runStep(script, dir, env) {
  writeFileSync(join(dir, "step.sh"), script);
  const output = join(dir, "github-output.txt");
  rmSync(output, { force: true });
  const r = spawnSync("bash", ["--noprofile", "--norc", "-eo", "pipefail", join(dir, "step.sh")], {
    cwd: dir,
    encoding: "utf8",
    env: { ...process.env, GITHUB_OUTPUT: output, ...env },
  });
  const lines = existsSync(output) ? readFileSync(output, "utf8").split("\n").filter(Boolean) : [];
  return { status: r.status, out: `${r.stdout}${r.stderr}`, outputs: Object.fromEntries(lines.map((l) => [l.split("=")[0], l.slice(l.indexOf("=") + 1)])) };
}

describe("Release builds: the job build web (GA-401)", () => {
  const web = job(workflow, "web");

  it("is named build web, checks out what 'What to build' chose without a token, and keeps the zip as an artifact named like the file", () => {
    // HT-124: in builds.yml, called with What to build's choice as inputs.ref; skipped on a version bump into main
    expect(web).toContain("    name: build web\n    if: ${{ !inputs.skip }}\n    runs-on: ubuntu-24.04\n");
    expect(web).toContain("          ref: ${{ inputs.ref }}\n          persist-credentials: false\n");
    expect(read(".github/workflows/release-builds.yml")).toContain("      ref: ${{ needs.what.outputs.ref }}\n");
    expect(web).not.toContain("permissions:");
    expect(web).not.toMatch(/secrets\./);
    expect(web).toContain("          name: ${{ steps.version.outputs.zip }}\n          path: ${{ runner.temp }}/web/${{ steps.version.outputs.zip }}\n");
    // the run's other jobs download it with the archives: its name starts like theirs
    expect(job(workflow, "sums")).toContain("          pattern: hersir-*\n");
  });

  // GA-422 QA: after the csp check, the build's settings check (scripts/web-release.mjs settings), on purpose.
  it("builds with npm ci and npm run build:web, HERSIR_WEB_R2 from the checked variable, then checks the page's connect-src and its settings", () => {
    expect(web).toContain("          R2: ${{ vars.HERSIR_WEB_R2 }}\n");
    expect(web).toContain("          HERSIR_WEB_R2: ${{ steps.r2.outputs.r2 }}\n");
    const script = stepRun(workflow, "Build (npm run build:web)");
    expect(script).toBe(
      'npm ci\nnpm run build:web\nnode scripts/web-release.mjs csp dist-web/index.html "$HERSIR_WEB_R2"\n' +
        'node scripts/web-release.mjs settings dist-web "$VITE_HERSIR_WEB_CLIENT_ID" "$VITE_VAPID_PUBLIC_KEY"\n',
    );
    // the variable reaches the build only through the step that checks it
    expect(web.split("vars.HERSIR_WEB_R2")).toHaveLength(2);
  });

  it("runs on a pull request that changes scripts/web-release.mjs", () => {
    expect(read(".github/workflows/release-builds.yml").split("\njobs:")[0]).toContain("      - scripts/web-release.mjs\n");
  });

  describe.runIf(unix)("Hersir Cloud's R2 endpoint (HERSIR_WEB_R2)", () => {
    const script = stepRun(workflow, "Hersir Cloud's R2 endpoint (HERSIR_WEB_R2)");
    const step = (event, r2) => runStep(script, folder("r2"), { GITHUB_EVENT_NAME: event, R2: r2 });

    it("is a script with no expressions in it", () => {
      expect(script).not.toContain("${{");
    });

    it.each(["release", "workflow_dispatch"])("a %s with the variable: passes it on", (event) => {
      const r = step(event, R2);
      expect(r.status, r.out).toBe(0);
      expect(r.outputs.r2).toBe(R2);
      expect(r.out).toContain(`Hersir Cloud's R2 endpoint: ${R2}`);
    });

    it.each(["release", "workflow_dispatch"])("a %s without it: stops with one line that says what to set", (event) => {
      const r = step(event, "");
      expect(r.status).toBe(1);
      expect(r.out).toBe(
        "The repository has no variable HERSIR_WEB_R2, so the PWA isn't built: set it to Hersir Cloud's R2 endpoint, https://<account id>.eu.r2.cloudflarestorage.com (Settings → Secrets and variables → Actions → Variables), then build the release again.\n",
      );
      expect(r.outputs.r2).toBeUndefined();
    });

    it("a pull request without it: a stand-in endpoint, with a warning, never R2's wildcard", () => {
      const r = step("pull_request", "");
      expect(r.status, r.out).toBe(0);
      expect(r.outputs.r2).toBe("https://00000000000000000000000000000000.eu.r2.cloudflarestorage.com");
      expect(r.out).toMatch(/^::warning::The repository has no variable HERSIR_WEB_R2/);
    });

    it.each([
      "https://*.eu.r2.cloudflarestorage.com",
      "https://0123456789ABCDEF0123456789ABCDEF.eu.r2.cloudflarestorage.com",
      "http://0123456789abcdef0123456789abcdef.eu.r2.cloudflarestorage.com",
      "https://0123456789abcdef0123456789abcdef.r2.cloudflarestorage.com",
      `${R2}/`,
      `${R2} https://evil.example`,
      "https://0123456789abcdef0123456789abcdef.eu.r2.cloudflarestorage.com.evil.example",
      "https://cloud.hersir.dev",
    ])("refuses %s, also on a pull request", (value) => {
      for (const event of ["release", "pull_request"]) {
        const r = step(event, value);
        expect(r.status, `${event}: ${r.out}`).toBe(1);
        expect(r.out).toBe(`HERSIR_WEB_R2 is ${value}, not an R2 endpoint like https://<32-character account id>.eu.r2.cloudflarestorage.com.\n`);
      }
    });
  });

  describe.runIf(unix)("The version", () => {
    // the job build has a step of this name too
    const script = stepRun(job(workflow, "web"), "The version");
    // A checkout of a commit whose tauri.conf.json and package.json say these versions.
    const checkout = (tauri, npm) => {
      const dir = folder("version");
      mkdirSync(join(dir, "src-tauri"));
      writeFileSync(join(dir, "src-tauri/tauri.conf.json"), JSON.stringify({ version: tauri }));
      writeFileSync(join(dir, "package.json"), JSON.stringify({ version: npm }));
      const git = (...a) => expect(spawnSync("git", a, { cwd: dir }).status).toBe(0);
      git("init", "-q");
      git("add", "-A");
      git("-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "release");
      return dir;
    };

    it("names the zip after the version and keeps the commit, for a release and a pull request", () => {
      for (const tag of ["v1.2.3", ""]) {
        const dir = checkout(VERSION, VERSION);
        const r = runStep(script, dir, { TAG: tag });
        const commit = spawnSync("git", ["rev-parse", "HEAD"], { cwd: dir, encoding: "utf8" }).stdout.trim();
        expect(r.status, r.out).toBe(0);
        expect(r.outputs).toEqual({ version: VERSION, commit, zip: "hersir-web-1.2.3.zip" });
        expect(r.out).toBe(`Building hersir-web-1.2.3.zip from ${commit}.\n`);
      }
    });

    it("stops when the tag isn't the version, or package.json says another one", () => {
      let r = runStep(script, checkout(VERSION, VERSION), { TAG: "v1.2.4" });
      expect(r.status).toBe(1);
      expect(r.out).toBe("The release is v1.2.4, but its src-tauri/tauri.conf.json says version 1.2.3.\n");
      r = runStep(script, checkout(VERSION, "1.2.2"), { TAG: "v1.2.3" });
      expect(r.status).toBe(1);
      expect(r.out).toBe("package.json says version 1.2.2, but src-tauri/tauri.conf.json says 1.2.3, so the PWA would say another version than the release.\n");
    });

    it("the repository's own package.json and tauri.conf.json say the same version, as the step needs", () => {
      expect(JSON.parse(read("package.json")).version).toBe(JSON.parse(read("src-tauri/tauri.conf.json")).version);
    });
  });

  // GA-401 QA, round 2: the step's env is what the test below gives it, and no step that runs zip names a variable zip
  // reads as its own options ($ZIP, $ZIPOPT), which made zip pack the zip inside dist-web on Ubuntu's runner.
  it("Pack hersir-web-X.Y.Z.zip gets the zip's name in WEB_ZIP, and no step that runs zip sets ZIP or ZIPOPT", () => {
    expect(stepEnv(workflow, "Pack hersir-web-X.Y.Z.zip")).toEqual({
      VERSION: "${{ steps.version.outputs.version }}",
      COMMIT: "${{ steps.version.outputs.commit }}",
      WEB_ZIP: "${{ steps.version.outputs.zip }}",
    });
    const zipping = [];
    for (const text of [workflow, read(".github/workflows/deploy-web.yml")]) {
      for (const name of stepNames(text)) {
        const run = stepScript(text, name);
        if (run === null || !/(^|[\s;&|(])zip\s/m.test(run)) continue;
        zipping.push(name);
        const env = stepEnv(text, name);
        expect(Object.keys(env), name).not.toContain("ZIP");
        expect(Object.keys(env), name).not.toContain("ZIPOPT");
      }
    }
    expect(zipping).toContain("Pack hersir-web-X.Y.Z.zip");
  });

  const zipTools = linux && spawnSync("zip", ["-v"]).status === 0 && spawnSync("unzip", ["-v"]).status === 0;
  describe.runIf(zipTools)("Pack hersir-web-X.Y.Z.zip", () => {
    const script = stepRun(workflow, "Pack hersir-web-X.Y.Z.zip");
    // A checkout with scripts/web-release.mjs and a build in dist-web, and the runner's temp folder.
    const pack = (files = BUILD) => {
      const dir = folder("pack");
      mkdirSync(join(dir, "scripts"));
      cpSync(SCRIPT, join(dir, "scripts/web-release.mjs"));
      build(files, join(dir, "dist-web"));
      const temp = join(dir, "runner-temp");
      mkdirSync(temp);
      const r = runStep(script, dir, { VERSION, COMMIT, WEB_ZIP: "hersir-web-1.2.3.zip", RUNNER_TEMP: temp });
      return { ...r, dir, zip: join(temp, "web/hersir-web-1.2.3.zip") };
    };

    it("packs the build and its list at the zip's root, without folder entries, and checks it unpacked", () => {
      const r = pack();
      expect(r.status, r.out).toBe(0);
      const names = spawnSync("unzip", ["-Z1", r.zip], { encoding: "utf8" }).stdout.trim().split("\n").sort();
      expect(names).toEqual([...Object.keys(BUILD), LIST].sort());
      expect(r.out).toContain(`holds exactly the 5 files its ${LIST} names, of Hersir ${VERSION} (${COMMIT}), each with its sha256.`);
      // what is in the zip is the build, and its list is the one the build got
      const out = folder("unpacked");
      expect(spawnSync("unzip", ["-q", r.zip, "-d", out]).status).toBe(0);
      for (const [path, text] of Object.entries(BUILD)) expect(readFileSync(join(out, path), "utf8")).toBe(text);
      expect(readFileSync(join(out, LIST), "utf8")).toBe(readFileSync(join(r.dir, "dist-web", LIST), "utf8"));
      expect(JSON.parse(readFileSync(join(out, LIST), "utf8"))).toMatchObject({ version: VERSION, commit: COMMIT });
    });

    it("packs without the files' owners or extra attributes (zip -X) and leaves nothing else in the build", () => {
      const r = pack();
      expect(r.status, r.out).toBe(0);
      const info = spawnSync("zipinfo", ["-v", r.zip], { encoding: "utf8" }).stdout ?? "";
      expect(info).not.toMatch(/Unix UID\/GID|extended-timestamp/i);
      // Info-ZIP's zip reads its default options from $ZIP: the zip must land in the runner's temp folder, not in the build
      expect(existsSync(join(r.dir, "dist-web", "hersir-web-1.2.3.zip"))).toBe(false);
    });

    it("stops when the build has a file Cloudflare may not serve at its address, and packs nothing", () => {
      const r = pack({ ...BUILD, ".DS_Store": "x" });
      expect(r.status).toBe(1);
      expect(r.out).toContain(".DS_Store isn't a plain path");
      expect(existsSync(r.zip)).toBe(false);
    });
  });
});

describe("Release builds: the zip is signed with the rest", () => {
  it("SHA256SUMS lists the PWA's zip last, so the release's signature covers it", () => {
    const sums = stepRun(workflow, "Write SHA256SUMS");
    expect(sums).toContain(
      'archives="hersir-$version-linux-x86_64.tar.gz hersir-$version-macos-arm64.tar.gz hersir-$version-windows-x86_64.zip hersir-web-$version.zip"',
    );
  });

  it("the check on this computer and the deploy read the list by the same name, hersir-web.json", () => {
    expect(LIST).toBe("hersir-web.json");
    expect(read("crates/gizai-agents/src/web_check.rs")).toContain('pub const LIST_NAME: &str = "hersir-web.json";');
    expect(read(".github/workflows/deploy-web.yml")).toContain("https://app.hersir.dev/hersir-web.json");
  });
});


// ---------- GA-422: Hersir Cloud's client id and VAPID public key in the build ----------

const CLIENT = "8b3aae4b-0f6e-451d-a356-a4917dd4094f";
// a real P-256 public key, uncompressed, in base64url, as php artisan webpush:vapid --show prints VAPID_PUBLIC_KEY
const VAPID = "BPT1f0rzkCJZauiDkE6AzNEnGHz0mHiXwEjvXXC0xWWmEUPwjEpTcGxDZGWgj1SfYSkvYJHPpHh9QK9Wqc1dZmc";
const CLIENT_STEP = "Hersir Cloud's client id for the PWA (HERSIR_WEB_CLIENT_ID)";
const VAPID_STEP = "Hersir Cloud's VAPID public key (HERSIR_WEB_VAPID_PUBLIC_KEY)";
const AUDIT_STEP = "Hersir Cloud's audit key (HERSIR_WEB_AUDIT_KEY)";
const WHERE = "(Settings → Secrets and variables → Actions → Variables)";

// A stand-in build as npm run build:web leaves it with both: the page's script holds both, the service worker the key.
const SET = {
  ...BUILD,
  "assets/web-1a2b.js": `const c="${CLIENT}",v="${VAPID}";console.log('the Chief');\n`,
  "sw.js": `self.k="${VAPID}";\n`,
};

describe("scripts/web-release.mjs settings: the build has Hersir Cloud's client id and VAPID public key in it (GA-422)", () => {
  const settingsError = (files) => {
    try {
      checkSettings(build(files), CLIENT, VAPID);
      return "it checks";
    } catch (e) {
      return e.message;
    }
  };

  it("passes when a script of the page holds both and sw.js the VAPID key, and says so in one line", () => {
    const dir = build(SET);
    const r = cli(["settings", dir, CLIENT, VAPID]);
    expect(r.status, r.err).toBe(0);
    expect(r.err).toBe("");
    expect(r.out).toBe(
      `${dir}'s page holds Hersir Cloud's client id ${CLIENT} and VAPID public key ${VAPID}, and its service worker the VAPID public key.\n`,
    );
  });

  it("passes when the page's two settings are in two of its scripts, wherever the build puts them", () => {
    const r = cli([
      "settings",
      build({ ...BUILD, "assets/signin-0a1b.js": `x("${CLIENT}")\n`, "assets/deep/notify-2c3d.js": `y("${VAPID}")\n`, "sw.js": `"${VAPID}"\n` }),
      CLIENT,
      VAPID,
    ]);
    expect(r.status, r.err).toBe(0);
  });

  it.each([
    ["the page without the client id (a build without VITE_HERSIR_WEB_CLIENT_ID)", { "assets/web-1a2b.js": `v="${VAPID}"\n` }, "client"],
    ["the client id only in sw.js, which never signs in", { "assets/web-1a2b.js": `v="${VAPID}"\n`, "sw.js": `"${VAPID}","${CLIENT}"\n` }, "client"],
    ["the client id only in index.html, not in a script", { "index.html": `${SET["index.html"]}<!-- ${CLIENT} -->\n`, "assets/web-1a2b.js": `v="${VAPID}"\n` }, "client"],
    ["another client id (the pull request's stand-in)", { "assets/web-1a2b.js": `c="00000000-0000-0000-0000-000000000000",v="${VAPID}"\n` }, "client"],
    ["the page without the VAPID key (a build without VITE_VAPID_PUBLIC_KEY)", { "assets/web-1a2b.js": `c="${CLIENT}"\n` }, "page key"],
    ["the VAPID key only in sw.js", { "assets/web-1a2b.js": `c="${CLIENT}"\n`, "sw.js": `"${VAPID}"\n` }, "page key"],
    ["sw.js without the VAPID key", { "sw.js": "self.k=\"\";\n" }, "worker key"],
    ["another VAPID key in sw.js", { "sw.js": `self.k="B${"A".repeat(86)}";\n` }, "worker key"],
  ])("fails on %s, with one line that says what the build didn't take", (_, change, what) => {
    const dir = build({ ...SET, ...change });
    const r = cli(["settings", dir, CLIENT, VAPID]);
    expect(r.status).toBe(1);
    expect(r.out).toBe("");
    const line = {
      client: `No script of ${dir}'s page holds the client id ${CLIENT}: the build didn't take VITE_HERSIR_WEB_CLIENT_ID, so the PWA can't sign in.\n`,
      "page key": `No script of ${dir}'s page holds the VAPID public key ${VAPID}: the build didn't take VITE_VAPID_PUBLIC_KEY, so Allow notifications can't turn them on.\n`,
      "worker key": `${dir}'s service worker, sw.js, doesn't hold the VAPID public key ${VAPID}: the build didn't take VITE_VAPID_PUBLIC_KEY.\n`,
    }[what];
    expect(r.err).toBe(line);
  });

  it("fails on a folder without sw.js or without any build, and checkSettings throws the line the command prints", () => {
    const { "sw.js": _, ...noWorker } = SET;
    const dir = build(noWorker);
    expect(cli(["settings", dir, CLIENT, VAPID])).toMatchObject({ status: 1, err: `${dir} has no sw.js, the PWA's service worker: run npm run build:web first.\n` });
    expect(settingsError(noWorker)).toMatch(/ has no sw\.js, the PWA's service worker: run npm run build:web first\.$/);
    expect(cli(["settings", join(scratch, "nowhere"), CLIENT, VAPID]).status).not.toBe(0);
    expect(settingsError(SET)).toBe("it checks");
    expect(WORKER).toBe("sw.js");
  });

  it.each([
    ["an empty client id", "", VAPID, 'The client id is "", not a UUID in lowercase hex.'],
    ["a client id in capitals", CLIENT.toUpperCase(), VAPID, `The client id is "${CLIENT.toUpperCase()}", not a UUID in lowercase hex.`],
    ["a client id without dashes", CLIENT.replaceAll("-", ""), VAPID, null],
    ["a client id in braces", `{${CLIENT}}`, VAPID, null],
    ["a part of a client id", CLIENT.slice(0, 8), VAPID, null],
    ["an empty VAPID key", CLIENT, "", 'The VAPID public key is "", not 87 base64url characters starting with B.'],
    ["a VAPID key one character short", CLIENT, VAPID.slice(0, 86), null],
    ["a VAPID key with base64's padding", CLIENT, `${VAPID}=`, null],
    ["a VAPID key in base64, not base64url (+)", CLIENT, `${VAPID.slice(0, 40)}+${VAPID.slice(41)}`, null],
    ["a VAPID key in base64, not base64url (/)", CLIENT, `${VAPID.slice(0, 40)}/${VAPID.slice(41)}`, null],
    ["a VAPID key that doesn't start with B (not an uncompressed key)", CLIENT, `A${VAPID.slice(1)}`, null],
    ["a VAPID private key (43 characters)", CLIENT, "x".repeat(43), null],
  ])("refuses %s with exit code 2, on a build that holds everything: an empty or partial value can't pass by matching any file", (_, id, key, line) => {
    const r = cli(["settings", build(SET), id, key]);
    expect(r.status).toBe(2);
    if (line) expect(r.err).toBe(`${line}\n`);
    else expect(r.err).toMatch(/^The (client id|VAPID public key) is ".*", not (a UUID in lowercase hex|87 base64url characters starting with B)\.\n$/);
    // checkSettings refuses them too
    expect(() => checkSettings(build(SET), id, key)).toThrow();
  });

  it("refuses a call without its three arguments, with the usage and exit code 2", () => {
    const dir = build(SET);
    for (const args of [["settings"], ["settings", dir], ["settings", dir, CLIENT], ["settings", dir, CLIENT, VAPID, "more"]]) {
      const r = cli(args);
      expect(r.status, args.join(" ")).toBe(2);
      expect(r.err).toContain("settings <folder> <client id> <VAPID public key>");
    }
  });

  it("CLIENT_ID takes what Passport 13 makes, a UUID in lowercase hex; VAPID_KEY a real P-256 public key, uncompressed, in base64url", () => {
    for (let i = 0; i < 20; i++) {
      expect(CLIENT_ID.test(randomUUID())).toBe(true);
      const { x, y } = generateKeyPairSync("ec", { namedCurve: "prime256v1" }).publicKey.export({ format: "jwk" });
      const raw = Buffer.concat([Buffer.from([4]), Buffer.from(x, "base64url"), Buffer.from(y, "base64url")]);
      expect(raw).toHaveLength(65);
      expect(raw.toString("base64url"), "a VAPID key").toMatch(VAPID_KEY);
    }
    expect(CLIENT_ID.test(CLIENT)).toBe(true);
    expect(VAPID_KEY.test(VAPID)).toBe(true);
    expect(CLIENT_ID.test(`${CLIENT}\n`)).toBe(false);
    expect(VAPID_KEY.test(`${VAPID}\n`)).toBe(false);
  });
});

describe("Release builds: the job build web's client id and VAPID key (GA-422)", () => {
  const web = job(workflow, "web");

  it("checks HERSIR_WEB_R2, then HERSIR_WEB_CLIENT_ID and HERSIR_WEB_VAPID_PUBLIC_KEY, before it builds", () => {
    expect(stepNames(web)).toEqual([
      "The version",
      "Hersir Cloud's R2 endpoint (HERSIR_WEB_R2)",
      CLIENT_STEP,
      VAPID_STEP,
      AUDIT_STEP,
      "Build (npm run build:web)",
      "Pack hersir-web-X.Y.Z.zip",
    ]);
    expect(web).toContain("        id: client\n");
    expect(web).toContain("        id: vapid\n");
  });

  it("each variable reaches the build only through the step that checks it, by the names vite and the PWA read", () => {
    expect(stepEnv(workflow, CLIENT_STEP)).toEqual({ CLIENT_ID: "${{ vars.HERSIR_WEB_CLIENT_ID }}" });
    expect(stepEnv(workflow, VAPID_STEP)).toEqual({ VAPID: "${{ vars.HERSIR_WEB_VAPID_PUBLIC_KEY }}" });
    expect(stepEnv(workflow, "Build (npm run build:web)")).toEqual({
      HERSIR_WEB_R2: "${{ steps.r2.outputs.r2 }}",
      VITE_HERSIR_WEB_CLIENT_ID: "${{ steps.client.outputs.id }}",
      VITE_VAPID_PUBLIC_KEY: "${{ steps.vapid.outputs.key }}",
      VITE_HERSIR_AUDIT_KEY: "${{ steps.audit.outputs.key }}",
    });
    for (const name of ["vars.HERSIR_WEB_CLIENT_ID", "vars.HERSIR_WEB_VAPID_PUBLIC_KEY"]) expect(workflow.split(name), name).toHaveLength(2);
    expect(workflow).not.toMatch(/secrets\.HERSIR_WEB/);
    // the names the build reads
    expect(read("src/web/signin.ts")).toContain("import.meta.env?.VITE_HERSIR_WEB_CLIENT_ID");
    expect(read("src/web/notify.ts")).toContain("import.meta.env?.VITE_VAPID_PUBLIC_KEY");
    expect(read("vite.config.ts")).toContain('loadEnv(mode, process.cwd(), "VITE_").VITE_VAPID_PUBLIC_KEY');
  });

  it("the steps take what scripts/web-release.mjs settings takes: the same patterns", () => {
    const pattern = (name, v) => stepRun(workflow, name).match(new RegExp(`^${v}='(.*)'$`, "m"))[1];
    expect(pattern(CLIENT_STEP, "id_re")).toBe(CLIENT_ID.source);
    expect(pattern(VAPID_STEP, "key_re")).toBe(VAPID_KEY.source);
  });

  it("the workflow's header names the three variables, and that a release stops without any of them", () => {
    const header = workflow.split("\non:")[0];
    for (const name of ["HERSIR_WEB_R2", "HERSIR_WEB_CLIENT_ID", "HERSIR_WEB_VAPID_PUBLIC_KEY"]) expect(header).toContain(name);
    expect(header).toContain("A release stops without\n# any of the three.");
  });

  // HT-186: the audit log's public key is Teams', which is off in a release: without it a release goes on
  describe.runIf(unix)("the audit log's public key (HT-186)", () => {
    const script = stepRun(workflow, AUDIT_STEP);
    const step = (value) => runStep(script, folder("audit"), { GITHUB_EVENT_NAME: "release", AUDIT: value });
    const audit = () => generateKeyPairSync("ed25519").publicKey.export({ type: "spki", format: "der" }).subarray(-32).toString("base64");

    it("comes from the variable, and the PWA reads it by the name the build gives it", () => {
      expect(stepEnv(workflow, AUDIT_STEP)).toEqual({ AUDIT: "${{ vars.HERSIR_WEB_AUDIT_KEY }}" });
      expect(script).not.toContain("${{");
      expect(web).toContain("        id: audit\n");
      expect(read("src/web/teams/audit.ts")).toContain("import.meta.env?.VITE_HERSIR_AUDIT_KEY");
    });

    it("a real Ed25519 public key goes to the build, and is never printed: the private seed has the same form", () => {
      for (let i = 0; i < 5; i++) {
        const key = audit();
        const r = step(key);
        expect(r.status, r.out).toBe(0);
        expect(r.outputs).toEqual({ key });
        expect(r.out).not.toContain(key);
      }
    });

    it("without it the build goes on, with a warning that names it", () => {
      const r = step("");
      expect(r.status, r.out).toBe(0);
      expect(r.outputs).toEqual({});
      expect(r.out).toMatch(/^::warning::The repository has no variable HERSIR_WEB_AUDIT_KEY, /);
    });

    it("another form stops the build, without printing it", () => {
      const key = audit();
      for (const bad of [key.slice(0, 43), `${key}=`, ` ${key}`, `${key}\n`, key.replace("=", ""), `HERSIR_AUDIT_KEY=${key}`, Buffer.alloc(64, 7).toString("base64")]) {
        const r = step(bad);
        expect(r.status, JSON.stringify(bad)).toBe(1);
        expect(r.outputs).toEqual({});
        expect(r.out).toMatch(/^HERSIR_WEB_AUDIT_KEY isn't /);
        expect(r.out).not.toContain(bad.trim());
      }
    });
  });

  it("Teams stays off in every build GitHub makes: no workflow turns VITE_HERSIR_TEAMS on (HT-186)", () => {
    const dir = new URL("../.github/workflows/", import.meta.url);
    for (const f of readdirSync(dir)) expect(readFileSync(new URL(f, dir), "utf8"), f).not.toContain("VITE_HERSIR_TEAMS");
  });

  // Both steps, run with bash as GitHub runs them, for each event.
  const STEPS = [
    {
      name: CLIENT_STEP,
      variable: "HERSIR_WEB_CLIENT_ID",
      env: "CLIENT_ID",
      output: "id",
      good: CLIENT,
      standIn: "00000000-0000-0000-0000-000000000000",
      pattern: CLIENT_ID,
      form: "a UUID in lowercase hex like 01234567-89ab-cdef-0123-456789abcdef",
      said: `Hersir Cloud's client id for the PWA: ${CLIENT}`,
      bad: [
        CLIENT.toUpperCase(),
        CLIENT.replaceAll("-", ""),
        `{${CLIENT}}`,
        `${CLIENT} `,
        ` ${CLIENT}`,
        `${CLIENT}\n`,
        `${CLIENT},${CLIENT}`,
        "1",
        "9b1e3c3d-0000-4000-8000-00000000000g",
        // a Passport client secret pasted by mistake
        "s3cr3tS3CR3Ts3cr3tS3CR3Ts3cr3tS3CR3Ts3cr",
      ],
    },
    {
      name: VAPID_STEP,
      variable: "HERSIR_WEB_VAPID_PUBLIC_KEY",
      env: "VAPID",
      output: "key",
      good: VAPID,
      standIn: `B${"A".repeat(86)}`,
      pattern: VAPID_KEY,
      form: "87 base64url characters starting with B",
      said: `Hersir Cloud's VAPID public key: ${VAPID}`,
      bad: [
        VAPID.slice(0, 86),
        `${VAPID}A`,
        `${VAPID}=`,
        `A${VAPID.slice(1)}`,
        `${VAPID.slice(0, 40)}/${VAPID.slice(41)}`,
        `${VAPID.slice(0, 40)}+${VAPID.slice(41)}`,
        `${VAPID} `,
        `${VAPID}\n`,
        // the VAPID_PRIVATE_KEY that php artisan webpush:vapid --show prints beside it
        "Kq3UoE0b7m0b2c5Xn1Kx7hQ0lW2yK9gT3bQ8tP4fZ1c",
        `VAPID_PUBLIC_KEY=${VAPID}`,
      ],
    },
  ];

  describe.runIf(unix).each(STEPS)("$name", (s) => {
    const script = stepRun(workflow, s.name);
    const step = (event, value, dir = folder("settings")) => ({ ...runStep(script, dir, { GITHUB_EVENT_NAME: event, [s.env]: value }), dir });

    it("is a script with no expressions in it", () => {
      expect(script).not.toContain("${{");
    });

    it.each(["release", "workflow_dispatch", "pull_request"])("a %s with the variable: passes it on, and says it", (event) => {
      const r = step(event, s.good);
      expect(r.status, r.out).toBe(0);
      expect(r.outputs).toEqual({ [s.output]: s.good });
      expect(r.out).toBe(`${s.said}\n`);
    });

    it.each(["release", "workflow_dispatch"])("a %s without it: stops with one line that names it, its form and where to set it", (event) => {
      const r = step(event, "");
      expect(r.status).toBe(1);
      expect(r.outputs).toEqual({});
      expect(r.out.split("\n")).toHaveLength(2);
      expect(r.out).toMatch(new RegExp(`^The repository has no variable ${s.variable}, so the PWA isn't built: `));
      expect(r.out).toContain(s.form);
      expect(r.out).toContain(WHERE);
      expect(r.out).toMatch(/then build the release again\.\n$/);
      expect(r.out).not.toContain("::warning::");
    });

    it("a pull request without it: a stand-in that the build's check takes, with a warning", () => {
      const r = step("pull_request", "");
      expect(r.status, r.out).toBe(0);
      expect(r.outputs).toEqual({ [s.output]: s.standIn });
      expect(s.standIn).toMatch(s.pattern);
      const lines = r.out.split("\n");
      expect(lines[0]).toMatch(new RegExp(`^::warning::The repository has no variable ${s.variable}, so this pull request's PWA .* stand-in .*${s.standIn}\\. A release stops without it\\.$`));
      expect(lines.slice(1)).toEqual([s.said.replace(s.good, s.standIn), ""]);
    });

    it.each(s.bad.map((v) => [JSON.stringify(v), v]))("refuses %s on a release, a dispatch and a pull request, in one line that never prints it", (_, value) => {
      for (const event of ["release", "workflow_dispatch", "pull_request"]) {
        const r = step(event, value);
        expect(r.status, `${event}: ${r.out}`).toBe(1);
        expect(r.outputs).toEqual({});
        expect(r.out.split("\n")).toHaveLength(2);
        expect(r.out).toMatch(new RegExp(`^${s.variable} isn't `));
        expect(r.out).toContain(`(it has ${value.length} characters)`);
        expect(r.out).toContain(WHERE);
        expect(r.out).toMatch(/then build the release again\.\n$/);
        if (value.trim().length > 8) expect(r.out).not.toContain(value.trim());
      }
    });

    it("runs nothing a value holds", () => {
      const r = step("release", `$(touch pwned)\`touch pwned2\`'"; touch pwned3`);
      expect(r.status).toBe(1);
      expect(readdirSync(r.dir).filter((f) => f.startsWith("pwned"))).toEqual([]);
    });
  });
});

// The real npm run build:web (vite build --mode web), into scratch folders, never dist-web: with both settings, without
// the client id, without the VAPID key, and without either (as Release builds built it before GA-422).
describe("npm run build:web with Hersir Cloud's settings, and without one (GA-422)", () => {
  const VITE = join(ROOT, "node_modules/vite/bin/vite.js");
  const builds = {};
  const viteBuild = (name, settings) => {
    const out = folder(`vite-${name}`);
    const env = { ...process.env, HERSIR_WEB_R2: R2, ...settings };
    for (const k of ["HERSIR_WEB_FIXTURE", "HERSIR_WEB_CLOUD", "HERSIR_WEB_SOCKET"]) delete env[k];
    for (const k of ["VITE_HERSIR_WEB_CLIENT_ID", "VITE_VAPID_PUBLIC_KEY"]) if (!(k in settings)) delete env[k];
    const r = spawnSync(process.execPath, [VITE, "build", "--mode", "web", "--outDir", out, "--emptyOutDir", "--logLevel", "error"], {
      cwd: ROOT,
      encoding: "utf8",
      env,
    });
    if (r.status !== 0) throw new Error(`vite build --mode web (${name}) failed: ${r.stdout}${r.stderr}`);
    return out;
  };
  // every file of a build, by its path with /, and with vite's content hash taken out of its name
  const paths = (dir, at = "") =>
    readdirSync(join(dir, at), { withFileTypes: true }).flatMap((e) =>
      e.isDirectory() ? paths(dir, `${at}${e.name}/`) : [`${at}${e.name}`],
    );
  const shape = (dir) => paths(dir).map((p) => p.replace(/-[A-Za-z0-9_-]{8}\.(js|css)$/, "-#.$1")).sort();
  const holding = (dir, text) => paths(dir).filter((p) => readFileSync(join(dir, p), "utf8").includes(text));

  beforeAll(() => {
    builds.both = viteBuild("both", { VITE_HERSIR_WEB_CLIENT_ID: CLIENT, VITE_VAPID_PUBLIC_KEY: VAPID });
    builds.noClient = viteBuild("no-client", { VITE_VAPID_PUBLIC_KEY: VAPID });
    builds.noKey = viteBuild("no-key", { VITE_HERSIR_WEB_CLIENT_ID: CLIENT });
    builds.neither = viteBuild("neither", {});
  }, 240_000);

  it("with both: the page's script holds the client id, the service worker and the page the VAPID key, and settings passes", () => {
    const withId = holding(builds.both, CLIENT);
    expect(withId.length).toBeGreaterThan(0);
    expect(withId.every((p) => p.endsWith(".js") && p !== "sw.js")).toBe(true);
    expect(holding(builds.both, VAPID)).toContain("sw.js");
    expect(holding(builds.both, VAPID).some((p) => p.endsWith(".js") && p !== "sw.js")).toBe(true);
    const r = cli(["settings", builds.both, CLIENT, VAPID]);
    expect(r.status, r.err).toBe(0);
  });

  it("without the client id, settings fails with its line; without the VAPID key, with the key's line", () => {
    expect(holding(builds.noClient, CLIENT)).toEqual([]);
    let r = cli(["settings", builds.noClient, CLIENT, VAPID]);
    expect(r.status).toBe(1);
    expect(r.err).toBe(`No script of ${builds.noClient}'s page holds the client id ${CLIENT}: the build didn't take VITE_HERSIR_WEB_CLIENT_ID, so the PWA can't sign in.\n`);
    expect(holding(builds.noKey, VAPID)).toEqual([]);
    r = cli(["settings", builds.noKey, CLIENT, VAPID]);
    expect(r.status).toBe(1);
    expect(r.err).toBe(`No script of ${builds.noKey}'s page holds the VAPID public key ${VAPID}: the build didn't take VITE_VAPID_PUBLIC_KEY, so Allow notifications can't turn them on.\n`);
    // the page with both, but a service worker built without the key
    const mixed = folder("vite-mixed");
    cpSync(builds.both, mixed, { recursive: true });
    cpSync(join(builds.noKey, "sw.js"), join(mixed, "sw.js"));
    r = cli(["settings", mixed, CLIENT, VAPID]);
    expect(r.status).toBe(1);
    expect(r.err).toBe(`${mixed}'s service worker, sw.js, doesn't hold the VAPID public key ${VAPID}: the build didn't take VITE_VAPID_PUBLIC_KEY.\n`);
  });

  it("nothing else changes: the same files as a build without either, and the csp check, the list and its check pass as before", () => {
    expect(shape(builds.both)).toEqual(shape(builds.neither));
    expect(shape(builds.noClient)).toEqual(shape(builds.neither));
    expect(shape(builds.noKey)).toEqual(shape(builds.neither));
    expect(paths(builds.both)).toContain("index.html");
    expect(paths(builds.both)).toContain("sw.js");
    for (const dir of [builds.both, builds.neither]) {
      const copy = folder("vite-listed");
      cpSync(dir, copy, { recursive: true });
      expect(cli(["csp", join(copy, "index.html"), R2]).status).toBe(0);
      expect(cli(["list", copy, VERSION, COMMIT]).status).toBe(0);
      const r = cli(["check", copy, VERSION, COMMIT]);
      expect(r.status, r.err).toBe(0);
      expect(r.out).toBe(`${copy} holds exactly the ${paths(dir).length} files its ${LIST} names, of Hersir ${VERSION} (${COMMIT}), each with its sha256.\n`);
    }
    // the page is the same page: the same policy, and the same tags but for vite's file names
    const page = (dir) => readFileSync(join(dir, "index.html"), "utf8").replace(/-[A-Za-z0-9_-]{8}\.(js|css)/g, "-#.$1");
    expect(page(builds.both)).toBe(page(builds.neither));
  });

  // The step Build (npm run build:web) as it is in the workflow, with the env it gets there, and a stand-in npm that
  // leaves one of the real builds in dist-web: it fails when the build hasn't taken either setting.
  describe.runIf(unix)("the step Build (npm run build:web)", () => {
    const script = stepRun(workflow, "Build (npm run build:web)");
    const run = (built, settings = {}) => {
      const dir = folder("build-step");
      mkdirSync(join(dir, "scripts"));
      cpSync(SCRIPT, join(dir, "scripts/web-release.mjs"));
      mkdirSync(join(dir, "bin"));
      writeFileSync(
        join(dir, "bin/npm"),
        '#!/bin/sh\necho "npm $*" >> "$RAN"\nif [ "$1" = run ] && [ "$2" = build:web ]; then rm -rf dist-web && cp -R "$BUILT" dist-web; fi\n',
      );
      chmodSync(join(dir, "bin/npm"), 0o755);
      const r = runStep(script, dir, {
        PATH: `${join(dir, "bin")}:${process.env.PATH}`,
        RAN: join(dir, "ran.txt"),
        BUILT: built,
        HERSIR_WEB_R2: R2,
        VITE_HERSIR_WEB_CLIENT_ID: CLIENT,
        VITE_VAPID_PUBLIC_KEY: VAPID,
        ...settings,
      });
      return { ...r, ran: readFileSync(join(dir, "ran.txt"), "utf8").trim().split("\n") };
    };

    it("passes on the build with both, after npm ci and npm run build:web", () => {
      const r = run(builds.both);
      expect(r.status, r.out).toBe(0);
      expect(r.ran).toEqual(["npm ci", "npm run build:web"]);
      expect(r.out).toContain("dist-web/index.html connects only to https://cloud.hersir.dev");
      expect(r.out).toContain(`dist-web's page holds Hersir Cloud's client id ${CLIENT} and VAPID public key ${VAPID}`);
    });

    it.each([
      ["without the client id", "noClient", /^No script of dist-web's page holds the client id /m],
      ["without the VAPID key", "noKey", /^No script of dist-web's page holds the VAPID public key /m],
      ["without either (a build that ignores them)", "neither", /^No script of dist-web's page holds the client id /m],
    ])("fails on the build %s, so it is never packed", (_, which, line) => {
      const r = run(builds[which]);
      expect(r.status).toBe(1);
      expect(r.out).toMatch(line);
    });

    it("fails, never passes, when a setting didn't reach the step (an empty value would be in every file)", () => {
      for (const settings of [{ VITE_HERSIR_WEB_CLIENT_ID: "" }, { VITE_VAPID_PUBLIC_KEY: "" }]) {
        const r = run(builds.both, settings);
        expect(r.status, JSON.stringify(settings)).toBe(2);
      }
    });
  });
});
