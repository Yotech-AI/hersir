// GA-19 QA: Settings → Runs → Use memory, the app-wide switch (HT-91: for the Chief's chat). Rendered to HTML on the server with its state handed in
// (React's useState takes the next value of `queue`); a flip is tried on the element tree with the api mocked.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";

const queue: unknown[] = [];
const sets: unknown[] = [];
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init?: unknown) => [queue.length ? queue.shift() : init, (x: unknown) => sets.push(x)]) as unknown as typeof R.useState;
  const useEffect = (() => {}) as typeof R.useEffect;
  return { ...R, default: { ...R, useState, useEffect }, useState, useEffect };
});
const api = vi.hoisted(() => ({ memoryEnabled: vi.fn(), setMemoryEnabled: vi.fn() }));
vi.mock("../api", () => api);

const { MemorySetting } = await import("./MemorySetting");

const said: [boolean, string][] = [];
const say = (ok: boolean, t: string) => said.push([ok, t]);
const render = (on: boolean | null) => { queue.push(on); return renderToStaticMarkup(<MemorySetting say={say} />); };

/** The checkbox in the element tree (components called as functions). */
function checkbox(on: boolean | null): { checked: boolean; disabled: boolean; onChange: (e: unknown) => void } {
  queue.push(on);
  const seen: unknown[] = [];
  const walk = (n: ReactNode): void => {
    if (!n || typeof n !== "object") return;
    if (Array.isArray(n)) { n.forEach(walk); return; }
    const el = n as ReactElement<Record<string, unknown>>;
    if (typeof el.type === "function") { walk((el.type as (p: unknown) => ReactNode)(el.props)); return; }
    if (el.props?.type === "checkbox") seen.push(el.props);
    walk(el.props?.children as ReactNode);
    walk(el.props?.hint as ReactNode);
  };
  walk(MemorySetting({ say }));
  expect(seen).toHaveLength(1);
  return seen[0] as { checked: boolean; disabled: boolean; onChange: (e: unknown) => void };
}

beforeEach(() => { queue.length = 0; sets.length = 0; said.length = 0; api.setMemoryEnabled.mockReset(); });

describe("Settings → Runs → Use memory", () => {
  // HT-91: Memory is the Chief's (HT-90), so the hint is about the Chief's chat, not every agent's runs
  it("is on, with what it gives, when memory is on", () => {
    const html = render(true);
    expect(html).toContain('<input type="checkbox" checked=""/>Use memory');
    expect(html).toContain('<span class="hint">The Chief&#x27;s chat gets its notes from Memory.</span>');
    expect(html).not.toContain("An agent&#x27;s form can turn it off.");
  });
  it("says what off means when it is off", () => {
    const html = render(false);
    expect(html).toContain('<input type="checkbox"/>Use memory');
    expect(html).toContain('<span class="hint">Off: the Chief&#x27;s chat gets no notes.</span>');
  });
  it("says what it does while it loads, as on is the default", () => {
    expect(render(null)).toContain('<span class="hint">The Chief&#x27;s chat gets its notes from Memory.</span>');
  });
  // GA-393: one line each. HT-91: neither names every agent, runs or what is learned any more; neither names the Team Lead
  it("names the Chief, not the Team Lead (GA-254), nor every agent (HT-91)", () => {
    for (const on of [true, false]) {
      const hint = render(on).match(/<span class="hint">(.*?)<\/span>/)?.[1] ?? "";
      expect(hint.toLowerCase(), String(on)).toContain("the chief&#x27;s chat");
      expect(hint.replace(/&#x27;/g, "'").length, String(on)).toBeLessThanOrEqual(80);
      expect(hint, String(on)).not.toMatch(/Team Lead|every agent|runs|learned/);
    }
  });
  it("can't be switched before it has loaded", () => {
    expect(checkbox(null).disabled).toBe(true);
    expect(checkbox(true).disabled).toBe(false);
  });
  it("saves a flip at once, and flips back with the error when saving fails", async () => {
    api.setMemoryEnabled.mockResolvedValue(undefined);
    checkbox(true).onChange({ target: { checked: false } });
    expect(api.setMemoryEnabled).toHaveBeenCalledWith(false);
    expect(sets).toEqual([false]);
    await Promise.resolve();
    expect(said).toEqual([]);

    sets.length = 0;
    api.setMemoryEnabled.mockRejectedValue("database is locked");
    checkbox(false).onChange({ target: { checked: true } });
    expect(api.setMemoryEnabled).toHaveBeenLastCalledWith(true);
    await new Promise((r) => setTimeout(r, 0));
    expect(sets).toEqual([true, false]);
    expect(said).toEqual([[false, "database is locked"]]);
  });
});
