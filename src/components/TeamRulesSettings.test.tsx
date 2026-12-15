// HT-113 QA: Settings → Team → Team rules. One text box per team with its character count; over 3,000 characters Save is
// refused with the reason, word for word as the backend refuses it, and nothing is sent. Rendered to HTML on the server with
// its state handed in (React's useState takes the next value of `queue`: teams, drafts, errors, saving); Save is tried on the
// element tree with the api mocked.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { TeamRules } from "../types";

const queue: unknown[] = [];
const sets: unknown[] = [];
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init?: unknown) => [queue.length ? queue.shift() : init, (x: unknown) => sets.push(x)]) as unknown as typeof R.useState;
  const useEffect = (() => {}) as typeof R.useEffect;
  return { ...R, default: { ...R, useState, useEffect }, useState, useEffect };
});
const api = vi.hoisted(() => ({ teamRules: vi.fn(), setTeamRules: vi.fn() }));
vi.mock("../api", () => api);

const { TeamRulesSettings } = await import("./TeamRulesSettings");
const { TEAM_RULES_TEXT } = await import("../lib/teamRules");

const said: [boolean, string][] = [];
const say = (ok: boolean, t: string) => said.push([ok, t]);
const team = (id: string, name: string, text: string): TeamRules => ({ teamId: id, teamName: name, text, chars: [...text].length, max: 3000 });
type State = { teams: TeamRules[] | null; drafts?: Record<string, string>; errors?: Record<string, string>; saving?: string | null };
const put = (s: State) => queue.push(s.teams, s.drafts ?? {}, s.errors ?? {}, s.saving ?? null);
const render = (s: State) => { put(s); return renderToStaticMarkup(<TeamRulesSettings say={say} />); };

type Props = Record<string, unknown> & { onClick?: () => Promise<void>; disabled?: boolean; value?: string };
/** The buttons and text boxes in the element tree (components called as functions). */
function tree(s: State): { buttons: Props[]; boxes: Props[] } {
  put(s);
  const buttons: Props[] = [];
  const boxes: Props[] = [];
  const walk = (n: ReactNode): void => {
    if (!n || typeof n !== "object") return;
    if (Array.isArray(n)) { n.forEach(walk); return; }
    const el = n as ReactElement<Record<string, unknown>>;
    if (typeof el.type === "function") { walk((el.type as (p: unknown) => ReactNode)(el.props)); return; }
    if (el.type === "button") buttons.push(el.props as Props);
    if (el.type === "textarea") boxes.push(el.props as Props);
    walk(el.props?.children as ReactNode);
  };
  walk(TeamRulesSettings({ say }));
  return { buttons, boxes };
}

const RULES = "1. New cards go to To do.\n2. Paused agents take no cards.";

beforeEach(() => { queue.length = 0; sets.length = 0; said.length = 0; api.setTeamRules.mockReset(); });

describe("Settings → Team → Team rules", () => {
  it("shows one text box with the team's rules, its count and the section's line", () => {
    const html = render({ teams: [team("t1", "My team", RULES)] });
    expect(html).toContain(TEAM_RULES_TEXT);
    expect(html).toContain(">Team rules<");
    expect(html).toContain(`data-team-rules="t1"`);
    expect(html).toContain("1. New cards go to To do.\n2. Paused agents take no cards.</textarea>");
    expect(html).toContain(`<span class="hint">${[...RULES].length} of 3,000 characters</span>`);
    expect(html).toContain("Save team rules");
    // nothing changed: Save waits
    const { buttons, boxes } = tree({ teams: [team("t1", "My team", RULES)] });
    expect(boxes).toHaveLength(1);
    expect(buttons.map((b) => b.disabled)).toEqual([true]);
  });

  it("counts a draft as you type, with a comma in the thousands", () => {
    const draft = "x".repeat(2345);
    expect(render({ teams: [team("t1", "My team", "")], drafts: { t1: draft } })).toContain("2,345 of 3,000 characters");
    // exactly 3,000 fits: no error, and Save goes
    const full = "é".repeat(3000);
    const html = render({ teams: [team("t1", "My team", "")], drafts: { t1: full } });
    expect(html).toContain("3,000 of 3,000 characters");
    expect(html).not.toContain('class="error"');
  });

  it("over 3,000 characters shows the reason beside the count, and Save is refused with it and sends nothing", async () => {
    const over = "x".repeat(3214);
    const why = "Team rules are at most 3,000 characters, and this text has 3,214: make it shorter.";
    const html = render({ teams: [team("t1", "My team", "")], drafts: { t1: over } });
    expect(html).toContain(`<span class="error">${why}</span>`);
    expect(html).toContain("3,214 of 3,000 characters");
    const { buttons } = tree({ teams: [team("t1", "My team", "")], drafts: { t1: over } });
    await buttons[0].onClick!();
    expect(api.setTeamRules).not.toHaveBeenCalled();
    expect(said).toEqual([[false, why]]);
  });

  it("Save sends the team's text and says it is saved", async () => {
    api.setTeamRules.mockResolvedValue(team("t1", "My team", "1. One."));
    const { buttons } = tree({ teams: [team("t1", "My team", RULES)], drafts: { t1: "1. One." } });
    expect(buttons[0].disabled).toBe(false);
    await buttons[0].onClick!();
    expect(api.setTeamRules).toHaveBeenCalledWith("t1", "1. One.");
    expect(said).toEqual([[true, "Team rules saved."]]);
  });

  it("a refusal from Hersir shows under the box, and Save says it", async () => {
    api.setTeamRules.mockRejectedValue("team t1 not found");
    const { buttons } = tree({ teams: [team("t1", "My team", RULES)], drafts: { t1: "1. One." } });
    await buttons[0].onClick!();
    expect(said).toEqual([[false, "team t1 not found"]]);
    expect(sets).toContainEqual({ t1: "team t1 not found" });
  });

  it("with more teams each box has its team's name, and Save names the team", async () => {
    const teams = [team("t1", "Builders", RULES), team("t2", "Research", "")];
    const html = render({ teams });
    expect(html).toContain(">Builders<");
    expect(html).toContain(">Research<");
    expect(html).not.toContain(">Team rules</label>");
    api.setTeamRules.mockResolvedValue(team("t2", "Research", "1. Read first."));
    const { buttons } = tree({ teams, drafts: { t2: "1. Read first." } });
    expect(buttons.map((b) => b.disabled)).toEqual([true, false]);
    await buttons[1].onClick!();
    expect(api.setTeamRules).toHaveBeenCalledWith("t2", "1. Read first.");
    expect(said).toEqual([[true, "Team rules of Research saved."]]);
  });
});
