// GA-444: the setup in the terminal follows this file's rules, ported to Rust (crates/hersir-tui/src/onboarding.rs). Both
// answer the same cases, in crates/hersir-tui/tests/it/onboarding_cases.json: this test for the window, hersir-tui's
// tests/it/onboarding.rs for the terminal. So the same folder and answers give the same clients, projects, keys, CLIs and
// first message in both, and a rule changed on one side alone fails on the other. After a change on purpose:
// ONBOARDING_CASES=update npx vitest run src/lib/onboardingTerminal.test.ts writes the window's answers.
import { describe, expect, it } from "vitest";
import type { Cli, CliStatus, FoundRepo } from "../types";
import { ACCESS, accessLine, accessThatHolds, agentsCli, claudeCodeFound, clientName, cliRows, clisToSave, CLAUDE_CODE_DOCS, defaultPicks, firstMessage, freeKey,
  groupRepos, KNOWN_CLIS, noChatNote, ownerOf, picksLine, projectsToMake, repoLine, SEED_TEMPLATE, WELCOME, type Access, type ChiefFolder } from "./onboarding";

const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const file = new URL("../../crates/hersir-tui/tests/it/onboarding_cases.json", import.meta.url);
const env = (globalThis as { process?: { env: Record<string, string | undefined> } }).process?.env ?? {};

type Case = {
  name: string; repos: FoundRepo[]; you: string | null; picked: string[] | null; existing: { key: string; repoPath: string | null }[];
  folder: string | null; chief: ChiefFolder | null; claude: boolean; access: Access; want?: unknown;
};
type Cases = {
  now: number; texts?: unknown; owners: [string | null, (string | null)?][]; clients: [string, string?][]; keys: [string, string[], string?][];
  clis: { listed: CliStatus[]; found: Cli[]; want?: unknown }[]; setups: Case[];
};
const cases: Cases = JSON.parse(fs.readFileSync(file, "utf8"));

const texts = {
  welcome: WELCOME, docs: CLAUDE_CODE_DOCS, known: KNOWN_CLIS, seed: SEED_TEMPLATE, access: ACCESS.map((a) => [a.key, a.title, a.line]),
  // the terminal's two sentences of its own are in the Rust test; these name what the window says
  noChat: [noChatNote(false), noChatNote(true)],
};

const clis = (c: Cases["clis"][number]) => {
  const rows = cliRows(c.listed, c.found);
  return { rows: rows.map((r) => [r.key, r.cli.name, r.builtIn, r.problem ?? null]), claude: claudeCodeFound(c.listed), save: clisToSave(c.listed, c.found), agents: agentsCli(rows) };
};

const setup = (c: Case) => {
  const groups = groupRepos(c.repos, c.you);
  const picked = c.picked ?? defaultPicks(c.repos, cases.now);
  const level = accessThatHolds(c.access, c.claude, c.chief);
  const make = projectsToMake(groups, picked, {}, c.existing);
  const readable = level !== "careful" && !!c.chief && !c.chief.problem;
  return {
    groups: groups.map((g) => [g.key, g.client, g.repos.map((r) => [r.name, repoLine(r, cases.now)])]),
    ticked: defaultPicks(c.repos, cases.now),
    picks: picksLine(groups, picked),
    levels: ACCESS.map((a) => { const l = accessLine(a.key, c.claude, c.chief); return [a.key, l.line, l.off]; }),
    level,
    make: make.map((p) => [p.client, p.name, p.key, p.repoPath, p.repoUrl, p.defaultBranch]),
    message: make.length ? firstMessage(c.folder, make, readable) : null,
  };
};

if (env.ONBOARDING_CASES === "update") {
  const now: Cases = {
    ...cases, texts, owners: cases.owners.map(([url]) => [url, ownerOf(url)]), clients: cases.clients.map(([owner]) => [owner, clientName(owner)]),
    keys: cases.keys.map(([name, taken]) => [name, taken, freeKey(name, taken)]), clis: cases.clis.map((c) => ({ ...c, want: clis(c) })),
    setups: cases.setups.map((c) => ({ ...c, want: setup(c) })),
  };
  fs.writeFileSync(file, `${JSON.stringify(now, null, 1)}\n`);
}

describe("the cases the setup in the terminal answers too (GA-444)", () => {
  const want: Cases = JSON.parse(fs.readFileSync(file, "utf8"));
  it("the texts", () => expect(texts).toEqual(want.texts));
  it("the owner in a repository's link", () => { for (const [url, owner] of want.owners) expect(ownerOf(url), String(url)).toBe(owner); });
  it("a client's name from an owner", () => { for (const [owner, name] of want.clients) expect(clientName(owner), owner).toBe(name); });
  it("a project's key", () => { for (const [name, taken, key] of want.keys) expect(freeKey(name, taken), `${name} ${taken}`).toBe(key); });
  it("the coding CLIs", () => { for (const c of want.clis) expect(clis(c)).toEqual(c.want); });
  for (const c of want.setups) it(`a setup: ${c.name}`, () => expect(setup(c)).toEqual(c.want));
});
