// HT-85 QA: the Chief chat's text box keeps what you typed and added (its draft, lib/drafts.ts) until you send it: also when you
// go to another page and after a restart. The chat is taken off the page and drawn again (another page, then back); a restart
// is resetDrafts() (the page's memory goes, localStorage stays, as GA-248 keeps it). What comes back is the text, the chips
// and "Pasted from the clipboard" under a pasted image, with nothing pasted, checked or uploaded again; after a restart the
// files are checked once more (checkFiles), and one that is gone is dropped with "Not added: …". A send that worked clears
// the draft (also a message sent while the Chief answers); a failed send and a ready answer (HT-7) keep it; removing a chip
// removes the file from it. The box's key is the chat's thread id, before a chat exists `new:<workspace id>`, so another
// computer's workspace keeps its own. Ask the Chief (HT-14) puts `@<project> ` on a line of its own above a draft.
// There is no DOM here: as in ChatPasteImage.test.tsx a small hook runtime renders the real ChatThread (components called as
// functions, their hooks kept by their place in the tree and their key, effects run after each render); the editor is a
// stand-in that records its props and its handle's calls, and the api is a fake that records calls.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import type { ChatItem, Member } from "../../types";

type Inst = { slots: unknown[]; i: number };
type EffectSlot = { effect: true; deps?: unknown[]; first: boolean; cleanup?: () => void };
const h = vi.hoisted(() => ({
  cur: null as Inst | null,
  dirty: false,
  effects: [] as (() => void)[],
  calls: [] as [string, unknown[]][],
  answers: {} as Record<string, (...a: unknown[]) => unknown>,
  editor: null as null | Record<string, unknown>,
  /** what the editor's handle was asked: goto's positions */
  goto: [] as number[],
  chat: { messages: [], draft: "", tool: null, working: false, queue: [] as unknown[], pending: [], error: null, setWorking: () => {}, reload: () => {} },
  ws: null as unknown,
  drop: null as null | ((paths: string[]) => void),
  /** what the Chief asked (waitingItems), for a ready answer */
  items: [] as unknown[],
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
  // the handle is made again on each render; as in React, the ref goes back to null when the component goes (unless another
  // one set it meanwhile)
  const useImperativeHandle = ((ref: unknown, make: () => unknown) => {
    if (!h.cur) return R.useImperativeHandle(ref as never, make as never);
    const s = slot<EffectSlot & { mine?: unknown }>(() => ({ effect: true, first: false }));
    if (ref && typeof ref === "object") {
      const r = ref as { current: unknown };
      r.current = s.mine = make();
      s.cleanup = () => { if (r.current === s.mine) r.current = null; };
    }
  }) as typeof R.useImperativeHandle;
  const useSyncExternalStore = ((subscribe: never, snapshot: () => unknown, server?: () => unknown) => (h.cur ? snapshot() : R.useSyncExternalStore(subscribe, snapshot, server))) as typeof R.useSyncExternalStore;
  const hooks = { useState, useRef, useMemo, useCallback, useEffect, useLayoutEffect: useEffect, useImperativeHandle, useSyncExternalStore };
  return { ...R, default: { ...R, ...hooks }, ...hooks };
});
vi.mock("@tanstack/react-virtual", () => ({
  useVirtualizer: () => ({ getVirtualItems: () => [], getTotalSize: () => 0, measureElement: () => {} }),
}));
vi.mock("./useChat", () => ({ useChat: () => h.chat }));
// the editor: its props, and a handle whose goto (the cursor) is recorded
vi.mock("../MarkdownEditor", () => ({
  MarkdownEditor: (p: Record<string, unknown>) => {
    h.editor = p;
    const handle = p.handle as { current: unknown } | undefined;
    if (handle) handle.current = { focus: () => {}, clear: () => {}, startLink: () => {}, goto: (n: number) => { h.goto.push(n); } };
    return null;
  },
}));
vi.mock("../Avatar", () => ({ Avatar: () => null }));
vi.mock("../../lib/useDropZone", () => ({ useDropZone: (_ref: unknown, onDrop: (paths: string[]) => void) => { h.drop = onDrop; return false; } }));
vi.mock("../../lib/hosts", async (orig) => {
  const real = await orig<typeof import("../../lib/hosts")>();
  return { ...real, useWorkspace: () => real.workspaceOf(h.ws as Parameters<typeof real.workspaceOf>[0]) };
});
vi.mock("../../lib/waiting", async (orig) => ({ ...(await orig<typeof import("../../lib/waiting")>()),
  useWaitingItems: (on: boolean) => (on ? h.items : []) }));
vi.mock("../../router", async (orig) => ({ ...(await orig<Record<string, unknown>>()), go: (r: unknown) => { h.calls.push(["go", [r]]); } }));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: (opts: unknown) => { h.calls.push(["open", [opts]]); return Promise.resolve([SPEC]); },
}));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => {
      h.calls.push([k, a]);
      const answer = h.answers[k];
      return answer ? Promise.resolve().then(() => answer(...a)) : new Promise(() => {});
    };
  }
  return out;
});
vi.stubGlobal("window", { devicePixelRatio: 1, addEventListener: () => {}, removeEventListener: () => {} });
// the next frame: at once
vi.stubGlobal("requestAnimationFrame", (f: (t: number) => void) => { f(0); return 0; });
// the page's localStorage: kept over a restart (GA-248)
const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, v); },
  removeItem: (k: string) => { store.delete(k); },
});

const SPEC = "/home/me/Downloads/spec.pdf";
const PASTED = "/home/me/.local/share/hersir/pasted/019a-1/pasted-image-2026-12-15_10-02-03.png";
const PASTED_NAME = "pasted-image-2026-12-15_10-02-03.png";

const { ChatThread } = await import("./ChatThread");
const { fileFolder } = await import("../../lib/files");
const { DRAFTS_KEY, readDraft, resetDrafts, saveDraft } = await import("../../lib/drafts");
const { askChiefForCard, clearTyped, peekTyped } = await import("../../lib/askChief");

const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "chief", status: "active", isLead: false,
  allowedTools: [], chatEnabled: true } as Member;
/** What is on screen: the chat (`threadId`, opened at `item`), or another page (`shown` false). */
const ui = { threadId: "c1" as string | null, item: undefined as string | undefined, shown: true };
function Root() {
  return ui.shown ? <ChatThread threadId={ui.threadId} agent={lead} item={ui.item} /> : null;
}

// ---- the hook runtime (ChatPasteImage.test.tsx's, with an element's key in its place, as React keeps state by it) ----
const insts = new Map<string, Inst>();
const unmount = (inst: Inst) => { for (const s of inst.slots) if ((s as EffectSlot)?.effect) (s as EffectSlot).cleanup?.(); };
const keyOf = (n: unknown) => (n && typeof n === "object" && "key" in n ? (n as { key: string | null }).key : null);
function expand(node: ReactNode, path: string, seen: Set<string>): ReactNode {
  if (Array.isArray(node)) return node.map((n, i) => expand(n, `${path}.${keyOf(n) ?? i}`, seen));
  if (!node || typeof node !== "object" || !("props" in node)) return node;
  const el = node as ReactElement<Record<string, unknown>>;
  if (typeof el.type === "function") {
    const key = `${path}>${el.type.name}${el.key != null ? `#${el.key}` : ""}`;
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
  for (let i = 0; i < 4; i++) { await new Promise((r) => setTimeout(r, 0)); render(); }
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
const squash = (s: string) => s.replace(/\s+/g, " ").trim();
/** The chips above the text box: each one's name and what is under it. */
const chips = () => findAll(tree, (f) => f.type === "span" && f.props.className === "fname").map((f) => {
  const [b, under] = f.props.children as ReactElement<{ children: ReactNode }>[];
  return [squash(textOf(b.props.children)), squash(textOf(under.props.children))];
});
/** The warning banner's text, or null. */
const banner = () => {
  const b = findAll(tree, (f) => f.type === "div" && f.props.className === "chat-banner warn")[0];
  return b ? squash(textOf(b.props.children as ReactNode)) : null;
};
type Btn = { onClick: (e?: unknown) => unknown; disabled?: boolean };
const button = (label: string) => {
  const all = findAll(tree, (f) => f.type === "button" && f.props["aria-label"] === label).map((f) => f.props as Btn);
  if (all.length !== 1) throw new Error(`${all.length} buttons labelled ${label}`);
  return all[0];
};
const called = (name: string) => h.calls.filter(([k]) => k === name).map(([, a]) => a);
/** The text in the box. */
const boxText = () => h.editor!.value as string;
/** Types in the text box (the editor's onChange). */
function type(text: string) { (h.editor!.onChange as (md: string) => void)(text); render(); }
/** Ctrl+V with an image on the clipboard. */
async function paste() {
  (h.editor!.onPasteNoText as () => void)();
  await settle();
}
/** + → Add files, which picks SPEC. */
async function pickSpec() {
  (findAll(tree, (f) => f.type === "span" && f.props["aria-haspopup"] === "menu")[0].props.onClick as () => void)();
  render();
  const add = findAll(tree, (f) => f.type === "button" && f.props.role === "menuitem" && squash(textOf(f.props.children as ReactNode)) === "Add files");
  (add[0].props.onClick as () => void)();
  await settle();
}
/** Another page, then back to the chat. */
async function awayAndBack() {
  ui.shown = false;
  render();
  // only the stand-in for the app is left: the chat is gone
  expect([...insts.keys()]).toEqual([">Root"]);
  ui.shown = true;
  render();
  await settle();
}
/** Hersir quits and starts again: the chat goes, the page's memory goes, its localStorage stays. */
async function restart() {
  ui.shown = false;
  render();
  resetDrafts();
  h.calls.length = 0;
  ui.shown = true;
  render();
  await settle();
}
/** Type, add a file with + and paste an image: the box the card's first criterion fills. On another computer's workspace
 *  (`there`) the picked file's chip names no folder (GA-374). */
async function fill(text = "Here is the spec and the error", there = false) {
  type(text);
  await pickSpec();
  await paste();
  expect(chips()).toEqual([["spec.pdf", there ? "" : squash(fileFolder(SPEC))], [PASTED_NAME, "Pasted from the clipboard"]]);
}
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

const MAC = { id: "this", name: "MacBook", state: "this", offlineSince: null, inbox: 0, message: null, projects: [] };
const PC = { id: "pc", name: "PC", state: "connected", offlineSince: null, inbox: 0, message: null, projects: [] };
const onMac = { hosts: [MAC, PC], selected: "this", switching: false, epoch: 1, went: null, error: null };
const onPc = { ...onMac, selected: "pc" };
const SPEC_THERE = "remote:01a22d4e-5046-760c-84b9-4fa1eae28790/spec.pdf";
const PASTED_THERE = "remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/pasted-image-2026-12-15_10-02-03.png";
/** On PC's workspace check_files uploads the file there and answers its remote: path (GA-374). */
const upload = (paths: unknown) => ({ ok: (paths as string[]).map((p) => (p === PASTED ? PASTED_THERE : p === SPEC ? SPEC_THERE : p)), failed: [] });

let clipboard: (string | null)[] = [];
beforeEach(() => {
  for (const [, inst] of insts) unmount(inst);
  insts.clear();
  store.clear();
  resetDrafts();
  clearTyped();
  h.calls.length = 0;
  h.editor = null;
  h.goto.length = 0;
  h.items = [];
  h.chat = { ...h.chat, working: false, queue: [] };
  h.ws = onMac;
  ui.threadId = "c1";
  ui.item = undefined;
  ui.shown = true;
  clipboard = [PASTED];
  h.answers = {
    chatClis: () => [],
    checkFiles: (paths) => ({ ok: paths as string[], failed: [] }),
    pasteClipboardImage: () => (clipboard.length ? clipboard.shift() : null),
    sendChat: () => "c1",
  };
  render();
});

describe("going to another page and back", () => {
  it("the text, both chips and Pasted from the clipboard come back", async () => {
    await fill();
    await awayAndBack();
    expect(boxText()).toBe("Here is the spec and the error");
    expect(chips()).toEqual([["spec.pdf", squash(fileFolder(SPEC))], [PASTED_NAME, "Pasted from the clipboard"]]);
    expect(banner()).toBeNull();
  });

  it("nothing is pasted, picked or checked again for them", async () => {
    await fill();
    expect(called("pasteClipboardImage")).toHaveLength(1);
    expect(called("checkFiles")).toEqual([[[SPEC]], [[PASTED]]]);
    expect(called("open")).toHaveLength(1);
    await awayAndBack();
    await awayAndBack();
    expect(called("pasteClipboardImage")).toHaveLength(1);
    expect(called("checkFiles")).toHaveLength(2);
    expect(called("open")).toHaveLength(1);
  });

  it("Send then sends the same paths, as they were added", async () => {
    await fill();
    await awayAndBack();
    button("Send").onClick();
    await settle();
    expect(called("sendChat")).toEqual([["c1", "Here is the spec and the error", null, [SPEC, PASTED]]]);
  });

  it("the draft is saved as it is when the chat goes, also typed a moment before", async () => {
    type("typed just now");
    expect(readDraft("c1")).toBeNull();
    ui.shown = false;
    render();
    expect(readDraft("c1")).toMatchObject({ text: "typed just now", files: [], pasted: [] });
  });

  it("typing is saved after a short wait (about 300 ms), without leaving the chat", async () => {
    type("first words");
    await sleep(100);
    expect(readDraft("c1")).toBeNull();
    type("first words, more");
    await sleep(400);
    expect(readDraft("c1")).toMatchObject({ text: "first words, more" });
    expect(JSON.parse(store.get(DRAFTS_KEY)!).c1).toMatchObject({ text: "first words, more", files: [], pasted: [] });
  });

  it("a file added is saved at once, with whether it was pasted", async () => {
    await pickSpec();
    expect(readDraft("c1")).toMatchObject({ text: "", files: [SPEC], pasted: [] });
    await paste();
    expect(readDraft("c1")).toMatchObject({ text: "", files: [SPEC, PASTED], pasted: [PASTED] });
  });

  it("a file dropped on the chat is kept too", async () => {
    h.drop!(["/home/me/notes.md"]);
    await settle();
    await awayAndBack();
    expect(chips()).toEqual([["notes.md", squash(fileFolder("/home/me/notes.md"))]]);
  });

  it("an empty box keeps no draft", async () => {
    type("x");
    type("");
    await awayAndBack();
    expect(readDraft("c1")).toBeNull();
    expect(store.has(DRAFTS_KEY)).toBe(false);
    expect(boxText()).toBe("");
  });
});

describe("when the draft goes", () => {
  it("a send that worked clears the box and its draft", async () => {
    await fill();
    button("Send").onClick();
    await settle();
    expect(called("sendChat")).toHaveLength(1);
    expect(readDraft("c1")).toBeNull();
    expect(store.has(DRAFTS_KEY)).toBe(false);
    await awayAndBack();
    expect(boxText()).toBe("");
    expect(chips()).toEqual([]);
  });

  it("Enter clears it the same way", async () => {
    type("Sent with Enter");
    await pickSpec();
    (h.editor!.onEnter as (md: string) => void)("Sent with Enter");
    await settle();
    expect(called("sendChat")).toEqual([["c1", "Sent with Enter", null, [SPEC]]]);
    await awayAndBack();
    expect(readDraft("c1")).toBeNull();
    expect(boxText()).toBe("");
    expect(chips()).toEqual([]);
  });

  it("a message sent while the Chief answers (HT-63) clears it too", async () => {
    h.chat = { ...h.chat, working: true };
    render();
    await fill("And look at this");
    button("Send").onClick();
    await settle();
    expect(called("sendChat")).toEqual([["c1", "And look at this", null, [SPEC, PASTED]]]);
    expect(readDraft("c1")).toBeNull();
    await awayAndBack();
    expect(boxText()).toBe("");
    expect(chips()).toEqual([]);
  });

  it("a send still on its way when you go to another page (a big file being copied) clears the draft once it worked", async () => {
    let done: (id: string) => void = () => {};
    h.answers.sendChat = () => new Promise<string>((r) => { done = r; });
    await fill();
    button("Send").onClick();
    await settle();
    expect(called("sendChat")).toHaveLength(1);
    // the board, while the files are copied
    ui.shown = false;
    render();
    done("c1");
    await new Promise((r) => setTimeout(r, 0));
    ui.shown = true;
    render();
    await settle();
    expect(readDraft("c1")).toBeNull();
    expect(boxText()).toBe("");
    expect(chips()).toEqual([]);
  });

  it("a send that failed keeps the box and its draft", async () => {
    h.answers.sendChat = () => { throw new Error("offline"); };
    await fill();
    button("Send").onClick();
    await settle();
    expect(called("sendChat")).toHaveLength(1);
    expect(boxText()).toBe("Here is the spec and the error");
    expect(chips()).toHaveLength(2);
    await awayAndBack();
    expect(boxText()).toBe("Here is the spec and the error");
    expect(chips()).toEqual([["spec.pdf", squash(fileFolder(SPEC))], [PASTED_NAME, "Pasted from the clipboard"]]);
    expect(readDraft("c1")).toMatchObject({ files: [SPEC, PASTED], pasted: [PASTED] });
  });

  it("a ready answer (HT-7) goes on its own: the box and its draft stay", async () => {
    const READY = "Use CSV";
    const asked: ChatItem = { id: "m1", threadId: "c1", bodyMd: "Which format?", createdAt: 0, kind: "question", title: "CSV or JSON?",
      taskIds: [], tasks: [], answers: [READY], waiting: true, answer: null, closed: null, recommended: null };
    h.items = [asked];
    ui.item = "m1";
    render();
    await fill("half a sentence");
    const ready = findAll(tree, (f) => f.type === "button" && f.props.title === "Sends this answer");
    expect(ready).toHaveLength(1);
    (ready[0].props.onClick as () => void)();
    await settle();
    expect(called("sendChat")).toEqual([["c1", READY, null, [], "m1"]]);
    expect(boxText()).toBe("half a sentence");
    expect(chips()).toHaveLength(2);
    await awayAndBack();
    expect(boxText()).toBe("half a sentence");
    expect(chips()).toEqual([["spec.pdf", squash(fileFolder(SPEC))], [PASTED_NAME, "Pasted from the clipboard"]]);
  });

  it("removing a file's chip removes the file from the draft", async () => {
    await fill();
    button(`Remove ${PASTED_NAME}`).onClick();
    render();
    expect(readDraft("c1")).toMatchObject({ files: [SPEC], pasted: [] });
    button("Remove spec.pdf").onClick();
    render();
    expect(readDraft("c1")).toMatchObject({ files: [], pasted: [] });
    await awayAndBack();
    expect(chips()).toEqual([]);
    expect(boxText()).toBe("Here is the spec and the error");
  });

  it("the first message of a chat that doesn't exist yet clears its new: draft", async () => {
    ui.threadId = null;
    h.answers.sendChat = () => "c9";
    render();
    type("Start here");
    ui.shown = false;
    render();
    expect(readDraft("new:this")).toMatchObject({ text: "Start here" });
    ui.shown = true;
    render();
    expect(boxText()).toBe("Start here");
    button("Send").onClick();
    await settle();
    expect(called("sendChat")).toEqual([[null, "Start here", null, []]]);
    expect(readDraft("new:this")).toBeNull();
    // the chat it opened starts empty
    ui.threadId = "c9";
    render();
    expect(boxText()).toBe("");
    expect(readDraft("c9")).toBeNull();
  });
});

describe("one draft per box", () => {
  it("two chats don't mix: each keeps its own", async () => {
    type("for chat one");
    ui.threadId = "c2";
    render();
    expect(boxText()).toBe("");
    type("for chat two");
    await pickSpec();
    ui.threadId = "c1";
    render();
    expect(boxText()).toBe("for chat one");
    expect(chips()).toEqual([]);
    ui.threadId = "c2";
    render();
    expect(boxText()).toBe("for chat two");
    expect(chips()).toEqual([["spec.pdf", squash(fileFolder(SPEC))]]);
  });

  it("another computer's workspace has its own draft (new:<workspace id> before a chat exists)", async () => {
    ui.threadId = null;
    render();
    type("on this computer");
    h.ws = onPc;
    h.answers.checkFiles = upload;
    render();
    expect(boxText()).toBe("");
    type("on PC");
    await pickSpec();
    h.ws = onMac;
    render();
    expect(boxText()).toBe("on this computer");
    expect(chips()).toEqual([]);
    h.ws = onPc;
    render();
    expect(boxText()).toBe("on PC");
    expect(chips()).toEqual([["spec.pdf", ""]]);
    expect(readDraft("new:this")).toMatchObject({ text: "on this computer", files: [] });
    expect(readDraft("new:pc")).toMatchObject({ text: "on PC", files: [SPEC_THERE] });
  });

  it("on another computer's workspace, its remote: paths come back without a new upload, and go with Send", async () => {
    h.ws = onPc;
    h.answers.checkFiles = upload;
    render();
    await fill("For PC", true);
    expect(called("checkFiles")).toEqual([[[SPEC]], [[PASTED]]]);
    await awayAndBack();
    expect(called("checkFiles")).toHaveLength(2);
    expect(called("pasteClipboardImage")).toHaveLength(1);
    expect(chips()).toEqual([["spec.pdf", ""], [PASTED_NAME, "Pasted from the clipboard"]]);
    button("Send").onClick();
    await settle();
    expect(called("sendChat")).toEqual([["c1", "For PC", null, [SPEC_THERE, PASTED_THERE]]]);
  });
});

describe("after a restart", () => {
  it("the text and the files come back; the files are checked again, once", async () => {
    await fill();
    await restart();
    expect(boxText()).toBe("Here is the spec and the error");
    expect(called("checkFiles")).toEqual([[[SPEC, PASTED]]]);
    expect(called("pasteClipboardImage")).toEqual([]);
    expect(chips()).toEqual([["spec.pdf", squash(fileFolder(SPEC))], [PASTED_NAME, "Pasted from the clipboard"]]);
    expect(banner()).toBeNull();
    // going to another page and back after that checks nothing again
    await awayAndBack();
    expect(called("checkFiles")).toHaveLength(1);
    expect(chips()).toHaveLength(2);
  });

  it("a file that is gone (a pasted image older than a day) is dropped, and Not added names it", async () => {
    await fill();
    h.answers.checkFiles = () => ({ ok: [SPEC], failed: [`can't read ${PASTED_NAME}`] });
    await restart();
    expect(boxText()).toBe("Here is the spec and the error");
    expect(chips()).toEqual([["spec.pdf", squash(fileFolder(SPEC))]]);
    expect(banner()).toBe(`Not added: can't read ${PASTED_NAME}`);
    // the draft lost it too, in localStorage as well
    expect(readDraft("c1")).toMatchObject({ files: [SPEC], pasted: [] });
    expect(JSON.parse(store.get(DRAFTS_KEY)!).c1).toMatchObject({ files: [SPEC], pasted: [] });
    button("Send").onClick();
    await settle();
    expect(called("sendChat")).toEqual([["c1", "Here is the spec and the error", null, [SPEC]]]);
  });

  it("the text comes back when every file is gone", async () => {
    await fill();
    h.answers.checkFiles = () => ({ ok: [], failed: ["can't read spec.pdf", `can't read ${PASTED_NAME}`] });
    await restart();
    expect(boxText()).toBe("Here is the spec and the error");
    expect(chips()).toEqual([]);
    expect(banner()).toBe(`Not added: can't read spec.pdf; can't read ${PASTED_NAME}`);
  });

  it("a draft of only text checks nothing", async () => {
    type("only words");
    await restart();
    expect(boxText()).toBe("only words");
    expect(called("checkFiles")).toEqual([]);
  });

  it("on another computer's workspace its remote: paths stay as they are: not checked, not uploaded again", async () => {
    h.ws = onPc;
    h.answers.checkFiles = upload;
    render();
    await fill("For PC", true);
    await restart();
    expect(boxText()).toBe("For PC");
    expect(called("checkFiles")).toEqual([]);
    expect(called("pasteClipboardImage")).toEqual([]);
    expect(chips()).toEqual([["spec.pdf", ""], [PASTED_NAME, "Pasted from the clipboard"]]);
    button("Send").onClick();
    await settle();
    expect(called("sendChat")).toEqual([["c1", "For PC", null, [SPEC_THERE, PASTED_THERE]]]);
  });

  it("a draft kept in localStorage by an earlier run comes back the same way", async () => {
    ui.shown = false;
    render();
    store.set(DRAFTS_KEY, JSON.stringify({ c1: { text: "from yesterday", files: [SPEC, PASTED], pasted: [PASTED], at: 1 } }));
    resetDrafts();
    h.answers.checkFiles = () => ({ ok: [SPEC], failed: [`can't read ${PASTED_NAME}`] });
    ui.shown = true;
    render();
    await settle();
    expect(boxText()).toBe("from yesterday");
    expect(called("checkFiles")).toEqual([[[SPEC, PASTED]]]);
    expect(chips()).toEqual([["spec.pdf", squash(fileFolder(SPEC))]]);
    expect(banner()).toBe(`Not added: can't read ${PASTED_NAME}`);
  });
});

describe("Ask the Chief for a card (HT-14) with a draft", () => {
  it("puts @<project> on a line of its own above the draft, with the cursor after it; the draft isn't lost", async () => {
    type("half a thought\nand a second line");
    await pickSpec();
    ui.shown = false;
    render();
    askChiefForCard("KADE");
    expect(peekTyped()).toBe("@KADE ");
    ui.shown = true;
    render();
    await settle();
    expect(boxText()).toBe("@KADE \nhalf a thought\nand a second line");
    expect(h.goto).toEqual(["@KADE ".length]);
    expect(chips()).toEqual([["spec.pdf", squash(fileFolder(SPEC))]]);
    // the box took it: the next time the chat opens it isn't added again
    expect(peekTyped()).toBeNull();
    await awayAndBack();
    expect(boxText()).toBe("@KADE \nhalf a thought\nand a second line");
  });

  it("a draft that starts with that line already doesn't get it twice", async () => {
    ui.shown = false;
    render();
    saveDraft("c1", { text: "@KADE \nthe login bug", files: [], pasted: [] });
    askChiefForCard("KADE");
    ui.shown = true;
    render();
    await settle();
    expect(boxText()).toBe("@KADE \nthe login bug");
    expect(h.goto).toEqual(["@KADE ".length]);
  });

  it("without a draft the box starts with @<project> as before, and nothing moves the cursor", async () => {
    ui.shown = false;
    render();
    askChiefForCard("KADE");
    ui.shown = true;
    render();
    await settle();
    expect(boxText()).toBe("@KADE ");
    expect(h.goto).toEqual([]);
    expect(h.editor!.autoFocus).toBe(true);
  });
});

// Jeffrey's Reply and Edit (ChatMessage's MessageActions, under a message): Reply puts a quote of the answer above what the box
// holds; Edit puts your message after it, and what you send next goes at the end of the chat as that message edited.
describe("Reply and Edit", () => {
  type Actions = { reply: (text: string) => void; edit: (m: unknown) => void };
  const actions = () => findAll(tree, (f) => typeof (f.props.value as Actions | undefined)?.reply === "function")[0].props.value as Actions;
  const MINE = { id: "u1", threadId: "c1", role: "user", bodyMd: "Split off a smaller first step", createdAt: Date.UTC(2026, 11, 21, 9, 5) };
  const editBanner = () => {
    const b = findAll(tree, (f) => f.type === "div" && f.props.className === "chat-banner" && f.props.role === "status")[0];
    return b ? squash(textOf(b.props.children as ReactNode)) : null;
  };

  it("Reply puts the answer's start as a quote above what is typed, with the cursor at the end", () => {
    type("and the totals?");
    actions().reply("## Four cards\n\n- **KADE-1** export");
    render();
    expect(boxText()).toBe("> Four cards KADE-1 export\n\nand the totals?");
    expect(h.goto).toEqual([boxText().length]);
  });

  it("Edit puts your message after the draft; Send sends it marked as edited, at the end, and the banner goes", async () => {
    type("half a thought");
    const first = actions();
    actions().edit(MINE);
    render();
    expect(boxText()).toBe("half a thought\n\nSplit off a smaller first step");
    expect(editBanner()).toMatch(/^Editing your message from \d\d:\d\d: it goes again at the end of the chat, marked Edited\.$/);
    // the same buttons as before: the messages don't draw again
    expect(actions()).toBe(first);
    type("Split off a smaller first step, and move it to next week");
    button("Send").onClick();
    await settle();
    expect(called("sendChat")).toEqual([["c1", '[Edited: replaces my earlier message "Split off a smaller first step"]\n\nSplit off a smaller first step, and move it to next week', null, []]]);
    expect(editBanner()).toBeNull();
  });

  it("Stop editing sends the box as it is", async () => {
    actions().edit(MINE);
    render();
    button("Stop editing").onClick();
    render();
    expect(editBanner()).toBeNull();
    button("Send").onClick();
    await settle();
    expect(called("sendChat")).toEqual([["c1", "Split off a smaller first step", null, []]]);
  });

  it("another chat isn't being edited", () => {
    actions().edit(MINE);
    render();
    ui.threadId = "c2";
    render();
    expect(editBanner()).toBeNull();
  });
});
