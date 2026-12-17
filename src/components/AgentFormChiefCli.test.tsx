// HT-102 QA: the agent form's Runs on for the Chief. Codex runs the chat on its own app server, so a Chief on Codex gets no
// warning; one on a CLI that can't run the chat (an Other CLI) is told so by name. Rendered to HTML on the server as
// DefaultsSettings.test.tsx does: the drawer's state is handed in, in the order of AgentDrawer's useState calls (the draft it
// starts from, the models, their error, the CLIs, Settings → Defaults, the Coordinator's project, the draft), and the
// commands are mocked (none answer).
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { CliStatus, RunsOnDefaults } from "../types";
import { CAN_NOTHING } from "../lib/clis";
import { draftFrom, type AgentDraft } from "../lib/agents";

const queue: unknown[] = [];
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    const v = queue.length ? queue.shift() : typeof init === "function" ? (init as () => unknown)() : init;
    return R.useState(v);
  }) as typeof R.useState;
  return { ...R, default: { ...R, useState }, useState };
});
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});

const { AgentDrawer } = await import("./AgentForm");

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/\s+/g, " ").trim();
const cli = (id: string, name: string, kind: CliStatus["kind"], chat: boolean): CliStatus =>
  ({ id, name, kind, command: id, env: [], args: "", path: `/bin/${id}`, problem: null, version: null, chief: false, agents: [],
     can: { ...CAN_NOTHING, chat }, login: "unknown", loginHint: null }) as CliStatus;
const CLIS = [cli("claude_code", "Claude Code", "claude_code", true), cli("cx", "Codex", "codex", true), cli("cr", "Crush", "other", false)];
const DEFAULTS: RunsOnDefaults = { chief: { cli: "claude_code", model: null, effort: null }, coordinators: { cli: "claude_code", model: null, effort: null },
                                   agents: { cli: "claude_code", model: null, effort: null } };

/** The Chief's form, on its own line on `cliId`. */
function chiefOn(cliId: string): string {
  const d: AgentDraft = { ...draftFrom(null, { name: "Chief", role: "lead", chat: true }), cli: cliId, runsOnDefault: false };
  queue.length = 0;
  queue.push(d, null, null, CLIS, DEFAULTS, null, d);
  return text(renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ name: "Chief", role: "lead", chat: true }} onClose={() => {}} />));
}

describe("the agent form's Runs on for the Chief (HT-102)", () => {
  it("has no warning for a Chief on Codex or on Claude Code", () => {
    for (const id of ["cx", "claude_code"]) {
      const t = chiefOn(id);
      expect(t, id).not.toContain("can't run the Chief's chat");
      expect(t, id).not.toContain("The Chief's chat runs on Claude Code");
    }
  });

  it("names a CLI that can't run the chat", () => {
    expect(chiefOn("cr")).toContain("Crush can't run the Chief's chat: pick another CLI");
  });

  it("offers a Chief on Codex Codex's efforts, max and ultra among them, without minimal", () => {
    const t = chiefOn("cx");
    expect(t).toContain("Codex decides Low Medium High Extra high Max Ultra");
    expect(t).not.toContain("Minimal");
  });
});
