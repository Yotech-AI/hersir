// The first start's onboarding (OnboardingPage), step by step. React itself renders it (react-dom/client, so its state,
// effects and events are the real ones) into a small stand-in DOM, and the api is a fake over a small world that records
// each call: the CLIs installed, a projects folder's repositories, the clients and projects there are, Claude Code's MCP
// servers, and Hersir Cloud.
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import type { Cli, CliStatus, FoundRepo, McpCandidate, McpScan, ProjectInput, ProjectScan } from "../types";

// ---- a stand-in DOM, as much of it as React DOM and the onboarding use ----
const HTML = "http://www.w3.org/1999/xhtml";
type Listener = { f: (e: unknown) => void; capture: boolean };
class FakeNode {
  childNodes: FakeNode[] = [];
  parentNode: FakeNode | null = null;
  attrs = new Map<string, string>();
  listeners = new Map<string, Listener[]>();
  style: Record<string, unknown> = { setProperty(k: string, v: string) { (this as Record<string, unknown>)[k] = v; }, removeProperty() {} };
  nodeValue: string | null = null;
  // what React DOM sets as properties on fields: their value, tick and type (a field is a text field until React says)
  value = "";
  checked = false;
  type = "";
  selectionStart = 0;
  selectionEnd = 0;
  innerHTML = "";
  constructor(public nodeType: number, public nodeName: string, public ownerDocument: FakeNode | null, public namespaceURI = HTML) {}
  get tagName() { return this.nodeName; }
  get firstChild(): FakeNode | null { return this.childNodes[0] ?? null; }
  get lastChild(): FakeNode | null { return this.childNodes[this.childNodes.length - 1] ?? null; }
  get nextSibling(): FakeNode | null { const p = this.parentNode; return p ? p.childNodes[p.childNodes.indexOf(this) + 1] ?? null : null; }
  get textContent(): string { return this.nodeType === 3 ? this.nodeValue ?? "" : this.childNodes.map((c) => c.textContent).join(""); }
  set textContent(t: string) {
    for (const c of this.childNodes) c.parentNode = null;
    this.childNodes = [];
    if (t) this.appendChild(doc.createTextNode(t));
  }
  get options() { return this.all().filter((n) => n.nodeName === "OPTION"); }
  appendChild(c: FakeNode) { return this.insertBefore(c, null); }
  insertBefore(c: FakeNode, ref: FakeNode | null) {
    c.parentNode?.removeChild(c);
    const i = ref ? this.childNodes.indexOf(ref) : -1;
    if (i < 0) this.childNodes.push(c); else this.childNodes.splice(i, 0, c);
    c.parentNode = this;
    return c;
  }
  removeChild(c: FakeNode) {
    this.childNodes.splice(this.childNodes.indexOf(c), 1);
    c.parentNode = null;
    // as in a browser: the focus leaves with the element that had it
    if (c.contains(focused())) Object.assign(doc, { activeElement: body });
    return c;
  }
  setAttribute(k: string, v: unknown) { this.attrs.set(k, String(v)); }
  setAttributeNS(_ns: string, k: string, v: unknown) { this.attrs.set(k, String(v)); }
  removeAttribute(k: string) { this.attrs.delete(k); }
  removeAttributeNS(_ns: string, k: string) { this.attrs.delete(k); }
  getAttribute(k: string) { return this.attrs.get(k) ?? null; }
  hasAttribute(k: string) { return this.attrs.has(k); }
  addEventListener(type: string, f: (e: unknown) => void, opt?: boolean | { capture?: boolean }) {
    const capture = typeof opt === "boolean" ? opt : !!opt?.capture;
    this.listeners.set(type, [...(this.listeners.get(type) ?? []), { f, capture }]);
  }
  removeEventListener(type: string, f: (e: unknown) => void) { this.listeners.set(type, (this.listeners.get(type) ?? []).filter((l) => l.f !== f)); }
  contains(n: FakeNode | null) { for (let x = n; x; x = x.parentNode) if (x === this) return true; return false; }
  /** Selectors of tag names, `.class` and `[attr=value]`, comma-separated. */
  matches(sel: string) {
    return this.nodeType === 1 && sel.split(",").map((s) => s.trim()).some((s) => {
      const attr = /^\[([\w-]+)=["']?([^"'\]]*)["']?\]$/.exec(s);
      if (attr) return this.getAttribute(attr[1]) === attr[2];
      if (s.startsWith(".")) return (this.getAttribute("class") ?? "").split(" ").includes(s.slice(1));
      return this.nodeName.toLowerCase() === s.toLowerCase();
    });
  }
  closest(sel: string): FakeNode | null { for (let x: FakeNode | null = this; x; x = x.parentNode) if (x.matches(sel)) return x; return null; }
  querySelectorAll(sel: string) { return this.all().slice(1).filter((n) => n.matches(sel)); }
  querySelector(sel: string) { return this.querySelectorAll(sel)[0] ?? null; }
  scrollIntoView() {}
  focus() { Object.assign(doc, { activeElement: this }); }
  blur() { if (focused() === this) Object.assign(doc, { activeElement: body }); }
  getBoundingClientRect() { return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0 }; }
  /** This node and every node under it, in document order. */
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { const n = new FakeNode(1, tag.toUpperCase(), this); if (n.nodeName === "INPUT") n.type = "text"; return n; }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);
const focused = () => (doc as unknown as { activeElement: FakeNode }).activeElement;
/** Who listens to the window itself (its focus), by event. */
const atWindow = new Map<string, (() => void)[]>();
const win = { document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1,
  addEventListener(type: string, f: () => void) { atWindow.set(type, [...(atWindow.get(type) ?? []), f]); },
  removeEventListener(type: string, f: () => void) { atWindow.set(type, (atWindow.get(type) ?? []).filter((x) => x !== f)); } };
// oninput: React DOM listens for input events only where the document has them
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win, oninput: null });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** An event at `target`, through the listeners on the way as a browser calls them (capture down, then bubble up). */
function fire(target: FakeNode, type: string, extra: Record<string, unknown> = {}) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  let stopped = false;
  const e = { type, target, bubbles: true, button: 0, defaultPrevented: false, timeStamp: 0, ...extra,
    preventDefault() { e.defaultPrevented = true; }, stopPropagation() { stopped = true; } };
  for (const n of [...path].reverse()) for (const l of n.listeners.get(type) ?? []) if (l.capture && !stopped) l.f(e);
  for (const n of path) for (const l of n.listeners.get(type) ?? []) if (!l.capture && !stopped) l.f(e);
  return e;
}

// ---- the fakes ----
const h = vi.hoisted(() => ({
  calls: [] as [string, unknown[]][],
  /** What the fake api answers, by function name; one without an answer never settles. */
  api: {} as Record<string, (...a: unknown[]) => unknown>,
  /** The folder the dialog of Change gives. */
  dialog: null as string | null,
  opened: [] as string[],
  /** Who listens to cloud-changed and restore-changed. */
  heard: { cloud: [] as ((s: unknown) => void)[], restore: [] as ((s: unknown) => void)[] },
  /** Who listens to rows-changed. */
  rows: [] as ((table: string) => void)[],
}));
vi.mock("../api", () => Object.fromEntries(["appInfo", "listUsers", "getTeam", "findClis", "listClis", "saveClis", "githubStatus", "listProjects",
  "projectsFolderGuess", "scanProjectsFolder", "checkAgentFolders", "teamTemplates", "previewTeamTemplate", "importTeamTemplate", "scanClaudeCodeMcp",
  "listMcpServers", "importMcpServers", "listClients", "saveClient", "saveProject", "finishOnboarding", "skipOnboarding",
  // whether it still waits, asked again after a write that a terminal's Start or Skip makes (GA-444)
  "onboardingPending", "onRowsChanged",
  // Restore from Hersir Cloud on the first step (GA-360), then GA-218's restore
  "cloudStatus", "onCloudChanged", "cloudSignIn", "cloudCancelSignIn", "cloudEnterRecovery", "cloudListBackups", "cloudStartRestore",
  "restoreStatus", "onRestoreChanged", "cancelRestore", "restartToRestore"].map((name) => [name, (...a: unknown[]) => {
  h.calls.push([name, a]);
  const f = h.api[name];
  return f ? Promise.resolve().then(() => f(...a)) : new Promise(() => {});
}])));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: () => Promise.resolve(h.dialog) }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (url: string) => { h.opened.push(url); return Promise.resolve(); } }));
// Restart now (UpdateNotice's RestartButton) asks first while agents work; none do on the first start
vi.mock("../lib/useLiveRuns", () => ({ useLiveRuns: () => [] }));
vi.mock("../components/chat/useChat", () => ({ useChatLive: () => [] }));

const { createRoot } = await import("react-dom/client");
const { createElement } = await import("react");
const { OnboardingPage } = await import("./OnboardingPage");
const { WELCOME } = await import("../lib/onboarding");

// ---- the world the fake api answers from ----
const DAY = 86_400_000;
const CODE = "/home/jefsev/code";
const WORK = "/home/jefsev/work";
const claudeCode = (found: boolean): CliStatus => ({ id: "claude_code", name: "Claude Code", kind: "claude_code", command: "claude", env: [], args: "",
  path: found ? "/home/jefsev/.local/bin/claude" : null, problem: found ? null : "claude isn't on your login shell's PATH" });
const CODEX: Cli = { id: "", name: "Codex", kind: "codex", command: "/home/jefsev/.npm-global/bin/codex", env: [], args: "" };
const repo = (folder: string, name: string, owner: string | null, daysAgo: number): FoundRepo => ({
  path: `${folder}/${name}`, name, remoteUrl: owner ? `https://github.com/${owner}/${name}` : null, branch: "main", stack: ["Laravel"],
  lastActivityAt: Date.now() - daysAgo * DAY, project: null,
});
const server = (key: string, name: string, extra: Partial<McpCandidate> = {}): McpCandidate => ({ key, name, account: "Claude Code", scope: "user",
  folder: null, transport: "http", command: "", args: [], url: `https://mcp.${name}.com/mcp`, envNames: [], headerNames: [], already: false, clash: null, ...extra });
const SERVERS: McpScan = { servers: [server("user:figma", "figma"), server("user:linear", "linear", { clash: "linear" })], problems: [] };
const TEMPLATES = [
  { key: "software", name: "Software team", description: "The five agents a new install gets." },
  { key: "agency", name: "Agency", description: "Client work, with a design step." },
];

let world: {
  claude: boolean; listed: CliStatus[]; guess: string | null; folders: Record<string, ProjectScan>; clients: { id: string; name: string }[];
  projects: { id: string; key: string; repoPath: string | null }[]; servers: string[]; chat: string | null;
  /** Why the agent form refuses each folder; a folder that is not here is fine. */
  refused: Record<string, string>;
  /** The project whose first save fails. */
  failsOnce: string | null;
  /** Whether the first start's setup still waits: not once a terminal finished or skipped it. */
  waits: boolean;
};
beforeEach(() => {
  world = { claude: true, listed: [], guess: CODE, clients: [], projects: [], servers: ["linear"], chat: "thread-1", failsOnce: null, refused: {}, waits: true, folders: {
    [CODE]: { folder: CODE, problems: [], repos: [repo(CODE, "api", "groene-fiets", 5), repo(CODE, "old-site", "groene-fiets", 400),
      repo(CODE, "sandbox", null, 9), repo(CODE, "webshop", "groene-fiets", 2)] },
    [WORK]: { folder: WORK, problems: [], repos: [repo(WORK, "portal", "kade-logistics", 1)] },
  } };
  h.calls = [];
  h.dialog = null;
  h.opened = [];
  h.heard = { cloud: [], restore: [] };
  h.rows = [];
  h.api = {
    onboardingPending: () => world.waits,
    onRowsChanged: (cb) => {
      h.rows.push(cb as (table: string) => void);
      return () => { h.rows = h.rows.filter((f) => f !== cb); };
    },
    appInfo: () => ({ version: "0.0.0", data_dir: "/data", you_id: "you", selftest: false }),
    listUsers: () => [{ id: "p0", name: "Someone else", handle: "else", openTasks: 0 }, { id: "you", name: "Jefsev", handle: "jefsev", openTasks: 0 }],
    getTeam: () => ({ id: "t1", name: "My team", states: [], labels: [], members: [] }),
    findClis: () => (world.listed.some((c) => c.name === "Codex") ? [] : [CODEX]),
    listClis: () => [claudeCode(world.claude), ...world.listed],
    saveClis: (clis) => {
      world.listed = (clis as Cli[]).map((c) => ({ ...c, id: c.id || `cli-${c.name.toLowerCase()}`, path: c.command, problem: null }));
      return [claudeCode(world.claude), ...world.listed];
    },
    githubStatus: () => ({ account: "jefsev" }),
    listProjects: () => world.projects.map((p) => ({ ...p })),
    projectsFolderGuess: () => world.guess,
    scanProjectsFolder: (folder) => structuredClone(world.folders[String(folder)] ?? { folder, repos: [], problems: [`There is no folder at ${folder}.`] }),
    checkAgentFolders: (folders) => (folders as { path: string }[]).map((f) => ({ path: f.path, error: world.refused[f.path] ?? null, warning: null })),
    teamTemplates: () => TEMPLATES,
    previewTeamTemplate: (source) => {
      const t = TEMPLATES.find((x) => x.key === (source as { builtin: string }).builtin)!;
      return { teamName: t.name, columns: [{ name: "To do", kind: "ready", auto: true, next: null, agents: ["Builder"] }], agents: [], labelsAdded: [], notes: [] };
    },
    importTeamTemplate: () => "team-2",
    scanClaudeCodeMcp: () => SERVERS,
    listMcpServers: () => world.servers.map((name) => ({ id: name, name })),
    importMcpServers: (picks) => {
      const names = (picks as { name: string }[]).map((p) => p.name);
      world.servers.push(...names);
      return names.map((name) => ({ id: name, name }));
    },
    listClients: () => world.clients.map((c) => ({ ...c })),
    saveClient: (_id, input) => {
      world.clients.push({ id: `client-${world.clients.length + 1}`, name: (input as { name: string }).name });
      return `client-${world.clients.length}`;
    },
    saveProject: (_id, input) => {
      const p = input as ProjectInput;
      if (world.failsOnce === p.name) {
        world.failsOnce = null;
        return Promise.reject("the disk is full");
      }
      world.projects.push({ id: `project-${world.projects.length + 1}`, key: p.key, repoPath: p.repoPath ?? null });
      return `project-${world.projects.length}`;
    },
    finishOnboarding: () => world.chat,
    skipOnboarding: () => undefined,
  };
});

// ---- helpers ----
const tick = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });
async function until(done: () => boolean) {
  const end = Date.now() + 1500;
  await tick();
  while (!done() && Date.now() < end) await tick();
}
let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
let done: Mock<(to: unknown, note?: string) => void>;
afterEach(async () => {
  if (root) await act(async () => { root!.unmount(); });
  root = null;
  container?.parentNode?.removeChild(container);
  Object.assign(doc, { activeElement: body });
});

const squash = (s: string) => s.replace(/\s+/g, " ").trim();
const text = (n: FakeNode = container) => squash(n.textContent);
const heading = () => text(container.all().find((n) => n.nodeName === "H1")!);
const byId = (id: string) => container.all().find((n) => n.attrs.get("id") === id) ?? null;
const byLabel = (label: string) => container.all().find((n) => n.attrs.get("aria-label") === label) ?? null;
const byClass = (c: string, at: FakeNode = container) => at.all().filter((n) => n.nodeType === 1 && (n.attrs.get("class") ?? "").split(" ").includes(c));
const button = (name: string) => container.all().find((n) => n.nodeName === "BUTTON" && text(n) === name) ?? null;
const off = (n: FakeNode | null) => !!n?.hasAttribute("disabled");
const calls = (name: string) => h.calls.filter(([n]) => n === name).map(([, a]) => a);
const alert = () => { const a = container.all().find((n) => n.attrs.get("role") === "alert"); return a ? text(a) : null; };
const on = (title: string) => () => heading() === title;
/** The radio of the choice whose row starts with `name`. */
const option = (name: string) => container.all().find((n) => n.nodeName === "LABEL" && text(n).startsWith(name))!.all().find((n) => n.nodeName === "INPUT")!;
const ticked = () => container.all().filter((n) => n.nodeName === "INPUT" && n.checked).map((n) => n.attrs.get("aria-label"));
const summary = () => Object.fromEntries(container.all().filter((n) => n.nodeName === "DT").map((dt) => [text(dt), text(dt.nextSibling!)]));
const start = () => button("Start with the Chief");
const finished = () => done.mock.calls.length > 0;
const sent = () => calls("finishOnboarding")[0][0] as Record<string, unknown>;
const saved = () => calls("saveProject").map(([, input]) => input as ProjectInput);

const click = async (n: FakeNode | null, then: () => boolean = () => true) => {
  expect(n, "the thing to click").not.toBeNull();
  await act(async () => { fire(n!, "click"); });
  await until(then);
};
const type = async (field: FakeNode | null, value: string) => {
  expect(field, "the field").not.toBeNull();
  await act(async () => { field!.value = value; fire(field!, "input"); });
  await tick();
};
const setBox = async (box: FakeNode | null, checked: boolean) => {
  expect(box, "the box").not.toBeNull();
  await act(async () => { box!.checked = checked; fire(box!, "click"); });
  await tick();
};

async function mount() {
  done = vi.fn();
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  await act(async () => { root!.render(createElement(OnboardingPage, { onDone: done })); });
  await until(() => byId("onb-you")?.value === "Jefsev");
}
/** The first start opened, with everything it looks up at the start there. */
async function open() {
  await mount();
  await until(() => !text().includes("Looking…") && calls("listMcpServers").length > 0 && calls("previewTeamTemplate").length === TEMPLATES.length);
}
const toProjects = () => click(button("Continue"), () => on("Your projects")() && (!world.guess || text().includes("repositor")));
async function toTeam() { await toProjects(); await click(button("Continue"), on("Choose a team")); }
async function toAccess() { await toTeam(); await click(button("Continue"), on("Agent access")); }
async function toReady() { await toAccess(); await click(button("Continue"), on("Ready to start")); }

describe("the steps", () => {
  it("Welcome shows your name and what was found, and Continue adds the CLIs found", async () => {
    await open();
    expect(heading()).toBe("Welcome to Hersir");
    expect(text()).toContain("Claude Code");
    expect(text()).toContain("Codex");
    expect(text()).toContain("GitHubjefsev");
    await toProjects();
    expect(calls("saveClis")).toEqual([[[CODEX]]]);
  });

  it("Continue waits until the CLIs are looked up, so the ones found are added", async () => {
    let found: (clis: Cli[]) => void = () => {};
    h.api.findClis = () => new Promise<Cli[]>((resolve) => { found = resolve; });
    await mount();
    expect(text()).toContain("Looking…");
    expect(off(button("Continue"))).toBe(true);
    await act(async () => { found([CODEX]); });
    await until(() => !off(button("Continue")));
    await toProjects();
    expect(calls("saveClis")).toEqual([[[CODEX]]]);
  });

  it("when the CLIs can't be looked up, it says so and you can still go on", async () => {
    h.api.findClis = () => Promise.reject("the login shell didn't answer");
    await mount();
    await until(() => alert() !== null);
    expect(alert()).toBe("the login shell didn't answer");
    await click(button("Continue"), on("Your projects"));
    expect(calls("saveClis")).toEqual([]);
  });

  it("without Claude Code it says how to install it, and Look again finds it once it is there", async () => {
    world.claude = false;
    await open();
    expect(text()).toContain("Claude Code isn't installed yet. The Chief's chat needs it.");
    const link = container.all().find((n) => n.nodeName === "A" && text(n) === "How to install Claude Code")!;
    await click(link, () => h.opened.length > 0);
    expect(h.opened).toEqual(["https://docs.claude.com/en/docs/claude-code"]);
    world.claude = true;
    await click(button("Look again"), () => !text().includes("isn't installed yet"));
    expect(calls("findClis")).toHaveLength(2);
    expect(button("Look again")).toBeNull();
  });

  it("without a name the step stays", async () => {
    await open();
    await type(byId("onb-you"), "  ");
    await click(button("Continue"), () => alert() !== null);
    expect(alert()).toBe("Type your name to continue.");
    expect(heading()).toBe("Welcome to Hersir");
    expect(calls("saveClis")).toEqual([]);
  });

  it("Your projects shows the guessed folder's repositories per client, the active ones ticked", async () => {
    await open();
    await toProjects();
    expect(calls("scanProjectsFolder")).toEqual([[CODE]]);
    expect(byLabel("Projects folder")!.value).toBe(CODE);
    expect(text()).toContain("4 repositories3 projects for 1 client");
    expect(byLabel("Client name for Groene Fiets")!.value).toBe("Groene Fiets");
    expect(text()).toContain("Your own work");
    expect(ticked()).toEqual(["webshop", "api", "sandbox"]);
  });

  it("a folder that was typed but not looked in is looked in first, and the step stays", async () => {
    await open();
    await toProjects();
    await type(byLabel("Projects folder"), ` ${WORK} `);
    await click(button("Continue"), () => text().includes("portal"));
    expect(heading()).toBe("Your projects");
    expect(calls("scanProjectsFolder")).toEqual([[CODE], [WORK]]);
    expect(ticked()).toEqual(["portal"]);
    await click(button("Continue"), on("Choose a team"));
  });

  it("a folder that isn't there says so, and you can go on without projects", async () => {
    await open();
    await toProjects();
    await type(byLabel("Projects folder"), "/nowhere");
    await click(button("Continue"), () => text().includes("There is no folder"));
    expect(heading()).toBe("Your projects");
    expect(text()).toContain("0 repositoriesThere is no folder at /nowhere.");
    await click(button("Continue"), on("Choose a team"));
  });

  it("Look again keeps your ticks and ticks a repository that is new", async () => {
    await open();
    await toProjects();
    await setBox(byLabel("api"), false);
    await setBox(byLabel("old-site"), true);
    world.folders[CODE].repos.push(repo(CODE, "new-app", null, 0));
    await click(byLabel("Look again"), () => text().includes("new-app"));
    expect(ticked().sort()).toEqual(["new-app", "old-site", "sandbox", "webshop"]);
  });

  it("the answer of an older look that comes late is dropped", async () => {
    world.guess = null;
    const answer: Record<string, (scan: ProjectScan) => void> = {};
    h.api.scanProjectsFolder = (folder) => new Promise((resolve) => { answer[String(folder)] = resolve; });
    await open();
    await toProjects();
    await type(byLabel("Projects folder"), CODE);
    await click(byLabel("Look again"), () => CODE in answer);
    h.dialog = WORK;
    await click(button("Change"), () => WORK in answer);
    await act(async () => { answer[WORK](world.folders[WORK]); });
    await until(() => text().includes("portal"));
    await act(async () => { answer[CODE](world.folders[CODE]); });
    await tick();
    expect(text()).toContain("portal");
    expect(text()).not.toContain("webshop");
    expect(off(byLabel("Look again"))).toBe(false);
  });

  it("Choose a team lists the templates, the new install's own picked", async () => {
    await open();
    await toTeam();
    expect(option("Software team").checked).toBe(true);
    expect(option("Agency").checked).toBe(false);
    expect(text()).toContain("Software teamRecommended");
  });

  it("an MCP server whose name is taken stops Continue until it has another", async () => {
    await open();
    await toAccess();
    await setBox(byLabel("Use linear"), true);
    await click(button("Continue"));
    expect(heading()).toBe("Agent access");
    expect((doc as unknown as { activeElement: FakeNode }).activeElement).toBe(byLabel("New name for linear"));
    await type(byLabel("New name for linear"), "linear-2");
    await click(button("Continue"), on("Ready to start"));
    expect(summary().Tools).toBe("linear-2");
  });
});

describe("Start", () => {
  it("makes the clients and projects, and opens the Chief's chat with the message the last step showed", async () => {
    await open();
    await toReady();
    expect(summary()).toEqual({ Name: "Jefsev", Projects: "3 projects, 1 client", Team: "Software team", Access: "Careful", Tools: "None" });
    expect(text()).toContain("Message to the Chief");
    await click(start(), finished);
    expect(calls("saveClient")).toEqual([[null, { name: "Groene Fiets" }]]);
    expect(saved().map((p) => [p.name, p.key, p.clientId, p.repoPath, p.repoUrl, p.defaultBranch, p.teamId])).toEqual([
      ["webshop", "WEBS", "client-1", `${CODE}/webshop`, "https://github.com/groene-fiets/webshop", "main", null],
      ["api", "API", "client-1", `${CODE}/api`, "https://github.com/groene-fiets/api", "main", null],
      ["sandbox", "SAND", null, `${CODE}/sandbox`, null, "main", null],
    ]);
    expect(calls("importTeamTemplate")).toEqual([]);
    expect(calls("importMcpServers")).toEqual([]);
    const message = String(sent().firstMessage);
    expect(sent()).toEqual({ youName: "Jefsev", teamName: "Software team", agentsCli: "claude_code", chiefFolder: null, autoMode: false, firstMessage: message });
    expect(message).toContain(`these projects from ${CODE}:\n- webshop (WEBS), for Groene Fiets\n- api (API), for Groene Fiets\n- sandbox (SAND)\n`);
    expect(done).toHaveBeenCalledWith({ page: "chat", id: "thread-1" }, undefined);
  });

  it("uses a client there is already, and the name you gave one", async () => {
    world.clients = [{ id: "client-9", name: "de groene fiets" }];
    await open();
    await toProjects();
    await type(byLabel("Client name for Groene Fiets"), "De Groene Fiets");
    await click(button("Continue"), on("Choose a team"));
    await click(button("Continue"), on("Agent access"));
    await click(button("Continue"), on("Ready to start"));
    await click(start(), finished);
    expect(calls("saveClient")).toEqual([]);
    expect(saved().map((p) => p.clientId)).toEqual(["client-9", "client-9", null]);
  });

  it("pressed again after it failed halfway, makes nothing twice", async () => {
    await open();
    await toTeam();
    await setBox(option("Agency"), true);
    await click(button("Continue"), on("Agent access"));
    await setBox(byLabel("Use figma"), true);
    await click(button("Continue"), on("Ready to start"));
    expect(summary().Team).toBe("Agency");
    world.failsOnce = "sandbox";
    await click(start(), () => alert() !== null);
    expect(alert()).toBe("sandbox couldn't be added: the disk is full");
    expect(done).not.toHaveBeenCalled();
    expect(off(start())).toBe(false);

    await click(start(), finished);
    expect(calls("importTeamTemplate")).toEqual([[{ builtin: "agency" }, "Agency"]]);
    expect(calls("saveClient")).toHaveLength(1);
    expect(saved().map((p) => p.name)).toEqual(["webshop", "api", "sandbox", "sandbox"]);
    expect(saved().every((p) => p.teamId === "team-2")).toBe(true);
    expect(world.projects.map((p) => p.key)).toEqual(["WEBS", "API", "SAND"]);
    expect(calls("importMcpServers")).toEqual([[[{ key: "user:figma", name: "figma" }]]]);
    expect(sent().teamName).toBe("My team");
    expect(String(sent().firstMessage)).toContain("- webshop (WEBS), for Groene Fiets\n- api (API), for Groene Fiets\n- sandbox (SAND)\n");
  });

  it("pressed again after the last part failed, imports no server twice and still names every project", async () => {
    let fails = true;
    h.api.finishOnboarding = () => (fails ? Promise.reject("the database is locked") : world.chat);
    await open();
    await toAccess();
    await setBox(byLabel("Use figma"), true);
    await click(button("Continue"), on("Ready to start"));
    await click(start(), () => alert() !== null);
    expect(alert()).toBe("the database is locked");
    expect(world.projects).toHaveLength(3);
    expect(summary().Projects).toBe("3 projects, 1 client");

    fails = false;
    await click(start(), finished);
    expect(saved()).toHaveLength(3);
    expect(calls("saveClient")).toHaveLength(1);
    expect(calls("importMcpServers")).toHaveLength(1);
    expect(String(sent().firstMessage)).toContain("- webshop (WEBS), for Groene Fiets\n- api (API), for Groene Fiets\n- sandbox (SAND)\n");
  });

  it("after a Start that failed, a project made by then keeps its key to itself", async () => {
    world.folders[CODE].repos = [repo(CODE, "webshop", "groene-fiets", 1), repo(CODE, "website", "groene-fiets", 2)];
    world.failsOnce = "website";
    await open();
    await toReady();
    await click(start(), () => alert() !== null);
    expect(world.projects.map((p) => p.key)).toEqual(["WEBS"]);
    // back to the projects, where the one that was made is unticked
    await click(byLabel("Edit projects"), on("Your projects"));
    await setBox(byLabel("webshop"), false);
    await click(button("Continue"), on("Choose a team"));
    await click(button("Continue"), on("Agent access"));
    await click(button("Continue"), on("Ready to start"));
    expect(summary().Projects).toBe("2 projects, 1 client");
    await click(start(), finished);
    expect(world.projects.map((p) => p.key)).toEqual(["WEBS", "WEBS2"]);
    expect(String(sent().firstMessage)).toContain("- webshop (WEBS), for Groene Fiets\n- website (WEBS2), for Groene Fiets\n");
  });

  it("without projects the chat opens with the welcome", async () => {
    world.guess = null;
    await open();
    await toReady();
    expect(summary().Projects).toBe("None yet");
    expect(text()).toContain(squash(WELCOME));
    await click(start(), finished);
    expect(saved()).toEqual([]);
    expect(sent().firstMessage).toBeNull();
  });

  it("Balanced lets the Chief read the projects folder, and the message says so", async () => {
    await open();
    await toAccess();
    expect(option("Careful").checked).toBe(true);
    expect(text()).toContain(`The Chief may also read everything in ${CODE}.`);
    await setBox(option("Balanced"), true);
    await click(button("Continue"), on("Ready to start"));
    expect(summary().Access).toBe("Balanced");
    expect(text()).toContain(`You may read everything else in ${CODE} too.`);
    await click(start(), finished);
    expect([sent().chiefFolder, sent().autoMode]).toEqual([CODE, false]);
    expect(sent().firstMessage).toContain(`You may read everything else in ${CODE} too.`);
  });

  it("Full speed asks for auto mode too", async () => {
    await open();
    await toAccess();
    await setBox(option("Full speed"), true);
    await click(button("Continue"), on("Ready to start"));
    expect(summary().Access).toBe("Full speed");
    await click(start(), finished);
    expect([sent().chiefFolder, sent().autoMode]).toEqual([CODE, true]);
  });

  it("a folder no agent may have can't be the Chief's, and Full speed goes without it", async () => {
    world.refused[CODE] = "it holds keys or logins (~/.ssh)";
    await open();
    await toAccess();
    expect(off(option("Balanced"))).toBe(true);
    expect(text()).toContain(`The Chief can't read ${CODE}: it holds keys or logins (~/.ssh).`);
    await setBox(option("Full speed"), true);
    await click(button("Continue"), on("Ready to start"));
    await click(start(), finished);
    expect([sent().chiefFolder, sent().autoMode]).toEqual([null, true]);
    expect(sent().firstMessage).not.toContain("You may read");
  });

  it("Balanced needs a projects folder, and picking another one asks about that one", async () => {
    world.guess = null;
    await open();
    await toAccess();
    expect(off(option("Balanced"))).toBe(true);
    expect(text()).toContain("Needs a projects folder: pick one on the Projects step.");
    expect(calls("checkAgentFolders")).toEqual([]);
    await click(byLabel("Back to Projects"), on("Your projects"));
    await type(byLabel("Projects folder"), WORK);
    await click(button("Continue"), () => text().includes("1 repository"));
    expect(calls("checkAgentFolders")).toEqual([[[{ path: WORK, access: "read" }]]]);
    await click(button("Continue"), on("Choose a team"));
    await click(button("Continue"), on("Agent access"));
    expect(off(option("Balanced"))).toBe(false);
    expect(text()).toContain(`The Chief may also read everything in ${WORK}.`);
  });

  it("without Claude Code it adds the projects and opens the board with why there is no chat", async () => {
    world.claude = false;
    world.chat = null;
    await open();
    expect(text()).toContain("Claude Code isn't installed yet. The Chief's chat needs it.");
    await toAccess();
    expect(off(option("Full speed"))).toBe(true);
    expect(text()).toContain("Needs Claude Code, which isn't installed.");
    await click(button("Continue"), on("Ready to start"));
    expect(text()).not.toContain("Message to the Chief");
    await click(button("Add my projects"), finished);
    expect(saved()).toHaveLength(3);
    expect(done.mock.calls[0][0]).toEqual({ page: "board" });
    expect(done.mock.calls[0][1]).toContain("Claude Code");
  });
});

describe("Skip setup", () => {
  it("skips, and saves nothing else", async () => {
    await open();
    await click(button("Skip setup"), finished);
    expect(calls("skipOnboarding")).toHaveLength(1);
    expect(done).toHaveBeenCalledWith(null);
    for (const name of ["saveClis", "saveClient", "saveProject", "importMcpServers", "importTeamTemplate", "finishOnboarding"]) expect(calls(name), name).toEqual([]);
  });

  it("an error from it shows, and the step stays", async () => {
    h.api.skipOnboarding = () => Promise.reject("the database is locked");
    await open();
    await click(button("Skip setup"), () => alert() !== null);
    expect(alert()).toBe("the database is locked");
    expect(done).not.toHaveBeenCalled();
  });
});

// ---- the same setup in a terminal (GA-444) ----
// hersir-tui asks the same questions, and it starts Hersir with a hidden window that shows this setup meanwhile. Its Start
// writes actors and teams, its skip writes settings: the window then asks whether the setup still waits, and leaves it.
describe("finished or skipped in a terminal (GA-444)", () => {
  const wrote = async (table: string) => { await act(async () => { for (const f of h.rows) f(table); }); await tick(); };
  const comesForward = async () => { await act(async () => { for (const f of atWindow.get("focus") ?? []) f(); }); await tick(); };

  for (const table of ["actors", "teams", "settings"]) {
    it(`leaves the setup as Skip does after a write to ${table}, once, and saves nothing`, async () => {
      await open();
      await toTeam();
      world.waits = false;
      await wrote(table);
      await until(finished);
      await wrote("actors");
      await wrote("teams");
      await comesForward();
      expect(done.mock.calls).toEqual([[null]]);
      for (const name of ["saveClient", "saveProject", "importMcpServers", "importTeamTemplate", "finishOnboarding", "skipOnboarding"]) expect(calls(name), name).toEqual([]);
    });
  }

  it("a window that comes forward asks again too, also when no write was heard", async () => {
    await open();
    world.waits = false;
    await comesForward();
    await until(finished);
    expect(done.mock.calls).toEqual([[null]]);
  });

  it("stays, with what you typed, while the setup still waits, and asks only after writes that can end it", async () => {
    await open();
    await type(byId("onb-you"), "Ada");
    await wrote("settings");
    await wrote("actors");
    expect(calls("onboardingPending")).toHaveLength(2);
    for (const table of ["tasks", "projects", "clients", "chat_threads"]) await wrote(table);
    expect(calls("onboardingPending")).toHaveLength(2);
    expect(done).not.toHaveBeenCalled();
    expect(byId("onb-you")?.value).toBe("Ada");
  });

  it("stays when whether it waits can't be asked", async () => {
    h.api.onboardingPending = () => Promise.reject("the database is locked");
    await open();
    await wrote("actors");
    expect(done).not.toHaveBeenCalled();
    expect(heading()).toBe("Welcome to Hersir");
  });

  it("finishing in the window itself still opens the Chief's chat, though its own writes are heard first", async () => {
    let answer: (chat: string) => void = () => {};
    h.api.finishOnboarding = () => { world.waits = false; return new Promise((r) => { answer = r as (chat: string) => void; }); };
    await open();
    await toReady();
    await click(start(), () => calls("finishOnboarding").length === 1);
    await wrote("actors");
    await wrote("teams");
    await comesForward();
    expect(done).not.toHaveBeenCalled();
    await act(async () => { answer("thread-1"); });
    await until(finished);
    expect(done.mock.calls).toEqual([[{ page: "chat", id: "thread-1" }, undefined]]);
  });

  it("skipping in the window itself leaves once", async () => {
    h.api.skipOnboarding = () => { world.waits = false; for (const f of h.rows) f("settings"); };
    await open();
    await click(button("Skip setup"), finished);
    await wrote("settings");
    expect(done.mock.calls).toEqual([[null]]);
  });

  it("Start after a terminal finished it leaves the setup, without a chat of its own", async () => {
    await open();
    await toReady();
    world.waits = false;
    h.api.finishOnboarding = () => Promise.reject("Nothing to set up");
    await click(start(), finished);
    expect(done.mock.calls).toEqual([[null]]);
  });

  it("after a Start that failed, the setup stays and still leaves when a terminal finishes it", async () => {
    world.failsOnce = "sandbox";
    await open();
    await toReady();
    await click(start(), () => alert() !== null);
    await tick();
    expect(done).not.toHaveBeenCalled();
    world.waits = false;
    await wrote("teams");
    await until(finished);
    expect(done.mock.calls).toEqual([[null]]);
  });

  it("no longer listens once it is gone", async () => {
    await open();
    expect(h.rows).toHaveLength(1);
    await act(async () => { root!.unmount(); });
    root = null;
    await tick();
    expect(h.rows).toEqual([]);
    expect(atWindow.get("focus") ?? []).toEqual([]);
  });
});

// ---- Restore from Hersir Cloud on the first step (GA-360, design/hersir-cloud.md) ----
// A strip under the first step's actions opens the three steps in place of the step: Sign in (cloud_sign_in), Your
// recovery code (cloud_enter_recovery on a computer whose key is "needed"), Pick a backup (cloud_list_backups, newest
// first with the computer that made each); Restore asks, cloud_start_restore downloads it, then GA-218's restore (its
// steps from restore-changed) and Restart now (restart_to_restore). The fake Hersir Cloud answers as GA-359's contract says.
const RECOVERY = "HC-7K2Q-M4VB-9TXD-2HWN-PL6R-Q8YC";
const WRONG_CODE = "That recovery code doesn't open this account's backups.";
type Cloud = { signedIn: boolean; email: string | null; signingIn: boolean; plan: unknown; key: "missing" | "here" | "needed"; recoveryMadeAt: number | null;
  backup: { on: boolean; every: "daily" | "manual"; onQuit: boolean; running: { step: string; done: number; total: number } | null; last: null; next: null; lastError: null } };
let cloud: Cloud;
const MB = 1024 ** 2;
const cloudBackup = (name: string, hoursAgo: number, device: string, reason: string) => ({
  name, madeAt: Date.now() - hoursAgo * 3_600_000, device: { id: device.toLowerCase(), name: device, this: false }, reason, bytes: 38 * MB, restorable: true, problem: null });
const CLOUD_LIST = [
  cloudBackup("hc-manual-old", 70, "work-laptop", "manual"),
  cloudBackup("hc-daily-new", 1, "PC", "daily"),
  cloudBackup("hc-quit-mid", 30, "PC", "quit"),
];
const noRestore = { state: "none", folder: null, snapshot: null, step: null, error: null, savedToday: null, result: null };
let signIn: { resolve: () => void; reject: (e: string) => void } | null;
beforeEach(() => {
  cloud = { signedIn: false, email: null, signingIn: false, plan: null, key: "missing", recoveryMadeAt: null,
    backup: { on: false, every: "daily", onQuit: false, running: null, last: null, next: null, lastError: null } };
  signIn = null;
  Object.assign(h.api, {
    cloudStatus: () => structuredClone(cloud),
    onCloudChanged: (cb: (s: unknown) => void) => { h.heard.cloud.push(cb); return () => {}; },
    // waits for the browser until the test says how the sign-in went
    cloudSignIn: () => new Promise((resolve, reject) => {
      cloud.signingIn = true;
      signIn = {
        resolve: () => { Object.assign(cloud, { signedIn: true, signingIn: false, email: "you@example.com", key: "needed" }); resolve(structuredClone(cloud)); },
        reject: (e) => { cloud.signingIn = false; reject(e); },
      };
    }),
    cloudCancelSignIn: () => { signIn?.reject("The sign-in was cancelled."); },
    cloudEnterRecovery: (code: unknown) => {
      if (code !== RECOVERY) throw WRONG_CODE;
      cloud.key = "here";
      return structuredClone(cloud);
    },
    cloudListBackups: () => structuredClone(CLOUD_LIST),
    cloudStartRestore: () => structuredClone(noRestore),
    restoreStatus: () => structuredClone(noRestore),
    onRestoreChanged: (cb: (s: unknown) => void) => { h.heard.restore.push(cb); return () => {}; },
    cancelRestore: () => structuredClone(noRestore),
    restartToRestore: () => undefined,
  });
});
const sendCloud = async () => { await act(async () => { for (const cb of h.heard.cloud) cb(structuredClone(cloud)); }); await tick(); };
const sendRestore = async (s: unknown) => { await act(async () => { for (const cb of h.heard.restore) cb(structuredClone(s)); }); await tick(); };
const cloudSteps = () => byClass("cloud-step").map((li) => `${["on", "done", "later"].find((c) => byClass(c).includes(li))}: ${text(byClass("title", li)[0])}`);
const stepBody = (n: number) => text(byClass("body", byClass("cloud-step")[n - 1])[0]);
const askBox = () => container.all().find((n) => n.attrs.get("role") === "alertdialog") ?? null;
const askButton = (name: string) => askBox()!.all().find((n) => n.nodeName === "BUTTON" && text(n) === name) ?? null;
const enter = async (at: FakeNode, then: () => boolean = () => true) => {
  await act(async () => {
    fire(at, "keydown", { key: "Enter", keyCode: 13, which: 13, repeat: false, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, isComposing: false });
  });
  await until(then);
};

describe("Restore from Hersir Cloud on the first step (GA-360)", () => {
  it("is a strip under the first step's actions only, with the design's line and button, and reads Hersir Cloud only once opened", async () => {
    await open();
    const strip = byClass("onb-cloud");
    expect(strip).toHaveLength(1);
    expect(text(strip[0])).toBe("Moving from another computer? Your data comes back from your backup in Hersir Cloud.Restore from Hersir Cloud");
    expect(strip[0].all().find((n) => n.nodeName === "BUTTON")?.attrs.get("class")).toBe("btn sm");
    expect(calls("cloudStatus")).toEqual([]);
    await toProjects();
    expect(byClass("onb-cloud")).toEqual([]);
    await click(button("Back"), on("Welcome to Hersir"));
    expect(byClass("onb-cloud")).toHaveLength(1);
    expect(calls("cloudStatus")).toEqual([]);
  });

  it("opens the three steps in place of the first step, and Back comes back to it", async () => {
    await open();
    await click(button("Restore from Hersir Cloud"), () => cloudSteps().length === 3);
    expect(heading()).toBe("Restore from Hersir Cloud");
    expect(focused()?.nodeName).toBe("H1");
    expect(text()).toContain("Your data from a backup in Hersir Cloud. It replaces what is on this computer, which Hersir saves first.");
    expect(calls("cloudStatus")).toHaveLength(1);
    // signed out: step 1 on accent, step 2's field off, step 3 later with its hint
    expect(cloudSteps()).toEqual(["on: Sign in", "later: Your recovery code", "later: Pick a backup"]);
    expect(stepBody(1)).toBe("Sign inSign inOpens your browser: your password, then your authenticator's code.");
    expect(off(byId("onb-cloud-code"))).toBe(true);
    expect(byId("onb-cloud-code")?.attrs.get("placeholder")).toBe("HC-____-____-____-____-____-____");
    expect(byClass("onb-cloud")).toEqual([]);
    expect(byClass("onb-actions")[0].childNodes.map((n) => text(n))).toEqual(["Back"]);
    await click(button("Back"), on("Welcome to Hersir"));
    expect(text(byId("onb-step")!)).toBe("Step 1 of 5");
    expect(byClass("cloud-step")).toEqual([]);
    expect(byId("onb-you")?.value).toBe("Jefsev");
  });

  it("goes through sign in, the recovery code and a backup to Restart now", async () => {
    await open();
    await click(button("Restore from Hersir Cloud"), () => cloudSteps().length === 3);
    // 1. Sign in: the browser opens; the step waits with Cancel
    await click(button("Sign in"), () => stepBody(1).includes("Waiting for you to sign in in your browser…"));
    expect(calls("cloudSignIn")).toHaveLength(1);
    expect(button("Cancel")).not.toBeNull();
    await act(async () => { signIn!.resolve(); });
    await until(() => cloudSteps()[0] === "done: Sign in");
    expect(stepBody(1)).toContain("Signed in as you@example.com");
    // 2. Your recovery code: a wrong one shows the refusal as it is and stays on the step
    expect(cloudSteps()).toEqual(["done: Sign in", "on: Your recovery code", "later: Pick a backup"]);
    expect(stepBody(3)).toBe("Pick a backupYour backups show once the code is right.");
    expect(off(byId("onb-cloud-code"))).toBe(false);
    await type(byId("onb-cloud-code"), "HC-0000-0000-0000-0000-0000-0000");
    await click(button("Check"), () => alert() !== null);
    expect(alert()).toBe(WRONG_CODE);
    expect(cloudSteps()[1]).toBe("on: Your recovery code");
    expect(calls("cloudListBackups")).toEqual([]);
    // Enter checks the code, and doesn't go to the onboarding's Continue
    await type(byId("onb-cloud-code"), `  ${RECOVERY} `);
    expect(alert()).toBeNull();
    await enter(byId("onb-cloud-code")!, () => cloudSteps()[1] === "done: Your recovery code");
    expect(calls("cloudEnterRecovery")).toEqual([["HC-0000-0000-0000-0000-0000-0000"], [RECOVERY]]);
    expect(heading()).toBe("Restore from Hersir Cloud");
    expect(stepBody(2)).toContain("Accepted.");
    // 3. Pick a backup: newest first, each with the computer that made it
    await until(() => byClass("backup-list").length === 1);
    expect(cloudSteps()).toEqual(["done: Sign in", "done: Your recovery code", "on: Pick a backup"]);
    const rows = byClass("backup-list")[0].childNodes;
    expect(rows.map((li) => text(byClass("bk-what", li)[0]))).toEqual(["Daily · PC", "On quit · PC", "By hand · work-laptop"]);
    expect(rows.map((li) => text(byClass("bk-size", li)[0]))).toEqual(["38 MB", "38 MB", "38 MB"]);
    expect(stepBody(3)).toContain("Hersir restarts to finish, as a restore from a folder does.");
    // Restore asks first, as for a folder's backup; Cancel leaves it
    const restoreOf = (i: number) => rows[i].all().find((n) => n.nodeName === "BUTTON" && text(n) === "Restore")!;
    await click(restoreOf(0), () => askBox() !== null);
    expect(text(askBox()!)).toContain("Restore this backup?");
    expect(text(askBox()!)).toContain("Daily, today ");
    expect(text(askBox()!)).toContain(", from PC. Hersir first saves today's data as a backup. After a restart, Hersir shows your data as it was then");
    await click(askButton("Cancel"), () => askBox() === null);
    expect(calls("cloudStartRestore")).toEqual([]);
    await click(restoreOf(0), () => askBox() !== null);
    await click(askButton("Restore"), () => askBox() === null);
    expect(calls("cloudStartRestore")).toEqual([["hc-daily-new"]]);
    // the download, then GA-218's restore, then Restart now
    cloud.backup.running = { step: "downloading", done: 640 * MB, total: 1200 * MB };
    await sendCloud();
    expect(text()).toContain("Downloading: 640 of 1,200 MB…");
    expect(button("Cancel restore")).not.toBeNull();
    cloud.backup.running = { step: "checking", done: 0, total: 0 };
    await sendCloud();
    expect(text()).toContain("Checking the backup…");
    cloud.backup.running = null;
    await sendCloud();
    await sendRestore({ ...noRestore, state: "staging", step: "Copying files (3 of 14)" });
    expect(text()).toContain("Copying files (3 of 14)…");
    const snapshot = { name: "hc-daily-new", reason: "daily", madeAt: CLOUD_LIST[1]!.madeAt, deviceId: "pc", deviceName: "PC", thisComputer: false, appVersion: "0.21.0",
      schemaVersion: 41, dbBytes: 1, filesCount: 0, filesBytes: 0, filesMissing: 0, restorable: true, problem: null };
    await sendRestore({ ...noRestore, state: "ready", snapshot, savedToday: "gizai-before-restore-x" });
    expect(text()).toContain("Restore ready: today ");
    expect(button("Cancel restore")).not.toBeNull();
    await click(button("Restart now"), () => calls("restartToRestore").length === 1);
    expect(calls("restartToRestore")).toEqual([[]]);
    expect(done).not.toHaveBeenCalled();
  });

  it("Cancel stops the sign-in without an error, and Sign in shows again", async () => {
    await open();
    await click(button("Restore from Hersir Cloud"), () => cloudSteps().length === 3);
    await click(button("Sign in"), () => button("Cancel") !== null);
    await click(button("Cancel"), () => button("Sign in") !== null);
    expect(calls("cloudCancelSignIn")).toHaveLength(1);
    expect(text()).not.toContain("The sign-in was cancelled.");
    expect(cloudSteps()).toEqual(["on: Sign in", "later: Your recovery code", "later: Pick a backup"]);
  });

  it("shows a sign-in's refusal under step 1 as it is", async () => {
    await open();
    await click(button("Restore from Hersir Cloud"), () => cloudSteps().length === 3);
    await click(button("Sign in"), () => button("Cancel") !== null);
    await act(async () => { signIn!.reject("Hersir Cloud couldn't be reached."); });
    await until(() => stepBody(1).includes("Hersir Cloud couldn't be reached."));
    expect(stepBody(1)).toBe("Sign inSign inOpens your browser: your password, then your authenticator's code.Hersir Cloud couldn't be reached.");
  });
});
