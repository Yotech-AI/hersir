// GA-39: the agent form's Tools section: each MCP server from Settings with a switch (off until switched on), one line on
// its tools and their risk, its sign-in and last-run state, the npm/npx warning, and Codex/Gemini agents shown disabled
// with the reason. Rendered to HTML on the server, so no data loads: the servers and the agent's view are handed to the
// component's state directly (in the order its useState calls come). The switches' handlers are called on the element
// tree, with the hooks replaced, to see what the form gets.
import { describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { AgentMcpView, AgentServer, McpServerView, McpToolView } from "../types";
import coreRs from "../../crates/gizai-core/src/mcp_servers.rs?raw";

// Values for the next useState calls, in order; then each useState starts as written.
const queue: unknown[] = [];
// Direct: the component is called as a function (no React render): useState hands its value and a setter that does nothing.
let direct = false;
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    const v = queue.length ? queue.shift() : typeof init === "function" ? (init as () => unknown)() : init;
    return direct ? [v, () => {}] : R.useState(v);
  }) as typeof R.useState;
  const useEffect = ((f: () => void, deps?: unknown[]) => (direct ? undefined : R.useEffect(f, deps))) as typeof R.useEffect;
  return { ...R, default: { ...R, useState, useEffect }, useState, useEffect };
});

const { AgentToolsField, MCP_NOT_ON } = await import("./AgentTools");
const { AgentDrawer } = await import("./AgentForm");

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&lt;/g, "<")
  .replace(/&gt;/g, ">").replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();

const tool = (name: string, risk: string, summary: string): McpToolView => ({
  name, description: `${name} things`, params: [], hints: { readOnly: risk === "low", destructive: risk === "high", idempotent: false, openWorld: false },
  hintsSent: [], risk, summary, notes: [],
});
const server = (s: Partial<McpServerView> & { id: string; name: string }): McpServerView => ({
  transport: "http", command: "", args: [], envNames: [], url: `https://${s.name}.example.com/mcp`, headerNames: [], clientId: "", signInBy: "", source: "",
  signIn: "", problem: null, missing: [], listed: null, usedBy: [], ...s,
});
const otus = server({ id: "s-otus", name: "otus", signIn: "signed_in", listed: { serverName: "otus", serverVersion: "1.2.0", listedAt: 0, tools: [
  tool("search", "low", "Only reads: it searches your notes."),
  tool("update_note", "medium", "Changes things: it edits a note."),
  tool("delete_note", "high", "May delete or overwrite: it removes a note."),
] } });
const local = server({ id: "s-local", name: "local", transport: "stdio", command: "npx", args: ["-y", "@acme/mcp"], url: "" });
const acme = server({ id: "s-acme", name: "acme", signIn: "needs_sign_in", headerNames: ["X-Api-Key"], missing: ["X-Api-Key"] });
const servers = [otus, local, acme];
const view: AgentMcpView = { disabled: null, warning: null, servers: [
  { serverId: "s-otus", name: "otus", transport: "http", on: true, toolsOff: [], signIn: "signed_in", lastRun: { status: "connected", at: 1_700_000_000_000 },
    tools: [], summary: "", risk: "high" },
  { serverId: "s-local", name: "local", transport: "stdio", on: false, toolsOff: [], signIn: "", lastRun: { status: "failed", at: 1_700_000_000_000 },
    tools: [], summary: "", risk: "unknown" },
] };

type Props = Parameters<typeof AgentToolsField>[0];
/** The field as HTML, with the servers and the agent's view loaded. */
function render(p: Partial<Props>, loaded: { servers?: McpServerView[] | null; view?: AgentMcpView | null; err?: string | null } = {}) {
  queue.push(loaded.servers === undefined ? servers : loaded.servers, loaded.view === undefined ? view : loaded.view, loaded.err ?? null);
  try {
    return renderToStaticMarkup(<AgentToolsField agentId="a1" kind="claude_code" allowedTools={[]} value={[]} onChange={() => {}} {...p} />);
  } finally { queue.length = 0; }
}
/** The HTML of one server's row. */
const row = (html: string, name: string) => {
  const at = html.indexOf(`aria-label="Use ${name}"`);
  const start = html.lastIndexOf("<li", at);
  const next = html.indexOf('<li class="ma-server', at);
  return html.slice(start, next < 0 ? undefined : next);
};

/** Calls function components down the tree, so every element's handlers can be reached. */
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
/** The field's element tree with the servers loaded, and what its onChange got. */
function tree(p: Partial<Props>) {
  const got: AgentServer[][] = [];
  direct = true;
  queue.push(servers, view, null);
  try {
    const t = expand(AgentToolsField({ agentId: "a1", kind: "claude_code", allowedTools: [], value: [], onChange: (v) => got.push(v), ...p }));
    const input = (label: string) => findAll(t, (x) => x["aria-label"] === label)[0] as { onChange: (e: unknown) => void; disabled?: boolean; checked?: boolean };
    return { t, got, input };
  } finally { direct = false; queue.length = 0; }
}

describe("the Tools section in the agent form", () => {
  it("comes between Permissions and Instructions, with the MCP servers field", () => {
    const html = renderToStaticMarkup(<AgentDrawer teamId="t1" onClose={() => {}} />);
    const [perm, tools, instr] = ["<h3>Permissions</h3>", "<h3>Tools</h3>", "<h3>Instructions</h3>"].map((h) => html.indexOf(h));
    expect(perm).toBeGreaterThan(0);
    expect(tools).toBeGreaterThan(perm);
    expect(instr).toBeGreaterThan(tools);
    const section = html.slice(tools, instr);
    expect(section).toContain(">MCP servers<");
    expect(text(section)).toContain("Everything is off until you switch it on.");
  });
});

describe("AgentToolsField", () => {
  it("says it is loading, then that there are no servers yet", () => {
    expect(text(render({}, { servers: null }))).toContain("Loading the MCP servers…");
    expect(text(render({}, { servers: [] }))).toContain("No MCP servers yet: add or import them in Settings → MCP servers.");
  });

  it("lists every server off by default", () => {
    const html = render({ value: [] });
    expect(html).toContain('aria-label="MCP servers"');
    for (const s of servers) {
      expect(row(html, s.name)).toContain(`<b>${s.name}</b>`);
      expect(row(html, s.name)).not.toMatch(/checked/);
      expect(row(html, s.name)).not.toContain("disabled");
    }
    // a server that is off shows no tool switches
    expect(html).not.toContain('aria-label="Use search"');
    expect(text(html)).toContain("Off until you switch them on.");
  });

  it("says in one line per server what its tools allow and how risky they are", () => {
    const html = render({});
    const o = row(html, "otus");
    expect(text(o)).toContain("3 tools: 1 only read, 1 change things, 1 may delete or overwrite. High risk.");
    expect(o).toContain('<span class="badge fail">High risk</span>');
    const l = row(html, "local");
    expect(text(l)).toContain("Its tools aren't listed yet: List tools in Settings → MCP servers shows them.");
    expect(l).toContain('<span class="badge outline">Not listed yet</span>');
  });

  it("shows a server switched on with a switch, a risk and one line per tool, and how many are on", () => {
    const html = render({ value: [{ serverId: "s-otus", on: true, toolsOff: ["delete_note"] }] });
    const o = row(html, "otus");
    expect(o).toMatch(/aria-label="Use otus" checked=""/);
    expect(o).toMatch(/aria-label="Use search" checked=""/);
    expect(o).toMatch(/aria-label="Use update_note" checked=""/);
    expect(o).not.toMatch(/aria-label="Use delete_note" checked/);
    const t = text(o);
    expect(t).toContain("search Low risk Only reads: it searches your notes.");
    expect(t).toContain("update_note Medium risk Changes things: it edits a note.");
    expect(t).toContain("delete_note High risk May delete or overwrite: it removes a note.");
    expect(t).toContain("High risk. 2 of 3 on.");
  });

  it("says a server switched on before its tools are listed gets all of them", () => {
    const html = render({ value: [{ serverId: "s-local", on: true, toolsOff: [] }] });
    expect(text(row(html, "local"))).toContain("List its tools in Settings → MCP servers to switch them one by one; until then, all its tools are on.");
  });

  it("says next to a signed-in server's switch that its tools act as you in that service", () => {
    const html = render({});
    expect(text(row(html, "otus"))).toContain("Signed in Connected in its last run");
    expect(text(row(html, "otus"))).toContain("Signed in: its tools act as you in otus. Switch it on only for an agent you trust with that.");
    expect(row(html, "acme")).not.toContain("act as you");
    expect(row(html, "local")).not.toContain("act as you");
  });

  it("shows the sign-in state: Needs sign-in, and that a run leaves it out until then", () => {
    const html = render({});
    const a = row(html, "acme");
    expect(a).toContain('<span class="badge needs">Needs sign-in</span>');
    expect(text(a)).toContain("Needs sign-in: a run leaves it out until you sign in in Settings → MCP servers.");
    expect(text(a)).toContain("No value saved for X-Api-Key: a run leaves it out until you enter it in Settings → MCP servers.");
    expect(row(html, "local")).not.toContain("sign-in");
  });

  it("shows each server's state in the agent's last run: connected or failed", () => {
    const html = render({});
    expect(row(html, "otus")).toContain('<span class="badge ok" title="At ');
    expect(text(row(html, "otus"))).toContain("Connected in its last run");
    expect(row(html, "local")).toContain('class="badge fail"');
    expect(text(row(html, "local"))).toContain("Failed to connect in its last run");
    // a server that wasn't in the agent's last run (or a new agent) says nothing about it
    expect(text(row(html, "acme"))).not.toContain("last run");
    expect(text(render({ agentId: undefined }, { view: null }))).not.toContain("last run");
  });

  it("warns when a server is on and the agent may run npm or npx", () => {
    const warn = "This agent may run npm or npx, and an MCP server is on: a server's answer could try to make it run code. Take npm and npx out of its commands, or switch the server off.";
    const on: AgentServer[] = [{ serverId: "s-otus", on: true, toolsOff: [] }];
    for (const cmd of ["Bash(npm:*)", "Bash(npx:*)"]) {
      expect(text(render({ allowedTools: ["Bash(git:*)", cmd], value: on })), cmd).toContain(warn);
    }
    expect(text(render({ allowedTools: ["Bash(npm:*)"], value: [] }))).not.toContain(warn);
    expect(text(render({ allowedTools: ["Bash(npm:*)"], value: [{ serverId: "s-otus", on: false, toolsOff: ["search"] }] }))).not.toContain(warn);
    expect(text(render({ allowedTools: ["Bash(git:*)", "Bash(npm run build:*)"], value: on }))).not.toContain(warn);
  });

  for (const kind of ["codex", "gemini"] as const) {
    it(`shows the servers disabled with the reason for an agent on ${kind}`, () => {
      const html = render({ kind, allowedTools: ["Bash(npm:*)"], value: [{ serverId: "s-otus", on: true, toolsOff: [] }] });
      for (const s of servers) {
        expect(row(html, s.name)).toMatch(new RegExp(`aria-label="Use ${s.name}" disabled=""`));
        // the attribute, not the word: Codex's reason says what Gizai "hasn't checked yet"
        expect(row(html, s.name)).not.toContain('checked=""');
      }
      // GA-55: each CLI says why, in the same words as mcp_not_on in crates/gizai-core/src/mcp_servers.rs
      expect(text(html)).toContain(MCP_NOT_ON[kind]);
      expect(MCP_NOT_ON[kind]).toContain(kind === "codex" ? "Codex" : "Gemini");
      expect(MCP_NOT_ON[kind]).toContain("the browser");
      // GA-231 and GA-232: the form and mcp_not_on both say Hersir, word for word
      expect(MCP_NOT_ON[kind]).toContain("Hersir");
      expect(MCP_NOT_ON[kind]).not.toMatch(/Gizai/i);
      expect(coreRs).toContain(MCP_NOT_ON[kind]!.split(": ")[0]!);
      // no tool switches and no npm warning while it can't use them
      expect(html).not.toContain('aria-label="Use search"');
      expect(text(html)).not.toContain("This agent may run npm or npx");
    });
  }
});

describe("the switches", () => {
  it("switch a server on with all its tools, and leave the others as they are", () => {
    const { got, input } = tree({ value: [{ serverId: "s-local", on: false, toolsOff: ["x"] }] });
    input("Use otus").onChange({ target: { checked: true } });
    expect(got).toEqual([[{ serverId: "s-local", on: false, toolsOff: ["x"] }, { serverId: "s-otus", on: true, toolsOff: [] }]]);
  });

  it("switch one tool off, and a server off keeping its tools off", () => {
    const value: AgentServer[] = [{ serverId: "s-otus", on: true, toolsOff: [] }];
    const { got, input } = tree({ value });
    input("Use delete_note").onChange({ target: { checked: false } });
    input("Use otus").onChange({ target: { checked: false } });
    expect(got).toEqual([[{ serverId: "s-otus", on: true, toolsOff: ["delete_note"] }], [{ serverId: "s-otus", on: false, toolsOff: [] }]]);
  });

  it("are disabled for an agent on Codex", () => {
    const { input } = tree({ kind: "codex", value: [{ serverId: "s-otus", on: true, toolsOff: [] }] });
    expect([input("Use otus").disabled, input("Use otus").checked]).toEqual([true, false]);
    expect(input("Use search")).toBeUndefined();
  });
});

// GA-120: a server Claude Code signs in to (Settings → MCP servers → Who signs in). Gizai can't list its tools, so an agent
// that has it on gets all of them; its tools act as you in that service, through Claude Code's own sign-in, and it never
// needs Gizai's sign-in.
describe("a server Claude Code signs in to", () => {
  const figma = server({ id: "s-figma", name: "figma", url: "https://mcp.figma.com/mcp", signInBy: "claude_code", signIn: "claude_code" });
  const NO_LIST = "Claude Code signs in to this server, so Hersir can't list its tools. An agent that has it on gets all of them.";

  it("says Claude Code signs in and that its tools act as you, with no Needs sign-in warning", () => {
    for (const on of [false, true]) {
      const html = render({ value: [{ serverId: "s-figma", on, toolsOff: [] }] }, { servers: [figma, acme] });
      const f = row(html, "figma");
      expect(f).toContain('<span class="badge outline">Claude Code signs in</span>');
      const t = text(f);
      expect(t).toContain("Claude Code signs in: its tools act as you in figma. Switch it on only for an agent you trust with that.");
      expect(t).toContain(NO_LIST);
      expect(t).not.toContain("Needs sign-in");
      expect(t).not.toContain("a run leaves it out");
      expect(t).not.toContain("List its tools in Settings");
      expect(t).not.toContain("Its tools aren't listed yet");
      // the other server still needs Gizai's sign-in
      expect(text(row(html, "acme"))).toContain("Needs sign-in: a run leaves it out until you sign in in Settings → MCP servers.");
    }
  });

  it("can be switched on like any other server", () => {
    const got: AgentServer[][] = [];
    direct = true;
    queue.push([figma], view, null);
    try {
      const t = expand(AgentToolsField({ agentId: "a1", kind: "claude_code", allowedTools: [], value: [], onChange: (v) => got.push(v) }));
      const sw = findAll(t, (x) => x["aria-label"] === "Use figma")[0] as { onChange: (e: unknown) => void; disabled?: boolean };
      expect(sw.disabled).toBe(false);
      sw.onChange({ target: { checked: true } });
    } finally { direct = false; queue.length = 0; }
    expect(got).toEqual([[{ serverId: "s-figma", on: true, toolsOff: [] }]]);
  });
});

// GA-271: After the Chief uses it, per MCP server, only in the form of an agent with Chat on (`lead`, the Chief): two radio
// buttons (Ask for my OK, the default, and Allow) in a named group, and the warning under Allow, read out when it shows.
describe("After the Chief uses it, per server (GA-271)", () => {
  const WARN = (name: string) => `What ${name} returns can steer the Chief: with Allow, what the Chief does after using it runs without your OK.`;
  /** The radio button `value` (ask or allow) of a server's group, as HTML. */
  const radio = (html: string, id: string, value: string) =>
    (html.match(/<input type="radio"[^>]*>/g) ?? []).find((i) => i.includes(`name="trust-${id}"`) && i.includes(`value="${value}"`)) ?? "";

  it("shows each server with Ask for my OK chosen in the Chief's form, and nothing of it in other agents' forms", () => {
    const html = render({ lead: true, value: [{ serverId: "s-otus", on: true, toolsOff: [] }] });
    for (const s of servers) {
      const r = row(html, s.name);
      expect(text(r), s.name).toContain("After the Chief uses it: Ask for my OK Allow");
      expect(r).toContain(`role="radiogroup" aria-label="After the Chief uses ${s.name}"`);
      expect(radio(r, s.id, "ask"), s.name).toContain('checked=""');
      expect(radio(r, s.id, "allow"), s.name).not.toContain("checked");
      expect(text(r)).not.toContain("can steer the Chief");
    }
    for (const html of [render({}), render({ lead: false, value: [{ serverId: "s-otus", on: true, toolsOff: [], trusted: true }] })]) {
      expect(text(html)).not.toContain("After the Chief uses it");
      expect(html).not.toContain('type="radio"');
    }
  });

  it("shows Allow chosen with the warning under it, tied to Allow for a screen reader, and only on that server", () => {
    const html = render({ lead: true, value: [{ serverId: "s-otus", on: true, toolsOff: [], trusted: true }, { serverId: "s-local", on: false, toolsOff: [], trusted: false }] });
    const r = row(html, "otus");
    expect(radio(r, "s-otus", "allow")).toContain('checked=""');
    expect(radio(r, "s-otus", "ask")).not.toContain("checked");
    expect(radio(r, "s-otus", "allow")).toContain('aria-describedby="trust-s-otus-warn"');
    expect(r).toContain(`<div aria-live="polite"><span id="trust-s-otus-warn" class="warn">${WARN("otus")}</span></div>`);
    for (const other of ["local", "acme"]) {
      expect(text(row(html, other))).not.toContain("can steer the Chief");
      expect(radio(row(html, other), other === "local" ? "s-local" : "s-acme", "ask")).toContain('checked=""');
    }
  });

  it("is two native radio buttons per server with one name, so the arrow keys move between them and Tab reaches the group", () => {
    const html = render({ lead: true });
    for (const s of servers) {
      expect(html.match(new RegExp(`name="trust-${s.id}"`, "g")), s.name).toHaveLength(2);
      expect(radio(html, s.id, "ask")).not.toContain("tabindex");
      expect(radio(html, s.id, "allow")).not.toContain("disabled");
    }
    // each choice has its label around it
    expect(row(html, "otus")).toMatch(/<label class="check"><input type="radio" [^>]*value="ask"[^>]*\/> Ask for my OK<\/label>/);
    expect(row(html, "otus")).toMatch(/<label class="check"><input type="radio" [^>]*value="allow"[^>]*\/> Allow<\/label>/);
  });

  it("hands the form Allow or Ask for one server, keeping its other switches, also for a server that is off", () => {
    const value: AgentServer[] = [{ serverId: "s-otus", on: true, toolsOff: ["delete_note"] }];
    const { t, got } = tree({ lead: true, value });
    const pick = (id: string, v: string) => (findAll(t, (x) => x.name === `trust-${id}` && x.value === v)[0] as { onChange: () => void }).onChange();
    pick("s-otus", "allow");
    pick("s-local", "allow");
    pick("s-otus", "ask");
    expect(got).toEqual([
      [{ serverId: "s-otus", on: true, toolsOff: ["delete_note"], trusted: true }],
      [{ serverId: "s-otus", on: true, toolsOff: ["delete_note"] }, { serverId: "s-local", on: false, toolsOff: [], trusted: true }],
      [{ serverId: "s-otus", on: true, toolsOff: ["delete_note"], trusted: false }],
    ]);
  });

  it("is disabled, like the switches, for a Chief on Codex", () => {
    const html = render({ lead: true, kind: "codex" });
    expect(radio(html, "s-otus", "ask")).toContain("disabled");
    expect(radio(html, "s-otus", "allow")).toContain("disabled");
  });

  it("is saved: an off server on Allow is kept, Allow and Ask are a change, and left out reads as Ask", async () => {
    const { cleanSwitches, sameSwitches, trustServer } = await import("../lib/mcp");
    expect(cleanSwitches([{ serverId: "a", on: false, toolsOff: [], trusted: true }, { serverId: "b", on: false, toolsOff: [], trusted: false }]))
      .toEqual([{ serverId: "a", on: false, toolsOff: [], trusted: true }]);
    const ask: AgentServer[] = [{ serverId: "a", on: true, toolsOff: [] }];
    expect(sameSwitches(ask, trustServer(ask, "a", true))).toBe(false);
    expect(sameSwitches(ask, trustServer(ask, "a", false))).toBe(true);
    expect(sameSwitches([], trustServer([], "a", false))).toBe(true);
    expect(sameSwitches([], trustServer([], "a", true))).toBe(false);
  });

  it("is passed by the agent form as Chat on, for the MCP servers and for Web and the browser", async () => {
    const form = (await import("./AgentForm.tsx?raw")).default;
    expect(form).toMatch(/<AgentToolsField [^\n]*lead=\{d\.chat\}/);
    expect(form).toMatch(/<AgentCliToolsFields [^\n]*lead=\{d\.chat\}/);
  });
});

// GA-418 QA: while the Chief's After the Chief uses a tool from outside Hersir is on Auto (`auto`), each server's choice is
// disabled and says "Auto is on", without the warning under Allow, and keeps its value for when Ask comes back.
describe("After the Chief uses it, per server, while Auto is on (GA-418)", () => {
  const radio = (html: string, id: string, value: string) =>
    (html.match(/<input type="radio"[^>]*>/g) ?? []).find((i) => i.includes(`name="trust-${id}"`) && i.includes(`value="${value}"`)) ?? "";
  const value: AgentServer[] = [{ serverId: "s-otus", on: true, toolsOff: [], trusted: true }, { serverId: "s-local", on: true, toolsOff: [] }];

  it("disables every server's choice with Auto is on, keeps Allow and Ask as saved, and shows no warning", () => {
    const html = render({ lead: true, auto: true, value });
    for (const s of servers) {
      const r = row(html, s.name);
      expect(text(r), s.name).toContain("After the Chief uses it: Ask for my OK Allow Auto is on");
      expect(radio(r, s.id, "ask"), s.name).toContain("disabled");
      expect(radio(r, s.id, "allow"), s.name).toContain("disabled");
      expect(radio(r, s.id, "allow"), s.name).not.toContain("aria-describedby");
      expect(text(r), s.name).not.toContain("can steer the Chief");
    }
    expect(radio(row(html, "otus"), "s-otus", "allow")).toContain('checked=""');
    expect(radio(row(html, "local"), "s-local", "ask")).toContain('checked=""');
  });

  it("is as before on Ask: enabled, no Auto is on, and the warning under Allow", () => {
    const html = render({ lead: true, auto: false, value });
    expect(text(html)).not.toContain("Auto is on");
    expect(radio(row(html, "otus"), "s-otus", "allow")).not.toContain("disabled");
    expect(text(row(html, "otus"))).toContain("can steer the Chief");
  });

  it("shows nothing of it in other agents' forms", () => {
    const html = render({ lead: false, auto: true, value });
    expect(text(html)).not.toContain("Auto is on");
    expect(html).not.toContain('type="radio"');
  });
});
