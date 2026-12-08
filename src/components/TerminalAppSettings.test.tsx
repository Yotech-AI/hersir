// GA-417 QA: Settings → MCP servers → Terminal app (TerminalAppSettings, on GA-404's terminal_client_status and
// terminal_client_new_key). With a key: what it is, the key's fingerprint, when it was made and last used, and Make a new
// key. Without one: why, and Make a new key. Make a new key asks first, with the card's words; Cancel, Escape and a click
// beside the dialog make nothing; Make a new key in it calls terminal_client_new_key once and shows the new status and a
// line that the old key is refused. A failing command shows its error and the row stays usable. The card's texts are
// written out here word for word, not taken from src/lib/terminalApp.ts.
//
// Rendered to HTML on the server, so no data loads: the component's state is handed in, in the order of its useState calls
// (st, busy, err, asking, made). Buttons are used on the element tree with the hooks replaced (each setter records what it
// is given), and the api is mocked to see what is called.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { TerminalClientStatus } from "../types";

const queue: unknown[] = [];
let sets: unknown[][] | null = null;
const effects: (() => unknown)[] = [];
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    const v = queue.length ? queue.shift() : typeof init === "function" ? (init as () => unknown)() : init;
    if (!sets) return R.useState(v);
    const mine: unknown[] = [];
    sets.push(mine);
    return [v, (x: unknown) => mine.push(x)];
  }) as typeof R.useState;
  const useEffect = ((f: () => void, deps?: unknown[]) => (sets ? void effects.push(f) : R.useEffect(f, deps))) as typeof R.useEffect;
  const useRef = ((init: unknown) => (sets ? { current: init } : R.useRef(init))) as typeof R.useRef;
  return { ...R, default: { ...R, useState, useEffect, useRef }, useState, useEffect, useRef };
});

const calls: [string, unknown[]][] = [];
const answers: Record<string, (...a: unknown[]) => unknown> = {};
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => { calls.push([k, a]); return new Promise((ok) => ok(answers[k]?.(...a))); };
  }
  return out;
});

const { TerminalAppSettings } = await import("./TerminalAppSettings");
const { terminalText, onWindows } = await import("../lib/terminalApp");

// The card's texts, word for word.
const ASK_TEXT = "A hersir-tui that is open now reconnects with the new key; anything else with the old key is refused.";
const NEW = "Make a new key";

const FP = "3f9a1c0e5b7d2a64";
const MADE = new Date(2026, 10, 23, 14, 2).getTime(); // 23 Nov 2026, 14:02 local time
const USED = new Date(2026, 11, 8, 9, 15).getTime(); // 8 Dec 2026, 09:15
const status = (s: Partial<TerminalClientStatus> = {}): TerminalClientStatus => ({ fingerprint: FP, madeAt: MADE, lastUsedAt: USED, ...s });

const decode = (s: string) => s.replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&");
const text = (html: string) => decode(html.replace(/<[^>]+>/g, " ")).replace(/\s+/g, " ").trim();

type State = { st?: TerminalClientStatus | null; busy?: string; err?: string | null; asking?: boolean; made?: boolean };
const states = (s: State) => [s.st === undefined ? status() : s.st, s.busy ?? "", s.err ?? null, s.asking ?? false, s.made ?? false];
function render(s: State = {}) {
  queue.push(...states(s));
  try { return renderToStaticMarkup(<TerminalAppSettings />); } finally { queue.length = 0; }
}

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
type Button = { onClick: (e?: unknown) => unknown; disabled?: boolean; className?: string };
// the index of each state among the useState calls
const ST = 0, BUSY = 1, ERR = 2, ASKING = 3, MADE_NOW = 4;

/** The row as an element tree with state `s`; `got[i]` gets what the i-th useState's setter was given. */
function tree(s: State = {}) {
  sets = [];
  effects.length = 0;
  queue.push(...states(s));
  try {
    const t = expand(TerminalAppSettings());
    const got = sets;
    const fx = [...effects];
    const button = (name: string) => findAll(t, (p) => typeof p.onClick === "function" && label(p) === name) as Button[];
    const dialog = () => findAll(t, (p) => p.role === "alertdialog")[0] as { onKeyDown: (e: unknown) => void } | undefined;
    const scrim = () => findAll(t, (p) => p.className === "ask-scrim")[0] as { onMouseDown: (e: unknown) => void } | undefined;
    return { t, got, fx, button, dialog, scrim };
  } finally { sets = null; queue.length = 0; }
}
const settle = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  calls.length = 0;
  for (const k of Object.keys(answers)) delete answers[k];
});
afterEach(() => {
  vi.unstubAllGlobals();
});

describe("the section's text", () => {
  it("is Type hersir in a terminal. on Linux and macOS, and hersir-tui on Windows", () => {
    expect(terminalText(false)).toBe("Type hersir in a terminal.");
    expect(terminalText(true)).toBe("Type hersir-tui in a terminal.");
  });

  it("knows Windows by the web view's user agent", () => {
    vi.stubGlobal("navigator", { userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/131.0" });
    expect(onWindows()).toBe(true);
    expect(terminalText()).toBe("Type hersir-tui in a terminal.");
    vi.stubGlobal("navigator", { userAgent: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko)" });
    expect(onWindows()).toBe(false);
    expect(terminalText()).toBe("Type hersir in a terminal.");
    vi.stubGlobal("navigator", { userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)" });
    expect(terminalText()).toBe("Type hersir in a terminal.");
  });
});

describe("with a key", () => {
  it("shows the key's fingerprint, when it was made and last used, and Make a new key", () => {
    const html = render();
    const t = text(html);
    expect(t).toContain(`Key ${FP}`);
    expect(t).toContain("Made 23 Nov 2026, 14:02 · Last used 8 Dec 2026, 09:15");
    expect(t).toContain("The board, cards, runs and the Inbox, with the Chief beside them, live on this Hersir: the window and the terminal can be open at once.");
    expect(t).toContain("It is in your keychain only; Hersir keeps its fingerprint.");
    expect(html).toContain(`<button type="button" class="btn">${NEW}</button>`);
    expect(t).not.toContain("There is no key yet");
    expect(t).not.toContain(ASK_TEXT);
    expect(html).toContain('aria-label="Terminal app"');
    // the full date on hover
    expect(html).toMatch(/title="[^"]*November 2026[^"]*"/);
    expect(html).toMatch(/title="[^"]*December 2026[^"]*"/);
  });

  it("not used yet, and made without a time", () => {
    const t = text(render({ st: status({ lastUsedAt: null }) }));
    expect(t).toContain("Made 23 Nov 2026, 14:02 · Not used yet");
    expect(text(render({ st: status({ madeAt: null, lastUsedAt: null }) }))).toContain("Made · Not used yet");
  });
});

describe("without a key", () => {
  it("says why, with the Secret Service on Linux, and still offers Make a new key", () => {
    const html = render({ st: status({ fingerprint: null, madeAt: null, lastUsedAt: null }) });
    const t = text(html);
    expect(t).toContain("There is no key yet. Hersir makes it when it starts and keeps it in your keychain (on Linux that needs a Secret Service, such as gnome-keyring or KeePassXC).");
    expect(t).not.toContain("Key ");
    expect(t).not.toContain("Last used");
    expect(html).toContain(`<button type="button" class="btn">${NEW}</button>`);
  });
});

describe("loading", () => {
  it("says it is checking, with no button, and the first effect asks terminal_client_status", async () => {
    const t = text(render({ st: null, busy: "load" }));
    expect(t).toBe("Checking the terminal key…");
    vi.stubGlobal("window", { addEventListener: () => {}, removeEventListener: () => {} });
    answers.terminalClientStatus = () => status();
    const { fx, got } = tree({ st: null, busy: "load" });
    for (const f of fx) f();
    await settle();
    expect(calls.map((c) => c[0])).toEqual(["terminalClientStatus"]);
    expect(got[ST]).toEqual([status()]);
    expect(got[BUSY]).toEqual(["load", ""]);
  });

  it("back in the window (focus), it asks the status again for when hersir-tui last used the key, but not while busy", async () => {
    const on: Record<string, () => void> = {};
    vi.stubGlobal("window", { addEventListener: (n: string, f: () => void) => { on[n] = f; }, removeEventListener: () => {} });
    const later = status({ lastUsedAt: USED + 3_600_000 });
    answers.terminalClientStatus = () => later;
    const idle = tree();
    // the effects: alive, load, focus
    idle.fx[2]();
    on.focus();
    await settle();
    expect(calls.map((c) => c[0])).toEqual(["terminalClientStatus"]);
    expect(idle.got[ST]).toEqual([later]);

    calls.length = 0;
    const busy = tree({ busy: "new" });
    busy.fx[2]();
    on.focus();
    await settle();
    expect(calls).toEqual([]);
  });

  it("a failing status shows its error and Try again, which asks again", async () => {
    const html = render({ st: null, err: "The keychain is locked" });
    expect(text(html)).toContain("The keychain is locked");
    expect(html).toContain('role="alert"');
    expect(html).toContain('<button type="button" class="btn sm">Try again</button>');
    answers.terminalClientStatus = () => status();
    const { button, got } = tree({ st: null, err: "The keychain is locked" });
    button("Try again")[0].onClick();
    await settle();
    expect(calls.map((c) => c[0])).toEqual(["terminalClientStatus"]);
    expect(got[ST]).toEqual([status()]);
  });
});

describe("Make a new key asks first", () => {
  it("its button opens the question and calls nothing", async () => {
    const { button, got } = tree();
    expect(button(NEW)).toHaveLength(1);
    button(NEW)[0].onClick();
    await settle();
    expect(got[ASKING]).toEqual([true]);
    expect(calls).toEqual([]);
  });

  it("the question has the card's words, focus starts on Cancel, and Make a new key is the danger button", () => {
    const html = render({ asking: true });
    expect(html).toContain('role="alertdialog"');
    expect(text(html)).toContain(`Make a new key? ${ASK_TEXT}`);
    expect(html).toContain('<button type="button" class="btn danger">Make a new key</button>');
    expect(html).toContain('<button type="button" class="btn ghost">Cancel</button>');
  });

  it("Cancel, Escape and a click beside it make nothing", async () => {
    const a = tree({ asking: true });
    a.button("Cancel")[0].onClick();
    expect(a.got[ASKING]).toEqual([false]);

    const b = tree({ asking: true });
    const stop = { key: "Escape", preventDefault: () => {}, stopPropagation: () => {} };
    b.dialog()!.onKeyDown(stop);
    expect(b.got[ASKING]).toEqual([false]);

    const c = tree({ asking: true });
    const scrimEl = {};
    c.scrim()!.onMouseDown({ target: scrimEl, currentTarget: scrimEl });
    expect(c.got[ASKING]).toEqual([false]);
    // a click inside the dialog isn't one beside it
    const d = tree({ asking: true });
    d.scrim()!.onMouseDown({ target: {}, currentTarget: {} });
    expect(d.got[ASKING]).toEqual([]);

    await settle();
    expect(calls).toEqual([]);
  });

  it("Make a new key in the question calls terminal_client_new_key once, then shows the new key and that the old one is refused", async () => {
    const fresh = status({ fingerprint: "a1b2c3d4e5f60718", madeAt: USED + 60_000, lastUsedAt: null });
    answers.terminalClientNewKey = () => fresh;
    const { button, got } = tree({ asking: true });
    const make = button(NEW).find((b) => b.className === "btn danger")!;
    make.onClick();
    await settle();
    expect(calls).toEqual([["terminalClientNewKey", []]]);
    expect(got[ASKING]).toEqual([false]);
    expect(got[BUSY]).toEqual(["new", ""]);
    expect(got[ST]).toEqual([fresh]);
    expect(got[MADE_NOW]).toEqual([false, true]);
    expect(got[ERR]).toEqual([null]);

    const t = text(render({ st: fresh, made: true }));
    expect(t).toContain("Key a1b2c3d4e5f60718");
    expect(t).toContain("Not used yet");
    expect(t).toContain("A new key is in your keychain. The old one is refused from now on.");
  });

  it("while it makes the key, its button says so and is off", () => {
    const html = render({ busy: "new" });
    expect(html).toContain('<button type="button" class="btn" disabled="">Making a new key…</button>');
  });

  it("a failing new key shows its error, asks the status again, and leaves the row usable", async () => {
    answers.terminalClientNewKey = () => { throw new Error("no Secret Service"); };
    answers.terminalClientStatus = () => status();
    const { button, got } = tree({ asking: true });
    button(NEW).find((b) => b.className === "btn danger")!.onClick();
    await settle();
    await settle();
    expect(calls.map((c) => c[0])).toEqual(["terminalClientNewKey", "terminalClientStatus"]);
    expect(String(got[ERR].find((e) => e))).toContain("no Secret Service");
    expect(got[MADE_NOW]).toEqual([false]);
    expect(got[BUSY]).toEqual(["new", ""]);

    const html = render({ err: "Error: no Secret Service" });
    expect(text(html)).toContain("no Secret Service");
    expect(html).toContain(`<button type="button" class="btn">${NEW}</button>`);
  });
});
