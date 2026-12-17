// GA-57: the Files section on a task's and a project's page (FileDrop): a drop on it, or anywhere when it is the only one,
// and Add files add the files at once with addFiles(type, id, paths); an archived task's takes none. GA-381: on another
// computer's workspace the files go up first and only their remote: paths are added. HT-14: the New task drawer (and its
// own Files section, PendingFiles) is gone; this file was NewTaskDrawerFiles.test.tsx and keeps the page's half.
// There is no DOM here, so a small hook runtime stands in for React: components are called as functions and keep
// their hooks between renders by their place in the tree, effects run after each render and clean up when a component goes.
// Drops come in through the real lib/useDropZone and lib/drop, from a fake Tauri webview; the api, the file picker and the
// router are fakes that record what they are given.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import type { DragDropEvent } from "@tauri-apps/api/webview";
import type { FileOwner, FileRow } from "../types";

type Box = { left: number; top: number; right: number; bottom: number };
type Inst = { slots: unknown[]; i: number };
type EffectSlot = { effect: true; deps?: unknown[]; first: boolean; cleanup?: () => void };
const h = vi.hoisted(() => ({
  cur: null as Inst | null,
  dirty: false,
  effects: [] as (() => void)[],
  calls: [] as [string, unknown[]][],
  answers: {} as Record<string, (...a: unknown[]) => unknown>,
  picks: [] as (string[] | string | null)[],
  dragDrop: null as null | ((e: { payload: DragDropEvent }) => void),
  scrolled: 0,
  // GA-381: the window's workspace (lib/hosts.ts), this computer's own unless a test shows another computer's
  ws: null as unknown,
}));

vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const slot = <T,>(make: () => T): T => {
    const c = h.cur!;
    if (c.i === c.slots.length) c.slots.push(make());
    return c.slots[c.i++] as T;
  };
  const changed = (deps?: unknown[], prev?: unknown[]) => !deps || !prev || deps.length !== prev.length || deps.some((d, i) => !Object.is(d, prev[i]));
  const useState = ((init: unknown) => {
    if (!h.cur) return R.useState(init);
    const box = slot(() => {
      const b = { v: typeof init === "function" ? (init as () => unknown)() : init, set: (x: unknown) => {
        const v = typeof x === "function" ? (x as (p: unknown) => unknown)(b.v) : x;
        if (!Object.is(v, b.v)) { b.v = v; h.dirty = true; }
      } };
      return b;
    });
    return [box.v, box.set];
  }) as typeof R.useState;
  const useRef = ((init: unknown) => (h.cur ? slot(() => ({ current: init })) : R.useRef(init))) as typeof R.useRef;
  const useMemo = ((f: () => unknown, deps: unknown[]) => {
    if (!h.cur) return R.useMemo(f, deps);
    const s = slot(() => ({ deps: undefined as unknown[] | undefined, v: undefined as unknown }));
    if (changed(deps, s.deps)) { s.v = f(); s.deps = deps; }
    return s.v;
  }) as typeof R.useMemo;
  const useCallback = ((f: unknown, deps: unknown[]) => (h.cur ? useMemo(() => f, deps) : R.useCallback(f as () => void, deps))) as typeof R.useCallback;
  const useEffect = ((f: () => void | (() => void), deps?: unknown[]) => {
    if (!h.cur) return R.useEffect(f, deps);
    const s = slot<EffectSlot>(() => ({ effect: true, first: true }));
    if (s.first || changed(deps, s.deps)) {
      s.first = false;
      s.deps = deps;
      h.effects.push(() => { s.cleanup?.(); const c = f(); s.cleanup = typeof c === "function" ? c : undefined; });
    }
  }) as typeof R.useEffect;
  const hooks = { useState, useRef, useMemo, useCallback, useEffect, useLayoutEffect: useEffect };
  return { ...R, default: { ...R, ...hooks }, ...hooks };
});
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: (cb: (e: { payload: DragDropEvent }) => void) => { h.dragDrop = cb; return Promise.resolve(() => {}); } }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: (opts: unknown) => { h.calls.push(["open", [opts]]); return Promise.resolve(h.picks.length ? h.picks.shift() : null); },
}));
vi.mock("../router", async (orig) => ({ ...(await orig<Record<string, unknown>>()), go: (r: unknown) => { h.calls.push(["go", [r]]); } }));
vi.mock("./MarkdownEditor", () => ({ MarkdownEditor: () => null }));
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => { h.calls.push([k, a]); return Promise.resolve().then(() => h.answers[k]?.(...a)); };
  }
  return out;
});
vi.mock("../lib/hosts", async (orig) => {
  const real = await orig<typeof import("../lib/hosts")>();
  const own = { hosts: [], selected: null, switching: false, epoch: 0, went: null, error: null };
  return { ...real, useWorkspace: () => real.workspaceOf((h.ws ?? own) as Parameters<typeof real.workspaceOf>[0]) };
});
vi.stubGlobal("window", { devicePixelRatio: 1, addEventListener: () => {}, removeEventListener: () => {} });

const { FileDrop } = await import("./FileDrop");

const row = (path: string): FileRow => ({ id: `f-${path}`, name: path.split("/").pop()!, sizeBytes: 10, sha256: "x", createdAt: 0 });
const defaults: Record<string, (...a: unknown[]) => unknown> = {
  listFiles: () => [], addFiles: (_t, _id, paths) => ({ added: (paths as string[]).map(row), failed: [] }), onRowsChanged: () => () => {},
};

// What is on screen: the page's Files section (task or project page).
const ui = { page: null as null | { type: FileOwner; id: string; readOnly?: boolean } };
// Where its box is, in CSS pixels: a drop at x 1000 is outside it.
const PAGE: Box = { left: 0, top: 0, right: 800, bottom: 600 };
function Root() {
  return <>{ui.page && <FileDrop ownerType={ui.page.type} ownerId={ui.page.id} readOnly={ui.page.readOnly} />}</>;
}

// ---- the hook runtime ----
const insts = new Map<string, Inst>();
const unmount = (inst: Inst) => { for (const s of inst.slots) if ((s as EffectSlot)?.effect) (s as EffectSlot).cleanup?.(); };
const keyOf = (n: unknown) => (n && typeof n === "object" && "key" in n ? (n as { key: string | null }).key : null);
function expand(node: ReactNode, path: string, seen: Set<string>): ReactNode {
  if (Array.isArray(node)) return node.map((n, i) => expand(n, `${path}.${keyOf(n) ?? i}`, seen));
  if (!node || typeof node !== "object" || !("props" in node)) return node;
  const el = node as ReactElement<Record<string, unknown>>;
  if (typeof el.type === "function") {
    const key = `${path}>${el.type.name}`;
    seen.add(key);
    let inst = insts.get(key);
    if (!inst) insts.set(key, (inst = { slots: [], i: 0 }));
    inst.i = 0;
    h.cur = inst;
    let out: ReactNode;
    try { out = (el.type as (p: unknown) => ReactNode)(el.props); } finally { h.cur = null; }
    return expand(out, key, seen);
  }
  const p = el.props;
  // A ref on an element gets a stand-in with a box: the page's Files section.
  if (p.ref && typeof p.ref === "object") {
    (p.ref as { current: unknown }).current = { getBoundingClientRect: () => PAGE, scrollIntoView: () => { h.scrolled++; } };
  }
  return { ...el, props: { ...p, children: expand(p.children as ReactNode, `${path}>${String(el.type)}`, seen) } } as ReactNode;
}
let tree: ReactNode = null;
function render() {
  for (let n = 0; n < 30; n++) {
    h.dirty = false;
    const seen = new Set<string>();
    tree = expand(<Root />, "", seen);
    for (const [k, inst] of insts) if (!seen.has(k)) { unmount(inst); insts.delete(k); }
    for (const f of h.effects.splice(0)) f();
    if (!h.dirty) return;
  }
  throw new Error("the render never settled");
}
async function settle() {
  for (let i = 0; i < 3; i++) { await new Promise((r) => setTimeout(r, 0)); render(); }
}

// ---- finding things on screen ----
type Found = { type: unknown; props: Record<string, unknown> };
function findAll(node: ReactNode, pred: (f: Found) => boolean, out: Found[] = []): Found[] {
  if (Array.isArray(node)) node.forEach((n) => findAll(n, pred, out));
  else if (node && typeof node === "object" && "props" in node) {
    const el = node as ReactElement<Record<string, unknown>>;
    const f = { type: el.type, props: el.props };
    if (pred(f)) out.push(f);
    findAll(el.props.children as ReactNode, pred, out);
  }
  return out;
}
function textOf(node: ReactNode): string {
  if (typeof node === "string" || typeof node === "number") return ` ${node} `;
  if (Array.isArray(node)) return node.map(textOf).join("");
  if (node && typeof node === "object" && "props" in node) return textOf((node as ReactElement<{ children?: ReactNode }>).props.children);
  return "";
}
const text = () => textOf(tree).replace(/\s+/g, " ").trim();
const strings = (p: Record<string, unknown>) => [p.children].flat(Infinity).filter((c) => typeof c === "string").join("");
type Btn = { onClick: (e?: unknown) => unknown; disabled?: boolean; type?: string; autoFocus?: boolean };
/** Buttons whose text or aria-label is `name`. */
const buttons = (name: string) => findAll(tree, (f) => f.type === "button" && (strings(f.props) === name || f.props["aria-label"] === name)).map((f) => f.props as Btn);
const button = (name: string) => {
  const all = buttons(name);
  if (all.length !== 1) throw new Error(`${all.length} buttons called ${name}`);
  return all[0];
};
const ev = { preventDefault: () => {}, stopPropagation: () => {} };
async function click(name: string) { await button(name).onClick(ev); await settle(); }
/** The page's Files section: its class. */
const zones = () => findAll(tree, (f) => f.type === "div" && /^filedrop( |$)/.test(String(f.props.className ?? "")));
const called = (name: string) => h.calls.filter(([k]) => k === name).map(([, a]) => a);
function drag(type: DragDropEvent["type"], x: number, y: number, paths: string[] = []) {
  const payload = (type === "leave" ? { type } : type === "over" ? { type, position: { x, y } } : { type, paths, position: { x, y } }) as DragDropEvent;
  h.dragDrop!({ payload });
  render();
}
const defer = <T,>() => { let resolve!: (v: T) => void, reject!: (e: unknown) => void; const promise = new Promise<T>((a, b) => { resolve = a; reject = b; }); return { promise, resolve, reject }; };

beforeEach(() => {
  for (const inst of insts.values()) unmount(inst);
  insts.clear();
  h.effects.length = 0;
  h.calls.length = 0;
  h.picks.length = 0;
  h.scrolled = 0;
  h.ws = null;
  h.answers = { ...defaults };
  ui.page = null;
  tree = null;
});

const SPEC = "/home/jef/Downloads/spec.pdf", SHOT = "/home/jef/shots/login.png", CSV = "/home/jef/exports/invoices.csv";

describe("the Files sections on the task and project pages", () => {
  for (const type of ["task", "project"] as const) {
    it(`a ${type} page's Files section adds the files dropped on it, or anywhere when it is the only one`, async () => {
      ui.page = { type, id: `${type}-1` };
      render();
      await settle();
      drag("enter", 100, 100, [SPEC]);
      expect(zones()[0].props.className).toBe("filedrop hover");
      drag("drop", 100, 100, [SPEC]);
      await settle();
      drag("drop", 1000, 100, [SHOT]); // outside its box: the only zone on screen
      await settle();
      expect(called("addFiles")).toEqual([[type, `${type}-1`, [SPEC]], [type, `${type}-1`, [SHOT]]]);
      expect(zones()[0].props.className).toBe("filedrop");
    });
  }

  it("a task page's Add files adds the picked files at once", async () => {
    ui.page = { type: "task", id: "task-1" };
    render();
    await settle();
    h.picks.push([SPEC, SHOT]);
    await click("Add files");
    await settle();
    expect(called("open")).toEqual([[{ multiple: true, directory: false, title: "Add files" }]]);
    expect(called("addFiles")).toEqual([["task", "task-1", [SPEC, SHOT]]]);
  });

  it("an archived task's Files section takes no drops", async () => {
    ui.page = { type: "task", id: "task-1", readOnly: true };
    render();
    await settle();
    drag("drop", 100, 100, [SPEC]);
    await settle();
    expect(called("addFiles")).toEqual([]);
  });

  it("the task's Files section shows the files added to it", async () => {
    h.answers.listFiles = (_t, id) => (id === "t-new" ? [row(SPEC), row(CSV)] : []);
    ui.page = { type: "task", id: "t-new" };
    render();
    await settle();
    expect(called("listFiles")).toEqual([["task", "t-new"]]);
    expect(findAll(tree, (f) => f.type === "b").map((f) => strings(f.props))).toEqual(["spec.pdf", "invoices.csv"]);
  });
});

// GA-381 QA (GA-375's #1): on another computer's workspace a file goes up to that computer when it is picked or dropped
// (check_files uploads it), and only its remote: path there is kept and sent: a card's or project's Files box adds only
// those. A host whose answer holds any other path (one on this computer, one on the
// host) adds nothing for it. On this computer nothing changes: no upload, this computer's paths are listed and added.
describe("on another computer's workspace", () => {
  const MAC = { id: "this", name: "MacBook", state: "this", offlineSince: null, inbox: 0, message: null, projects: [] };
  const PC = { id: "pc", name: "PC", state: "connected", offlineSince: null, inbox: 0, message: null, projects: [] };
  const onPc = () => { h.ws = { hosts: [MAC, PC], selected: "pc", switching: false, epoch: 1, went: null, error: null }; };
  const UP: Record<string, string> = {
    [SPEC]: "remote:019ad6c1-5046-760c-84b9-4fa1eae28781/spec.pdf",
    [SHOT]: "remote:019ad6c1-5046-760c-84b9-4fa1eae28782/login.png",
    [CSV]: "remote:019ad6c1-5046-760c-84b9-4fa1eae28783/invoices.csv",
  };
  const NOT_UPLOADED = "Not added: a file wasn't uploaded, add it again";
  const note = () => text().includes(NOT_UPLOADED);

  beforeEach(() => {
    onPc();
    h.answers.checkFiles = (paths) => ({ ok: (paths as string[]).map((p) => UP[p]), failed: [] });
  });

  describe("a card's or project's Files box", () => {
    for (const type of ["task", "project"] as const) {
      it(`a ${type}'s Files box uploads a dropped file, then adds only its path there`, async () => {
        ui.page = { type, id: `${type}-1` };
        render();
        await settle();
        drag("drop", 100, 100, [SPEC, SHOT]);
        await settle();
        expect(called("checkFiles")).toEqual([[[SPEC, SHOT]]]);
        expect(called("addFiles")).toEqual([[type, `${type}-1`, [UP[SPEC], UP[SHOT]]]]);
        expect(h.calls.map(([k]) => k).filter((k) => k === "checkFiles" || k === "addFiles")).toEqual(["checkFiles", "addFiles"]);
      });
    }

    it("Add files uploads the picked files, then adds only their paths there", async () => {
      ui.page = { type: "task", id: "task-1" };
      render();
      await settle();
      h.picks.push([SPEC, CSV]);
      await click("Add files");
      await settle();
      expect(called("checkFiles")).toEqual([[[SPEC, CSV]]]);
      expect(called("addFiles")).toEqual([["task", "task-1", [UP[SPEC], UP[CSV]]]]);
    });

    it("says Uploading… while the files go up, and Add files is off", async () => {
      const d = defer<unknown>();
      h.answers.checkFiles = () => d.promise;
      ui.page = { type: "task", id: "task-1" };
      render();
      await settle();
      drag("drop", 100, 100, [SPEC]);
      await settle();
      expect(text()).toContain("Uploading…");
      expect(button("Add files").disabled).toBe(true);
      d.resolve({ ok: [UP[SPEC]], failed: [] });
      await settle();
      expect(text()).not.toContain("Uploading…");
      expect(called("addFiles")).toEqual([["task", "task-1", [UP[SPEC]]]]);
    });

    for (const [what, answer] of [
      ["the path on this computer", SPEC],
      ["a path on the host", "C:\\Users\\pc\\secrets.txt"],
    ] as const) {
      it(`a host that answers ${what} adds nothing (no add_files) and says to add it again`, async () => {
        h.answers.checkFiles = () => ({ ok: [answer], failed: [] });
        ui.page = { type: "task", id: "task-1" };
        render();
        await settle();
        drag("drop", 100, 100, [SPEC]);
        await settle();
        expect(called("addFiles")).toEqual([]);
        expect(note()).toBe(true);
      });
    }

    it("a file the upload refuses is named, and the uploaded one is added", async () => {
      h.answers.checkFiles = () => ({ ok: [UP[SPEC], SHOT], failed: ["big.iso is over 100 MB"] });
      ui.page = { type: "task", id: "task-1" };
      render();
      await settle();
      drag("drop", 100, 100, [SPEC, SHOT, "/home/jef/big.iso"]);
      await settle();
      expect(called("addFiles")).toEqual([["task", "task-1", [UP[SPEC]]]]);
      expect(text()).toContain("Not added: big.iso is over 100 MB; a file wasn't uploaded, add it again");
    });

    it("an upload that fails as a whole adds nothing and says why", async () => {
      h.answers.checkFiles = () => Promise.reject("PC is offline.");
      ui.page = { type: "task", id: "task-1" };
      render();
      await settle();
      drag("drop", 100, 100, [SPEC]);
      await settle();
      expect(called("addFiles")).toEqual([]);
      expect(text()).toContain("PC is offline.");
    });
  });

  describe("on this computer's own workspace", () => {
    beforeEach(() => { h.ws = { hosts: [MAC, PC], selected: "this", switching: false, epoch: 1, went: null, error: null }; });

    it("a card's Files box uploads nothing: this computer's paths are added, as before, and the bar says Adding…", async () => {
      const d = defer<unknown>();
      h.answers.addFiles = () => d.promise;
      ui.page = { type: "task", id: "task-1" };
      render();
      await settle();
      drag("drop", 100, 100, [SPEC]);
      await settle();
      expect(text()).toContain("Adding…");
      d.resolve({ added: [row(SPEC)], failed: [] });
      await settle();
      expect(called("checkFiles")).toEqual([]);
      expect(called("addFiles")).toEqual([["task", "task-1", [SPEC]]]);
    });
  });
});
