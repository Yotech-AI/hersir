// HT-67 QA: the sidebar has no Memory section any more (its foot's Memory row opens #/memory, every note), so the Memory
// page's top bar picks which notes it shows: Folder, before Notes | Graph, with All notes, Shared, then each agent other
// than the Chief (an agent that shares another's folder, GA-96, reads "Name · Owner's folder"). A pick opens that scope's
// home (#/memory, #/memory/shared, #/memory/agent/<id>), in the graph while the graph shows; a page for an agent that is
// gone keeps an option of its own, selected.
//
// MemoryPage is called as a function with React's state hooks replaced (as in components/SidebarFold.test.tsx), its data
// handed in (useData), and `go` recorded; the top bar it returns is rendered to HTML on the server, and the picker's
// onChange is called on the element it renders. src/router.ts's href is the real one, so a pick is checked as its address.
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
  return { ...(await orig<object>()), getTeam: as("team"), memoryNotes: as("notes"), listTasks: as("tasks"), memoryRecent: as("recent") };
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
const { href } = await import("../router");
type Route = import("../router").Route;

const agent = (actorId: string, name: string, roleKey: string, more: Partial<Member> = {}): Member => ({
  actorId, name, kind: "agent", roleKey, handle: name.toLowerCase().replace(/ /g, "-"), status: "active", isLead: false,
  chatEnabled: false, ...more,
});
const chief = agent("lead", "Chief", "lead", { isLead: true, chatEnabled: true });
const backend = agent("be", "Backend Agent", "backend");
const be2 = agent("be2", "Backend Agent 2", "backend", { sharesMemoryWith: "be" });
const shop = agent("shop", "Shop Agent", "backend", { sharesMemoryWith: "other" });
const qa = agent("qa", "QA Agent", "qa");
const you: Member = { ...agent("u1", "Jeffrey", "owner"), kind: "user" };
const note = (id: string, path: string, scope: "shared" | "agent", ownerId?: string): MemoryNote =>
  ({ id, path, scope, ownerId, bodyMd: "", currentVersion: 1, updatedAt: 1, chars: 0 });

function team(members: Member[], notes: MemoryNote[] = []) {
  state.data = {
    team: { id: "t1", name: "Software", members, states: [], labels: [] },
    notes: [
      note("n1", "Standards/Rust style", "shared"), note("n2", "Agents/Backend Agent/Notes", "agent", "be"),
      note("n3", "Agents/QA Agent/Notes", "agent", "qa"), note("n4", "Agents/Other Team Agent/Notes", "agent", "other"),
      note("n5", "Chief/Notes", "agent", "lead"), ...notes,
    ],
    recent: [],
  };
}

type Props = Record<string, unknown> & { children?: ReactNode };
/** The page's top bar for `route` (its first element), as MemoryPage returns it. */
function topbar(route: Route): ReactElement<Props> {
  slots.length = 0; slot = 0;
  const page = MemoryPage({ route, youId: "u1" }) as ReactElement<Props>;
  const bar = [page.props.children].flat()[0] as ReactElement<Props>;
  expect(bar.props.className).toBe("topbar");
  return bar;
}
/** The Folder picker's element in the top bar (a component of MemoryPage's own). */
function picker(route: Route): ReactElement<Props> {
  const found: ReactElement<Props>[] = [];
  const walk = (n: ReactNode): void => {
    if (!n || typeof n !== "object") return;
    if (Array.isArray(n)) { n.forEach(walk); return; }
    const el = n as ReactElement<Props>;
    if (typeof el.type === "function" && (el.type as { name?: string }).name === "ScopePicker") { found.push(el); return; }
    walk(el.props?.children);
  };
  walk(topbar(route));
  expect(found).toHaveLength(1);
  return found[0]!;
}
/** The picker as HTML. */
const select = (route: Route) => renderToStaticMarkup(picker(route));
/** Its options: value, text and whether selected. */
const options = (route: Route) => [...select(route).matchAll(/<option value="([^"]*)"( selected="")?>([^<]*)<\/option>/g)]
  .map((m) => ({ value: m[1], text: m[3]!.replace(/&#x27;/g, "'"), selected: !!m[2] }));
/** Picks `value` in the picker on `route`; answers the address it goes to. */
function pick(route: Route, value: string): string {
  state.go.mockReset();
  const el = picker(route);
  const rendered = (el.type as (p: Props) => ReactElement<Props>)(el.props);
  (rendered.props.onChange as (e: { target: { value: string } }) => void)({ target: { value } });
  expect(state.go).toHaveBeenCalledTimes(1);
  return href(state.go.mock.calls[0]![0] as Route);
}

beforeEach(() => {
  store.clear(); state.go.mockReset();
  team([you, chief, backend, qa]);
});

describe("the Memory page's Folder (HT-67)", () => {
  it("is a select labelled Folder in the top bar's actions, before Notes | Graph and New note", () => {
    const bar = renderToStaticMarkup(topbar({ page: "memory" }));
    expect(bar).toMatch(/<div class="actions"><select class="chip" aria-label="Folder" title="Which notes this page shows">/);
    expect(bar.indexOf('aria-label="Folder"')).toBeLessThan(bar.indexOf('aria-label="Show"'));
    expect(bar.indexOf('aria-label="Folder"')).toBeLessThan(bar.indexOf("New note"));
    expect(bar.match(/aria-label="Folder"/g)).toHaveLength(1);
  });
  it("lists All notes, Shared, then each agent in the team's order, without the Chief; All notes is selected on #/memory", () => {
    expect(options({ page: "memory" })).toEqual([
      { value: "", text: "All notes", selected: true },
      { value: "shared", text: "Shared", selected: false },
      { value: "be", text: "Backend Agent", selected: false },
      { value: "qa", text: "QA Agent", selected: false },
    ]);
    expect(select({ page: "memory" })).not.toContain("Chief");
  });
  it("lists every agent when the team has no Chief", () => {
    team([you, backend, qa]);
    expect(options({ page: "memory" }).map((o) => o.text)).toEqual(["All notes", "Shared", "Backend Agent", "QA Agent"]);
  });
  it("has only All notes and Shared when the team has no agents", () => {
    team([you]);
    expect(options({ page: "memory" }).map((o) => o.text)).toEqual(["All notes", "Shared"]);
  });
  it("names an agent that shares another's folder with that folder, its owner's name from the notes when on another team (GA-96)", () => {
    team([you, chief, backend, be2, qa, shop]);
    expect(options({ page: "memory" }).map((o) => [o.value, o.text])).toEqual([
      ["", "All notes"], ["shared", "Shared"], ["be", "Backend Agent"], ["be2", "Backend Agent 2 · Backend Agent's folder"],
      ["qa", "QA Agent"], ["shop", "Shop Agent · Other Team Agent's folder"],
    ]);
  });
  it.each<[string, Route, string]>([
    ["Shared", { page: "memory", scope: "shared" }, "shared"],
    ["an agent's folder", { page: "memory", scope: "be" }, "be"],
    ["a note in an agent's folder", { page: "memory", scope: "be", id: "n2" }, "be"],
    ["a note under All notes", { page: "memory", id: "n1" }, ""],
    ["the graph of Shared", { page: "memory", scope: "shared", view: "graph" }, "shared"],
    ["the graph of every note", { page: "memory", view: "graph" }, ""],
  ])("selects the folder shown: %s", (_, route, value) => {
    const opts = options(route);
    expect(opts.filter((o) => o.selected).map((o) => o.value)).toEqual([value]);
    expect(opts).toHaveLength(4);
  });
  it("opens the folder picked, at its home (a note open is left)", () => {
    expect(pick({ page: "memory" }, "shared")).toBe("#/memory/shared");
    expect(pick({ page: "memory" }, "be")).toBe("#/memory/agent/be");
    expect(pick({ page: "memory", scope: "be", id: "n2" }, "qa")).toBe("#/memory/agent/qa");
    expect(pick({ page: "memory", scope: "shared", id: "n1" }, "")).toBe("#/memory");
  });
  it("opens an agent that shares a folder by its own id, which shows that shared folder", () => {
    team([you, chief, backend, be2]);
    expect(pick({ page: "memory" }, "be2")).toBe("#/memory/agent/be2");
    const bar = renderToStaticMarkup(topbar({ page: "memory", scope: "be2" }));
    expect(bar).toContain("<b>Backend Agent 2 · Backend Agent&#x27;s folder</b>");
  });
  it("stays in the graph while the graph shows", () => {
    expect(pick({ page: "memory", view: "graph" }, "shared")).toBe("#/memory/shared/graph");
    expect(pick({ page: "memory", scope: "shared", view: "graph" }, "be")).toBe("#/memory/agent/be/graph");
    expect(pick({ page: "memory", scope: "be", view: "graph" }, "")).toBe("#/memory/graph");
  });
  it("keeps the crumbs as they were: Memory / Shared notes, Memory / the agent", () => {
    expect(renderToStaticMarkup(topbar({ page: "memory", scope: "shared" }))).toMatch(/<div class="crumbs"><a href="#\/memory\/shared">Memory<\/a><span class="sep">\/<\/span><b>Shared notes<\/b><\/div>/);
    expect(renderToStaticMarkup(topbar({ page: "memory", scope: "be" }))).toMatch(/<div class="crumbs"><a href="#\/memory\/agent\/be">Memory<\/a><span class="sep">\/<\/span><b>Backend Agent<\/b><\/div>/);
    expect(renderToStaticMarkup(topbar({ page: "memory" }))).toMatch(/<b>Chief<\/b><\/div>/);
  });
});

describe("a Memory page for an agent that is gone (HT-67)", () => {
  it("keeps an option of its own, named by its folder in the notes, last and selected", () => {
    team([you, chief, backend, qa], [note("g1", "Agents/Old Agent/Notes", "agent", "old")]);
    const opts = options({ page: "memory", scope: "old" });
    expect(opts.at(-1)).toEqual({ value: "old", text: "Old Agent", selected: true });
    expect(opts.filter((o) => o.selected)).toHaveLength(1);
    expect(opts.map((o) => o.text)).toEqual(["All notes", "Shared", "Backend Agent", "QA Agent", "Old Agent"]);
    expect(renderToStaticMarkup(topbar({ page: "memory", scope: "old" }))).toContain("<b>Old Agent</b>");
  });
  it("names it Agent when none of its notes is left, and a pick still opens another folder", () => {
    const opts = options({ page: "memory", scope: "nobody" });
    expect(opts.at(-1)).toEqual({ value: "nobody", text: "Agent", selected: true });
    expect(pick({ page: "memory", scope: "nobody" }, "shared")).toBe("#/memory/shared");
    expect(pick({ page: "memory", scope: "nobody" }, "")).toBe("#/memory");
  });
  it("adds no such option for a folder the picker lists", () => {
    for (const route of [{ page: "memory" }, { page: "memory", scope: "shared" }, { page: "memory", scope: "qa" }] as Route[]) {
      expect(options(route)).toHaveLength(4);
    }
  });
});
