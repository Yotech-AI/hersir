// GA-45: the agent form's Folders list (Permissions). HT-49: the form has no Folders any more: agents get extra folders from
// their CLI's own settings, and folders saved before stay as saved. Rendered to HTML on the server, so no data loads: this
// checks what a new agent's form shows, and what the form saves and loads again.
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { AgentDrawer } from "./AgentForm";
import { draftFrom, inputFrom, type AgentDraft } from "../lib/agents";
import { FOLDERS_NOTE } from "../lib/clis";
import { fitCliTools, NO_CLI_TOOLS, sameCliTools } from "../lib/cliTools";
import type { Member } from "../types";

describe("Folders in the agent form", () => {
  // HT-49: no Folders list, no Add folder and no Permissions section, for a board agent or the Chief
  it("are gone: no list, no Add folder and no Permissions section, for a board agent or the Chief", () => {
    for (const preset of [{ role: "backend" }, { name: "Chief", role: "lead", chat: true }]) {
      const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={preset} onClose={() => {}} />);
      for (const gone of [">Folders<", "Add folder", "<h3>Permissions</h3>", "They limit the file tools", "update_checkout",
        FOLDERS_NOTE.claude_code.replace(/'/g, "&#x27;")]) {
        expect(html, `${preset.role}: ${gone}`).not.toContain(gone);
      }
    }
  });

  it("says for each CLI what it does with the folders, and that an Other CLI can't limit them", () => {
    expect(Object.keys(FOLDERS_NOTE).sort()).toEqual(["claude_code", "codex", "gemini", "other"]);
    expect(FOLDERS_NOTE.claude_code).toContain("can't edit or write files in a read folder");
    expect(FOLDERS_NOTE.gemini).toContain("only the read and change folders");
    expect(FOLDERS_NOTE.other).toContain("can't limit folders");
  });
});

// HT-49: the draft has no folders, and a save sends none (null: unchanged), so folders saved before stay as saved and a new
// agent gets none.
describe("saving and loading the folders", () => {
  it("starts a new agent with none: the draft has no folders, and a save sends null", () => {
    expect(draftFrom(null)).not.toHaveProperty("folders");
    expect(inputFrom(draftFrom(null)).folders).toBeNull();
  });

  it("leaves a saved agent's folders out of the form, and a save leaves them as saved, also when another field changes", () => {
    const m = { actorId: "a1", name: "Backend Agent", roleKey: "backend", kind: "agent", isLead: false, allowedTools: [],
      folders: [{ path: "/home/u/Herd/shared", access: "read" }, { path: "/srv/out", access: "change" }] } as unknown as Member;
    const d = draftFrom(m);
    expect(d).not.toHaveProperty("folders");
    expect(inputFrom(d).folders).toBeNull();
    const input = inputFrom({ ...d, model: "sonnet" });
    expect([input.model, input.folders]).toEqual(["sonnet", null]);
  });
});

// GA-53: the agent form without Wake-up or heartbeat (the columns decide). HT-20: no Tools section any more (Hersir keeps
// no MCP servers, and the CLI's own tools are your CLI's settings). HT-49: no Chat, Memory or Permissions section either;
// the Chief's one setting for tools from outside Hersir (GA-418) sits in Agent, under Effort.
describe("the agent form without a Tools section (GA-53, HT-20)", () => {
  const sections = (html: string) => [...html.matchAll(/<h3>([^<]+)<\/h3>/g)].map((m) => m[1]);
  const section = (html: string, title: string) => {
    const at = html.indexOf(`<h3>${title}</h3>`);
    const next = html.indexOf("<h3>", at + 1);
    return html.slice(at, next < 0 ? undefined : next);
  };
  const OUTSIDE = "Tools from outside Hersir";

  it("has Agent, Work and Instructions (HT-49), and no Tools, Wake-up or heartbeat, opened from an empty spot", () => {
    const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ role: "backend" }} onClose={() => {}} />);
    expect(sections(html)).toEqual(["Agent", "Work", "Instructions"]);
    // HT-49: no Use memory of its own: Settings → Runs decides for every agent
    expect(html).not.toContain('id="a-memory"');
    expect(html).not.toContain("Use memory");
    expect(html).not.toContain("Wakes up");
    expect(html).not.toContain("Wake-up");
    expect(html).not.toMatch(/heartbeat/i);
    // Work holds only Cards at once
    const work = section(html, "Work");
    expect([...work.matchAll(/<label for="[^"]*">([^<]+)<\/label>/g)].map((m) => m[1])).toEqual(["Cards at once"]);
    expect(html).toMatch(/<option value="backend" selected="">/);
    // nothing of the Tools section is left: no MCP servers, Web, Browser or Built-in tools, and no other agent gets the Chief's setting
    for (const gone of ["<h3>Tools</h3>", ">MCP servers<", "Built-in tools", 'aria-label="Browser"', "Loading the tools…", OUTSIDE]) {
      expect(html, gone).not.toContain(gone);
    }
  });

  it("keeps the Chief's setting for tools from outside Hersir in Agent under Effort, on Ask for my OK; its board check went to Settings → Runs (HT-49)", () => {
    const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ name: "Chief", role: "lead", chat: true }} onClose={() => {}} />);
    expect(sections(html)).toEqual(["Agent", "Instructions"]);
    expect(html).not.toContain('aria-label="Board check minutes"');
    expect(html).not.toContain("Check the board every");
    expect(html).not.toMatch(/heartbeat/i);
    const agent = section(html, "Agent");
    expect(agent).toContain(`>${OUTSIDE}<`);
    const ask = (agent.match(/<input type="radio"[^>]*>/g) ?? []).find((i) => i.includes('name="outside-auto"') && i.includes('value="ask"')) ?? "";
    expect(ask).toContain('checked=""');
    // under Effort
    expect(agent.indexOf(OUTSIDE)).toBeGreaterThan(agent.indexOf('<label for="a-effort">Effort</label>'));
    expect(html).not.toContain("Monthly budget");
    expect(html).not.toContain("<h3>Tools</h3>");
    expect(html).not.toContain(">MCP servers<");
  });

  it("shows the setting in no other agent's form, also a Team Lead's without Chat", () => {
    for (const preset of [{ name: "Backend Agent", role: "backend" }, { name: "Team Lead", role: "lead" }, { name: "Scout", role: "research", chat: false }]) {
      const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={preset} onClose={() => {}} />);
      expect(html, preset.name).not.toContain(OUTSIDE);
      expect(html, preset.name).not.toContain('name="outside-auto"');
    }
  });

  it("loads an agent saved with MCP switches without them, and saves the rest without them or an old heartbeat", () => {
    const m = { actorId: "a1", name: "Backend Agent 2", roleKey: "backend", kind: "agent", isLead: false, allowedTools: [], chatEnabled: false,
      wakeup: "heartbeat", heartbeatMinutes: 20, boardCheckMinutes: null,
      tools: { mcp: [{ serverId: "otus", on: true, toolsOff: ["delete_doc"] }] } } as unknown as Member;
    const d = draftFrom(m);
    expect(d).not.toHaveProperty("mcp");
    expect(d).not.toHaveProperty("wakeup");
    const input = inputFrom({ ...d, maxRuns: "2" });
    expect(input.maxRuns).toBe(2);
    for (const k of ["mcp", "tools", "wakeup", "heartbeatMinutes"]) expect(input, k).not.toHaveProperty(k);
  });

  it("saves no MCP switches and sends the CLI tools only when they changed: no saveAgentMcp, and the saved tools go back as they were", async () => {
    const form = (await import("./AgentForm.tsx?raw")).default;
    expect(form).not.toContain("saveAgentMcp");
    expect(form).not.toContain("AgentToolsField");
    expect(form).not.toContain("AgentCliToolsFields");
    expect(form).toContain("if (!sameCliTools(cliTools, initial.cliTools)) await saveAgentCliTools(id, cliToolsToSave(cliTools, initial.cliTools));");
    // the only switch the form changes is the Chief's Auto
    expect(form.match(/set\("cliTools",[^)]*\)/g)).toEqual(['set("cliTools", { ...d.cliTools, outsideAuto: v })']);
  });
});

// HT-21: Hersir has no tool rules of its own. The agent form asks for the name, role, Runs on, model, effort, cards at once
// and instructions, and nothing about tools: no Permission mode and no Allowed commands (they were in Permissions, with
// suggestions under them). The Chief's one setting for tools from outside Hersir (GA-418) stays.
describe("the agent form asks nothing about tools (HT-21)", () => {
  const labels = (html: string) => [...html.matchAll(/<label(?: for="[^"]*")?>([^<]+)<\/label>/g)].map((m) => m[1]);
  const section = (html: string, title: string) => {
    const at = html.indexOf(`<h3>${title}</h3>`);
    const next = html.indexOf("<h3>", at + 1);
    return html.slice(at, next < 0 ? undefined : next);
  };
  const GONE = ["Permission mode", "Allowed commands", 'id="a-perm"', 'id="a-tools"', "tool-sugg", "acceptEdits", "Bash(", "Everything else is refused"];

  it("asks a new board agent for name, role, Runs on, model, effort, cards at once and instructions, and the Chief only for Runs on, model, effort and instructions (HT-49)", () => {
    for (const preset of [{ role: "backend" }, { name: "QA Agent", role: "qa" }]) {
      const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={preset} onClose={() => {}} />);
      expect(labels(html), preset.role).toEqual(["Name", "Role", "Runs on", "Model", "Effort", "Cards at once", "Instructions"]);
      for (const id of ["a-name", "a-role", "a-cli", "a-model", "a-effort", "a-runs"]) expect(html, `${preset.role}: ${id}`).toContain(`id="${id}"`);
      for (const gone of GONE) expect(html, `${preset.role}: ${gone}`).not.toContain(gone);
    }
    const chief = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ name: "Chief", role: "lead", chat: true }} onClose={() => {}} />);
    expect(labels(chief)).toEqual(["Runs on", "Model", "Effort", "Tools from outside Hersir", "Instructions"]);
    for (const id of ["a-cli", "a-model", "a-effort"]) expect(chief, id).toContain(`id="${id}"`);
    for (const id of ["a-name", "a-role", "a-runs"]) expect(chief, id).not.toContain(`id="${id}"`);
    for (const gone of GONE) expect(chief, `lead: ${gone}`).not.toContain(gone);
  });

  it("has no Permissions section (HT-49): no folders or budget, and the Chief's setting for tools from outside Hersir sits in Agent", () => {
    const backend = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ role: "backend" }} onClose={() => {}} />);
    const chiefHtml = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ name: "Chief", role: "lead", chat: true }} onClose={() => {}} />);
    for (const html of [backend, chiefHtml]) {
      expect(html).not.toContain("<h3>Permissions</h3>");
      expect(labels(html)).not.toContain("Folders");
      expect(labels(html)).not.toContain("Monthly budget ($)");
    }
    expect(section(chiefHtml, "Agent")).toContain('name="outside-auto"');
  });

  it("no longer fetches a role's allowed commands: no roleTools in the form or the commands", async () => {
    const form = (await import("./AgentForm.tsx?raw")).default;
    const api = (await import("../api.ts?raw")).default;
    for (const gone of ["roleTools", "role_tools", "permissionMode", "allowedTools", "PERMISSIONS", "usesAllowedTools", "parseTools", "oneRule"]) {
      expect(form, gone).not.toContain(gone);
    }
    expect(api).not.toContain("role_tools");
    expect(api).not.toContain("roleTools");
  });
});

// GA-96: Shares memory with, in the Memory section under Use memory. HT-49: gone from the form, with the Memory section:
// sharing saved before stays as it is (src/lib/memoryGroups.test.ts), and a new agent gets its own folder.
describe("Shares memory with in the agent form (GA-96)", () => {
  it("is gone, with the Memory section, from every agent's form (HT-49)", () => {
    for (const preset of [{ role: "backend" }, { name: "Ops: 2/3", role: "devops" }, { name: "Chief", role: "lead", chat: true }, { name: "Team Lead", role: "lead" }]) {
      const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={preset} onClose={() => {}} />);
      for (const gone of ["<h3>Memory</h3>", 'id="a-shares"', "Shares memory with", "Its own folder", "The Chief keeps its own notes"]) {
        expect(html, `${JSON.stringify(preset)}: ${gone}`).not.toContain(gone);
      }
    }
  });
});

// GA-99, where GA-93 meets GA-96: Slash commands and skills (saved with saveAgentCliTools) and Shares memory with (Memory,
// saved with updateAgent). HT-20: the form has no Tools section, so slash commands keep what was saved. HT-49: the form has
// no Shares memory with either: a save sends none (null), so the saved sharing stays, and doesn't send the CLI tools again.
describe("Slash commands and skills as saved, next to Shares memory with (GA-99, HT-20)", () => {
  const saved = { actorId: "a2", name: "Backend Agent 2", roleKey: "backend", kind: "agent", isLead: false, allowedTools: [], adapter: "claude_code",
    sharesMemoryWith: "a1", cliTools: { ...NO_CLI_TOOLS, slashCommands: true } } as unknown as Member;
  /** What Save changes sends for draft `d` (as AgentDrawer's save): the agent with its Shares memory with, and its CLI
   *  tools only when they changed (null: not sent). */
  const sends = (d: AgentDraft, initial: AgentDraft) => {
    const tools = fitCliTools(d.cliTools, "claude_code");
    return { sharesMemoryWith: inputFrom(d).sharesMemoryWith, slashCommands: sameCliTools(tools, initial.cliTools) ? null : tools.slashCommands };
  };

  it("has neither Shares memory with nor a Tools section with the switch", () => {
    const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ role: "backend" }} onClose={() => {}} />);
    expect(html).not.toContain("Shares memory with");
    expect(html).not.toContain("<h3>Tools</h3>");
    expect(html).not.toContain("Slash commands and skills");
  });

  it("loads slash commands as saved, and no shared folder into the form", () => {
    const initial = draftFrom(saved);
    expect(initial.cliTools.slashCommands).toBe(true);
    expect(initial).not.toHaveProperty("memoryWith");
  });

  it("a change to another field keeps slash commands on, doesn't send the CLI tools again, and leaves the shared folder as saved", () => {
    const initial = draftFrom(saved);
    expect(sends({ ...initial, model: "sonnet" }, initial)).toEqual({ sharesMemoryWith: null, slashCommands: null });
    expect(sends(initial, initial)).toEqual({ sharesMemoryWith: null, slashCommands: null });
    expect(draftFrom({ ...saved, sharesMemoryWith: "a3" } as Member).cliTools.slashCommands).toBe(true);
  });
});
