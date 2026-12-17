// HT-90 QA: Memory is the Chief's, so the Memory page works on Chief/ only. It has no Folder picker any more (HT-67 had
// All notes, Shared and each agent there): every route, the old #/memory/shared and #/memory/agent/<id> too, shows every
// note under the Chief's name. The tree shows Chief/, with Chief/Archive/ in it once that has notes; an archived note has no
// Rename (read only), nor has the archive. New note lists Chief/ and its folders, never the archive, whatever note is open,
// and says how full Memory is (memorySize), as Recently changed does.
//
// MemoryPage is called as a function with React's state hooks replaced (as in components/SidebarFold.test.tsx), its data
// handed in (useData), and `go` recorded; the parts it returns are rendered to HTML on the server.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { Member, MemoryNote } from "../types";

const slots: unknown[] = [];
let slot = 0;
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init?: unknown) => {
    const k = slot++;
    if (!(k in slots)) slots[k] = typeof init === "function" ? (init as () => unknown)() : init;
    return [slots[k], (v: unknown) => { slots[k] = typeof v === "function" ? (v as (x: unknown) => unknown)(slots[k]) : v; }];
  }) as unknown as typeof R.useState;
  const useEffect = (() => {}) as typeof R.useEffect;
  const useLayoutEffect = (() => {}) as typeof R.useLayoutEffect;
  const useRef = ((current: unknown) => ({ current })) as typeof R.useRef;
  const useMemo = ((f: () => unknown) => f()) as typeof R.useMemo;
  const hooks = { useState, useEffect, useLayoutEffect, useRef, useMemo };
  return { ...R, default: { ...R, ...hooks }, ...hooks };
});

const state = vi.hoisted(() => ({ data: {} as Record<string, unknown>, go: vi.fn() }));
vi.mock("../api", async (orig) => {
  // Each read the page makes names itself, so the replaced useData hands back its fixture at once.
  const as = (key: string) => () => { const p: Record<string, unknown> = { key }; p.then = () => p; p.catch = () => p; return p; };
  return {
    ...(await orig<object>()), getTeam: as("team"), memoryNotes: as("notes"), listTasks: as("tasks"), memoryRecent: as("recent"),
    memorySize: as("size"),
  };
});
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => { key: string }) => ({ data: state.data[fetch().key] ?? null, error: null, reload: () => {}, setData: () => {} }),
}));
vi.mock("../lib/team", async (orig) => ({ ...(await orig<object>()), useCurrentTeam: () => ["t1", () => {}] }));
vi.mock("../router", async (orig) => ({ ...(await orig<object>()), go: state.go }));

const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, String(v)); },
  removeItem: (k: string) => { store.delete(k); },
});

const { MemoryPage } = await import("./MemoryPage");
const { parseHash } = await import("../router");
type Route = import("../router").Route;

const agent = (actorId: string, name: string, roleKey: string, more: Partial<Member> = {}): Member => ({
  actorId, name, kind: "agent", roleKey, handle: name.toLowerCase().replace(/ /g, "-"), status: "active", isLead: false,
  chatEnabled: false, ...more,
});
const chief = agent("lead", "Chief", "lead", { isLead: true, chatEnabled: true });
const backend = agent("be", "Backend Agent", "backend");
const qa = agent("qa", "QA Agent", "qa");
const you: Member = { ...agent("u1", "Jeffrey", "owner"), kind: "user" };
const note = (id: string, path: string, ownerId = "lead"): MemoryNote =>
  ({ id, path, scope: "agent", ownerId, bodyMd: "", currentVersion: 1, updatedAt: 1, chars: 0 });

/** Notes as they are after the move at start: the Chief's in Chief/, the rest in Chief/Archive/<its old path>. */
const MOVED = [
  note("c1", "Chief/Notes"), note("c2", "Chief/Prefs/Editor"),
  note("a1", "Chief/Archive/Standards/Rust style"), note("a2", "Chief/Archive/Agents/Backend Agent/Notes"), note("a3", "Chief/Archive/Old idea"),
];

function setup(notes: MemoryNote[] = MOVED) {
  state.data = {
    team: { id: "t1", name: "Software", members: [you, chief, backend, qa], states: [], labels: [] },
    notes, recent: [], size: { chars: 1423, limit: 10000 },
  };
}

type Props = Record<string, unknown> & { children?: ReactNode };
type El = ReactElement<Props>;
/** The page as MemoryPage returns it for `route`; `keep` keeps the state set since the last call (a click). */
function page(route: Route, keep = false): El {
  if (!keep) slots.length = 0;
  slot = 0;
  return MemoryPage({ route, youId: "u1" }) as El;
}
/** The elements in `root` whose component is named `name` (the page's own parts are functions in MemoryPage.tsx). */
function find(root: ReactNode, name: string): El[] {
  const found: El[] = [];
  const walk = (n: ReactNode): void => {
    if (!n || typeof n !== "object") return;
    if (Array.isArray(n)) { n.forEach(walk); return; }
    const el = n as El;
    if (typeof el.type === "function" && (el.type as { name?: string }).name === name) { found.push(el); return; }
    walk(el.props?.children);
  };
  walk(root);
  return found;
}
const one = (root: ReactNode, name: string): El => { const f = find(root, name); expect(f, name).toHaveLength(1); return f[0]!; };
/** The top bar (the page's first element), as HTML. */
const topbar = (route: Route) => {
  const bar = [page(route).props.children].flat()[0] as El;
  expect(bar.props.className).toBe("topbar");
  return { el: bar, html: renderToStaticMarkup(bar) };
};
/** The file explorer as HTML, with `open` folders open. */
function tree(route: Route, open: string[] = []): string {
  store.set("gizai.memory.open", JSON.stringify(open));
  const p = page(route);
  return renderToStaticMarkup(one(p, "Files"));
}
/** The tree's folders, in order, by the name each row reads. */
const folders = (html: string) => [...html.matchAll(/role="treeitem" aria-expanded="(?:true|false)" aria-label="([^"]*)"/g)].map((m) => m[1]);
/** The button in `root` whose text has `text`. */
function button(root: ReactNode, text: string): El {
  const found: El[] = [];
  const walk = (n: ReactNode): void => {
    if (!n || typeof n !== "object") return;
    if (Array.isArray(n)) { n.forEach(walk); return; }
    const el = n as El;
    if (el.type === "button" && JSON.stringify([el.props.children].flat().filter((c) => typeof c === "string")).includes(text)) found.push(el);
    walk(el.props?.children);
  };
  walk(root);
  expect(found, text).toHaveLength(1);
  return found[0]!;
}
/** New note, opened from the top bar on `route`, as HTML. */
function newNote(route: Route): string {
  const first = page(route);
  (button([first.props.children].flat()[0] as El, "New note").props.onClick as () => void)();
  const again = page(route, true);
  return renderToStaticMarkup(one(again, "NewNoteDrawer"));
}
/** New note's Folder choices: value and whether selected. */
const choices = (html: string) => {
  const sel = html.match(/<select id="mem-folder"[^>]*>(.*?)<\/select>/s)?.[1] ?? "";
  return [...sel.matchAll(/<option value="([^"]*)"( selected="")?>/g)].map((m) => (m[2] ? `${m[1]} (selected)` : m[1]));
};

beforeEach(() => {
  store.clear(); state.go.mockReset();
  setup();
});

const ROUTES: [string, Route][] = [
  ["#/memory", { page: "memory" }],
  // HT-91: the old addresses open #/memory (router.ts), so the page gets what #/memory gives
  ["#/memory/shared (an old route)", parseHash("#/memory/shared")],
  ["#/memory/agent/be (an old route)", parseHash("#/memory/agent/be")],
  ["#/memory/agent/be/a1 (an old note's route)", parseHash("#/memory/agent/be/a1")],
  ["the graph", { page: "memory", view: "graph" }],
  ["an open note", { page: "memory", id: "c1" }],
];

describe("the Memory page has no Folder picker (HT-90)", () => {
  it.each(ROUTES)("has none on %s: the top bar's actions are Notes | Graph and New note", (_, route) => {
    const { html } = topbar(route);
    expect(html).not.toContain('aria-label="Folder"');
    expect(html).not.toContain("<select");
    expect(html).not.toMatch(/>Shared<|All notes|Backend Agent|QA Agent/);
    expect(html.indexOf('aria-label="Show"')).toBeLessThan(html.indexOf("New note"));
  });
  it("names the page after the Chief on every route, the old ones too, and its crumb opens #/memory", () => {
    for (const route of ["#/memory", "#/memory/shared", "#/memory/agent/be", "#/memory/agent/gone"].map(parseHash)) {
      expect(topbar(route).html, JSON.stringify(route)).toMatch(/<div class="crumbs"><a href="#\/memory">Memory<\/a><span class="sep">\/<\/span><b>Chief<\/b><\/div>/);
    }
  });
  it("opens Notes and Graph at #/memory, whatever the old route was", () => {
    const { el } = topbar(parseHash("#/memory/agent/be/graph"));
    (button(el, "Notes").props.onClick as () => void)();
    (button(el, "Graph").props.onClick as () => void)();
    expect(state.go.mock.calls.map((c) => c[0])).toEqual([{ page: "memory" }, { page: "memory", view: "graph" }]);
  });
});

describe("every route shows every note (HT-90)", () => {
  it.each(ROUTES.filter(([, r]) => r.view !== "graph"))("the tree on %s gets every note", (_, route) => {
    expect((one(page(route), "Files").props.notes as MemoryNote[]).map((n) => n.id)).toEqual(MOVED.map((n) => n.id));
  });
  it("the graph and an open note's panel count every note as the page's", () => {
    const g = one(page({ page: "memory", view: "graph" }), "GlobalGraph");
    expect(MOVED.every((n) => (g.props.inScope as (n: MemoryNote) => boolean)(n))).toBe(true);
    const pane = one(page({ page: "memory", id: "a1" }), "NotePane");
    expect((pane.props.scopeNotes as MemoryNote[]).map((n) => n.id)).toEqual(MOVED.map((n) => n.id));
  });
  it("opens a note at #/memory/<note>, not under the old route", () => {
    const p = page(parseHash("#/memory/agent/be"));
    (one(p, "Files").props.onOpen as (n: MemoryNote) => void)(MOVED[2]!);
    expect(state.go).toHaveBeenCalledWith({ page: "memory", id: "a1" });
  });
});

describe("the tree: Chief/ and its archive (HT-90)", () => {
  it("shows only Chief/ while nothing is open, never the shared folders or Agents", () => {
    const html = tree({ page: "memory" });
    expect(folders(html)).toEqual(["Chief"]);
    for (const old of ["Standards", "Decisions", "Lessons", "Agents", "Clients"]) expect(html).not.toContain(`aria-label="${old}"`);
  });
  it("shows Chief/ also with no note at all", () => {
    setup([]);
    expect(folders(tree({ page: "memory" }))).toEqual(["Chief"]);
  });
  it("has Chief/Archive/ inside Chief/ once that has notes, with the old folders in it", () => {
    expect(folders(tree({ page: "memory" }, ["Chief", "Chief/Archive"]))).toEqual(["Chief", "Archive", "Agents", "Standards", "Prefs"]);
    setup([note("c1", "Chief/Notes")]);
    expect(folders(tree({ page: "memory" }, ["Chief"]))).toEqual(["Chief"]);
  });
  it("gives a note in Chief/ a Rename, an archived note none, and no Rename to Chief/ or the archive", () => {
    const html = tree({ page: "memory" }, ["Chief", "Chief/Archive", "Chief/Prefs"]);
    expect(html).toContain('aria-label="Rename Notes"');
    expect(html).toContain('aria-label="Rename Editor"');
    expect(html).toContain('aria-label="Rename Prefs"');
    expect(html).toContain("Old idea");
    expect(html).not.toContain('aria-label="Rename Old idea"');
    expect(html).not.toContain('aria-label="Rename Archive"');
    expect(html).not.toContain('aria-label="Rename Chief"');
    expect(html).not.toContain('aria-label="Rename Agents"');
  });
  it("shows an empty folder made here only inside Chief/, outside its archive", () => {
    store.set("gizai.memory.folders", JSON.stringify(["Chief/Drafts", "Lessons/Old", "Chief/Archive/New", "Agents/QA Agent/Sub"]));
    const html = tree({ page: "memory" }, ["Chief"]);
    expect(folders(html)).toEqual(["Chief", "Archive", "Drafts", "Prefs"]);
    expect(html).not.toMatch(/aria-label="(Lessons|Old|New|Sub)"/);
  });
});

describe("New note on Chief/ only (HT-90)", () => {
  it("lists Chief/ and its folders, never the archive, Chief/ picked, and says how full Memory is", () => {
    const html = newNote({ page: "memory" });
    expect(choices(html)).toEqual(["Chief (selected)", "Chief/Prefs"]);
    expect(html).toContain("Notes go in Chief/, at most 10,000 characters in all (1,423 of 10,000 characters now); Chief/Archive/ is read only.");
    expect(html).not.toContain("Agents read the shared folders");
  });
  it("starts in the open note's folder when that is in Chief/", () => {
    expect(choices(newNote({ page: "memory", id: "c2" }))).toEqual(["Chief", "Chief/Prefs (selected)"]);
  });
  it("starts in Chief/ from an archived note, as the archive is read only", () => {
    for (const id of ["a1", "a2", "a3"]) expect(choices(newNote({ page: "memory", id })), id).toEqual(["Chief (selected)", "Chief/Prefs"]);
  });
  it("leaves out the size while it is unknown", () => {
    state.data.size = null;
    expect(newNote({ page: "memory" })).toContain("Notes go in Chief/, at most 10,000 characters in all; Chief/Archive/ is read only.");
  });
});

describe("with no note open (HT-90)", () => {
  // HT-91: the bar above the tree says how full Memory is, so Recently changed no longer repeats it
  it("Recently changed says who wrote what, and leaves how full Memory is to the bar", () => {
    const p = page(parseHash("#/memory/shared"));
    const html = renderToStaticMarkup(one(p, "RecentChanges"));
    expect(html).toContain('<p class="faint">Who wrote each note last, and when: review what the Chief adds here.</p>');
    expect(html).not.toContain("Memory holds");
    expect(html).not.toContain("of 10,000 characters");
    expect(renderToStaticMarkup(one(p, "Files"))).toContain("1,423 of 10,000 characters");
  });
  it("with no note at all, says what Memory is now: the Chief's, at most 10,000 characters, notes in Chief/", () => {
    setup([]);
    const html = renderToStaticMarkup(one(page(parseHash("#/memory/agent/be")), "MemoryEmpty"));
    expect(html).toContain("<b>No notes yet</b>");
    expect(html).toContain("Memory is what the Chief keeps for later");
    expect(html).toContain("at most 10,000 characters");
    expect(html).toContain("Notes go in Chief/; Chief/Archive/");
    expect(html).not.toMatch(/Standards, Decisions and Lessons|each agent and the Chief have a folder/);
  });
});

// ---- HT-91 QA: the bar above the tree, New note of type note in Chief/ only, and New note off on an archived note ----

/** The Notes island (Files) on `route`, as HTML. */
const files = (route: Route) => renderToStaticMarkup(one(page(route), "Files"));
/** The button tag in `html` whose aria-label is `label`. */
const tagOf = (html: string, label: string) => html.match(new RegExp(`<button[^>]*aria-label="${label}"[^>]*>`))?.[0] ?? "";

describe("the bar above the tree says how full Memory is (HT-91)", () => {
  it.each(ROUTES.filter(([, r]) => r.view !== "graph"))("reads 1,423 of 10,000 characters on %s, as a meter", (_, route) => {
    const html = files(route);
    expect(html).toContain('<div class="mem-size"');
    expect(html).toContain("<span>1,423 of 10,000 characters</span>");
    expect(html).toContain('role="meter" aria-label="Memory used" aria-valuemin="0" aria-valuemax="10000" aria-valuenow="1423" aria-valuetext="1,423 of 10,000 characters"');
    expect(html).toContain('<span style="width:14.2%"></span>');
  });
  it("sits under the Notes header, above the search box and the tree", () => {
    const html = files({ page: "memory" });
    const at = (s: string) => { const i = html.indexOf(s); expect(i, s).toBeGreaterThanOrEqual(0); return i; };
    expect(at("mem-files-head")).toBeLessThan(at('class="mem-size"'));
    expect(at('class="mem-size"')).toBeLessThan(at('class="mem-search"'));
    expect(at('class="mem-search"')).toBeLessThan(at('role="treeitem"'));
  });
  it("is empty at 0 characters, full and no further past the limit", () => {
    state.data.size = { chars: 0, limit: 10000 };
    let html = files({ page: "memory" });
    expect(html).toContain("<span>0 of 10,000 characters</span>");
    expect(html).toContain('<span style="width:0%"></span>');
    state.data.size = { chars: 12345, limit: 10000 };
    html = files({ page: "memory" });
    expect(html).toContain("<span>12,345 of 10,000 characters</span>");
    expect(html).toContain('aria-valuenow="10000"');
    expect(html).toContain('<span style="width:100%"></span>');
  });
  it("is left out while the size is unknown", () => {
    state.data.size = null;
    expect(files({ page: "memory" })).not.toContain("mem-size");
  });
  it("is not on the graph, which has no tree", () => {
    expect(find(page({ page: "memory", view: "graph" }), "Files")).toHaveLength(0);
  });
  it("fills in the accent colour, on a line-coloured track", async () => {
    // node:fs as the CSS tests load it (lib/sidebarClosedCss.test.ts): the app's tsconfig has no Node types
    const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
    const css: string = fs.readFileSync(new URL("../styles/app.css", import.meta.url), "utf8");
    expect(css).toMatch(/\.mem-size-bar > span \{[^}]*background: var\(--accent\);/);
    expect(css).toMatch(/\.mem-size-bar \{[^}]*background: var\(--line\);/);
    expect(css).not.toMatch(/\.mem-size[^{]*\{[^}]*var\(--(live|needs)\)/);
  });
});

describe("New note makes a note of type note in Chief/ (HT-91)", () => {
  it("has a title and a folder, and no type or template to pick", () => {
    const html = newNote({ page: "memory" });
    expect(html).toContain('id="mem-title"');
    expect(html).toContain('id="mem-folder"');
    expect(html).not.toContain('id="mem-type"');
    expect(html).not.toContain("It starts as");
    expect(html).not.toContain("<pre");
    expect([...html.matchAll(/<label for="([^"]*)"/g)].map((m) => m[1])).toEqual(["mem-title", "mem-folder"]);
  });
  it.each([
    ["Chief/", { title: "Backup plan" }, "Chief/Backup plan"],
    ["a folder in Chief/", { title: "Rust style", folder: "Chief/Prefs" }, "Chief/Prefs/Rust style"],
    ["Chief/ when it was opened from an archived note's folder", { title: "Old idea 2", folder: "Chief/Archive/Standards" }, "Chief/Old idea 2"],
  ])("makes it in %s, starting as a note of type note", async (_, start, path) => {
    const { noteTemplate, today } = await import("../lib/memory");
    const drawer = one((() => { const first = page({ page: "memory" }); (button([first.props.children].flat()[0] as El, "New note").props.onClick as () => void)(); return page({ page: "memory" }, true); })(), "NewNoteDrawer");
    const made: [string, string][] = [];
    slots.length = 0; slot = 0;
    const out = (drawer.type as (p: Props) => El)({ ...drawer.props, start, onCreate: async (p: string, b: string) => { made.push([p, b]); } });
    await (button(out.props.actions as ReactNode, "Make the note").props.onClick as () => Promise<void>)();
    expect(made).toEqual([[path, noteTemplate("note", start.title, today())]]);
    expect(made[0]![1].startsWith("---\ntype: note\n")).toBe(true);
  });
});

describe("New note is off while an archived note is open (HT-91)", () => {
  it.each(["a1", "a2", "a3"])("is off in the top bar and the Notes header on %s, saying why", (id) => {
    const route: Route = { page: "memory", id };
    const top = button(topbar(route).el, "New note");
    expect(top.props.disabled).toBe(true);
    expect(top.props.title).toBe("Chief/Archive/ is read only");
    const head = tagOf(files(route), "New note");
    expect(head).toContain('title="Chief/Archive/ is read only"');
    expect(head).toContain('disabled=""');
  });
  it.each([["#/memory", { page: "memory" }], ["a note in Chief/", { page: "memory", id: "c2" }]] as [string, Route][])("is on on %s", (_, route) => {
    const top = button(topbar(route).el, "New note");
    expect(top.props.disabled).toBe(false);
    const head = tagOf(files(route), "New note");
    expect(head).toContain('title="New note"');
    expect(head).not.toContain("disabled");
  });
  it("keeps New folder on beside an archived note", () => {
    expect(tagOf(files({ page: "memory", id: "a1" }), "New folder")).not.toContain("disabled");
  });
});
