// GA-392 QA: lib/reveal.ts. reveal(id, focus) works as before (a card's run or comment, Screenshot settings): it waits for
// the element, scrolls it to the middle and focuses the control asked for, else its first one that isn't disabled. show()
// is that scrolling and focusing for an element in hand (the Settings window's search), and highlight() marks an element
// as just found (data-revealed) for about 2 seconds, from the start again when it already was.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/** A stand-in element: its attributes, whether it is a control (or disabled), and its controls inside. */
class El {
  attrs = new Map<string, string>();
  scrolls: unknown[] = [];
  focusedWith: unknown = null;
  offsetWidth = 0;
  constructor(public id = "", public control = false, public disabled = false, public inside: El[] = []) {}
  matches() { return this.control; }
  querySelector() { return this.inside.find((c) => !c.disabled) ?? null; }
  scrollIntoView(o: unknown) { this.scrolls.push(o); }
  focus(o: unknown) { focused = this; this.focusedWith = o; }
  setAttribute(k: string, v: string) { this.attrs.set(k, v); }
  removeAttribute(k: string) { this.attrs.delete(k); }
  hasAttribute(k: string) { return this.attrs.has(k); }
}
let focused: El | null = null;
let page: El[] = [];
vi.stubGlobal("document", { getElementById: (id: string) => page.find((e) => e.id === id) ?? null });
vi.stubGlobal("window", { setTimeout: (f: () => void, ms: number) => setTimeout(f, ms), clearTimeout: (t: number) => clearTimeout(t) });
vi.stubGlobal("requestAnimationFrame", (f: () => void) => setTimeout(f, 16));

const { highlight, reveal, show } = await import("./reveal");

beforeEach(() => { focused = null; page = []; vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); });

describe("reveal(id, focus), as before", () => {
  it("scrolls the element to the middle and focuses the control asked for, without scrolling again", () => {
    const box = new El("p-preview", true);
    const section = new El("project-preview", false, false, [new El("", true), box]);
    page = [section, box];
    reveal("project-preview", "p-preview");
    expect(section.scrolls).toEqual([{ block: "center" }]);
    expect(focused).toBe(box);
    expect(box.focusedWith).toEqual({ preventScroll: true });
  });

  it("focuses the first control that isn't disabled when the one asked for is", () => {
    const off = new El("agent-screenshots", true, true);
    const first = new El("", true);
    const section = new El("agent-browser", false, false, [off, first]);
    page = [section, off];
    reveal("agent-browser", "agent-screenshots");
    expect(focused).toBe(first);
  });

  it("waits for the element to be drawn, for up to 5 seconds", () => {
    const row = new El("run-1", true);
    reveal("run-1");
    vi.advanceTimersByTime(100);
    page = [row];
    vi.advanceTimersByTime(20);
    expect(row.scrolls).toEqual([{ block: "center" }]);
    expect(focused).toBe(row); // a control itself takes the focus
    const late = new El("run-2", true);
    reveal("run-2");
    vi.advanceTimersByTime(6000);
    page = [late];
    vi.advanceTimersByTime(100);
    expect(late.scrolls).toEqual([]);
  });
});

describe("show(el, wanted)", () => {
  it("scrolls el into view and focuses wanted, el itself when it is a control, or its first control", () => {
    const wanted = new El("", true);
    const row = new El("", false, false, [new El("", true), wanted]);
    show(row as unknown as HTMLElement, wanted as unknown as HTMLElement);
    expect(row.scrolls).toEqual([{ block: "center" }]);
    expect(focused).toBe(wanted);
    const sw = new El("", true);
    show(sw as unknown as HTMLElement);
    expect(focused).toBe(sw);
    const first = new El("", true);
    show(new El("", false, false, [new El("", true, true), first]) as unknown as HTMLElement, null);
    expect(focused).toBe(first);
  });
});

describe("highlight(el)", () => {
  it("marks el as just found for about 2 seconds", () => {
    const row = new El();
    highlight(row as unknown as HTMLElement);
    expect(row.hasAttribute("data-revealed")).toBe(true);
    vi.advanceTimersByTime(1900);
    expect(row.hasAttribute("data-revealed")).toBe(true);
    vi.advanceTimersByTime(200);
    expect(row.hasAttribute("data-revealed")).toBe(false);
  });

  it("starts over when el is found again while it is still marked", () => {
    const row = new El();
    highlight(row as unknown as HTMLElement);
    vi.advanceTimersByTime(1500);
    highlight(row as unknown as HTMLElement);
    vi.advanceTimersByTime(1500); // 3 s after the first, 1.5 s after the second
    expect(row.hasAttribute("data-revealed")).toBe(true);
    vi.advanceTimersByTime(600);
    expect(row.hasAttribute("data-revealed")).toBe(false);
  });
});
