// HT-65 QA: the contract of the pill under the chat's text box, read on both sides as text (Vite's ?raw), word for word as
// the card gives it, so a change on one side without the other fails here (HT-59 and the Coordinators' conversations build
// on it): `threadRunsOn(threadId: string): Promise<RunsOn>` calls the Tauri command `thread_runs_on`, a read on ALLOWED;
// `setChiefRunsOn(r: RunsOn): Promise<void>` calls `set_chief_runs_on`, on HOST_ONLY (as `set_runs_on_defaults`). Both are
// registered with Tauri and call runs_on::thread and runs_on::set_chief; RunsOn is the type of src/types.ts; the read
// reloads when a chat, an agent or a setting changes. The chat's text box gives the pill the chat's line and saves a pick
// with setChiefRunsOn; Runs on (set_chat_cli) is no longer on it. HT-123: the chat's pills became one trigger, RunsOnPanel,
// whose Chief row gets the same line and saves with the same pickLine; RunsOnPill stays for the board's text box and a
// Coordinator's own conversation.
import { describe, expect, it, vi } from "vitest";
import { READS } from "./lib/tables";
import libRs from "../src-tauri/src/lib.rs?raw";
import commandsRs from "../src-tauri/src/commands.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import runsOnRs from "../crates/gizai-core/src/runs_on.rs?raw";
import apiTs from "./api.ts?raw";
import typesTs from "./types.ts?raw";
import threadTsx from "./components/chat/ChatThread.tsx?raw";
import pillTsx from "./components/chat/RunsOnPill.tsx?raw";
import panelTsx from "./components/chat/RunsOnPanel.tsx?raw";

const invoked: [string, unknown][] = [];
const LINE = { cli: "claude_code", model: "sonnet", effort: "medium" };
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => { invoked.push([cmd, args]); return Promise.resolve(cmd === "thread_runs_on" ? LINE : null); },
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

describe("threadRunsOn", () => {
  it("is in src/api.ts as the card gives it, and calls thread_runs_on with the chat's id", async () => {
    expect(apiTs).toContain('export const threadRunsOn = (threadId: string): Promise<T.RunsOn> => invoke<T.RunsOn>("thread_runs_on", { threadId });');
    invoked.length = 0;
    expect(await api.threadRunsOn("c1")).toEqual(LINE);
    expect(invoked).toEqual([["thread_runs_on", { threadId: "c1" }]]);
  });

  it("thread_runs_on is a read on ALLOWED, not on HOST_ONLY, registered with Tauri, and calls runs_on::thread off the async threads", () => {
    expect(allowed).toContain("read thread_runs_on = commands::thread_runs_on [st] (thread_id: String);");
    expect(allowed.match(/\bthread_runs_on\b/g)).toHaveLength(2);
    expect(hostOnly.length).toBeGreaterThan(100);
    expect(hostOnly).not.toMatch(/"thread_runs_on"/);
    expect(handler).toMatch(/commands::thread_runs_on\b/);
    const cmd = command("thread_runs_on");
    expect(cmd).toContain("pub async fn thread_runs_on(st: State<'_, AppState>, thread_id: String) -> R<gizai_core::runs_on::RunsOn> {");
    expect(cmd).toContain("off(&st, move |st| gizai_core::runs_on::thread(&st.db, &thread_id).map_err(e)).await");
    expect(runsOnRs).toContain("pub fn thread(db: &Db, thread_id: &str) -> Result<RunsOn> {");
  });

  it("reloads when a chat, an agent or a setting changes (its own Runs on, the agent's line, Settings → Defaults and Coding CLIs)", () => {
    expect(READS.thread_runs_on).toEqual(["chat_threads", "actors", "settings"]);
  });
});

describe("setChiefRunsOn", () => {
  it("is in src/api.ts as the card gives it, and calls set_chief_runs_on with the line", async () => {
    expect(apiTs).toContain('export const setChiefRunsOn = (r: T.RunsOn): Promise<void> => invoke<void>("set_chief_runs_on", { runsOn: r });');
    invoked.length = 0;
    expect(await api.setChiefRunsOn(LINE)).toBeNull();
    expect(invoked).toEqual([["set_chief_runs_on", { runsOn: LINE }]]);
  });

  it("set_chief_runs_on is on HOST_ONLY with set_runs_on_defaults, not on ALLOWED, and registered with Tauri", () => {
    expect(hostOnly).toMatch(/"set_chief_runs_on"/);
    expect(hostOnly).toMatch(/"set_runs_on_defaults"/);
    expect(allowed).not.toMatch(/\bset_chief_runs_on\b/);
    expect(handler).toMatch(/commands::set_chief_runs_on\b/);
  });

  it("calls runs_on::set_chief as you, and tells the window the settings, the agents and the chats changed", () => {
    const cmd = command("set_chief_runs_on");
    expect(cmd).toContain("pub async fn set_chief_runs_on<Rt: Runtime>(app: AppHandle<Rt>, st: State<'_, AppState>, runs_on: gizai_core::runs_on::RunsOn) -> R<()> {");
    expect(cmd).toContain("gizai_core::runs_on::set_chief(&st.db, &st.you_id, runs_on)");
    for (const t of ["settings", "actors", "chat_threads"]) expect(cmd).toContain(`changed(&app, "${t}");`);
    expect(runsOnRs).toContain("pub fn set_chief(db: &Db, actor: &str, line: RunsOn) -> Result<RunsOn> {");
    // in one write: the chief line, the Chief on Default, the main chat's own Runs on cleared
    const fn = runsOnRs.slice(runsOnRs.indexOf("pub fn set_chief("), runsOnRs.indexOf("\n}", runsOnRs.indexOf("pub fn set_chief(")));
    expect(fn.match(/db\.write\(/g)).toHaveLength(1);
    expect(fn).toContain('clean_in(c, line, "The Chief", true)?');
    expect(fn).toContain("d.chief = line.clone();");
    expect(fn).toContain("runs_on_default=1");
    expect(fn).toContain("UPDATE chat_threads SET cli=NULL");
  });
});

describe("RunsOn and the pill", () => {
  it("RunsOn is HT-22's type in src/types.ts: { cli, model?, effort? }", () => {
    expect(typesTs).toContain("export type RunsOn = { cli: string; model?: string | null; effort?: string | null };");
  });

  it("RunsOnPill takes the card's props in src/components/chat/RunsOnPill.tsx", () => {
    // HT-59 adds `counts`, optional, for the Coordinators' title when they differ; the four props stay as HT-65 gave them.
    // HT-71 adds `name` and `byDefault`, optional, for a Coordinator's own pill (its title, and Default as its first choice)
    // HT-23 adds `changed` and `side`, optional, and `label` and `title` to byDefault, for a project's pill in the text box
    // ("Back to the project's default" first, the accent colour and "this request" once changed, the popover on its left),
    // and `title`, optional, the project's pill's own tooltip (the pick holds for this request's cards only). HT-97 takes
    // `side` away again: every pill sits under the text box on the right, and every popover opens on its right edge.
    expect(pillTsx).toMatch(/type Props = \{\s*who: string; value: RunsOn \| null; clis: ChatCli\[\]; onPick: \(r: RunsOn\) => Promise<void>;/);
    expect(pillTsx).toMatch(/\n\s*counts\?: \{ line: RunsOn; n: number \}\[\];\n/);
    expect(pillTsx).toMatch(/\n\s*name\?: string;\n/);
    expect(pillTsx).toMatch(/\n\s*byDefault\?: ByDefault;\n/);
    expect(pillTsx).toMatch(/\n\s*changed\?: boolean;\n/);
    expect(pillTsx).not.toMatch(/\bside\b/);
    expect(pillTsx).toMatch(/\n\s*title\?: string;\n\};/);
    expect(pillTsx).toContain("type ByDefault = { line: RunsOn; on: boolean; pick: () => Promise<void>; label?: string; title?: string };");
    expect(pillTsx).toContain("export function RunsOnPill({ who, value, clis, onPick, counts, name, byDefault, changed = false, title: ownTitle }: Props)");
    expect(pillTsx).toContain('<div ref={popRef} className="pop up right runs-on-pop" role="dialog" aria-label="Model and effort" onKeyDown={onKey}>');
  });

  it("the chat's text box gives it the chat's line (threadRunsOn) and saves a pick with setChiefRunsOn; set_chat_cli isn't used there", () => {
    // HT-123: through the one trigger's panel, whose Chief row saves with the Chief line's onPick
    expect(threadTsx).toContain("<RunsOnPanel chief={{ value: runsOn, onPick: pickLine }} clis={clis ?? []} projects={projects} web={web}");
    expect(threadTsx).not.toMatch(/<RunsOnPill\b/);
    expect(panelTsx).toContain("export type ChiefLine = { value: RunsOn; onPick: (r: RunsOn) => Promise<void> };");
    expect(panelTsx).toContain("<LineRow name={CHIEF} title={pillTitle(\"\")} value={chief.value} clis={clis} onPick={chief.onPick} report={report} />");
    expect(threadTsx).toContain("threadRunsOn(threadId)");
    expect(threadTsx).toMatch(/const pickLine = async \(r: RunsOn\) => \{\s*await setChiefRunsOn\(r\);/);
    expect(threadTsx).not.toMatch(/\bsetChatCli\b/);
  });
});
