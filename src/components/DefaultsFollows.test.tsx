// HT-59 QA: Settings → Defaults (HT-22) shows the Coordinators' line after a pick in the chat's pill. The pick
// (set_coordinators_runs_on) tells the window the settings changed; Defaults reads its lines with a second read,
// runsOnDefaults (READS: settings), and takes what it reads back, so the Coordinators' row shows the pick while the page is
// open. DefaultsSettings is called as a function with plain stand-ins for React's hooks (its effects run at once, its state
// setters are written down); useData is mocked: a read whose promise carries `value` gives that value at once. Then it is
// rendered with the new lines, to see the Coordinators' row on them.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { DependencyList, EffectCallback } from "react";
import type { CliStatus, RunsOnDefaults } from "../types";
import { CAN_NOTHING } from "../lib/clis";
import { READS } from "../lib/tables";

const s = vi.hoisted(() => ({ on: false, states: [] as unknown[], sets: [] as { i: number; v: unknown }[], n: 0, live: null as unknown }));
const ready = <T,>(value: T) => Object.assign(Promise.resolve(value), { value });
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    const v = s.states.length ? s.states.shift() : typeof init === "function" ? (init as () => unknown)() : init;
    if (!s.on) return R.useState(v);
    const i = s.n++;
    return [v, (x: unknown) => { s.sets.push({ i, v: x }); }];
  }) as typeof R.useState;
  const useEffect = ((e: EffectCallback, d?: DependencyList) => (s.on ? void e() : R.useEffect(e, d))) as typeof R.useEffect;
  return { ...R, useState, useEffect, default: { ...R, useState, useEffect } };
});
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  out.runsOnDefaults = () => ready(s.live);
  out.listProjects = () => ready([]);
  return out;
});
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => Promise<unknown> & { value?: unknown }) => {
    const p = fetch();
    return { data: p && "value" in p ? p.value : null, error: null, reload: () => {}, setData: () => {} };
  },
}));

const { DefaultsSettings } = await import("./DefaultsSettings");

const cli = (id: string, name: string, kind: CliStatus["kind"]): CliStatus =>
  ({ id, name, kind, command: id, env: [], args: "", path: null, problem: null, version: null, chief: false, agents: [], can: CAN_NOTHING, login: "unknown", loginHint: null }) as CliStatus;
const clis = [cli("claude_code", "Claude Code", "claude_code"), cli("c2", "Claude 2", "claude_code"), cli("cx", "Codex", "codex")];
const before: RunsOnDefaults = {
  chief: { cli: "claude_code", model: "opus", effort: "high" },
  coordinators: { cli: "claude_code", model: "opus", effort: "max" },
  agents: { cli: "claude_code", model: "opus", effort: "high" },
};
const picked: RunsOnDefaults = { ...before, coordinators: { cli: "c2", model: "sonnet", effort: "high" } };

/** The value selected in the select labelled `label`. */
function selected(html: string, label: string): string | undefined {
  const at = html.indexOf(`aria-label="${label}"`);
  expect(at, label).toBeGreaterThan(-1);
  return /<option value="([^"]*)" selected=""/.exec(html.slice(at, html.indexOf("</select>", at)))?.[1];
}

describe("Settings → Defaults follows the Coordinators' pill (HT-59)", () => {
  it("takes the lines it reads again, so the Coordinators' row shows the pill's pick while the page is open", () => {
    s.live = picked;
    s.on = true; s.n = 0; s.sets = []; s.states = [before, clis];
    try { DefaultsSettings({ say: () => {} }); } finally { s.on = false; s.states = []; }
    // its first useState is the lines (d): set to what it read back
    expect(s.sets).toContainEqual({ i: 0, v: picked });

    s.states = [picked, clis];
    const html = renderToStaticMarkup(<DefaultsSettings say={() => {}} />);
    s.states = [];
    expect(selected(html, "Coordinators: runs on")).toBe("c2");
    expect(selected(html, "Coordinators: effort")).toBe("high");
    // the Chief's and the agents' lines stay
    expect(selected(html, "The Chief: runs on")).toBe("claude_code");
    expect(selected(html, "Agents: runs on")).toBe("claude_code");
  });

  it("keeps what it has while the read hasn't answered", () => {
    s.live = null;
    s.on = true; s.n = 0; s.sets = []; s.states = [before, clis];
    try { DefaultsSettings({ say: () => {} }); } finally { s.on = false; s.states = []; }
    expect(s.sets.filter((x) => x.i === 0)).toEqual([]);
  });

  it("reads them again when a setting changes, as set_coordinators_runs_on says it did", () => {
    expect(READS.runs_on_defaults).toEqual(["settings"]);
  });
});
