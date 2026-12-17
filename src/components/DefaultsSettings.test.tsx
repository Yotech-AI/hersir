// HT-22 QA: Settings → Defaults (Figma frame 15), rendered to HTML on the server as CliSettings.test.tsx does: the
// component's state is handed in, in the order of DefaultsSettings' useState calls (the defaults, the CLIs); the projects
// come from a mocked useData. It has the card's intro, the table Who / Runs on / Model / Effort with The Chief, Coordinators
// and Agents (in that order, each with its line), the Chief and the Coordinators offered only the CLIs that run the chat
// (Claude Code accounts, and HT-102 Codex), and
// Per project with a row per project that isn't archived, whose first choice reads "Default · <the agents' line>".
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { CliStatus, Project, RunsOnDefaults } from "../types";
import { CAN_NOTHING } from "../lib/clis";

const queue: unknown[] = [];
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    const v = queue.length ? queue.shift() : typeof init === "function" ? (init as () => unknown)() : init;
    return R.useState(v);
  }) as typeof R.useState;
  return { ...R, default: { ...R, useState }, useState };
});

let projects: Project[] = [];
vi.mock("../lib/useData", () => ({ useData: () => ({ data: projects, error: null, reload: () => {} }) }));
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});

const { DefaultsSettings } = await import("./DefaultsSettings");

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&lt;/g, "<")
  .replace(/&gt;/g, ">").replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();

const cli = (id: string, name: string, kind: CliStatus["kind"]): CliStatus =>
  ({ id, name, kind, command: id, env: [], args: "", path: null, problem: null, version: null, chief: false, agents: [], can: CAN_NOTHING, login: "unknown", loginHint: null }) as CliStatus;
const clis = [cli("claude_code", "Claude Code", "claude_code"), cli("c2", "Claude 2", "claude_code"), cli("cx", "Codex", "codex")];
const d: RunsOnDefaults = {
  chief: { cli: "claude_code", model: null, effort: "high" },
  coordinators: { cli: "c2", model: null, effort: null },
  agents: { cli: "c2", model: "claude-opus-5-5", effort: "high" },
};
const project = (id: string, name: string, more: Partial<Project> = {}) => ({ id, key: name.toUpperCase(), name, status: "active", ...more }) as Project;

function render(state: { d?: RunsOnDefaults | null; clis?: CliStatus[] | null } = {}) {
  queue.length = 0;
  queue.push(state.d === undefined ? d : state.d, state.clis === undefined ? clis : state.clis);
  return renderToStaticMarkup(<DefaultsSettings say={() => {}} />);
}

/** The options of the select whose aria-label is `label`, as text. */
function options(html: string, label: string): string[] {
  const at = html.indexOf(`aria-label="${label.replace(/'/g, "&#x27;")}"`);
  expect(at, `a select labelled ${label}`).toBeGreaterThan(-1);
  const end = html.indexOf("</select>", at);
  return [...html.slice(at, end).matchAll(/<option[^>]*>([^<]*)<\/option>/g)].map((m) => text(m[1]));
}

describe("Settings → Defaults", () => {
  it("shows the intro and the table Who / Runs on / Model / Effort with The Chief, Coordinators and Agents in that order", () => {
    projects = [];
    const t = text(render());
    expect(t).toContain("Defaults What the Chief and the agents start on. They use your coding CLI's own settings, MCP servers and logins; here you only pick the account, model and effort. At the text box you can pick something else for one request.");
    expect(t).toContain("Who Runs on Model Effort");
    const chief = t.indexOf("The Chief Answers you and hands out the work.");
    const coords = t.indexOf("Coordinators Each project's Coordinator: it plans the project's cards and runs its board.");
    const agents = t.indexOf("Agents The agents that work the cards on the board.");
    expect(chief).toBeGreaterThan(-1);
    expect(coords).toBeGreaterThan(chief);
    expect(agents).toBeGreaterThan(coords);
  });

  it("offers the Chief and the Coordinators only Claude Code accounts, the agents every CLI, each on its saved line", () => {
    projects = [];
    const html = render();
    expect(options(html, "The Chief: runs on")).toEqual(["Claude Code", "Claude 2 (Claude Code)"]);
    expect(options(html, "Coordinators: runs on")).toEqual(["Claude Code", "Claude 2 (Claude Code)"]);
    expect(options(html, "Agents: runs on")).toEqual(["Claude Code", "Claude 2 (Claude Code)", "Codex"]);
    // the selected account and effort are the saved ones
    const selected = (label: string) => {
      const at = html.indexOf(`aria-label="${label}"`);
      return /<option value="([^"]*)" selected=""/.exec(html.slice(at, html.indexOf("</select>", at)))?.[1];
    };
    expect(selected("Coordinators: runs on")).toBe("c2");
    expect(selected("The Chief: effort")).toBe("high");
    expect(options(html, "The Chief: effort")).toEqual(["Claude Code's default", "Low", "Medium", "High", "Extra high", "Max"]);
  });

  it("lists Per project a row per project that isn't archived, whose first choice follows the agents' line", () => {
    projects = [project("p1", "Hersir"), project("p2", "Shop", { runsOn: { cli: "cx", model: "gpt-5-codex", effort: "xhigh" } }), project("p3", "Old", { status: "archived" })];
    const html = render();
    const t = text(html);
    expect(t).toContain("Per project");
    expect(t).toContain("Default follows the agents' line above");
    expect(t).not.toContain("Old");
    const hersir = options(html, "Hersir: runs on");
    expect(hersir[0]).toBe("Default · Claude 2 · Opus 5.5 · High");
    expect(hersir.slice(1)).toEqual(["Claude Code · Opus 5.5 · High", "Claude 2 · Opus 5.5 · High", "Codex · High"]);
    // a project with its own line shows it, with its Model and Effort beside it
    const shop = options(html, "Shop: runs on");
    expect(shop[0]).toBe("Default · Claude 2 · Opus 5.5 · High");
    expect(shop).toContain("Codex · gpt-5-codex · Extra high");
    expect(html).toContain('aria-label="Shop: effort"');
    expect(html).not.toContain('aria-label="Hersir: effort"');
  });

  it("HT-102: offers the Chief and the Coordinators Codex, which runs the chat, but not an Other CLI, with Codex's own efforts", () => {
    projects = [];
    const chatCan = { ...CAN_NOTHING, chat: true };
    const only = [cli("claude_code", "Claude Code", "claude_code"), { ...cli("cx", "Codex", "codex"), can: chatCan, chief: true },
                  cli("cr", "Crush", "other")];
    const onCodex: RunsOnDefaults = { chief: { cli: "cx", model: null, effort: "max" }, coordinators: { cli: "cx", model: null, effort: null },
                                      agents: { cli: "cx", model: null, effort: null } };
    const html = render({ d: onCodex, clis: only });
    expect(options(html, "The Chief: runs on")).toEqual(["Claude Code", "Codex"]);
    expect(options(html, "Coordinators: runs on")).toEqual(["Claude Code", "Codex"]);
    expect(options(html, "Agents: runs on")).toEqual(["Claude Code", "Codex", "Crush (Other)"]);
    // with only Codex installed the Chief's line is Codex itself, not its raw id with (missing)
    expect(text(html)).not.toContain("(missing)");
    const at = html.indexOf('aria-label="The Chief: runs on"');
    expect(/<option value="([^"]*)" selected=""/.exec(html.slice(at, html.indexOf("</select>", at)))?.[1]).toBe("cx");
    // until Codex's models are in: the levels its models take, max and ultra among them, and no minimal; a saved max is offered
    expect(options(html, "The Chief: effort")).toEqual(["Codex's default", "Low", "Medium", "High", "Extra high", "Max", "Ultra"]);
    expect(text(html)).not.toContain("(not offered)");
  });

  // HT-106 QA: the Chief and the Coordinators take any account that can run the chat (`can.chat`): every kind but an Other
  // that reads plain text, an ACP Other too. One you aren't signed in to is still offered, and says so; the agents get every CLI.
  it("HT-106: offers the Chief and the Coordinators any account that can run the chat, and says when you aren't signed in", () => {
    projects = [];
    const chatCan = { ...CAN_NOTHING, chat: true };
    const on = (c: CliStatus, more: Partial<CliStatus> = {}) => ({ ...c, can: chatCan, ...more }) as CliStatus;
    const all = [cli("claude_code", "Claude Code", "claude_code"), on(cli("cx", "Codex", "codex")), on(cli("oc", "OpenCode", "opencode"), { login: "no" }),
      on(cli("gk", "Grok Build", "grok"), { login: "yes" }), on(cli("mu", "Muse Code", "muse")), on(cli("ag", "Antigravity", "antigravity")),
      on(cli("me", "my-agent", "acp")), cli("ai", "aider", "other"),
      // not found: still offered, the row in Coding CLIs says why
      on(cli("g2", "Grok 2", "grok"), { login: "no", problem: "`grok2` isn't found" })];
    const onMuse: RunsOnDefaults = { chief: { cli: "mu", model: null, effort: null }, coordinators: { cli: "me", model: null, effort: null },
      agents: { cli: "ai", model: null, effort: null } };
    const html = render({ d: onMuse, clis: all });
    expect(text(html)).not.toContain("(missing)");
    const chat = ["Claude Code", "Codex", "OpenCode · not signed in", "Grok Build", "Muse Code", "Antigravity", "my-agent (Other)", "Grok 2 (Grok Build)"];
    expect(options(html, "The Chief: runs on")).toEqual(chat);
    expect(options(html, "Coordinators: runs on")).toEqual(chat);
    expect(options(html, "Agents: runs on")).toEqual([...chat.slice(0, 7), "aider (Other)", chat[7]]);
    expect(text(html)).not.toMatch(/\b(Inbox|New task|New chat|Gemini)\b/);
  });

  it("says No projects yet without any", () => {
    projects = [];
    expect(text(render())).toContain("No projects yet.");
  });
});
