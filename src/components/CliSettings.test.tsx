// HT-15: Settings → Coding CLIs (Figma frames 05 and 06): a group per CLI with its badge, name, version and Connected; a
// row per account with its name, "default" on one, its command and what runs on it; an account from before with its
// environment lines read only; a CLI found but not added with Found on this computer and Connect; and Add another Claude
// account, which asks a name and the command you type, and keeps the form open with what the shell said when it didn't
// start. Rendered to HTML on the server, so no data loads: the component's state is handed in, in the order of its
// useState calls (list, found, err, msg, account, other, busy). Buttons are used on the element tree with the hooks
// replaced, and the api is mocked to see what Save sends.
import { describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { Cli, CliStatus } from "../types";
import { CAN_NOTHING } from "../lib/clis";
import opencodeRs from "../../crates/gizai-agents/src/kinds/opencode.rs?raw";

const queue: unknown[] = [];
// Direct: components are called as functions; each useState's setter records what it is given, in `sets[i]`.
let sets: unknown[][] | null = null;
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    const v = queue.length ? queue.shift() : typeof init === "function" ? (init as () => unknown)() : init;
    if (!sets) return R.useState(v);
    const mine: unknown[] = [];
    sets.push(mine);
    return [v, (x: unknown) => mine.push(x)];
  }) as typeof R.useState;
  const useEffect = ((f: () => void, deps?: unknown[]) => (sets ? undefined : R.useEffect(f, deps))) as typeof R.useEffect;
  return { ...R, default: { ...R, useState, useEffect }, useState, useEffect };
});

const calls: [string, unknown[]][] = [];
const answers: Record<string, (...a: unknown[]) => unknown> = {};
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => { calls.push([k, a]); return Promise.resolve(answers[k]?.(...a)); };
  }
  return out;
});

const { CliSettings, commandHint, runsOnLine } = await import("./CliSettings");

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&lt;/g, "<")
  .replace(/&gt;/g, ">").replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();

const builtIn: CliStatus = { id: "claude_code", name: "Claude Code", kind: "claude_code", command: "", env: [], args: "", path: "~/.local/bin/claude",
  problem: null, version: null, chief: true, agents: ["Backend Agent", "QA Agent"], can: CAN_NOTHING, login: "unknown", loginHint: null };
const claude2: CliStatus = { id: "c2", name: "Claude 2", kind: "claude_code", command: "claude2", env: [], args: "", shell: true, path: null,
  problem: null, version: "2.1.341 (Claude Code)", chief: false, agents: ["Docs Agent"], can: CAN_NOTHING, login: "unknown", loginHint: null };
const before: CliStatus = { id: "c3", name: "Claude Code (2nd account)", kind: "claude_code", command: "claude", env: ["CLAUDE_CONFIG_DIR=~/.claude-2"],
  args: "", path: "/usr/bin/claude", problem: null, version: null, chief: false, agents: [], can: CAN_NOTHING, login: "unknown", loginHint: null };
const broken: CliStatus = { id: "c4", name: "Claude Work", kind: "claude_code", command: "claude-work", env: [], args: "", shell: true, path: null,
  problem: "`claude-work` didn't start: bash: line 1: claude-work: command not found", version: null, chief: false, agents: [], can: CAN_NOTHING, login: "unknown", loginHint: null };
const codexFound: Cli = { id: "", name: "Codex", kind: "codex", command: "/usr/bin/codex", env: [], args: "" };
const list = [builtIn, claude2, before, broken];

type Account = { id: string; kind: Cli["kind"]; name: string; command: string };
type OtherForm = { id: string; name: string; command: string; env: string; args: string };
type State = { list?: CliStatus[]; found?: Cli[]; err?: string | null; msg?: string | null; account?: Account | null; other?: OtherForm | null;
  busy?: boolean };
const ERR = 2, ACCOUNT = 4, OTHER = 5; // their places among CliSettings' useState calls
const states = (s: State) => [s.list ?? list, s.found ?? [codexFound], s.err ?? null, s.msg ?? null, s.account ?? null, s.other ?? null,
  s.busy ?? false];
function render(s: State = {}) {
  queue.push(...states(s));
  try { return renderToStaticMarkup(<CliSettings />); } finally { queue.length = 0; }
}
const group = (html: string, label: string) => {
  const at = html.indexOf(`<section class="cli-group" aria-label="${label}"`);
  return at < 0 ? "" : html.slice(at, html.indexOf("</section>", at));
};
const row = (html: string, name: string) => {
  const at = html.indexOf(`<span class="cl-title"><b>${name}</b>`);
  return at < 0 ? "" : html.slice(html.lastIndexOf("<li", at), html.indexOf("</li>", at));
};

function expand(node: ReactNode): ReactNode {
  if (Array.isArray(node)) return node.map(expand);
  if (node && typeof node === "object" && "props" in node) {
    const el = node as ReactElement<Record<string, unknown>>;
    if (typeof el.type === "function") return expand((el.type as (p: unknown) => ReactNode)(el.props));
    return { ...el, props: { ...el.props, children: expand(el.props.children as ReactNode) } } as ReactNode;
  }
  return node;
}
function findAll(node: ReactNode, pred: (p: Record<string, unknown>) => boolean, out: Record<string, unknown>[] = []) {
  if (Array.isArray(node)) node.forEach((n) => findAll(n, pred, out));
  else if (node && typeof node === "object" && "props" in node) {
    const p = (node as ReactElement<Record<string, unknown>>).props;
    if (pred(p)) out.push(p);
    findAll(p.children as ReactNode, pred, out);
  }
  return out;
}
const label = (p: Record<string, unknown>) => [p.children].flat(Infinity).filter((c) => typeof c === "string").join("");
/** CliSettings as an element tree with state `s`; `sets[i]` gets what the i-th useState's setter was given. */
function tree(s: State) {
  sets = [];
  queue.push(...states(s));
  try {
    const t = expand(CliSettings());
    const got = sets;
    const button = (name: string) => findAll(t, (p) => typeof p.onClick === "function" && label(p) === name) as { onClick: () => unknown; disabled?: boolean }[];
    return { t, got, button };
  } finally { sets = null; queue.length = 0; }
}
const flush = () => new Promise((r) => setTimeout(r, 0));
const saved = () => calls.filter(([k]) => k === "saveClis").map(([, a]) => a[0] as Cli[]);

describe("Settings → Coding CLIs (frame 05)", () => {
  it("shows a group per CLI with its badge, name, the version its account printed and Connected", () => {
    const g = group(render(), "Claude Code");
    expect(g).toContain('<span class="sb-cli" aria-hidden="true">C</span><b>Claude Code</b>');
    expect(g).toContain("2.1.341 (Claude Code)");
    expect(g).toContain('<span class="badge ok">Connected</span>');
    expect(text(g)).toContain("Add another Claude account");
  });

  it("shows a CLI found on this computer but not added with Found on this computer and Connect, and leaves out the ones not there", () => {
    const html = render();
    const g = text(group(html, "Codex"));
    expect(g).toContain("Codex Found on this computer Connect");
    expect(g).not.toContain("Connected");
    expect(g).not.toContain("Add another");
    expect(group(render({ found: [] }), "Codex")).toBe("");
  });

  it("shows a row per account: its name, default on the first, its command and what runs on it", () => {
    const html = render();
    expect(text(row(html, "Claude Code"))).toBe("Claude Code default claude The Chief · Backend Agent, QA Agent");
    const two = row(html, "Claude 2");
    expect(text(two)).toBe("Claude 2 claude2 Docs Agent Edit Remove");
    expect(two).toContain('<span class="mono faint cl-cmd" title="claude2">claude2</span>');
  });

  it("shows an account from before with its environment lines and program, read only", () => {
    const r = text(row(render(), "Claude Code (2nd account)"));
    expect(r).toContain("CLAUDE_CONFIG_DIR=~/.claude-2 /usr/bin/claude");
    expect(r).toContain("Its lines from before stay as they are.");
    expect(r).toContain("Remove");
    expect(r).not.toContain("Edit");
  });

  it("shows what the shell said for an account whose command didn't start", () => {
    const r = row(render(), "Claude Work");
    expect(r).toContain('<span class="warn">`claude-work` didn&#x27;t start: bash: line 1: claude-work: command not found</span>');
  });

  it("says what runs on a CLI in one quiet line", () => {
    expect(runsOnLine({ chief: true, agents: [] })).toBe("The Chief");
    expect(runsOnLine({ chief: false, agents: ["Backend Agent"] })).toBe("Backend Agent");
    expect(runsOnLine({ chief: true, agents: ["Backend Agent", "QA Agent", "Docs Agent"] })).toBe("The Chief · 3 agents");
    expect(runsOnLine({ chief: false, agents: [] })).toBe("");
    expect(runsOnLine({})).toBe("");
  });
});

describe("Add a Claude account (frame 06)", () => {
  const fresh: Account = { id: "", kind: "claude_code", name: "", command: "" };

  it("asks a name and the command you type, with the card's hint, Cancel and Add account", () => {
    const html = render({ account: fresh });
    const form = html.slice(html.indexOf('aria-label="Add a Claude account"'));
    expect(text(form)).toContain("Add a Claude account Name Command you type");
    expect(form).toContain('placeholder="Claude Work"');
    expect(form).toContain('placeholder="claude-work"');
    expect(text(form)).toContain("What you type in a terminal to start Claude Code on that account: an alias, a function or a script. "
      + "Hersir runs it through your own shell and tries it once before saving.");
    expect(text(form)).toContain("Cancel Add account");
    expect(commandHint("claude_code")).toBe("What you type in a terminal to start Claude Code on that account: an alias, a function or a script. "
      + "Hersir runs it through your own shell and tries it once before saving.");
    // nothing to add yet
    expect(tree({ account: fresh }).button("Add account")[0].disabled).toBe(true);
    expect(tree({ account: { ...fresh, name: "Claude Work" } }).button("Add account")[0].disabled).toBe(true);
  });

  it("opens from Add another Claude account", () => {
    const { button, got } = tree({});
    button("Add another Claude account")[0].onClick();
    expect(got[ACCOUNT]).toEqual([fresh]);
  });

  it("saves the new account as the command you type, and every account from before as it was", async () => {
    calls.length = 0;
    answers.saveClis = () => list;
    const { button } = tree({ account: { ...fresh, name: " Claude Work 2 ", command: " claude-work2 " } });
    expect(button("Add account")[0].disabled).toBe(false);
    button("Add account")[0].onClick();
    await flush();
    expect(saved()).toEqual([[
      { id: "c2", name: "Claude 2", kind: "claude_code", command: "claude2", env: [], args: "", shell: true },
      { id: "c3", name: "Claude Code (2nd account)", kind: "claude_code", command: "claude", env: ["CLAUDE_CONFIG_DIR=~/.claude-2"], args: "", shell: false },
      { id: "c4", name: "Claude Work", kind: "claude_code", command: "claude-work", env: [], args: "", shell: true },
      { id: "", name: "Claude Work 2", kind: "claude_code", command: "claude-work2", env: [], args: "", shell: true },
    ]]);
  });

  it("keeps the form open with what the shell said when the command didn't start", async () => {
    calls.length = 0;
    const said = "Claude Work 2: `claude-work2` didn't start, so it isn't saved. bash: line 1: claude-work2: command not found";
    answers.saveClis = () => Promise.reject(said);
    const account = { ...fresh, name: "Claude Work 2", command: "claude-work2" };
    const { button, got } = tree({ account });
    button("Add account")[0].onClick();
    await flush();
    expect(saved()).toHaveLength(1);
    expect(got[ERR]).toEqual([said]);
    expect(got[ACCOUNT]).toEqual([]); // the form stays open
    const html = render({ account, err: said });
    expect(html).toContain('aria-label="Add a Claude account"');
    expect(text(html.slice(html.indexOf('role="alert"')))).toContain(said);
  });

  it("edits an account that is the command you type under its own id", async () => {
    const { button, got } = tree({});
    button("Edit")[0].onClick();
    expect(got[ACCOUNT]).toEqual([{ id: "c2", kind: "claude_code", name: "Claude 2", command: "claude2" }]);
    calls.length = 0;
    answers.saveClis = () => list;
    const t = tree({ account: { id: "c2", kind: "claude_code", name: "Claude 2", command: "claude2b" } });
    expect(text(render({ account: { id: "c2", kind: "claude_code", name: "Claude 2", command: "claude2b" } }))).toContain("Edit Claude 2");
    t.button("Save account")[0].onClick();
    await flush();
    const sent = saved()[0];
    expect(sent.find((c) => c.id === "c2")).toEqual({ id: "c2", name: "Claude 2", kind: "claude_code", command: "claude2b", env: [], args: "", shell: true });
    expect(sent.find((c) => c.id === "c3")?.env).toEqual(["CLAUDE_CONFIG_DIR=~/.claude-2"]);
    expect(sent).toHaveLength(3);
  });

  it("connects a CLI found on this computer as it was found", async () => {
    calls.length = 0;
    answers.saveClis = () => list;
    tree({}).button("Connect")[0].onClick();
    await flush();
    expect(saved()[0].at(-1)).toEqual(codexFound);
  });
});

// HT-99: a CLI an older Hersir saved as Gemini comes from list_clis as Other (crates/gizai-core/src/clis.rs, `as_read`), with
// its id, name, program, environment line and shell kept, and the arguments that run it as plain text. Settings shows it
// among the Other CLIs, with no group or word of its own, and saving it keeps it the command you type.
describe("A CLI saved as Gemini (HT-99)", () => {
  const AS_TEXT = "-p {prompt} --output-format text -m {model}";
  const asOther: CliStatus = { id: "g1", name: "Gemini", kind: "other", command: "gemini", env: ["GOOGLE_CLOUD_PROJECT=p"], args: AS_TEXT,
    shell: true, path: null, problem: null, version: null, chief: false, agents: ["Backend Agent"], can: CAN_NOTHING, login: "unknown", loginHint: null };
  const openCode: CliStatus = { id: "o1", name: "OpenCode", kind: "other", command: "opencode", env: [], args: "run {prompt}", path: "/usr/bin/opencode",
    problem: null, version: null, chief: false, agents: [], can: CAN_NOTHING, login: "unknown", loginHint: null };
  const withIt = [builtIn, asOther, openCode];
  const form: OtherForm = { id: "g1", name: "Gemini", command: "gemini", env: "GOOGLE_CLOUD_PROJECT=p", args: AS_TEXT };

  it("is listed among the Other CLIs with its program, its arguments and what runs on it", () => {
    const html = render({ list: withIt, found: [] });
    expect([...html.matchAll(/<section class="cli-group" aria-label="([^"]+)"/g)].map((m) => m[1])).toEqual(["Claude Code", "Other CLIs"]);
    expect(text(row(group(html, "Other CLIs"), "Gemini"))).toBe(`Gemini GOOGLE_CLOUD_PROJECT=p gemini ${AS_TEXT} Backend Agent Edit Remove`);
    expect(text(html)).not.toMatch(/Gemini (CLI|account)|no longer|removed|moved/i);
  });

  it("opens in the Other CLI form with its lines and arguments", () => {
    const { button, got } = tree({ list: withIt, found: [] });
    button("Edit")[0].onClick();
    expect(got[OTHER]).toEqual([form]);
    expect(text(render({ list: withIt, found: [], other: form }))).toContain("Cancel Save CLI");
  });

  it("is saved as an Other that is still the command you type, and the other entries as they were", async () => {
    calls.length = 0;
    answers.saveClis = () => withIt;
    tree({ list: withIt, found: [], other: { ...form, name: " Gemini (old) " } }).button("Save CLI")[0].onClick();
    await flush();
    expect(saved()).toEqual([[
      { id: "g1", name: "Gemini (old)", kind: "other", command: "gemini", env: ["GOOGLE_CLOUD_PROJECT=p"], args: AS_TEXT, shell: true },
      { id: "o1", name: "OpenCode", kind: "other", command: "opencode", env: [], args: "run {prompt}", shell: false },
    ]]);
  });

  it("leaves an Other that is a program a program when it is saved, and adds a new one as a program", async () => {
    calls.length = 0;
    answers.saveClis = () => withIt;
    tree({ list: withIt, found: [], other: { id: "o1", name: "OpenCode", command: "opencode", env: "", args: "run -m {model} {prompt}" } })
      .button("Save CLI")[0].onClick();
    tree({ list: withIt, found: [], other: { id: "", name: "Aider", command: "aider", env: "", args: "--message {prompt}" } })
      .button("Add CLI")[0].onClick();
    await flush();
    const [edited, added] = saved();
    expect(edited.find((c) => c.id === "o1")).toEqual({ id: "o1", name: "OpenCode", kind: "other", command: "opencode", env: [], args: "run -m {model} {prompt}" });
    expect(edited.find((c) => c.id === "g1")?.shell).toBe(true);
    expect(added.at(-1)).toEqual({ id: "", name: "Aider", kind: "other", command: "aider", env: [], args: "--message {prompt}" });
  });
});

// HT-103: OpenCode is a CLI of its own: a group with its line on what it allows, and on a row you aren't signed in to, what to
// type. The line is the backend's (`kinds::opencode::SETTINGS_LINE`) word for word.
describe("OpenCode (HT-103)", () => {
  const LINE = "OpenCode allows everything unless your OpenCode permissions say ask or deny.";
  const oc = (login: CliStatus["login"], problem: string | null = null): CliStatus => ({ id: "oc1", name: "OpenCode", kind: "opencode",
    command: "/usr/bin/opencode", env: [], args: "", path: "/usr/bin/opencode", problem, version: null, chief: false, agents: ["Backend Agent"],
    can: CAN_NOTHING, login, loginHint: "opencode auth login" });
  const ocFound: Cli = { id: "", name: "OpenCode", kind: "opencode", command: "/usr/bin/opencode", env: [], args: "" };

  it("has a group of its own, after Codex, with its line on what it allows", () => {
    const html = render({ list: [builtIn, oc("yes")], found: [codexFound] });
    expect([...html.matchAll(/<section class="cli-group" aria-label="([^"]+)"/g)].map((m) => m[1])).toEqual(["Claude Code", "Codex", "OpenCode"]);
    const g = group(html, "OpenCode");
    expect(g).toContain(`<span class="hint cl-line">${LINE}</span>`);
    expect(text(g)).toContain("Connected");
    expect(text(group(html, "Claude Code"))).not.toContain(LINE);
    expect(text(group(html, "Codex"))).not.toContain(LINE);
  });

  it("shows its line and Connect when it is found on this computer but not added", () => {
    const g = text(group(render({ list: [builtIn], found: [ocFound] }), "OpenCode"));
    expect(g).toContain("OpenCode Found on this computer Connect");
    expect(g).toContain(LINE);
  });

  it("says on a row you aren't signed in to what to type, and nothing when you are or it is unknown", () => {
    const r = row(render({ list: [builtIn, oc("no")], found: [] }), "OpenCode");
    expect(r).toContain('<span class="warn">Not signed in. Type <span class="mono">opencode auth login</span> in a terminal, then open this page again.</span>');
    for (const login of ["yes", "unknown"] as const) {
      expect(text(row(render({ list: [builtIn, oc(login)], found: [] }), "OpenCode"))).not.toContain("Not signed in");
    }
    // a CLI that isn't found says that, not the sign-in line
    const gone = text(row(render({ list: [builtIn, oc("no", "/usr/bin/opencode not found")], found: [] }), "OpenCode"));
    expect(gone).toContain("/usr/bin/opencode not found");
    expect(gone).not.toContain("Not signed in");
  });

  it("is the backend's line, about 80 characters", async () => {
    const { OPENCODE_ALLOWS } = await import("../lib/clis");
    expect(OPENCODE_ALLOWS).toBe(LINE);
    expect(opencodeRs).toContain(`pub const SETTINGS_LINE: &str = "${LINE}";`);
    expect(LINE.length).toBeLessThanOrEqual(85);
  });
});

// HT-104 QA: a Grok Build account has a switch, one line, that loads your Claude Code setup in Hersir's runs; it is off unless
// saved on, and each change saves the list at once with the switch on that account only.
describe("Settings → Coding CLIs: Grok Build (HT-104)", () => {
  const grok: CliStatus = { id: "g1", name: "Grok Build", kind: "grok", command: "grok", env: [], args: "", shell: true, path: null,
    problem: null, version: "1.0.112", chief: false, agents: [], can: CAN_NOTHING, login: "unknown", loginHint: "grok login" };
  const SWITCH = "Load your Claude Code skills, MCP servers and hooks in Hersir's runs";

  it("shows Grok Build in a group of its own with the switch on its account, off unless saved on", async () => {
    const { GROK_CLAUDE_SETUP } = await import("../lib/clis");
    expect(GROK_CLAUDE_SETUP).toBe(SWITCH);
    expect(SWITCH.length).toBeLessThanOrEqual(80);
    const html = render({ list: [...list, grok], found: [] });
    const g = group(html, "Grok Build");
    expect(g).not.toBe("");
    const r = row(html, "Grok Build");
    expect(text(r)).toContain(SWITCH);
    expect(r).toMatch(/<input type="checkbox"(?![^>]*checked)[^>]*>/);
    expect(row(render({ list: [...list, { ...grok, claudeSetup: true }], found: [] }), "Grok Build")).toMatch(/<input type="checkbox"[^>]*checked/);
    // no switch on another kind's account
    expect(text(row(html, "Claude 2"))).not.toContain(SWITCH);
  });

  it("switching it saves the list at once, with claudeSetup on the Grok Build account only", async () => {
    calls.length = 0;
    answers.saveClis = () => [...list, { ...grok, claudeSetup: true }];
    const { t } = tree({ list: [...list, grok], found: [] });
    const boxes = findAll(t, (p) => p.type === "checkbox" && typeof p.onChange === "function") as { onChange: (e: unknown) => void }[];
    expect(boxes.length).toBe(1);
    boxes[0].onChange({ target: { checked: true } });
    await flush();
    const sent = saved().pop()!;
    expect(sent.find((c) => c.id === "g1")?.claudeSetup).toBe(true);
    expect(sent.filter((c) => c.id !== "g1").every((c) => c.claudeSetup === undefined)).toBe(true);
    // off again: left out
    calls.length = 0;
    const on = tree({ list: [...list, { ...grok, claudeSetup: true }], found: [] });
    (findAll(on.t, (p) => p.type === "checkbox")[0] as { onChange: (e: unknown) => void }).onChange({ target: { checked: false } });
    await flush();
    expect(saved().pop()!.find((c) => c.id === "g1")?.claudeSetup).toBe(false);
  });
});

// HT-104 QA, after merging HT-103: OpenCode and Grok Build each have their own group, OpenCode's before Grok Build's; the
// switch for your Claude Code setup is on the Grok Build account only, and OpenCode's line only in its own group.
describe("Settings → Coding CLIs: OpenCode and Grok Build side by side (HT-103, HT-104)", () => {
  const SWITCH = "Load your Claude Code skills, MCP servers and hooks in Hersir's runs";
  const LINE = "OpenCode allows everything unless your OpenCode permissions say ask or deny.";
  const oc: CliStatus = { id: "oc1", name: "OpenCode", kind: "opencode", command: "/usr/bin/opencode", env: [], args: "",
    path: "/usr/bin/opencode", problem: null, version: null, chief: false, agents: [], can: CAN_NOTHING, login: "yes",
    loginHint: "opencode auth login" };
  const grok: CliStatus = { id: "g1", name: "Grok Build", kind: "grok", command: "/usr/bin/grok", env: [], args: "", path: "/usr/bin/grok",
    problem: null, version: "1.0.112", chief: false, agents: [], can: CAN_NOTHING, login: "unknown", loginHint: "grok login" };

  it("lists Claude Code, OpenCode and Grok Build in that order, each with only its own line or switch", () => {
    const html = render({ list: [builtIn, grok, oc], found: [] });
    expect([...html.matchAll(/<section class="cli-group" aria-label="([^"]+)"/g)].map((m) => m[1])).toEqual(["Claude Code", "OpenCode", "Grok Build"]);
    expect(text(group(html, "OpenCode"))).toContain(LINE);
    expect(text(group(html, "OpenCode"))).not.toContain(SWITCH);
    expect(text(group(html, "Grok Build"))).toContain(SWITCH);
    expect(text(group(html, "Grok Build"))).not.toContain(LINE);
    expect([...html.matchAll(/<input type="checkbox"/g)].length).toBe(1);
  });
});

// HT-107 QA: Antigravity (`agy`) found on this computer has a group of its own, last of the groups, with Found on this
// computer and Connect, which saves it as it was found; added, its row says what `agy login --status` said when it couldn't
// tell whether you are signed in (the row's problem), or that you aren't, with `agy login`.
describe("Settings → Coding CLIs: Antigravity (HT-107)", () => {
  const agyFound: Cli = { id: "", name: "Antigravity", kind: "antigravity", command: "/home/u/.local/bin/agy", env: [], args: "" };
  const agy = (login: CliStatus["login"], problem: string | null = null): CliStatus => ({ id: "a1", name: "Antigravity", kind: "antigravity",
    command: "/home/u/.local/bin/agy", env: [], args: "", path: "~/.local/bin/agy", problem, version: "1.5.32", chief: false, agents: [],
    can: CAN_NOTHING, login, loginHint: "agy login" });
  const SAID = "`agy login --status` said: Error: failed to retrieve token: secret keyring is locked";

  it("found on this computer: a group of its own, after Codex, with Found on this computer and Connect", () => {
    const html = render({ list: [builtIn], found: [codexFound, agyFound] });
    expect([...html.matchAll(/<section class="cli-group" aria-label="([^"]+)"/g)].map((m) => m[1])).toEqual(["Claude Code", "Codex", "Antigravity"]);
    expect(text(group(html, "Antigravity"))).toContain("Antigravity Found on this computer Connect");
  });

  it("Connect saves it as it was found", async () => {
    calls.length = 0;
    answers.saveClis = () => list;
    tree({ list: [builtIn], found: [agyFound] }).button("Connect")[0].onClick();
    await flush();
    expect(saved()[0].at(-1)).toEqual(agyFound);
  });

  it("added: Connected with its version; without a keyring its row says what agy said, not the sign-in line", () => {
    const ok = render({ list: [builtIn, agy("yes")], found: [] });
    expect(text(group(ok, "Antigravity"))).toContain("Antigravity 1.5.32 Connected");
    const k = row(render({ list: [builtIn, agy("unknown", SAID)], found: [] }), "Antigravity");
    expect(k).toContain('<span class="warn">`agy login --status` said: Error: failed to retrieve token: secret keyring is locked</span>');
    expect(text(k)).not.toContain("Not signed in");
    const no = row(render({ list: [builtIn, agy("no")], found: [] }), "Antigravity");
    expect(no).toContain('<span class="warn">Not signed in. Type <span class="mono">agy login</span> in a terminal, then open this page again.</span>');
  });
});
