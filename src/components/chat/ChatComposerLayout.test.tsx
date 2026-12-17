// GA-83: the chat composer is one box, like Claude's. HT-40 (Figma hersir-slim, frame 01 15:162) made it one row, which the
// board's box and a Coordinator's keep: + on the left (36 square, no line), the text in the middle (one line high when
// empty, growing to 200px), and a round Send (36, the accent) on the right. HT-53 made the chat's own box taller while empty,
// like Claude's: files you add at the top, then the text across the box (two lines of room when empty, from the text's line
// height, so about 112 high at the chat's 16px), and at the box's foot a row with + on the left and Send on the right; Stop
// sits beside Send while the Chief answers (HT-63: Send, not Queue, as the message goes into that answer). The chat's box has a class of its own (composer-tall), so the
// shared rules stay the board's and a Coordinator's. HT-65 (like T3 Code): the pill with the Chief's model and effort
// (RunsOnPill, the picker) replaced Runs on; under the box a quiet row (28 high, 6 under it, 12, --text-3) has the @ hint,
// no Enter or Shift Enter tips. HT-97: the pill left the box's row for that quiet row, on its right, small (24 high, 12 in
// the hint's colour) in a group of its own (composer-pills); in the box stay only +, Stop and Send. A click in the box around the text,
// or on the hint under it, puts the cursor in it. HT-123: in the Chief chat the pills became one trigger, "Chief · C Opus 5.5"
// (RunsOnPanel, which the Composer gets as `runsOn`), in the same place. Rendered to HTML on the server; Composer and the
// trigger are taken from the elements ChatThread returns when called as a function with plain stand-ins for React's hooks,
// then rendered with the props each case needs.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { DependencyList, EffectCallback, ReactElement } from "react";
import type { ChatCli, Member } from "../../types";
import { CAN_NOTHING } from "../../lib/clis";

vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
// Calling a component as a function: useState gives its initial value, effects don't run, refs are plain objects.
// GA-190: the text being typed is the composer's own state (its first useState); `typed` stands in for it.
const fake = vi.hoisted(() => ({ on: false, typed: null as string | null }));
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    if (!fake.on) return R.useState(init);
    if (init === "" && fake.typed !== null) { const t = fake.typed; fake.typed = null; return [t, () => {}]; }
    return [typeof init === "function" ? (init as () => unknown)() : init, () => {}];
  }) as typeof R.useState;
  const useEffect = ((effect: EffectCallback, deps?: DependencyList) => (fake.on ? undefined : R.useEffect(effect, deps))) as typeof R.useEffect;
  const useLayoutEffect = ((effect: EffectCallback, deps?: DependencyList) => (fake.on ? undefined : R.useLayoutEffect(effect, deps))) as typeof R.useLayoutEffect;
  const useRef = ((init: unknown) => (fake.on ? { current: init } : R.useRef(init))) as typeof R.useRef;
  // GA-176: ChatThread keeps its groups and note actions between renders; called as a function, each is simply made.
  const useMemo = ((make: () => unknown, deps: DependencyList) => (fake.on ? make() : R.useMemo(make, deps))) as typeof R.useMemo;
  const useCallback = ((f: unknown, deps: DependencyList) => (fake.on ? f : R.useCallback(f as () => void, deps))) as typeof R.useCallback;
  const useImperativeHandle = ((ref: unknown, make: () => unknown, deps?: DependencyList) => (fake.on ? undefined : R.useImperativeHandle(ref as never, make as never, deps))) as typeof R.useImperativeHandle;
  // GA-328: the window's workspace (lib/hosts.ts useWorkspace) is a store: its snapshot as it is
  const useSyncExternalStore = ((subscribe: never, snapshot: () => unknown, server?: () => unknown) => (fake.on ? snapshot() : R.useSyncExternalStore(subscribe, snapshot, server))) as typeof R.useSyncExternalStore;
  const hooks = { useState, useEffect, useLayoutEffect, useRef, useMemo, useCallback, useImperativeHandle, useSyncExternalStore };
  return { ...R, ...hooks, default: { ...R, ...hooks } };
});
// GA-190: the thread's list draws only the groups in sight (@tanstack/react-virtual); with no messages here it draws none,
// and its hooks aren't among the stand-ins above.
vi.mock("@tanstack/react-virtual", () => ({
  useVirtualizer: () => ({ getVirtualItems: () => [], getTotalSize: () => 0, measureElement: () => {} }),
}));
vi.mock("./useChat", () => ({
  useChat: () => ({ messages: [], draft: "", tool: null, working: false, queue: [], error: null, setWorking: () => {} }),
}));

const { ChatThread } = await import("./ChatThread");
const { clearDraft, saveDraft } = await import("../../lib/drafts");

const lead = (status = "active") => ({ actorId: "lead", name: "Team Lead", kind: "agent", roleKey: "lead", handle: "lead", status, isLead: false,
  allowedTools: [], chatEnabled: true }) as Member;
const CLIS: ChatCli[] = [
  { id: "claude_code", name: "Claude Code", kind: "claude_code", can: CAN_NOTHING },
  { id: "cc2", name: "Claude Code 2", kind: "claude_code", can: CAN_NOTHING },
  { id: "codex", name: "Codex", kind: "codex", problem: "the chat runs on Claude Code only", can: CAN_NOTHING },
];

// A tree of elements: what a component returned, with the elements in its props (children) too.
type El = { type: unknown; props: Record<string, unknown> };
const isEl = (x: unknown): x is El => !!x && typeof x === "object" && "type" in x && "props" in x;
function elements(node: unknown, out: El[] = []): El[] {
  if (Array.isArray(node)) node.forEach((n) => elements(n, out));
  else if (isEl(node)) { out.push(node); Object.values(node.props).forEach((v) => elements(v, out)); }
  return out;
}
function call<P>(component: (p: P) => unknown, props: P): El[] {
  fake.on = true;
  try { return elements(component(props)); } finally { fake.on = false; }
}

type Props = Record<string, unknown>;
/** HT-123: what the Composer hands the trigger: the projects named with @, their picks and how to pick. */
type RunsOnFn = (projects: { keys: readonly string[]; picks: Record<string, unknown>; onPick: (key: string, line: unknown) => void }) => El;
const NONE_NAMED = { keys: [] as string[], picks: {}, onPick: () => {} };
/** The Chief chat's Composer: the one with the trigger under its box (`runsOn`). */
const chiefComposer = (els: El[]) => els.find((e) => typeof e.type === "function" && "runsOn" in e.props)!;
const composerEl = chiefComposer(call(ChatThread, { threadId: "c1", agent: lead() }));
const Composer = composerEl.type as (p: Props) => ReactElement;
const trigger = (composerEl.props.runsOn as RunsOnFn)(NONE_NAMED);
const Trigger = trigger.type as (p: Props) => ReactElement;
/** A stand-in for the trigger, to see where the Composer puts it. */
const HERE = () => <span className="picker-here" />;
const composer = (over: Props = {}) => renderToStaticMarkup(<Composer {...composerEl.props} runsOn={HERE} {...over} />);
/** The composer with `typed` in its text box (GA-190: the text is its own state, so it is called with the stand-ins). */
function composerTyped(typed: string, over: Props = {}) {
  fake.on = true;
  fake.typed = typed;
  let el: ReactElement;
  try { el = Composer({ ...composerEl.props, runsOn: HERE, ...over }); } finally { fake.on = false; fake.typed = null; }
  return renderToStaticMarkup(el);
}
const OPUS_HIGH = { cli: "claude_code", model: "claude-opus-5-5", effort: "high" };
const pill = (over: Props) => renderToStaticMarkup(
  <Trigger chief={{ value: OPUS_HIGH, onPick: () => Promise.resolve() }} coordinators={null} clis={CLIS} projects={NONE_NAMED} {...over} />);

/** Where `needle` first is in `html`, after `from`; -1 when it isn't there. */
const at = (html: string, needle: string, from = 0) => html.indexOf(needle, from);
/** Where the tag holding `needle` (an attribute) opens. */
const tagOf = (html: string, needle: string, from = 0) => html.lastIndexOf("<", at(html, needle, from));
/** True when the position `pos` lies inside the element that opens at `start` (a div): more divs opened than closed. */
function inside(html: string, start: number, pos: number): boolean {
  const between = html.slice(start, pos);
  return (between.match(/<div[\s>]/g) ?? []).length > (between.match(/<\/div>/g) ?? []).length;
}
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();

/** Where the element that opens at `start` (a div) closes: the end of its closing tag. */
function closeOf(html: string, start: number): number {
  const re = /<div[\s>]|<\/div>/g;
  re.lastIndex = start;
  let depth = 0;
  for (let m = re.exec(html); m; m = re.exec(html)) {
    depth += m[0] === "</div>" ? -1 : 1;
    if (depth === 0) return m.index + m[0].length;
  }
  return -1;
}

describe("the chat's composer is one tall box, with the text across it and a row with + and Send at its foot, and a quiet row under it (GA-83, HT-53)", () => {
  const page = renderToStaticMarkup(<ChatThread threadId="c1" agent={lead()} />);
  const box = at(page, '<div class="composer-box composer-tall"');
  const boxEnd = closeOf(page, box);
  const input = at(page, '<div class="composer-input composer-actions"', box);

  it("has the text first in the box, across it, then a row at the box's foot: + on the left and a round Send on the right", () => {
    expect(box).toBeGreaterThan(-1);
    // the text is the box's first child (no files added), not in the row
    expect(page.slice(box)).toMatch(/^<div class="composer-box composer-tall"><div class="md-editor composer-editor">/);
    const editor = at(page, 'class="md-editor composer-editor"', box);
    expect(input).toBeGreaterThanOrEqual(closeOf(page, tagOf(page, 'class="md-editor composer-editor"', box)));
    expect(input).toBeLessThan(boxEnd);
    const inputEnd = closeOf(page, input);
    // the row is the box's last child
    expect(page.slice(inputEnd, boxEnd)).toBe("</div>");
    expect(inside(page, input, editor)).toBe(false);
    const order = ['aria-label="Add files or link an item"', 'aria-label="Send"'].map((n) => at(page, n, input));
    expect([...order].sort((a, b) => a - b)).toEqual(order);
    for (const p of order) { expect(p).toBeGreaterThan(input); expect(p).toBeLessThan(inputEnd); }
    expect(page).toMatch(/<button type="button" class="btn ghost icon-only composer-plus" aria-label="Add files or link an item"/);
    expect(page).toMatch(/<button class="btn primary icon-only composer-send" disabled="" aria-label="Send" title="Send \(Enter\)">/);
    // the chat's box has a class of its own: the shared one-row box (the board's, a Coordinator's) isn't in it
    expect(page).not.toContain('<div class="composer-box"');
    expect(page).not.toContain('<div class="composer-input">');
    // no hint or other row inside the box, and no Runs on anywhere (HT-65: the pill took its place)
    expect(page.slice(box, boxEnd)).not.toContain("composer-hint");
    expect(page.slice(box, boxEnd)).not.toContain("composer-foot");
    expect(page).not.toContain('aria-label="Runs on"');
  });

  it("has the placeholder 'Ask the Chief. @ names a project' (HT-9's words)", () => {
    const placeholder = call(Composer, { ...composerEl.props, runsOn: undefined }).find((e) => e.props.ariaLabel === "Message the Chief")?.props.placeholder;
    expect(placeholder).toBe("Ask the Chief. @ names a project");
  });

  it("puts the @ hint on the left of a quiet row right under the box and the pills on its right: no Enter or Shift Enter tips, no Runs on (HT-65, HT-97)", () => {
    expect(page.match(/class="composer-hint"/g)).toHaveLength(1);
    expect(page.match(/class="composer-foot"/g)).toHaveLength(1);
    expect(page.match(/class="composer-pills"/g)).toHaveLength(1);
    expect(page).not.toContain("composer-row");
    // the row is the box's next sibling: nothing between the box's end and it
    expect(page.slice(boxEnd)).toMatch(/^<div class="composer-foot">/);
    const foot = page.slice(boxEnd, closeOf(page, boxEnd));
    // the hint first (on the left), then the pills' group as the row's last child (on the right)
    expect(foot).toMatch(/^<div class="composer-foot"><div class="composer-hint"><span><span class="kbd">@<\/span> links a task, project, client or agent<\/span><\/div><div class="composer-pills">/);
    const pills = at(foot, '<div class="composer-pills">');
    expect(foot.slice(closeOf(foot, pills))).toBe("</div>");
    expect(text(foot)).toBe("@ links a task, project, client or agent Chief · C Default");
    expect(foot).not.toContain("Enter");
    expect(foot).not.toContain('aria-label="Runs on"');
  });

  it("puts the one trigger with the Chief's line under the box, right of the @ hint, once; none in the box's row (HT-65, HT-97, HT-123)", () => {
    const inputEnd = closeOf(page, input);
    expect(page.match(/class="runs-on-trigger"/g)).toHaveLength(1);
    // HT-123: no pills any more in the Chief chat: not the Chief's, the Coordinators' or a project's
    expect(page).not.toContain("runs-on-pill");
    expect(page.slice(input, inputEnd)).not.toContain("runs-on-trigger");
    const foot = at(page, '<div class="composer-foot">');
    const pills = at(page, '<div class="composer-pills">', foot);
    const p = at(page, '<div class="runs-on-trigger"', foot);
    expect(p).toBeGreaterThan(at(page, 'class="composer-hint"', foot));
    expect(inside(page, pills, p)).toBe(true);
    expect(p).toBeGreaterThan(closeOf(page, tagOf(page, 'class="composer-hint"', foot)));
    // inside the box's row stay only + and Send
    expect(at(page, 'aria-label="Send"', input)).toBeLessThan(inputEnd);
    expect(page.slice(input, inputEnd).match(/<button/g)).toHaveLength(2);
    // HT-123: "Chief · " and the line, its title what the Chief answers on and when a change applies
    expect(page.slice(p)).toMatch(/^<div class="runs-on-trigger" data-who="chief"><button type="button" class="btn ghost runs-on-trigger-btn" title="What the Chief answers on: Claude Code · Default\. A change applies from the next message" aria-haspopup="dialog" aria-expanded="false"/);
    // the lead here names no line: the built-in Claude Code on its own model and effort
    expect(text(page.slice(p, closeOf(page, p)))).toBe("Chief · C Default");
  });

  it("shows files you added as removable chips at the top of the box, above the text and its row", () => {
    // HT-85: the files are the composer's own, from its draft when it is drawn
    saveDraft(composerEl.props.draftKey as string, { text: "", files: ["/home/you/invoice 2026.pdf"], pasted: [] });
    const html = composer();
    clearDraft(composerEl.props.draftKey as string);
    const start = at(html, '<div class="composer-box composer-tall"');
    const chips = at(html, '<ul class="files compact"');
    expect(chips).toBeGreaterThan(start);
    expect(chips).toBeLessThan(at(html, '<div class="composer-input composer-actions"'));
    expect(chips).toBeLessThan(at(html, "composer-editor"));
    expect(at(html, "composer-editor")).toBeLessThan(at(html, '<div class="composer-input composer-actions"'));
    expect(inside(html, start, chips)).toBe(true);
    expect(html).toContain('aria-label="Remove invoice 2026.pdf"');
  });

  it("puts the trigger it is given under the box, in the pills right of the @ hint, not in the box's row (HT-65, HT-97, HT-123)", () => {
    const html = composer();
    const row = at(html, '<div class="composer-input composer-actions"');
    const foot = at(html, '<div class="composer-foot"');
    expect(html.slice(row, closeOf(html, row))).not.toContain("picker-here");
    expect(at(html, 'aria-label="Send"')).toBeLessThan(foot);
    const here = at(html, 'class="picker-here"');
    expect(here).toBeGreaterThan(foot);
    expect(here).toBeGreaterThan(at(html, 'class="composer-hint"', foot));
    expect(inside(html, at(html, '<div class="composer-pills">', foot), here)).toBe(true);
  });

  it("without a pill has no pills' group under the box: the @ hint alone (HT-97)", () => {
    const html = composer({ runsOn: undefined });
    expect(html).not.toContain("composer-pills");
    const foot = at(html, '<div class="composer-foot"');
    expect(text(html.slice(foot, closeOf(html, foot)))).toBe("@ links a task, project, client or agent");
  });

  it("while the Chief answers: Stop and Send take Send's place in the box's row, after +, only Stop without text (HT-63)", () => {
    const typed = composerTyped("and one more thing", { working: true });
    // HT-65: the row under the box keeps the @ hint, also while it answers; HT-97: and the pills on its right
    expect(text(typed.slice(tagOf(typed, 'class="composer-hint"'), closeOf(typed, tagOf(typed, 'class="composer-hint"'))))).toBe("@ links a task, project, client or agent");
    const row = at(typed, '<div class="composer-input composer-actions"');
    const rowEnd = closeOf(typed, row);
    expect(at(typed, "composer-editor")).toBeLessThan(row);
    const stop = at(typed, 'class="btn stop-btn"');
    expect(stop).toBeGreaterThan(at(typed, 'aria-label="Add files or link an item"', row));
    expect(stop).toBeLessThan(rowEnd);
    expect(typed.slice(row, rowEnd)).not.toContain("picker-here");
    expect(at(typed, 'class="picker-here"')).toBeGreaterThan(at(typed, '<div class="composer-foot"'));
    // HT-63: the message goes into the answer under way, so the button says Send, and its tooltip when the Chief reads it
    const send = at(typed, 'aria-label="Send"');
    expect(send).toBeGreaterThan(stop);
    expect(send).toBeLessThan(rowEnd);
    expect(typed).toMatch(/<button class="btn primary icon-only composer-send" aria-label="Send" title="Send: the Chief reads it at its next step \(Enter\)">/);
    expect(typed).not.toContain("Queue");
    // and the text box says so
    expect(call(Composer, { ...composerEl.props, runsOn: undefined, working: true }).find((e) => e.props.ariaLabel === "Message the Chief")?.props.placeholder)
      .toBe("Message the Chief. It reads it at its next step");
    const empty = composerTyped("", { working: true });
    expect(empty).toContain('class="btn stop-btn"');
    expect(empty).not.toContain('aria-label="Send"');
  });

  it("is off while the Team Lead is paused: the box, + and Send", () => {
    const html = renderToStaticMarkup(<ChatThread threadId="c1" agent={lead("paused")} />);
    expect(html).toContain('class="composer-box composer-tall disabled"');
    expect(html).toMatch(/class="btn ghost icon-only composer-plus" disabled=""/);
    expect(html).toMatch(/<button class="btn primary icon-only composer-send" disabled="" aria-label="Send"/);
    expect(html).toContain('class="md-editor composer-editor disabled"');
    // Send stays off with text typed, too
    expect(composerTyped("hello", { disabled: true })).toMatch(/<button class="btn primary icon-only composer-send" disabled="" aria-label="Send"/);
  });
});

describe("the one trigger where the pills were, under the box (HT-65, HT-97, HT-123)", () => {
  type Chief = { value: unknown; onPick: unknown };
  it("is RunsOnPanel with the chat's line for the Chief, the CLIs from Settings and the projects the Composer hands it", () => {
    const chief = trigger.props.chief as Chief;
    expect(chief.value).toEqual({ cli: "claude_code", model: null, effort: null });
    expect(typeof chief.onPick).toBe("function");
    expect(trigger.props.clis).toEqual([]);
    // no Coordinator here: no Coordinators' row
    expect(trigger.props.coordinators).toBeNull();
    const named = { keys: ["HT"], picks: {}, onPick: () => {} };
    expect((composerEl.props.runsOn as RunsOnFn)(named).props.projects).toBe(named);
    // the Composer keeps the picks: the chat's box has `picks`, and no pills of its own
    expect(composerEl.props.picks).toBe(true);
    expect(composerEl.props).not.toHaveProperty("picker");
    expect(composerEl.props).not.toHaveProperty("coordinators");
  });

  it("before the first message shows the Chief's own line, the agent's Runs on, model and effort", () => {
    const own = { ...lead(), adapter: "cc2", model: "claude-sonnet-5-5", effort: "medium" } as Member;
    const el = chiefComposer(call(ChatThread, { threadId: null, agent: own }));
    expect(((el.props.runsOn as RunsOnFn)(NONE_NAMED).props.chief as Chief).value).toEqual({ cli: "cc2", model: "claude-sonnet-5-5", effort: "medium" });
  });

  it("shows 'Chief ·', the CLI's letter, the model in words and a caret: 'Chief · C Opus 5.5', the effort only in its title", () => {
    const html = pill({});
    expect(text(html)).toBe("Chief · C Opus 5.5");
    expect(html).toContain('<span class="runs-on-trigger-who">Chief ·</span><span class="sb-cli" aria-hidden="true">C</span><span class="runs-on-trigger-text">Opus 5.5</span>');
    expect(html).toContain("lucide-chevron-down");
    expect(html).toContain('aria-label="Chief: Claude Code, Opus 5.5 · High"');
    expect(html).toContain('title="What the Chief answers on: Claude Code · Opus 5.5 · High. A change applies from the next message"');
  });
});

describe("a click in the box around the text, or on the tips under it (GA-83, HT-40)", () => {
  // The onMouseDown of the box or of the row under it, with a stand-in for the editor and for the element clicked (its
  // closest() answers for the selectors of the elements it is in).
  const press = (within: string[], over: Props = {}, where: "composer-box" | "composer-foot" = "composer-box") => {
    const focus = vi.fn();
    const els = call(Composer, { ...composerEl.props, runsOn: undefined, editor: { current: { focus } }, ...over });
    const el = els.find((e) => typeof e.props.className === "string" && (e.props.className as string).split(" ")[0] === where)!;
    expect(el).toBeDefined();
    const preventDefault = vi.fn();
    const target = { closest: (sel: string) => (sel.split(",").some((s) => within.includes(s.trim())) ? {} : null) };
    (el.props.onMouseDown as (e: unknown) => void)({ target, preventDefault });
    return { focused: focus.mock.calls.length > 0, prevented: preventDefault.mock.calls.length > 0 };
  };

  it("on the box's edges or on the tips in the row under it puts the cursor in the text", () => {
    expect(press([])).toEqual({ focused: true, prevented: true });
    expect(press([], {}, "composer-foot")).toEqual({ focused: true, prevented: true });
  });
  it("in the room between + and Send, in the row at the box's foot (HT-53), puts the cursor in the text too", () => {
    expect(press([".composer-input", ".composer-actions"])).toEqual({ focused: true, prevented: true });
  });
  it("on a control (+, Send, Stop, Runs on, a file's Remove, the + menu) or in the text itself does nothing more", () => {
    for (const within of [["button"], ["select"], ["label"], ["a"], [".md-editor"], [".pop"]]) expect(press(within)).toEqual({ focused: false, prevented: false });
    // Runs on, in the row under the box
    expect(press(["select"], {}, "composer-foot")).toEqual({ focused: false, prevented: false });
  });
  it("does nothing while the Team Lead is paused", () => {
    expect(press([], { disabled: true })).toEqual({ focused: false, prevented: false });
    expect(press([], { disabled: true }, "composer-foot")).toEqual({ focused: false, prevented: false });
  });
});

// Vitest hands a .css file back empty, even with ?raw, so the stylesheet is read from disk. node:fs comes in through a
// computed specifier: the build type-checks tests without Node's types.
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const componentsCss: string = fs.readFileSync(new URL("../../styles/components.css", import.meta.url), "utf8");
/** The declarations of the first block whose selector is exactly `selector`. */
function rule(selector: string): Map<string, string> {
  const start = componentsCss.indexOf(`\n${selector} {`);
  if (start < 0) throw new Error(`no ${selector} block`);
  const body = componentsCss.slice(componentsCss.indexOf("{", start) + 1, componentsCss.indexOf("}", start)).replace(/\/\*[\s\S]*?\*\//g, "");
  const out = new Map<string, string>();
  for (const m of body.matchAll(/([\w-]+)\s*:\s*([^;]+);/g)) out.set(m[1] ?? "", (m[2] ?? "").trim());
  return out;
}
const px = (v: string) => v.split(/\s+/).map((p) => parseFloat(p));
/** A selector list's selectors, each with its spaces made single, sorted. */
const partsOf = (sel: string) => sel.split(",").map((p) => p.trim().replace(/\s+/g, " ")).filter(Boolean).sort();
/** HT-58: the chat's text box (the Chief's, composer-tall, and a Coordinator's, coord-composer: the same composer) hides its
 *  scroll bar: scrollbar-width for Firefox and newer WebKit, ::-webkit-scrollbar for WebKitGTK and macOS's WebKit. */
const NO_SCROLLBAR = [".composer-tall .composer-editor .cm-scroller", ".coord-composer .composer-editor .cm-scroller"].sort();
const NO_WEBKIT_SCROLLBAR = NO_SCROLLBAR.map((s) => `${s}::-webkit-scrollbar`);

describe("the composer's styles (GA-83, HT-40, HT-53)", () => {
  it("make the shared box's empty text (the board's, a Coordinator's) one line high; it grows to 200px, then scrolls", () => {
    const content = rule(".composer-editor .cm-content");
    expect(parseFloat(content.get("min-height") ?? "")).toBeCloseTo(parseFloat(content.get("line-height") ?? ""), 5);
    expect(content.get("min-height")).toMatch(/em$/);
    expect(rule(".composer-editor .cm-editor").get("max-height")).toBe("200px");
    expect(rule(".composer-editor .cm-scroller").get("overflow-y")).toBe("auto");
  });

  it("make the shared box (the board's, a Coordinator's) 50 high for one line: a faint 1px outline, padding 8, and a row as high as + and Send (32), radius 16 on --raised (T3 Code's card)", () => {
    const box = rule(".composer-box");
    expect(box.get("border")).toBe("1px solid color-mix(in srgb, var(--text) 9%, transparent)");
    expect(box.get("border-radius")).toBe("16px");
    expect(box.get("background")).toBe("var(--raised)");
    expect(box.get("padding")).toBe("8px");
    const plus = rule(".composer-input .btn.composer-plus");
    const send = rule(".composer-input .btn.composer-send");
    expect([plus.get("width"), plus.get("height"), send.get("width"), send.get("height")]).toEqual(["32px", "32px", "32px", "32px"]);
    // the text: one line (1.5em at the chat's 16px = 24) and 4 above and under it, so it sits in the middle of the 32 row
    const ed = rule(".composer-input > .composer-editor");
    expect(ed.get("flex")).toBe("1");
    const [padY] = px(ed.get("padding") ?? "");
    const line = parseFloat(rule(".composer-editor .cm-content").get("line-height") ?? "") * 16;
    expect(line + 2 * padY!).toBe(32);
    expect(1 + 8 + 32 + 8 + 1).toBe(50);
    // the row: the buttons stay at its foot as the text grows
    const row = rule(".composer-input");
    expect(row.get("display")).toBe("flex");
    expect(row.get("align-items")).toBe("flex-end");
    // focus brightens the outline, with no accent ring (T3 Code's)
    expect(rule(".composer-box:focus-within").get("border-color")).toBe("color-mix(in srgb, var(--text) 18%, transparent)");
    expect(rule(".composer-box:focus-within").get("box-shadow")).toBeUndefined();
  });

  // HT-53: the chat's own box (composer-tall), taller while empty like Claude's.
  it("make the chat's empty box about 108 high at 16px: two lines of room for the text, from its line height, above the row with + and Send", () => {
    const tall = rule(".composer-tall .composer-editor .cm-content");
    const m = /^calc\(([\d.]+)em \+ ([\d.]+)px\)$/.exec(tall.get("min-height") ?? "");
    expect(m).not.toBeNull();
    const [em, extra] = [parseFloat(m![1]!), parseFloat(m![2]!)];
    const [padTop, , padBottom] = px(tall.get("padding") ?? "");
    const lineEm = parseFloat(rule(".composer-editor .cm-content").get("line-height") ?? "");
    const gap = parseFloat(rule(".composer-box.composer-tall").get("gap") ?? "");
    const shared = rule(".composer-box");
    const pad = parseFloat(shared.get("padding") ?? "");
    const button = parseFloat(rule(".composer-input .btn.composer-send").get("height") ?? "");
    /** The empty box's height at a chat text size: its border and padding, the text's room (CodeMirror's content is border-box,
     *  so its min-height holds its padding), the gap and the row of 32px buttons. */
    const emptyBox = (fs: number) => 1 + pad + (em * fs + extra) + gap + button + pad + 1;
    // two lines of room for the text when empty: the min-height without its padding is two of its lines
    for (const fs of [14, 16, 20]) expect(em * fs + extra - padTop! - (padBottom ?? 0)).toBeCloseTo(2 * lineEm * fs, 5);
    // at the default 16px: 1 + 8 + 54 + 4 + 32 + 8 + 1 = 108, between 100 and 125
    expect(emptyBox(16)).toBe(108);
    expect(emptyBox(16)).toBeGreaterThanOrEqual(100);
    expect(emptyBox(16)).toBeLessThanOrEqual(125);
    // it follows the chat text size (Settings → Appearance): em, not px
    expect(emptyBox(20)).toBeGreaterThan(emptyBox(16));
    // the placeholder on the first line at the top left: little room above the text, and none on its left beyond the padding
    expect(padTop).toBeLessThanOrEqual(8);
    // the text grows to 200px and then scrolls, as the shared box's
    expect(rule(".composer-editor .cm-editor").get("max-height")).toBe("200px");
    expect(rule(".composer-editor .cm-scroller").get("overflow-y")).toBe("auto");
  });

  it("keep the chat's text its own height, never scrolling sideways (WebKit's odd space at the top), and the row's + left and Send right", () => {
    expect(rule(".composer-tall > .composer-editor").get("flex")).toBe("none");
    // a sideways scrollbar in the editor's first layout left the box 10px taller in WebKit (HT-53's odd space)
    expect(rule(".composer-tall .composer-editor .cm-scroller").get("overflow-x")).toBe("hidden");
    const row = rule(".composer-tall > .composer-actions");
    expect(row.get("align-items")).toBe("center");
    // the item after +'s menu (Send, or Stop then Send) goes to the right
    expect(rule(".composer-tall > .composer-actions > .pop-wrap + *").get("margin-left")).toBe("auto");
    // the shared row is still a flex row, so the row at the foot is too
    expect(rule(".composer-input").get("display")).toBe("flex");
  });

  it("give only the chat's box the tall rules: every rule for it names composer-tall, and the shared rules are as HT-40 left them", () => {
    const selectors = [...componentsCss.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/(^|\})\s*([^{}]+)\{/g)].map((m) => (m[2] ?? "").trim());
    const tallRules = selectors.filter((sel) => sel.includes("composer-tall"));
    expect(tallRules.length).toBeGreaterThanOrEqual(5);
    // HT-58: the two rules that hide the text box's scroll bar are a Coordinator's box's too (it is the same composer), and
    // hide the scroll bar and nothing more (the HT-58 tests below pin them). Every other rule for the chat's box names
    // composer-tall only.
    const hideRules = [NO_SCROLLBAR, NO_WEBKIT_SCROLLBAR].map((p) => p.join(","));
    const others = tallRules.filter((sel) => !hideRules.includes(partsOf(sel).join(",")));
    expect(others.length).toBe(tallRules.length - 2);
    for (const sel of others) for (const part of sel.split(",")) expect(part.trim()).toMatch(/^(\.composer-box)?\.composer-tall\b/);
    expect(rule(".composer-input > .composer-editor").get("flex")).toBe("1");
    expect(rule(".composer-input > .composer-editor").get("padding")).toBe("4px 0");
    expect(rule(".composer-editor .cm-content").get("min-height")).toBe("1.5em");
    expect(rule(".composer-box").get("gap")).toBe("8px");
  });

  it("make + a 32 square with no line, its icon in --text-2, and Send 32 round in the accent with the icon in --on-accent", () => {
    const plus = rule(".composer-input .btn.composer-plus");
    expect(plus.get("color")).toBe("var(--text-2)");
    expect(plus.has("border")).toBe(false);
    expect(plus.has("border-color")).toBe(false);
    expect(rule(".btn.ghost").get("border-color")).toBe("transparent");
    const send = rule(".composer-input .btn.composer-send");
    expect(send.get("border-radius")).toBe("50%");
    expect(send.get("color")).toBe("var(--on-accent)");
    expect(rule(".btn.primary").get("background")).toBe("var(--accent)");
    // + and Send carry the classes these rules are for (no 'sm': the 28px foot buttons are gone)
    const page = renderToStaticMarkup(<ChatThread threadId="c1" agent={lead()} />);
    expect(page).toContain('class="btn ghost icon-only composer-plus"');
    expect(page).toContain('class="btn primary icon-only composer-send"');
    expect(componentsCss).not.toMatch(/\n\.composer-foot \.btn/);
  });

  it("keep the tips on one line: a tip that doesn't fit drops out whole instead of wrapping the row", () => {
    const hint = rule(".composer-hint");
    expect(hint.get("flex-wrap")).toBe("wrap");
    expect(hint.get("overflow")).toBe("hidden");
    expect(hint.get("height")).toBe(rule(".composer-hint > span").get("height"));
    expect(rule(".composer-hint > span").get("white-space")).toBe("nowrap");
    expect(hint.get("min-width")).toBe("0");
  });

  it("have no rules left for Runs on's select and its hidden copy (HT-65)", () => {
    expect(componentsCss).not.toMatch(/\n\.runs-on \{/);
    expect(componentsCss).not.toMatch(/\.runs-on-(pick|size)\b/);
    expect(componentsCss).not.toMatch(/\.runs-on \.select/);
  });

  it("make the pill small and quiet: 12 in the hint's colour, round, 24 high, a box only on hover or while open, the caret in --text-3 (HT-65, HT-97)", () => {
    expect(componentsCss).not.toMatch(/\.composer-input \.btn\.runs-on-pill-btn/);
    const btn = rule(".composer-pills .btn.runs-on-pill-btn");
    expect(btn.get("color")).toBe(rule(".composer-hint").get("color"));
    expect(btn.get("color")).toBe("var(--text-3)");
    expect(btn.get("font-size")).toBe(rule(".composer-hint").get("font-size"));
    expect(btn.get("font-size")).toBe("12px");
    expect(btn.get("font-weight")).toBe("400");
    expect(btn.get("height")).toBe("24px");
    // it fits the height of the row under the box
    expect(px(btn.get("height")!)[0]).toBeLessThanOrEqual(px(rule(".composer-foot").get("height")!)[0]!);
    expect(btn.get("border-radius")).toBe("var(--radius-pill)");
    expect(btn.has("background")).toBe(false);
    // less padding than the 32px pill had (0 8px 0 7px)
    expect(Math.max(...px(btn.get("padding")!))).toBeLessThan(7);
    const hover = rule(".composer-pills .btn.runs-on-pill-btn:hover, .composer-pills .btn.runs-on-pill-btn.on");
    expect(hover.get("background")).toBe("var(--hover)");
    expect(hover.get("color")).toBe("var(--text)");
    expect(rule(".runs-on-pill-btn > .icon").get("color")).toBe("var(--text-3)");
    // a smaller caret and CLI letter
    expect(rule(".composer-pills .runs-on-pill-btn > .icon").get("width")).toBe("12px");
    expect(rule(".composer-pills .runs-on-pill-btn > .icon").get("height")).toBe("12px");
    const letter = rule(".composer-pills .runs-on-pill-btn > .sb-cli");
    expect(letter.get("width")).toBe("14px");
    expect(letter.get("height")).toBe("14px");
    expect(parseFloat(letter.get("font-size")!)).toBeLessThan(12);
  });

  it("put the pills on the right of the row under the box, and open their popover from that row, on its right edge, no wider than it (HT-97)", () => {
    const foot = rule(".composer-foot");
    expect(foot.get("position")).toBe("relative");
    expect(foot.has("flex-wrap")).toBe(false);
    const pills = rule(".composer-pills");
    expect(pills.get("display")).toBe("flex");
    expect(pills.get("justify-content")).toBe("flex-end");
    // the pill doesn't hold the popover: the row does, so every pill's popover has the row's width to open in
    expect(rule(".runs-on-pill").get("position")).toBe("static");
    const pop = rule(".composer-foot .pop.runs-on-pop");
    expect(pop.get("right")).toBe("0");
    expect(pop.get("width")).toBe("min(540px, 100%)");
    // upward
    expect(rule(".pop.up").get("bottom")).toBe("calc(100% + 6px)");
    // the side panel's own rules for its popover are gone: it is the same as every box's
    const terminalCss: string = fs.readFileSync(new URL("../../styles/terminal.css", import.meta.url), "utf8");
    expect(terminalCss.replace(/\/\*[\s\S]*?\*\//g, "")).not.toMatch(/\.runs-on-p(ill|op)\b/);
  });

  it("at narrow widths let the hint give way first, then the pills' words, each with an ellipsis, and nothing wraps (HT-97)", () => {
    // the hint takes only the room the pills leave (from 0), on one line, cut with an ellipsis
    const hint = rule(".composer-hint");
    expect(hint.get("flex")).toBe("1");
    expect(hint.get("min-width")).toBe("0");
    expect(hint.get("overflow")).toBe("hidden");
    const words = rule(".composer-hint > span");
    expect(words.get("text-overflow")).toBe("ellipsis");
    expect(words.get("white-space")).toBe("nowrap");
    expect(words.get("min-width")).toBe("0");
    // below 80px it wraps after the empty ::before onto the hidden second line: it hides whole
    expect(words.get("flex")).toBe("1 1 80px");
    expect(rule(".composer-hint::before").get("content")).toBe('""');
    expect(hint.get("height")).toBe(words.get("height"));
    // the pills keep their size until the hint is gone, then shrink
    const pills = rule(".composer-pills");
    expect(pills.get("flex")).toBe("0 1 auto");
    expect(pills.get("min-width")).toBe("0");
    // in a pill, the line's words give way first (a much larger flex-shrink), then the name before it; the button cuts the rest
    const text = rule(".runs-on-pill-btn .runs-on-pill-text");
    expect(text.get("flex")).toBe("0 1000 auto");
    expect(text.get("text-overflow")).toBe("ellipsis");
    expect(text.get("white-space")).toBe("nowrap");
    const who = rule(".runs-on-pill-btn > .runs-on-pill-who");
    expect(who.get("flex")).toBe("0 1 auto");
    expect(who.get("text-overflow")).toBe("ellipsis");
    expect(who.get("white-space")).toBe("nowrap");
    expect(rule(".composer-pills .btn.runs-on-pill-btn").get("overflow")).toBe("hidden");
    expect(rule(".composer-pills .btn.runs-on-pill-btn").get("min-width")).toBe("0");
  });

  it("make the row under the box quiet: 28 high, 6 under the box, 12 in --text-3", () => {
    const foot = rule(".composer-foot");
    expect(foot.get("height")).toBe("28px");
    expect(foot.get("margin-top")).toBe("6px");
    expect(foot.get("font-size")).toBe("12px");
    expect(foot.get("color")).toBe("var(--text-3)");
    expect(foot.get("display")).toBe("flex");
    expect(foot.get("justify-content")).toBe("space-between");
    expect(rule(".composer-hint").get("font-size")).toBe("12px");
    expect(rule(".composer-hint").get("color")).toBe("var(--text-3)");
    expect(rule(".composer-hint").get("flex")).toBe("1");
  });

  it("let the pill shrink before Send does: its words cut with an ellipsis, the letter and caret kept (HT-65)", () => {
    expect(rule(".runs-on-pill").get("min-width")).toBe("0");
    expect(rule(".runs-on-pill").get("flex")).toBe("0 1 auto");
    const words = rule(".runs-on-pill-btn .runs-on-pill-text");
    expect(words.get("overflow")).toBe("hidden");
    expect(words.get("text-overflow")).toBe("ellipsis");
    expect(words.get("white-space")).toBe("nowrap");
    expect(rule(".runs-on-pill-btn > .sb-cli").get("flex")).toBe("none");
    expect(rule(".runs-on-pill-btn > .icon").get("flex")).toBe("none");
  });
});

// HT-58 (Jefsev's test of 14 Dec: "Remove the scroll bar in the Chat input"): the chat's text box shows no scroll bar. It
// still grows to 200px and then scrolls with the wheel, the touchpad and the arrow keys (CodeMirror keeps the cursor in
// view). Other editors keep theirs: a card's description and comments. HT-78: the board's Ask the Chief box is the chat's
// now, so it shows none either. Every stylesheet is read, so a rule elsewhere that hides an editor's scroll bar shows up too.
/** Every rule of a stylesheet, comments left out: its selectors and its declarations (a rule inside @media too). */
function rulesOf(css: string): { selector: string; parts: string[]; decls: Map<string, string> }[] {
  const out: { selector: string; parts: string[]; decls: Map<string, string> }[] = [];
  for (const m of css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const selector = (m[1] ?? "").trim();
    const decls = new Map<string, string>();
    for (const d of (m[2] ?? "").matchAll(/([\w-]+)\s*:\s*([^;]+);?/g)) decls.set(d[1] ?? "", (d[2] ?? "").trim());
    out.push({ selector, parts: partsOf(selector), decls });
  }
  return out;
}
const stylesDir = new URL("../../styles/", import.meta.url);
const allRules: { file: string; selector: string; parts: string[]; decls: Map<string, string> }[] = (fs.readdirSync(stylesDir) as string[])
  .filter((f) => f.endsWith(".css"))
  .flatMap((file) => rulesOf(fs.readFileSync(new URL(file, stylesDir), "utf8")).map((r) => ({ file, ...r })));
/** A rule that hides the scroll bar of what it names. */
const hides = (r: { parts: string[]; decls: Map<string, string> }) =>
  r.decls.get("scrollbar-width") === "none" || (r.parts.some((p) => p.includes("::-webkit-scrollbar")) && r.decls.get("display") === "none");
/** The selectors (in any stylesheet) that hide a scroll bar in or around a text editor: CodeMirror, the Markdown editor, a
 *  composer, a chat card's comment box or the board's box. */
const editorHiders = allRules.filter(hides).filter((r) => r.parts.some((p) => /\.cm-|md-editor|md-surface|composer|board-ask|chat-card/.test(p)));

describe("the chat's text box shows no scroll bar, and still scrolls (HT-58)", () => {
  it("hides the scroll bar of the Chief's box and a Coordinator's: scrollbar-width none, and ::-webkit-scrollbar display none for WebKitGTK and macOS's WebKit", () => {
    const width = rulesOf(componentsCss).filter((r) => r.parts.join(",") === NO_SCROLLBAR.join(","));
    expect(width).toHaveLength(1);
    expect(width[0]!.decls.get("scrollbar-width")).toBe("none");
    const webkit = rulesOf(componentsCss).filter((r) => r.parts.join(",") === NO_WEBKIT_SCROLLBAR.join(","));
    expect(webkit).toHaveLength(1);
    expect(webkit[0]!.decls.get("display")).toBe("none");
    // they hide the scroll bar and change nothing else: no height, overflow or padding of their own
    expect([...width[0]!.decls.keys()]).toEqual(["scrollbar-width"]);
    expect([...webkit[0]!.decls.keys()]).toEqual(["display"]);
  });

  it("on the chat's box only: no other rule in any stylesheet hides an editor's scroll bar, so a card's description and comments keep theirs", () => {
    const parts = editorHiders.flatMap((r) => r.parts).sort();
    expect(parts).toEqual([...NO_SCROLLBAR, ...NO_WEBKIT_SCROLLBAR].sort());
    expect(editorHiders.every((r) => r.file === "components.css")).toBe(true);
    // every selector that hides it needs the chat's own box (composer-tall) or a Coordinator's (coord-composer) around the
    // composer's editor: a plain .md-editor (a card's description, a comment) and the shared .composer-editor aren't named
    // on their own (HT-78: the board's box is the chat's, composer-tall, so it has none either)
    for (const p of parts) expect(p).toMatch(/^\.(composer-tall|coord-composer) \.composer-editor \.cm-scroller(::-webkit-scrollbar)?$/);
    // the app's own scroll bar (design/islands) is still there for every other scroller, the editors' too
    const bar = rule("::-webkit-scrollbar");
    expect(bar.get("width")).toBe("10px");
    expect(bar.has("display")).toBe(false);
    expect(rule("::-webkit-scrollbar-thumb").get("background-color")).toBe("var(--scroll-thumb)");
    // HT-78: the board's box has no rules of its own around the editor any more (HT-40's 120px cap is gone): it grows to
    // 200px as the chat's does
    expect(allRules.filter((r) => r.parts.some((p) => p.includes("board-ask") && /composer|\.cm-|md-editor/.test(p)))).toEqual([]);
  });

  it("still grows to 200px and then scrolls up and down, never sideways: the scroller isn't hidden, only its bar", () => {
    expect(rule(".composer-editor .cm-editor").get("max-height")).toBe("200px");
    expect(rule(".composer-editor .cm-scroller").get("overflow-y")).toBe("auto");
    expect(rule(".composer-tall .composer-editor .cm-scroller").get("overflow-x")).toBe("hidden");
    // no rule anywhere stops the chat's text from scrolling up and down
    const chatScroller = allRules.filter((r) => r.parts.some((p) => /(composer-tall|coord-composer|composer-editor)[^,]*\.cm-(scroller|editor)$/.test(p)));
    for (const r of chatScroller) {
      expect(r.decls.get("overflow-y") ?? "auto").toBe("auto");
      expect(["hidden", "clip"]).not.toContain(r.decls.get("overflow"));
    }
  });

  it("is on the boxes the selectors name: the Chief's box is composer-tall, a Coordinator's text sits in coord-composer, and the board's box is the Chief's", () => {
    const page = renderToStaticMarkup(<ChatThread threadId="c1" agent={lead()} />);
    expect(page).toMatch(/<div class="composer-box composer-tall"><div class="md-editor composer-editor">/);
    // CoordinatorChat.tsx (HT-71): its text box is the Chief's, the shared Composer (Composer.tsx: the tall box with the
    // MarkdownEditor with composer-editor), inside coord-composer; it has no editor of its own
    const coord: string = fs.readFileSync(new URL("./CoordinatorChat.tsx", import.meta.url), "utf8");
    const start = coord.indexOf('<div className="coord-composer">');
    expect(start).toBeGreaterThan(-1);
    const editor = coord.indexOf("<Composer ", start);
    expect(editor).toBeGreaterThan(start);
    expect(coord.slice(start, editor)).not.toMatch(/<\/div>\s*<\/div>\s*<\/div>/);
    expect(coord).not.toContain("<MarkdownEditor");
    const shared: string = fs.readFileSync(new URL("./Composer.tsx", import.meta.url), "utf8");
    const tall = shared.indexOf("composer-box composer-tall");
    expect(tall).toBeGreaterThan(-1);
    expect(shared.match(/<MarkdownEditor className="composer-editor"/g)).toHaveLength(1);
    // BoardAsk.tsx (HT-78): the board's box is the shared Composer too (loaded with import()), so it is composer-tall and
    // shows no scroll bar; it has no editor or box of its own
    const board: string = fs.readFileSync(new URL("../BoardAsk.tsx", import.meta.url), "utf8");
    expect(board).toContain("<Box.Composer ");
    expect(board).not.toMatch(/<MarkdownEditor|board-ask-box|coord-composer/);
  });
});

// GA-328 QA: on another computer's workspace the composer is that computer's Chief's: "Ask the Chief on PC. @ names a project"
// (HT-9's words; the phone's are phone.test.tsx's).
describe("the composer on another computer's workspace (GA-328)", () => {
  // HT-71: the thread gives the shared box its words (chiefWords), so it is drawn again for each workspace
  const placeholder = () => {
    const el = chiefComposer(call(ChatThread, { threadId: "c1", agent: lead() }));
    return call(Composer, { ...el.props, runsOn: HERE })
      .find((e) => e.props.ariaLabel === "Message the Chief")?.props.placeholder;
  };
  it("says whose Chief it is; on this computer it is the Chief", async () => {
    const hosts = await import("../../lib/hosts");
    hosts.resetHosts();
    expect(placeholder()).toBe("Ask the Chief. @ names a project");
    const mine = { id: "this", name: "MacBook", state: "this" as const, offlineSince: null, inbox: 0, message: null, projects: [] };
    const pc = { id: "pc", name: "PC", state: "connected" as const, offlineSince: null, inbox: 0, message: null, projects: [] };
    hosts.putHosts([mine, pc]);
    // the window on PC (host_select never answers here: the workspace is PC's from the click on)
    void hosts.select("pc");
    expect(placeholder()).toBe("Ask the Chief on PC. @ names a project");
    hosts.resetHosts();
    expect(placeholder()).toBe("Ask the Chief. @ names a project");
  });
});
