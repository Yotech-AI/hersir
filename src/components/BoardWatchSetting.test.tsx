// HT-49 QA: Settings → Runs → the board watch. The switch Coordinators watch their boards (HT-64's `watchBoards`, on by
// default) and under it the Chief's heartbeat (HT-72's `board_check_minutes` on the Chief, 5 to 1440, empty for off), which
// can't be changed while the switch is off. Rendered to HTML on the server with its state handed in (React's useState takes
// the next value of `queue`: the Chief, the minutes as typed, busy); the switch and the minutes are tried on the element tree
// with the commands mocked.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { Member, Settings } from "../types";

const queue: unknown[] = [];
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init?: unknown) => [queue.length ? queue.shift() : init, () => {}]) as unknown as typeof R.useState;
  const useEffect = (() => {}) as typeof R.useEffect;
  return { ...R, default: { ...R, useState, useEffect }, useState, useEffect };
});
const api = vi.hoisted(() => ({ chatAgent: vi.fn(), getAgent: vi.fn(), updateAgent: vi.fn() }));
vi.mock("../api", () => api);

const { BoardWatchSetting } = await import("./BoardWatchSetting");
const bw = await import("../lib/boardWatch");

const CHIEF = {
  actorId: "chief", name: "Chief", kind: "agent", roleKey: "lead", isLead: true, chatEnabled: true, status: "idle", adapter: "claude_code",
  model: "opus", effort: "high", maxRuns: 1, instructionsMd: "You are the Chief.", boardCheckMinutes: 5, budgetUsdMicros: 3_000_000,
  folders: [{ path: "/srv/shared", access: "read" }], useMemory: true, sharesMemoryWith: null, runsOnDefault: false,
} as unknown as Member;

const s = (watchBoards: boolean) => ({ watchBoards, agentsPaused: false } as unknown as Settings);
const saved: Settings[] = [];
const said: [boolean, string][] = [];
const props = (on: boolean) => ({ s: s(on), setS: () => {}, save: (n: Settings) => { saved.push(n); }, say: (ok: boolean, t: string) => { said.push([ok, t]); } });

/** The HTML with this state: the Chief (undefined while it loads, null without one), the minutes as typed, busy. */
function html(on: boolean, chief: Member | null | undefined, text: string, busy = false) {
  queue.push(chief, text, busy);
  return renderToStaticMarkup(<BoardWatchSetting {...props(on)} />).replace(/&#x27;/g, "'");
}

type Input = { type?: string; id?: string; checked?: boolean; disabled?: boolean; value?: string; placeholder?: string;
  onChange: (e: unknown) => void; onBlur?: () => void; onKeyDown?: (e: unknown) => void };
/** The two inputs in the element tree (components called as functions): the switch and the minutes. */
function inputs(on: boolean, chief: Member | null | undefined, text: string): { box: Input; minutes: Input } {
  queue.push(chief, text, false);
  const seen: Input[] = [];
  const walk = (n: ReactNode): void => {
    if (!n || typeof n !== "object") return;
    if (Array.isArray(n)) { n.forEach(walk); return; }
    const el = n as ReactElement<Record<string, unknown>>;
    if (typeof el.type === "function") { walk((el.type as (p: unknown) => ReactNode)(el.props)); return; }
    if (el.type === "input") seen.push(el.props as unknown as Input);
    walk(el.props?.children as ReactNode);
  };
  walk(BoardWatchSetting(props(on)));
  expect(seen).toHaveLength(2);
  return { box: seen[0], minutes: seen[1] };
}
const flush = async () => { for (let i = 0; i < 5; i++) await Promise.resolve(); };

beforeEach(() => {
  queue.length = 0; saved.length = 0; said.length = 0;
  api.getAgent.mockReset(); api.updateAgent.mockReset();
  api.getAgent.mockResolvedValue(CHIEF); api.updateAgent.mockResolvedValue(undefined);
});

describe("Settings → Runs → Coordinators watch their boards (HT-49)", () => {
  it("is a switch with its line under it, on when watchBoards is on", () => {
    const h = html(true, CHIEF, "5");
    expect(h).toContain('<input type="checkbox" checked=""/>Coordinators watch their boards');
    expect(h).toContain("Hersir wakes a project's Coordinator when something happens on its board.");
    expect(html(false, CHIEF, "5")).toContain('<input type="checkbox"/>Coordinators watch their boards');
  });
  it("turned off, saves watchBoards false at once, and on again true", () => {
    inputs(true, CHIEF, "5").box.onChange({ target: { checked: false } });
    expect(saved).toHaveLength(1);
    expect(saved[0].watchBoards).toBe(false);
    inputs(false, CHIEF, "5").box.onChange({ target: { checked: true } });
    expect(saved[1].watchBoards).toBe(true);
  });
});

describe("Settings → Runs → The Chief's heartbeat (HT-49)", () => {
  it("sits under the switch and shows the Chief's 5 minutes, with its line", () => {
    const h = html(true, CHIEF, bw.heartbeatText(CHIEF.boardCheckMinutes));
    expect(h.indexOf("Coordinators watch their boards")).toBeLessThan(h.indexOf("The Chief's heartbeat"));
    expect(h).toContain('<label for="s-heartbeat">The Chief\'s heartbeat</label>');
    expect(h).toMatch(/Every<\/span><input id="s-heartbeat"[^>]*value="5"/);
    expect(h).toContain('placeholder="Off"');
    expect(h).toContain("Every N minutes the Chief looks across the boards for anything stuck.");
    const { minutes } = inputs(true, CHIEF, "5");
    expect([minutes.disabled, minutes.value]).toEqual([false, "5"]);
  });
  it("shows the heartbeat off as an empty field", () => {
    expect(bw.heartbeatText(null)).toBe("");
    expect(bw.heartbeatText(0)).toBe("");
    expect(bw.heartbeatText(15)).toBe("15");
  });
  it("can't be changed while the switch is off, nor without a Chief or while it loads", () => {
    expect(inputs(false, CHIEF, "5").minutes.disabled).toBe(true);
    expect(inputs(true, null, "").minutes.disabled).toBe(true);
    expect(inputs(true, undefined, "").minutes.disabled).toBe(true);
    expect(html(true, null, "")).toContain("There is no Chief yet");
  });
  it("saves 10 as board_check_minutes 10 on the Chief, the rest of it as saved", async () => {
    inputs(true, CHIEF, "10").minutes.onBlur!();
    await flush();
    expect(api.getAgent).toHaveBeenCalledWith("chief");
    expect(api.updateAgent).toHaveBeenCalledTimes(1);
    const [id, input] = api.updateAgent.mock.calls[0];
    expect(id).toBe("chief");
    expect(input).toMatchObject({ name: "Chief", roleKey: "lead", boardCheckMinutes: 10, chatEnabled: true, model: "opus", effort: "high",
      budgetUsdMicros: 3_000_000, instructionsMd: "You are the Chief.", folders: null, useMemory: null, sharesMemoryWith: null });
    expect(said).toEqual([[true, "The Chief's heartbeat is every 10 min."]]);
  });
  it("saves on Enter too", async () => {
    const e = { key: "Enter", preventDefault: () => {} };
    inputs(true, CHIEF, "30").minutes.onKeyDown!(e);
    await flush();
    expect(api.updateAgent.mock.calls[0][1]).toMatchObject({ boardCheckMinutes: 30 });
  });
  it("emptied, turns the heartbeat off (0)", async () => {
    inputs(true, CHIEF, "").minutes.onBlur!();
    await flush();
    expect(api.updateAgent.mock.calls[0][1]).toMatchObject({ boardCheckMinutes: 0 });
    expect(said).toEqual([[true, "The Chief's heartbeat is off."]]);
  });
  it("refuses a number outside 5 to 1440 and saves nothing, nor the value it has already", async () => {
    for (const bad of ["4", "1441", "7.5", "abc"]) {
      expect(bw.heartbeatError(bad), bad).toBe("Pick a number from 5 to 1440, or leave it empty for off");
      expect(html(true, CHIEF, bad)).toContain("Pick a number from 5 to 1440, or leave it empty for off");
      inputs(true, CHIEF, bad).minutes.onBlur!();
    }
    for (const ok of ["", "5", "1440"]) expect(bw.heartbeatError(ok), ok).toBeNull();
    inputs(true, CHIEF, "5").minutes.onBlur!();
    await flush();
    expect(api.updateAgent).not.toHaveBeenCalled();
  });
  it("says why when saving fails", async () => {
    api.updateAgent.mockRejectedValue("the Chief is gone");
    inputs(true, CHIEF, "10").minutes.onBlur!();
    await flush();
    expect(said).toEqual([[false, "the Chief is gone"]]);
  });
  it("keeps its Settings lines to one line of about 80 characters", () => {
    for (const t of [bw.WATCH_SWITCH, bw.WATCH_HINT, bw.HEARTBEAT_LABEL, bw.HEARTBEAT_HINT, bw.HEARTBEAT_OFF_HINT, bw.NO_CHIEF_HINT]) {
      expect(t.length, t).toBeLessThanOrEqual(80);
      expect(t).not.toContain("\n");
    }
  });
});
