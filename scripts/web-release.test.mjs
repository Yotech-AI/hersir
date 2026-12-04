// GA-401 QA: the PWA's files in a release. scripts/web-release.mjs (list, check, csp) as Release builds and Deploy
// app.hersir.dev run it, and Release builds' job build web (.github/workflows/release-builds.yml): its steps taken from
// the workflow as they are and run here with bash, as GitHub runs a bash step (-eo pipefail): the version, Hersir Cloud's
// R2 endpoint (HERSIR_WEB_R2) and the zip, packed with zip -X -D and checked unpacked. npm run build:web itself runs in
// CI and by hand (the QA run built it with an R2 endpoint and checked its connect-src); here the page is a stand-in.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";
import { LIST, checkCsp, checkFolder, connectSrc, listText, makeList, plainPath } from "./web-release.mjs";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const SCRIPT = join(ROOT, "scripts/web-release.mjs");
const WORKFLOW = ".github/workflows/release-builds.yml";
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
    expect(web).toContain("    name: build web\n    needs: what\n    runs-on: ubuntu-24.04\n");
    expect(web).toContain("          ref: ${{ needs.what.outputs.ref }}\n          persist-credentials: false\n");
    expect(web).not.toContain("permissions:");
    expect(web).not.toMatch(/secrets\./);
    expect(web).toContain("          name: ${{ steps.version.outputs.zip }}\n          path: ${{ runner.temp }}/web/${{ steps.version.outputs.zip }}\n");
    // the run's other jobs download it with the archives: its name starts like theirs
    expect(job(workflow, "sums")).toContain("          pattern: hersir-*\n");
  });

  it("builds with npm ci and npm run build:web, HERSIR_WEB_R2 from the checked variable, then checks the page's connect-src", () => {
    expect(web).toContain("          R2: ${{ vars.HERSIR_WEB_R2 }}\n");
    expect(web).toContain("          HERSIR_WEB_R2: ${{ steps.r2.outputs.r2 }}\n");
    const script = stepRun(workflow, "Build (npm run build:web)");
    expect(script).toBe('npm ci\nnpm run build:web\nnode scripts/web-release.mjs csp dist-web/index.html "$HERSIR_WEB_R2"\n');
    // the variable reaches the build only through the step that checks it
    expect(web.split("vars.HERSIR_WEB_R2")).toHaveLength(2);
  });

  it("runs on a pull request that changes scripts/web-release.mjs", () => {
    expect(workflow.split("\njobs:")[0]).toContain("      - scripts/web-release.mjs\n");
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

