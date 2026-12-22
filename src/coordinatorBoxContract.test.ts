// HT-71 QA: the contract of a Coordinator's text box and pill, read on both sides as text (Vite's ?raw), word for word as the
// card gives it, so a change on one side without the other fails here:
// - `messageCoordinator(projectId: string, text: string, files?: string[]): Promise<string>` calls the Tauri command
//   `message_coordinator` with the files (none: an empty list), a write on ALLOWED on its project, whose files a device
//   names by its uploads, as `send_chat`'s (`paths_in`, `paths_key`, `only_uploaded`);
// - `setCoordinatorRunsOn(projectId: string, r: RunsOn | null): Promise<void>` calls `set_coordinator_runs_on`, on HOST_ONLY,
//   not on ALLOWED, registered with Tauri, which calls runs_on::set_coordinator: in one write that Coordinator's own line, or
//   with null Default (the coordinators line), and its conversation's own Runs on cleared, refusing what set_chief refuses;
// - both chats render the same text box: ChatThread.tsx and CoordinatorChat.tsx draw the shared Composer, and neither has a
//   text box (MarkdownEditor) or a queue of its own.
import { describe, expect, it, vi } from "vitest";
import libRs from "../src-tauri/src/lib.rs?raw";
import commandsRs from "../src-tauri/src/commands.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import filesRs from "../src-tauri/src/remote/files.rs?raw";
import forwardRs from "../src-tauri/src/remote/forward.rs?raw";
import runsOnRs from "../crates/gizai-core/src/runs_on.rs?raw";
import apiTs from "./api.ts?raw";
import typesTs from "./types.ts?raw";
import threadTsx from "./components/chat/ChatThread.tsx?raw";
import coordTsx from "./components/chat/CoordinatorChat.tsx?raw";

const invoked: [string, unknown][] = [];
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => { invoked.push([cmd, args]); return Promise.resolve(cmd === "message_coordinator" ? "c-ht" : null); },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const api = await import("./api");

const allowed = dispatchRs.slice(dispatchRs.indexOf("remote_commands! {"), dispatchRs.indexOf("pub const HOST_ONLY"));
const hostOnly = /pub const HOST_ONLY: &\[&str\] = &\[([\s\S]*?)\];/.exec(dispatchRs)?.[1] ?? "";
const handler = /generate_handler!\[([\s\S]*?)\]\)/.exec(libRs)?.[1] ?? "";
/** The Tauri command `name`'s function, to its end. */
const command = (name: string) => {
  const at = commandsRs.indexOf(`pub async fn ${name}`);
  expect(at, name).toBeGreaterThan(-1);
  return commandsRs.slice(at, commandsRs.indexOf("\n}", at));
};

describe("messageCoordinator", () => {
  it("is in src/api.ts as the card gives it, and sends the files with the message", async () => {
    // HT-23 adds `picks` (the pills of the projects named with @), left out when there are none
    expect(apiTs).toMatch(/export const messageCoordinator = \(projectId: string, text: string, files\?: string\[\], picks: T\.RunsOnPick\[\] = \[\]\): Promise<string> =>/);
    invoked.length = 0;
    expect(await api.messageCoordinator("p-ht", "See the file", ["/home/you/columns.csv"])).toBe("c-ht");
    expect(await api.messageCoordinator("p-ht", "No file")).toBe("c-ht");
    const picks = [{ project: "HT", runsOn: { cli: "claude_code", model: "opus", effort: "high" } }];
    expect(await api.messageCoordinator("p-ht", "On Opus", [], picks)).toBe("c-ht");
    expect(invoked).toEqual([
      ["message_coordinator", { projectId: "p-ht", text: "See the file", files: ["/home/you/columns.csv"] }],
      ["message_coordinator", { projectId: "p-ht", text: "No file", files: [] }],
      ["message_coordinator", { projectId: "p-ht", text: "On Opus", files: [], picks }],
    ]);
  });

  it("its command takes the files and sends them with the message (HT-23: send_yours_picked, with the picks)", () => {
    const fn = command("message_coordinator");
    // HT-177: and the device it was written on, which only a host's dispatch sets (from_device)
    expect(fn).toMatch(/project_id: String, text: String, files: Option<Vec<String>>,\s+picks: Option<Vec<gizai_core::runs_on::Pick>>, from_device: Option<gizai_core::chat::SentFrom>\) -> R<String>/);
    expect(fn).toContain("send_yours_from(&st, &project_id, &text, files.unwrap_or_default(), picks.unwrap_or_default(), from_device)");
    expect(handler).toMatch(/\bcommands::message_coordinator\b/);
  });

  it("is a write on its project for a device, whose files are its uploads, as send_chat's", () => {
    expect(allowed).toContain("write message_coordinator = commands::message_coordinator [st] (project_id: String, text: String, files: Option<Vec<String>>, picks: Option<Vec<gizai_core::runs_on::Pick>>, from_device: Option<gizai_core::chat::SentFrom>) @ Project(project_id);");
    expect(hostOnly).not.toMatch(/"message_coordinator"/);
    expect(dispatchRs).toContain('"send_chat" | "message_coordinator" => paths_in(args, "files"),');
    expect(filesRs).toContain('"send_chat" | "message_coordinator" => Some("files"),');
    expect(forwardRs).toContain('"send_chat" | "message_coordinator" | "add_files" => {');
  });
});

describe("setCoordinatorRunsOn", () => {
  it("is in src/api.ts as the card gives it, and calls set_coordinator_runs_on with the project and the line or null", async () => {
    expect(apiTs).toMatch(/export const setCoordinatorRunsOn = \(projectId: string, r: T\.RunsOn \| null\): Promise<void> =>\s*invoke<void>\("set_coordinator_runs_on", \{ projectId, runsOn: r \}\);/);
    invoked.length = 0;
    const line = { cli: "claude_code", model: "sonnet", effort: "high" };
    await api.setCoordinatorRunsOn("p-ht", line);
    await api.setCoordinatorRunsOn("p-ht", null);
    expect(invoked).toEqual([
      ["set_coordinator_runs_on", { projectId: "p-ht", runsOn: line }],
      ["set_coordinator_runs_on", { projectId: "p-ht", runsOn: null }],
    ]);
  });

  it("RunsOn is the type it takes, in src/types.ts", () => {
    expect(typesTs).toContain("export type RunsOn = { cli: string; model?: string | null; effort?: string | null };");
  });

  it("set_coordinator_runs_on is on HOST_ONLY, not on ALLOWED, registered with Tauri, and calls runs_on::set_coordinator", () => {
    expect(hostOnly).toMatch(/"set_coordinator_runs_on"/);
    expect(allowed).not.toMatch(/\bset_coordinator_runs_on\b/);
    expect(handler).toMatch(/\bcommands::set_coordinator_runs_on\b/);
    const fn = command("set_coordinator_runs_on");
    expect(fn).toContain("project_id: String,");
    expect(fn).toContain("runs_on: Option<gizai_core::runs_on::RunsOn>) -> R<()>");
    expect(fn).toContain("gizai_core::runs_on::set_coordinator(&st.db, &st.you_id, &project_id, runs_on)");
    // the pill and the Coordinators' pill read again
    expect(fn).toContain('changed(&app, "actors");');
    expect(fn).toContain('changed(&app, "chat_threads");');
  });

  it("runs_on::set_coordinator is one write that refuses as set_chief does and clears its conversation's own Runs on", () => {
    const at = runsOnRs.indexOf("pub fn set_coordinator(");
    expect(at).toBeGreaterThan(-1);
    const fn = runsOnRs.slice(at, runsOnRs.indexOf("\n}", at));
    expect(fn).toContain("pub fn set_coordinator(db: &Db, actor: &str, project_id: &str, line: Option<RunsOn>) -> Result<RunsOn>");
    expect(fn.match(/db\.write\(/g)).toHaveLength(1);
    expect(fn).toMatch(/clean_in\(c, l, &format!\("\{key\} Coordinator"\), true\)\?/);
    expect(fn).toContain("runs_on_default=1");
    expect(fn).toContain("defaults_in(w.conn())?.coordinators");
    expect(fn).toContain("UPDATE chat_threads SET cli=NULL");
  });
});

describe("both chats render the same text box", () => {
  it("ChatThread.tsx and CoordinatorChat.tsx draw the shared Composer and ChatQueue, and neither has a box or a queue of its own", () => {
    for (const [name, src] of [["ChatThread.tsx", threadTsx], ["CoordinatorChat.tsx", coordTsx]] as const) {
      expect(src, name).toMatch(/import \{[^}]*\bComposer\b[^}]*\} from "\.\/Composer";/);
      expect(src.match(/<Composer /g), name).toHaveLength(1);
      expect(src, name).toMatch(/import \{ ChatQueue \} from "\.\/ChatQueue";/);
      expect(src, name).not.toContain("<MarkdownEditor");
      expect(src, name).not.toMatch(/function (Composer|Queued)\b/);
    }
    // each with its own words and its own draft: the Chief's thread's, a Coordinator's thread's (or its project's first)
    // the Chief's, or your own answer's while the sheet above the box holds an ask (T3 Code's)
    expect(threadTsx).toContain("const boxWords = sheetAsk ? answerWords(chief) : chief;");
    expect(threadTsx).toContain("words={boxWords}");
    expect(coordTsx).toContain("words={coordinatorWords(name)}");
    expect(coordTsx).toContain("const draftKey = threadId ?? `coordinator:${projectKey}`;");
    // the Coordinator's pill sets its own line, not the Chief's or the Coordinators'
    expect(coordTsx).toContain("await setCoordinatorRunsOn(c.projectId, r);");
    expect(coordTsx).toContain("await setCoordinatorRunsOn(c.projectId, null);");
    expect(coordTsx).not.toMatch(/\bsetChiefRunsOn\b|\bsetCoordinatorsRunsOn\b/);
  });
});
