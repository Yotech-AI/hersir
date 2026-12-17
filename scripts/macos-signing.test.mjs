// Tests for Hersir's own macOS signing certificate (HT-128): scripts/make-macos-signing-cert.sh, and the step in
// .github/workflows/builds.yml that signs Hersir.app with it. The script runs as it is, with the system's bash and
// openssl, on throwaway folders in a scratch folder: never Hersir's own certificate. HERSIR_SIGNING_REQUIREMENT points
// the requirement it writes at a scratch file, so the repository's macos-signing-requirement is never touched, and HOME
// is a scratch folder. The signing step is taken from builds.yml as it is and run with bash, as GitHub runs a bash step
// (-eo pipefail), with a throwaway certificate the script made, real openssl and base64, and stand-ins for macOS's
// security and codesign (which only a Mac has): that the real codesign accepts it only CI on macOS shows, once the two
// secrets are set. Not on Windows, where neither runs.
import { spawnSync } from "node:child_process";
import { X509Certificate } from "node:crypto";
import {
  chmodSync,
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const SCRIPT = join(ROOT, "scripts/make-macos-signing-cert.sh");
const BUILDS = ".github/workflows/builds.yml";
const unix = process.platform !== "win32";
const openssl = unix && spawnSync("openssl", ["version"]).status === 0;
const scratch = realpathSync(mkdtempSync(join(tmpdir(), "macos-signing-")));
afterAll(() => rmSync(scratch, { recursive: true, force: true }));

const read = (path) => readFileSync(join(ROOT, path), "utf8");
const builds = read(BUILDS);
const NAME = "hersir-macos-signing";
const BUNDLE_ID = JSON.parse(read("src-tauri/tauri.conf.json")).identifier;
const PINNED = join(ROOT, "macos-signing-requirement");
const pinnedBefore = existsSync(PINNED) ? readFileSync(PINNED, "utf8") : null;
afterAll(() => {
  // the repository's own requirement is as it was
  expect(existsSync(PINNED) ? readFileSync(PINNED, "utf8") : null).toBe(pinnedBefore);
});

const folder = (name) => mkdtempSync(join(scratch, `${name}-`));
const mode = (path) => statSync(path).mode & 0o777;

// The script, with a scratch HOME and requirement file. Returns its status, what it printed and the requirement file.
function make(args, { requirement = join(folder("req"), "macos-signing-requirement"), env = {} } = {}) {
  const home = folder("home");
  const run = spawnSync("bash", [SCRIPT, ...args], {
    cwd: scratch,
    encoding: "utf8",
    env: { ...process.env, HOME: home, HERSIR_SIGNING_REQUIREMENT: requirement, ...env },
  });
  return { status: run.status, out: run.stdout, err: run.stderr, requirement };
}

// A certificate the script made, made once for the tests that need one.
let made;
function certificate() {
  if (made) return made;
  const dir = join(folder("keys"), "hersir keys");
  const run = make([dir]);
  if (run.status !== 0) throw new Error(`make-macos-signing-cert.sh failed: ${run.out}${run.err}`);
  const crt = new X509Certificate(readFileSync(join(dir, `${NAME}.crt`)));
  made = {
    dir,
    run,
    crt,
    leaf: crt.fingerprint.replaceAll(":", "").toLowerCase(),
    password: readFileSync(join(dir, `${NAME}.password`), "utf8"),
    base64: readFileSync(join(dir, `${NAME}.p12.base64`), "utf8"),
    requirement: readFileSync(run.requirement, "utf8"),
  };
  return made;
}

describe.skipIf(!openssl)("scripts/make-macos-signing-cert.sh: Hersir's own certificate (HT-128)", () => {
  it("makes a self-signed code-signing certificate, common name Hersir, valid 10 years, with a .p12 its password opens", () => {
    const { dir, crt, password } = certificate();
    expect(crt.subject).toBe("CN=Hersir");
    expect(crt.issuer).toBe("CN=Hersir");
    // signed with its own key (a leaf, CA:FALSE, so not an issuer by OpenSSL's check)
    expect(crt.verify(crt.publicKey)).toBe(true);
    expect(crt.ca).toBe(false);
    // extended key usage: code signing only
    expect(crt.keyUsage).toEqual(["1.3.6.1.5.5.7.3.3"]);
    const days = (Date.parse(crt.validTo) - Date.parse(crt.validFrom)) / 86_400_000;
    expect(days).toBe(3650);
    expect(Date.parse(crt.validFrom)).toBeLessThanOrEqual(Date.now());
    // a random password of 48 hex characters, without a newline, which the secret gets as it is
    expect(password).toMatch(/^[0-9a-f]{48}$/);
    // the .p12 opens with it and holds that certificate and its key, with 3DES and a SHA-1 MAC (macOS's security
    // import refuses OpenSSL 3's default AES and PBKDF2)
    const p12 = join(dir, `${NAME}.p12`);
    const info = spawnSync("openssl", ["pkcs12", "-info", "-in", p12, "-passin", "env:PW", "-nodes"], {
      encoding: "utf8",
      env: { ...process.env, PW: password },
    });
    expect(info.status, info.stderr).toBe(0);
    const all = `${info.stdout}${info.stderr}`;
    expect(all).toMatch(/pbeWithSHA1And3-KeyTripleDES-CBC/);
    // what -info says about the .p12, without the key and certificate it prints (base64 can spell anything)
    const said = all.replace(/-----BEGIN ([A-Z ]+)-----[\s\S]*?-----END \1-----/g, "");
    expect(said).not.toMatch(/AES|PBKDF2|PBES2/i);
    expect(all).toContain("-----BEGIN PRIVATE KEY-----");
    expect(new X509Certificate(all.match(/-----BEGIN CERTIFICATE-----[\s\S]*?-----END CERTIFICATE-----/)[0]).fingerprint).toBe(crt.fingerprint);
    const wrong = spawnSync("openssl", ["pkcs12", "-in", p12, "-passin", "pass:not-it", "-nokeys"], { encoding: "utf8" });
    expect(wrong.status).not.toBe(0);
    // .p12.base64 is the same .p12, on one line
    expect(readFileSync(join(dir, `${NAME}.p12.base64`), "utf8")).toBe(readFileSync(p12).toString("base64"));
  });

  it("keeps the key to its owner: the folder 0700, each file 0600, nothing left beside them", () => {
    const { dir } = certificate();
    expect(mode(dir)).toBe(0o700);
    for (const f of [`${NAME}.p12`, `${NAME}.p12.base64`, `${NAME}.password`, `${NAME}.crt`]) expect(mode(join(dir, f)), f).toBe(0o600);
    expect(spawnSync("ls", ["-A", dir], { encoding: "utf8" }).stdout.trim().split("\n").sort()).toEqual(
      [`${NAME}.crt`, `${NAME}.p12`, `${NAME}.p12.base64`, `${NAME}.password`].sort(),
    );
  });

  it("writes the designated requirement every build must have: the bundle id and the certificate's leaf hash", () => {
    const { leaf, requirement, run } = certificate();
    expect(BUNDLE_ID).toBe("dev.hersir.app");
    expect(requirement).toBe(`designated => identifier "${BUNDLE_ID}" and certificate leaf = H"${leaf}"\n`);
    expect(mode(run.requirement)).toBe(0o644);
    expect(run.out).toContain(`  designated => identifier "${BUNDLE_ID}" and certificate leaf = H"${leaf}"\n`);
  });

  it("prints the two gh secret set commands, each on a line of its own that fish runs too, and never the password", () => {
    const { dir, run, password } = certificate();
    const lines = run.out.split("\n");
    expect(lines).toContain(`gh secret set MACOS_SIGNING_P12 --repo Yotech-AI/hersir < '${dir}/${NAME}.p12.base64'`);
    expect(lines).toContain(`gh secret set MACOS_SIGNING_PASSWORD --repo Yotech-AI/hersir < '${dir}/${NAME}.password'`);
    expect(run.out).toContain("safe, like the release key");
    expect(`${run.out}${run.err}`).not.toContain(password);
    expect(`${run.out}${run.err}`).not.toMatch(/BEGIN .*PRIVATE KEY/);
    // with HERSIR_SIGNING_REQUIREMENT (a test), no commit of the repository's file
    expect(run.out).not.toContain("git -C");
    // fish: no $?, bare VAR=value, heredoc or [[ in a command line
    for (const l of lines.filter((l) => /^(gh|git) /.test(l))) expect(l).not.toMatch(/\$\?|^\w+=|<<|\[\[/);
  });

  it("refuses a folder inside this repository, and makes nothing there", () => {
    const inside = join(ROOT, "scripts", "qa-ht128-never-here");
    const requirement = join(folder("req"), "macos-signing-requirement");
    const run = make([inside], { requirement });
    expect(run.status).not.toBe(0);
    expect(run.err).toContain("is inside this repository");
    expect(existsSync(inside)).toBe(false);
    expect(existsSync(requirement)).toBe(false);
    // also an existing folder in it, named with .. in its path
    const run2 = make([join(ROOT, "scripts", "..", "docs")], { requirement });
    expect(run2.status).not.toBe(0);
    expect(existsSync(join(ROOT, "docs", `${NAME}.p12`))).toBe(false);
  });

  it("refuses a folder inside another git checkout", () => {
    const repo = folder("checkout");
    expect(spawnSync("git", ["init", "-q", repo]).status).toBe(0);
    const requirement = join(folder("req"), "macos-signing-requirement");
    const run = make([join(repo, "keys")], { requirement });
    expect(run.status).not.toBe(0);
    expect(run.err).toContain("is inside the git checkout");
    expect(existsSync(join(repo, "keys"))).toBe(false);
    expect(existsSync(requirement)).toBe(false);
  });

  it("never replaces a .p12 that is there: that would lose the key every Mac knows", () => {
    const { dir } = certificate();
    const p12 = readFileSync(join(dir, `${NAME}.p12`));
    const requirement = join(folder("req"), "macos-signing-requirement");
    writeFileSync(requirement, "kept\n");
    const run = make([dir], { requirement });
    expect(run.status).not.toBe(0);
    expect(run.err).toContain("is there already");
    expect(readFileSync(join(dir, `${NAME}.p12`)).equals(p12)).toBe(true);
    expect(readFileSync(requirement, "utf8")).toBe("kept\n");
  });

  it("says how it runs without a folder, and when the folder's parent isn't there", () => {
    const none = make([]);
    expect(none.status).not.toBe(0);
    expect(none.err).toContain("Usage: scripts/make-macos-signing-cert.sh <folder>");
    const nowhere = make([join(scratch, "no-such-parent", "keys")]);
    expect(nowhere.status).not.toBe(0);
    expect(nowhere.err).toContain("isn't there");
  });

  it("says when it replaces another certificate's requirement: every Mac asks once more", () => {
    const requirement = join(folder("req"), "macos-signing-requirement");
    writeFileSync(requirement, 'designated => identifier "dev.hersir.app" and certificate leaf = H"0000000000000000000000000000000000000000"\n');
    const run = make([join(folder("new"), "keys")], { requirement });
    expect(run.status, run.err).toBe(0);
    expect(run.out).toContain("It replaces another certificate's");
    expect(readFileSync(requirement, "utf8")).toMatch(/^designated => identifier "dev\.hersir\.app" and certificate leaf = H"[0-9a-f]{40}"\n$/);
  });
});

// ---------- builds.yml: the signing step ----------

// The script of builds.yml's step, by its name: the block under its "run: |", without its indent.
function stepRun(name) {
  const lines = builds.split("\n");
  const at = lines.findIndex((l) => l.trim() === `- name: ${name}`);
  if (at < 0) throw new Error(`${BUILDS} has no step named ${name}`);
  const keys = " ".repeat(lines[at].indexOf("-") + 2);
  let i = at + 1;
  while (i < lines.length && lines[i] !== `${keys}run: |`) i++;
  const body = [];
  for (i++; i < lines.length && (lines[i].trim() === "" || lines[i].search(/\S/) > keys.length); i++) body.push(lines[i]);
  const pad = Math.min(...body.filter((l) => l.trim()).map((l) => l.search(/\S/)));
  return `${body.map((l) => l.slice(pad)).join("\n").trimEnd()}\n`;
}
// The step's lines, from its "- name:" to the next step.
function step(name) {
  const lines = builds.split("\n");
  const at = lines.findIndex((l) => l.trim() === `- name: ${name}`);
  const end = lines.findIndex((l, i) => i > at && /^ {6}- name: /.test(l));
  return lines.slice(at, end).join("\n");
}
const SIGN = "Sign Hersir.app with Hersir's certificate (macOS)";
const DELETE = "Delete the signing keychain (macOS)";
const stepNames = [...builds.matchAll(/^ {6}- name: (.*)$/gm)].map((m) => m[1]);

// Stand-ins for macOS's security and codesign: each writes its name and arguments, each in [], to $RAN. codesign -d -r-
// prints $FAKE_DR as the designated requirement, as a Mac's codesign does (with "# " and without quotes around a simple
// identifier); codesign fails with $FAIL_CODESIGN. security list-keychains prints the runner's login keychain.
const RECORD = '{ printf \'%s\' "${0##*/}"; for a in "$@"; do printf \' [%s]\' "$a"; done; echo; } >> "$RAN"\n';
const CODESIGN = `#!/bin/sh
${RECORD}case " $* " in *" -r- "*) printf '# designated => %s\\n' "$FAKE_DR"; echo "Executable=$3" >&2 ;; esac
exit "\${FAIL_CODESIGN:-0}"
`;
const SECURITY = `#!/bin/sh
${RECORD}if [ "$1" = list-keychains ] && [ "$4" != -s ]; then echo '    "/Users/runner/Library/Keychains/login.keychain-db"'; fi
exit 0
`;

// A checkout after install.sh --build-only on a Mac: tauri.conf.json, the pinned requirement, hersir-mcp and Hersir.app.
function checkout(requirement) {
  const dir = folder("checkout");
  mkdirSync(join(dir, "src-tauri"));
  cpSync(join(ROOT, "src-tauri/tauri.conf.json"), join(dir, "src-tauri/tauri.conf.json"));
  if (requirement !== undefined) writeFileSync(join(dir, "macos-signing-requirement"), requirement);
  mkdirSync(join(dir, "target/release/bundle/macos/Hersir.app/Contents/MacOS"), { recursive: true });
  writeFileSync(join(dir, "target/release/hersir-mcp"), "hersir-mcp\n");
  writeFileSync(join(dir, "target/release/bundle/macos/Hersir.app/Contents/MacOS/hersir"), "hersir\n");
  chmodSync(join(dir, "target/release/bundle/macos/Hersir.app/Contents/MacOS/hersir"), 0o755);
  mkdirSync(join(dir, "bin"));
  writeFileSync(join(dir, "bin/codesign"), CODESIGN);
  writeFileSync(join(dir, "bin/security"), SECURITY);
  chmodSync(join(dir, "bin/codesign"), 0o755);
  chmodSync(join(dir, "bin/security"), 0o755);
  mkdirSync(join(dir, "runner"));
  return dir;
}

// A step's script, run in dir as GitHub runs shell: bash, with $GITHUB_OUTPUT and $RUNNER_TEMP.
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
      RUNNER_TEMP: join(dir, "runner"),
      P12: "",
      P12_PASSWORD: "",
      TAG: "",
      BASE: "",
      FAKE_DR: "",
      ...env,
    },
  });
  const lines = (file) => (existsSync(file) ? readFileSync(file, "utf8").replace(/\n$/, "").split("\n") : []);
  const outputs = Object.fromEntries(lines(output).filter(Boolean).map((l) => [l.split("=")[0], l.slice(l.indexOf("=") + 1)]));
  return { status: run.status, out: `${run.stdout}${run.stderr}`, ran: lines(join(dir, "ran.txt")), outputs };
}

describe("builds.yml: Hersir.app signed with Hersir's certificate (HT-128), the contract", () => {
  it("signs after the build and before the archive is packed, on macOS only, and deletes the keychain whatever happens", () => {
    const at = (n) => stepNames.indexOf(n);
    expect(at(SIGN)).toBe(at("Build (install.sh --build-only)") + 1);
    expect(at(DELETE)).toBe(at(SIGN) + 1);
    expect(at(SIGN)).toBeLessThan(at("Pack (Linux, macOS)"));
    expect(step(SIGN)).toContain("        if: steps.mode.outputs.mode == 'build' && runner.os == 'macOS'\n");
    expect(step(DELETE)).toContain("        if: always() && steps.sign.outputs.keychain != ''\n");
    expect(stepRun(DELETE)).toContain('security delete-keychain "$KEYCHAIN"');
  });

  it("takes the two secrets as optional inputs of the reusable workflow, and Release builds and Install pass only those", () => {
    const call = builds.split("\njobs:")[0];
    expect(call).toMatch(/ {4}secrets:\n {6}MACOS_SIGNING_P12:\n(?: {8}.*\n)*? {8}required: false\n {6}MACOS_SIGNING_PASSWORD:\n(?: {8}.*\n)*? {8}required: false\n/);
    const pass = "    secrets:\n      MACOS_SIGNING_P12: ${{ secrets.MACOS_SIGNING_P12 }}\n      MACOS_SIGNING_PASSWORD: ${{ secrets.MACOS_SIGNING_PASSWORD }}\n";
    for (const w of ["release-builds.yml", "install.yml"]) {
      const t = read(`.github/workflows/${w}`);
      expect(t, w).toContain(pass);
      expect(t.split(pass), w).toHaveLength(2);
    }
  });

  it("checks the installed app keeps the pinned requirement when the build was signed", () => {
    const check = stepRun("Check the archive (Linux, macOS)");
    expect(step("Check the archive (Linux, macOS)")).toContain("          SIGNED: ${{ steps.sign.outputs.signed }}\n");
    expect(check).toContain('if [ "$SIGNED" = true ]; then');
    expect(check).toContain('codesign --verify --deep --strict "$app"');
    expect(check).toContain("macos-signing-requirement");
  });
});

describe.skipIf(!openssl)("builds.yml: the signing step, run with stand-ins for security and codesign (HT-128)", () => {
  const script = stepRun(SIGN);

  it("without the secrets keeps the ad-hoc signature, says so in one line, and passes: a fork's pull request", () => {
    const dir = checkout(undefined);
    const run = runStep(script, dir, {});
    expect(run.status, run.out).toBe(0);
    expect(run.out).toContain("No secrets MACOS_SIGNING_P12 and MACOS_SIGNING_PASSWORD");
    expect(run.out).toContain("Hersir.app keeps its ad-hoc signature");
    expect(run.outputs).toEqual({ signed: "false" });
    expect(run.ran).toEqual([]);
    // on a pull request into main too
    expect(runStep(script, dir, { BASE: "main" }).status).toBe(0);
  });

  it("without the secrets stops a release's build and that of the release's pull request into production", () => {
    for (const env of [{ TAG: "v9.9.9" }, { BASE: "production" }]) {
      const run = runStep(script, checkout(undefined), env);
      expect(run.status, JSON.stringify(env)).toBe(1);
      expect(run.out).toContain("a release's macOS build must be");
      expect(run.ran).toEqual([]);
    }
  });

  it("stops when only one of the two secrets is set, or the requirement isn't committed", () => {
    const { base64, password, requirement } = certificate();
    for (const env of [{ P12: base64 }, { P12_PASSWORD: password }]) {
      const run = runStep(script, checkout(requirement), env);
      expect(run.status).toBe(1);
      expect(run.out).toContain("Only one of the secrets");
    }
    const run = runStep(script, checkout(undefined), { P12: base64, P12_PASSWORD: password });
    expect(run.status).toBe(1);
    expect(run.out).toContain("macos-signing-requirement has no line designated =>");
    expect(run.ran).toEqual([]);
  });

  it("with the secrets signs hersir-mcp, then hersir in the app, then the app, with that certificate, and checks it", () => {
    const { base64, password, requirement, leaf } = certificate();
    const dir = checkout(requirement);
    // as codesign prints it: without the quotes around a simple identifier
    const run = runStep(script, dir, { P12: base64, P12_PASSWORD: password, FAKE_DR: `identifier ${BUNDLE_ID} and certificate leaf = H"${leaf}"` });
    expect(run.status, run.out).toBe(0);
    const keychain = join(dir, "runner/hersir-signing.keychain-db");
    expect(run.outputs).toEqual({ keychain, signed: "true" });
    const id = leaf.toUpperCase();
    const app = "target/release/bundle/macos/Hersir.app";
    const signs = run.ran.filter((l) => l.startsWith("codesign [--force]"));
    expect(signs).toEqual([
      `codesign [--force] [--sign] [${id}] [--keychain] [${keychain}] [--timestamp=none] [--identifier] [${BUNDLE_ID}.hersir-mcp] [target/release/hersir-mcp]`,
      `codesign [--force] [--sign] [${id}] [--keychain] [${keychain}] [--timestamp=none] [--identifier] [${BUNDLE_ID}] [${app}/Contents/MacOS/hersir]`,
      `codesign [--force] [--sign] [${id}] [--keychain] [${keychain}] [--timestamp=none] [--identifier] [${BUNDLE_ID}] [${app}]`,
    ]);
    expect(run.ran).toContain(`codesign [--verify] [--deep] [--strict] [--verbose=2] [${app}]`);
    expect(run.ran).toContain(`codesign [--verify] [--strict] [-R=identifier "${BUNDLE_ID}" and certificate leaf = H"${leaf}"] [${app}]`);
    // the signed hersir-mcp is in the app, and target/release/hersir-mcp is that copy, so install.sh keeps the app
    expect(readFileSync(join(dir, app, "Contents/MacOS/hersir-mcp"), "utf8")).toBe("hersir-mcp\n");
    expect(mode(join(dir, app, "Contents/MacOS/hersir-mcp"))).toBe(0o755);
    // the .p12 went into a keychain of the job's own, imported for codesign only, and is gone from the runner's folder
    expect(run.ran).toContain(`security [import] [${join(dir, "runner/hersir-signing.p12")}] [-k] [${keychain}] [-f] [pkcs12] [-P] [${password}] [-T] [/usr/bin/codesign]`);
    expect(run.ran.some((l) => l.startsWith(`security [create-keychain] [-p] `) && l.endsWith(` [${keychain}]`))).toBe(true);
    expect(run.ran).toContain(`security [list-keychains] [-d] [user] [-s] [${keychain}] [/Users/runner/Library/Keychains/login.keychain-db]`);
    expect(existsSync(join(dir, "runner/hersir-signing.p12"))).toBe(false);
    expect(run.out).toContain(`Hersir.app is signed with Hersir's certificate, and its designated requirement is the one pinned`);
    expect(run.out).not.toContain(password);
  });

  it("fails the job when the app is signed with another certificate than the pinned one", () => {
    const { base64, password, requirement } = certificate();
    const other = "0123456789abcdef0123456789abcdef01234567";
    const run = runStep(script, checkout(requirement), {
      P12: base64,
      P12_PASSWORD: password,
      FAKE_DR: `identifier ${BUNDLE_ID} and certificate leaf = H"${other}"`,
    });
    expect(run.status).toBe(1);
    expect(run.out).toContain("it is signed with another certificate than every Mac knows");
    expect(run.outputs.signed).toBeUndefined();
    // the keychain is named, so the next step deletes it
    expect(run.outputs.keychain).toMatch(/\/runner\/hersir-signing\.keychain-db$/);
  });

  it("fails when the .p12 doesn't import with the password, and when codesign's check fails", () => {
    const { base64, password, requirement, leaf } = certificate();
    const bad = runStep(script, checkout(requirement), { P12: base64, P12_PASSWORD: "not-it" });
    // the stand-in for security imports anything: the real one refuses, and openssl reads no certificate either
    expect(bad.status).toBe(1);
    expect(bad.out).toContain("Could not read the certificate in MACOS_SIGNING_P12");
    const fails = runStep(script, checkout(requirement), {
      P12: base64,
      P12_PASSWORD: password,
      FAKE_DR: `identifier ${BUNDLE_ID} and certificate leaf = H"${leaf}"`,
      FAIL_CODESIGN: "1",
    });
    expect(fails.status).not.toBe(0);
    expect(fails.outputs.signed).toBeUndefined();
  });
});
