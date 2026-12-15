// HT-91 QA: a note in Chief/Archive/ opens read only, whatever mode was chosen last: Read is on and Edit off (with why in
// its tooltip), there is no Save, the status says "Read only · version N", the title can't be typed in, a double click or
// "Write in it" doesn't open the editor, the properties are text, an older version has no Restore, and Link under Unlinked
// mentions is off for a note in the archive. A note in Chief/ keeps all of that.
//
// NotePane is rendered to HTML on the server with React's state hooks replaced (as in pages/MemoryChiefOnly.test.tsx), its
// note handed in (useDocEditor) and the editor a stand-in; the element tree is walked for the handlers.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { MemoryNote } from "../../types";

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
  const useRef = ((current: unknown) => ({ current })) as typeof R.useRef;
  const useMemo = ((f: () => unknown) => f()) as typeof R.useMemo;
  const hooks = { useState, useEffect, useRef, useMemo };
  return { ...R, default: { ...R, ...hooks }, ...hooks };
});

const state = vi.hoisted(() => ({
  doc: null as null | { id: string; path: string; title: string; currentVersion: number; updatedAt: number },
  text: "" as string,
  saves: [] as string[],
  replaced: [] as string[],
  edited: [] as string[],
}));
vi.mock("../../lib/useDocEditor", () => ({
  useDocEditor: () => ({
    doc: state.doc, text: state.text, base: 3, status: "saved", error: null,
    save: (md: string) => { state.saves.push(md); return Promise.resolve(true); },
    replace: (md: string) => { state.replaced.push(md); }, edit: (md: string) => { state.edited.push(md); }, setErr: () => {},
  }),
}));
vi.mock("../../lib/useData", () => ({ useData: () => ({ data: [], error: null, reload: () => {}, setData: () => {} }) }));
vi.mock("../../api", () => ({ docVersions: () => Promise.resolve([]), docVersionBody: () => Promise.resolve(""), renameDoc: () => Promise.resolve(), saveDoc: () => Promise.resolve() }));
vi.mock("../MarkdownEditor", () => ({ MarkdownEditor: () => <div className="editor-stand-in" /> }));
vi.mock("./NoteView", () => ({ NoteView: () => <div className="note-view-stand-in" /> }));

const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, String(v)); },
  removeItem: (k: string) => { store.delete(k); },
});

const { NotePane } = await import("./NotePane");

const note = (id: string, path: string, bodyMd = ""): MemoryNote =>
  ({ id, path, scope: "agent", ownerId: "lead", bodyMd, currentVersion: 3, updatedAt: 1, chars: bodyMd.length });
const BODY = "---\ntype: note\ntags: [db]\n---\n# Use SQLite\n\nOne file, no server.\n";
const NOTES = [
  note("c1", "Chief/Use SQLite", BODY),
  note("c2", "Chief/Flaky tests", "We Use SQLite in the tests too."),
  note("a1", "Chief/Archive/Lessons/Old lesson", BODY.replace("# Use SQLite", "# Old lesson") + "\nWhy we Use SQLite.\n"),
];
const links = { open: vi.fn(), create: vi.fn(), hover: vi.fn(), card: () => null } as never;

/** Opens note `id` (its text `text`), with `mode` chosen last (localStorage). */
function open(id: string, text = NOTES.find((n) => n.id === id)!.bodyMd, mode: "read" | "edit" = "edit") {
  const n = NOTES.find((x) => x.id === id)!;
  state.doc = { id, path: n.path, title: n.path, currentVersion: 3, updatedAt: 1 };
  state.text = text;
  store.set("gizai.memory.mode", mode);
  slots.length = 0;
}
const props = (id: string) => ({ id, notes: NOTES, scopeNotes: NOTES, links, tagFilter: null, onTag: () => {}, panel: true });
const html = (id: string) => { slot = 0; return renderToStaticMarkup(<NotePane {...props(id)} />); };
type El = ReactElement<Record<string, unknown> & { children?: ReactNode }>;
/** The elements of NotePane's own tree (not its parts' insides), found by `test`. */
function els(id: string, test: (el: El) => boolean): El[] {
  slot = 0;
  const found: El[] = [];
  const walk = (n: ReactNode): void => {
    if (!n || typeof n !== "object") return;
    if (Array.isArray(n)) { n.forEach(walk); return; }
    const el = n as El;
    if (test(el)) found.push(el);
    walk(el.props?.children);
    walk(el.props?.actions as ReactNode);
  };
  walk(NotePane(props(id)) as El);
  return found;
}
const text = (el: El) => JSON.stringify([el.props.children].flat().filter((c) => typeof c === "string"));
/** A button's tag in `h` by its text. */
const tag = (h: string, label: string) => h.match(new RegExp(`<button[^>]*>(?:<svg[\\s\\S]*?</svg>)?${label}</button>`))?.[0] ?? "";

beforeEach(() => { store.clear(); state.saves = []; state.replaced = []; state.edited = []; });

describe("a note in Chief/Archive/ opens read only (HT-91)", () => {
  it("reads, with Edit off and why, no Save, and Read only in its status, though Edit was chosen last", () => {
    open("a1");
    const h = html("a1");
    expect(tag(h, "Read")).toContain('aria-pressed="true"');
    expect(tag(h, "Edit")).toContain('aria-pressed="false"');
    expect(tag(h, "Edit")).toContain('disabled=""');
    expect(tag(h, "Edit")).toContain('title="Chief/Archive/ is read only: move the note out of it to edit it"');
    expect(tag(h, "Save")).toBe("");
    expect(h).toContain('role="status">Read only · version 3</span>');
    expect(h).not.toContain("editor-stand-in");
    expect(h).toContain("note-view-stand-in");
  });
  it("has a title that can't be typed in", () => {
    open("a1");
    // (its value comes from an effect, which doesn't run here)
    expect(html("a1")).toMatch(/<input class="title-input" aria-label="Note title" readOnly="" title="Chief\/Archive\/ is read only: move the note out of it to edit it" value=""\/>/);
  });
  it("doesn't open the editor on a double click, and keeps the mode chosen last for other notes", () => {
    open("a1", undefined, "read");
    const [reading] = els("a1", (el) => typeof el.props.onDoubleClick === "function");
    (reading!.props.onDoubleClick as (e: unknown) => void)({ target: { closest: () => null } });
    expect(store.get("gizai.memory.mode")).toBe("read");
    expect(html("a1")).not.toContain("editor-stand-in");
  });
  it("has no Write in it when it is empty", () => {
    open("a1", "");
    const h = html("a1");
    expect(h).toContain("This note is empty.");
    expect(h).not.toContain("Write in it");
  });
  it("shows its properties as text, with nothing to change or add", () => {
    open("a1");
    const h = html("a1");
    const props = h.slice(h.indexOf('<div class="mem-props">'), h.indexOf("</section>", h.indexOf('<div class="mem-props">')));
    expect(props).toContain('<div class="mem-prop read"><span class="mem-prop-key">type</span><span class="ellipsis" title="note">note</span></div>');
    expect(props).toContain('<span class="mem-prop-key">tags</span><span class="ellipsis" title="db">db</span>');
    expect(props).not.toMatch(/<input|<select|<button/);
  });
  it("shows an older version without Restore this version", () => {
    open("a1");
    slot = 0; NotePane(props("a1"));
    slots[2] = { version: 2, body: "older" };
    const [drawer] = els("a1", (el) => typeof el.type === "function" && (el.type as { name?: string }).name === "Drawer");
    expect(drawer!.props.subtitle).toBe("Chief/Archive/ is read only.");
    expect(els("a1", (el) => el.type === "button" && text(el).includes("Restore this version"))).toHaveLength(0);
  });
});

describe("a note in Chief/ stays as it was (HT-91)", () => {
  it("opens in the mode chosen last, with Edit on and Save", () => {
    open("c1");
    const h = html("c1");
    expect(tag(h, "Edit")).toContain('aria-pressed="true"');
    expect(tag(h, "Edit")).not.toContain("disabled");
    expect(tag(h, "Edit")).toContain('title="Edit the note&#x27;s Markdown"');
    expect(tag(h, "Save")).toContain('disabled=""');
    expect(h).toContain('role="status">Saved · version 3</span>');
    expect(h).toContain("editor-stand-in");
    expect(h).not.toMatch(/<input class="title-input"[^>]*readOnly/);
  });
  it("has its properties as a form, and Restore this version on an older one", () => {
    open("c1", undefined, "read");
    expect(html("c1")).toContain('<div class="mem-prop">');
    slot = 0; NotePane(props("c1"));
    slots[2] = { version: 2, body: "older" };
    const [drawer] = els("c1", (el) => typeof el.type === "function" && (el.type as { name?: string }).name === "Drawer");
    expect(drawer!.props.subtitle).toBe("Restoring saves this text as a new version; nothing is lost.");
    const [restore] = els("c1", (el) => el.type === "button" && text(el).includes("Restore this version"));
    (restore!.props.onClick as () => void)();
    expect(state.replaced).toEqual(["older"]);
  });
  it("opens the editor on a double click", () => {
    open("c1", undefined, "read");
    const [reading] = els("c1", (el) => typeof el.props.onDoubleClick === "function");
    (reading!.props.onDoubleClick as (e: unknown) => void)({ target: { closest: () => null } });
    expect(store.get("gizai.memory.mode")).toBe("edit");
  });
  it("can't link a mention in an archived note, and can in a note in Chief/", () => {
    open("c1", undefined, "read");
    const h = html("c1");
    const mentions = [...h.matchAll(/<div class="mem-mention"><div class="mem-row-line"><button class="mem-row" title="([^"]*)"[\s\S]*?(<button class="btn sm"[^>]*>)/g)].map((m) => [m[1], m[2]]);
    expect(mentions.map(([p]) => p).sort()).toEqual(["Chief/Archive/Lessons/Old lesson", "Chief/Flaky tests"]);
    const of = (p: string) => mentions.find(([x]) => x === p)![1]!;
    expect(of("Chief/Archive/Lessons/Old lesson")).toContain('disabled=""');
    expect(of("Chief/Archive/Lessons/Old lesson")).toContain('title="Chief/Archive/ is read only"');
    expect(of("Chief/Flaky tests")).not.toContain("disabled");
    expect(of("Chief/Flaky tests")).toContain('title="Make this a link to Use SQLite"');
  });
});
