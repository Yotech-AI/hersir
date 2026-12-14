// GA-45: the agent form's Folders list (Permissions). Rendered to HTML on the server, so no data loads: this checks
// what a new agent's form shows, and what the form saves and loads again.
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { AgentDrawer } from "./AgentForm";
import { draftFrom, foldersFrom, inputFrom, type AgentDraft } from "../lib/agents";
import { FOLDERS_NOTE } from "../lib/clis";
import { fitCliTools, NO_CLI_TOOLS, sameCliTools } from "../lib/cliTools";
import type { Member } from "../types";

describe("Folders in the agent form", () => {
  it("shows the list with an Add folder button and says it limits the file tools, not the commands", () => {
    const html = renderToStaticMarkup(<AgentDrawer teamId="t1" onClose={() => {}} />);
    const permissions = html.slice(html.indexOf("Permissions"));
    expect(permissions).toContain(">Folders<");
    expect(permissions).toContain("Add folder");
    // HT-21: no allowed commands any more
    expect(html).toContain("They limit the file tools, not the commands it runs: a command can still reach any folder.");
    expect(html).toContain("Never /, your home folder, Hersir&#x27;s data folder or folders with keys (~/.ssh, ~/.gnupg, ~/.config, …).");
    expect(html).toContain(FOLDERS_NOTE.claude_code.replace(/'/g, "&#x27;"));
    expect(html).not.toContain("update_checkout");
  });

  it("tells the Chief that it only reads them in chat", () => {
    const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ name: "Chief", role: "lead", chat: true }} onClose={() => {}} />);
    expect(html).toContain("In chat the Chief only reads them; read and change also lets it update that folder (update_checkout) after you say yes in the chat.");
  });

  it("says for each CLI what it does with the folders, and that an Other CLI can't limit them", () => {
    expect(Object.keys(FOLDERS_NOTE).sort()).toEqual(["claude_code", "codex", "gemini", "other"]);
    expect(FOLDERS_NOTE.claude_code).toContain("can't edit or write files in a read folder");
    expect(FOLDERS_NOTE.gemini).toContain("only the read and change folders");
    expect(FOLDERS_NOTE.other).toContain("can't limit folders");
  });
});

describe("saving and loading the folders", () => {
  it("starts a new agent with none", () => {
    expect(draftFrom(null).folders).toEqual([]);
    expect(inputFrom(draftFrom(null)).folders).toEqual([]);
  });

  it("sends the rows trimmed, without the empty ones, each with its access", () => {
    const d = { ...draftFrom(null), folders: [{ path: " ~/Herd/shared ", access: "read" as const }, { path: "   ", access: "change" as const },
      { path: "/srv/out", access: "change" as const }] };
    expect(inputFrom(d).folders).toEqual([{ path: "~/Herd/shared", access: "read" }, { path: "/srv/out", access: "change" }]);
    expect(foldersFrom([])).toEqual([]);
  });

  it("loads a saved agent's folders back into the form, as saved", () => {
    const m = { actorId: "a1", name: "Backend Agent", roleKey: "backend", kind: "agent", isLead: false, allowedTools: [],
      folders: [{ path: "/home/u/Herd/shared", access: "read" }, { path: "/srv/out", access: "change" }] } as unknown as Member;
    const d = draftFrom(m);
    expect(d.folders).toEqual([{ path: "/home/u/Herd/shared", access: "read" }, { path: "/srv/out", access: "change" }]);
    expect(inputFrom(d).folders).toEqual(d.folders);
    // an agent saved before folders existed has none
    expect(draftFrom({ ...m, folders: undefined }).folders).toEqual([]);
  });

  it("keeps the agent's folders when another field changes", () => {
    const m = { actorId: "a1", name: "Backend Agent", roleKey: "backend", kind: "agent", isLead: false, allowedTools: [],
      folders: [{ path: "/srv/out", access: "change" }] } as unknown as Member;
    const input = inputFrom({ ...draftFrom(m), model: "sonnet" });
    expect([input.model, input.folders]).toEqual(["sonnet", [{ path: "/srv/out", access: "change" }]]);
  });
});

// GA-53: the agent form without Wake-up or heartbeat (the columns decide). HT-20: no Tools section any more (Hersir keeps
// no MCP servers, and the CLI's own tools are your CLI's settings); the Chief's one setting for tools from outside Hersir
// (GA-418) is in Permissions.
describe("the agent form without a Tools section (GA-53, HT-20)", () => {
  const sections = (html: string) => [...html.matchAll(/<h3>([^<]+)<\/h3>/g)].map((m) => m[1]);
  const section = (html: string, title: string) => {
    const at = html.indexOf(`<h3>${title}</h3>`);
    const next = html.indexOf("<h3>", at + 1);
    return html.slice(at, next < 0 ? undefined : next);
  };
  const OUTSIDE = "Tools from outside Hersir";

  it("has Agent, Chat, Memory (GA-19), Work, Permissions and Instructions, and no Tools, Wake-up or heartbeat, opened from an empty spot", () => {
    const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ role: "backend" }} onClose={() => {}} />);
    expect(sections(html)).toEqual(["Agent", "Chat", "Memory", "Work", "Permissions", "Instructions"]);
    // Use memory, on for a new agent
    expect(section(html, "Memory")).toContain('<input id="a-memory" type="checkbox" checked=""/> Use memory');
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

  it("keeps the Chief's board check in Chat, and its setting for tools from outside Hersir in Permissions, on Ask for my OK", () => {
    const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ name: "Chief", role: "lead", chat: true }} onClose={() => {}} />);
    expect(sections(html)).toEqual(["Agent", "Chat", "Memory", "Work", "Permissions", "Instructions"]);
    expect(section(html, "Chat")).toContain('aria-label="Board check minutes"');
    expect(html).not.toMatch(/heartbeat/i);
    const permissions = section(html, "Permissions");
    expect(permissions).toContain(`>${OUTSIDE}<`);
    const ask = (permissions.match(/<input type="radio"[^>]*>/g) ?? []).find((i) => i.includes('name="outside-auto"') && i.includes('value="ask"')) ?? "";
    expect(ask).toContain('checked=""');
    // after the folders, before the budget
    expect(permissions.indexOf(OUTSIDE)).toBeGreaterThan(permissions.indexOf(">Folders<"));
    expect(permissions.indexOf(OUTSIDE)).toBeLessThan(permissions.indexOf("Monthly budget"));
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

  it("asks for name, role, Runs on, model, effort, cards at once and instructions, for a new agent and for the Chief", () => {
    for (const preset of [{ role: "backend" }, { name: "QA Agent", role: "qa" }, { name: "Chief", role: "lead", chat: true }]) {
      const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={preset} onClose={() => {}} />);
      const l = labels(html);
      for (const want of ["Name", "Role", "Runs on", "Model", "Effort", "Cards at once", "Instructions"]) expect(l, `${preset.role}: ${want}`).toContain(want);
      for (const id of ["a-name", "a-role", "a-cli", "a-model", "a-effort", "a-runs"]) expect(html, `${preset.role}: ${id}`).toContain(`id="${id}"`);
      for (const gone of GONE) expect(html, `${preset.role}: ${gone}`).not.toContain(gone);
    }
  });

  it("has a Permissions section with only the folders and the budget, and the Chief's setting for tools from outside Hersir", () => {
    const backend = section(renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ role: "backend" }} onClose={() => {}} />), "Permissions");
    expect(backend).toContain("Its folders and monthly budget. What it may run is set in Claude Code&#x27;s own settings.");
    expect(labels(backend)).toEqual(["Folders", "Monthly budget ($)"]);
    const chief = section(renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ name: "Chief", role: "lead", chat: true }} onClose={() => {}} />), "Permissions");
    expect(labels(chief)).toEqual(["Folders", "Tools from outside Hersir", "Monthly budget ($)"]);
    expect(chief).toContain('name="outside-auto"');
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

// GA-96: Shares memory with, in the Memory section under Use memory. Rendered on the server, so no agents load: the
// choices themselves are checked in src/lib/memoryGroups.test.ts.
describe("Shares memory with in the agent form (GA-96)", () => {
  const memory = (html: string) => html.slice(html.indexOf("<h3>Memory</h3>"), html.indexOf("<h3>", html.indexOf("<h3>Memory</h3>") + 1));
  const select = (html: string) => memory(html).match(/<select id="a-shares"[^>]*>.*?<\/select>/)?.[0] ?? "";

  it("sits under Use memory, on Its own folder for a new agent, and says what sharing does", () => {
    const html = memory(renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ role: "backend" }} onClose={() => {}} />));
    expect(html).toContain("Each agent has its own folder in Memory, or shares another agent&#x27;s.");
    expect(html.indexOf("Use memory")).toBeGreaterThan(-1);
    expect(html.indexOf('<label for="a-shares">Shares memory with</label>')).toBeGreaterThan(html.indexOf("Use memory"));
    expect(select(html)).toMatch(/^<select id="a-shares" class="select">/);
    expect(select(html)).toContain('<option value="" selected="">Its own folder</option>');
    expect(html).toContain("Backend Agent 2 with Backend Agent");
    expect(html).toContain("Joining moves its notes into that folder; back to its own folder, it starts a fresh Notes.");
  });

  it("names the new agent's own folder by its name", () => {
    const html = memory(renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ name: "Ops: 2/3", role: "devops" }} onClose={() => {}} />));
    expect(html).toContain("Its own folder (Agents/Ops- 2-3/)");
  });

  it("is off on the Chief's form, which keeps its own notes", () => {
    for (const preset of [{ name: "Chief", role: "lead", chat: true }, { name: "Team Lead", role: "lead" }, { name: "Chat Agent", role: "backend", chat: true }]) {
      const html = memory(renderToStaticMarkup(<AgentDrawer teamId="t1" preset={preset} onClose={() => {}} />));
      expect(select(html), JSON.stringify(preset)).toMatch(/^<select id="a-shares" class="select" disabled="">/);
      expect(html).toContain("The Chief keeps its own notes, in Chief/.");
    }
  });
});

// GA-99, where GA-93 meets GA-96: Slash commands and skills (saved with saveAgentCliTools) and Shares memory with (Memory,
// saved with updateAgent). HT-20: the form has no Tools section, so slash commands keep what was saved; a change to Shares
// memory with doesn't send the CLI tools again.
describe("Slash commands and skills as saved, next to Shares memory with (GA-99, HT-20)", () => {
  const saved = { actorId: "a2", name: "Backend Agent 2", roleKey: "backend", kind: "agent", isLead: false, allowedTools: [], adapter: "claude_code",
    sharesMemoryWith: "a1", cliTools: { ...NO_CLI_TOOLS, slashCommands: true } } as unknown as Member;
  /** What Save changes sends for draft `d` (as AgentDrawer's save): the agent with its Shares memory with, and its CLI
   *  tools only when they changed (null: not sent). */
  const sends = (d: AgentDraft, initial: AgentDraft) => {
    const tools = fitCliTools(d.cliTools, "claude_code");
    return { sharesMemoryWith: inputFrom(d).sharesMemoryWith, slashCommands: sameCliTools(tools, initial.cliTools) ? null : tools.slashCommands };
  };

  it("has Shares memory with in Memory, and no Tools section with the switch", () => {
    const html = renderToStaticMarkup(<AgentDrawer teamId="t1" preset={{ role: "backend" }} onClose={() => {}} />);
    expect(html.indexOf('<label for="a-shares">Shares memory with</label>')).toBeGreaterThan(html.indexOf("<h3>Memory</h3>"));
    expect(html).not.toContain("<h3>Tools</h3>");
    expect(html).not.toContain("Slash commands and skills");
  });

  it("loads both", () => {
    const initial = draftFrom(saved);
    expect([initial.cliTools.slashCommands, initial.memoryWith]).toEqual([true, "a1"]);
  });

  it("changing Shares memory with keeps slash commands on and doesn't send the CLI tools again", () => {
    const initial = draftFrom(saved);
    expect(sends({ ...initial, memoryWith: "" }, initial)).toEqual({ sharesMemoryWith: "", slashCommands: null });
    expect(sends({ ...initial, memoryWith: "a3" }, initial)).toEqual({ sharesMemoryWith: "a3", slashCommands: null });
    expect(draftFrom({ ...saved, sharesMemoryWith: "a3" } as Member).cliTools.slashCommands).toBe(true);
  });
});
