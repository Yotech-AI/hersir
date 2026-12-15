// HT-59 QA: the contract of the Coordinators' pill, read on both sides as text (Vite's ?raw), word for word as the card gives
// it, so a change on one side without the other fails here:
// - `coordinatorsRunsOn(): Promise<{ line: RunsOn | null; counts: { line: RunsOn; n: number }[] }>` calls the Tauri command
//   `coordinators_runs_on`, a read on ALLOWED (not HOST_ONLY), which calls runs_on::coordinators;
// - `setCoordinatorsRunsOn(r: RunsOn): Promise<void>` calls `set_coordinators_runs_on`, on HOST_ONLY (as
//   `set_runs_on_defaults`), not on ALLOWED, which calls runs_on::set_coordinators: in one write the coordinators line
//   becomes `r`, every Coordinator goes on Default, and each Coordinator conversation's own Runs on is cleared, refusing what
//   set_chief refuses;
// - both registered with Tauri, in src/api.ts and src/types.ts; the read reloads when a chat, an agent or a setting changes.
import { describe, expect, it, vi } from "vitest";
import { READS } from "./lib/tables";
import libRs from "../src-tauri/src/lib.rs?raw";
import commandsRs from "../src-tauri/src/commands.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import runsOnRs from "../crates/gizai-core/src/runs_on.rs?raw";
import apiTs from "./api.ts?raw";
import typesTs from "./types.ts?raw";

const invoked: [string, unknown][] = [];
const LINE = { cli: "claude_code", model: "opus", effort: "max" };
const READ = { line: LINE, counts: [{ line: LINE, n: 30 }] };
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => { invoked.push([cmd, args]); return Promise.resolve(cmd === "coordinators_runs_on" ? READ : null); },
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
/** The core function `name` in runs_on.rs, to its end. */
const coreFn = (name: string) => {
  const at = runsOnRs.indexOf(`pub fn ${name}(`);
  expect(at, name).toBeGreaterThan(-1);
  return runsOnRs.slice(at, runsOnRs.indexOf("\n}", at));
};

describe("coordinatorsRunsOn", () => {
  it("is in src/api.ts as the card gives it, and calls coordinators_runs_on with nothing", async () => {
    expect(apiTs).toMatch(/export const coordinatorsRunsOn = \(\): Promise<\{ line: T\.RunsOn \| null; counts: \{ line: T\.RunsOn; n: number \}\[\] \}> =>\s*invoke<T\.CoordinatorsRunsOn>\("coordinators_runs_on"\);/);
    invoked.length = 0;
    expect(await api.coordinatorsRunsOn()).toEqual(READ);
    expect(invoked).toEqual([["coordinators_runs_on", undefined]]);
  });

  it("its type is in src/types.ts: the line or null, and how many run on each line", () => {
    expect(typesTs).toContain("export type CoordinatorsRunsOn = { line: RunsOn | null; counts: { line: RunsOn; n: number }[] };");
  });

  it("coordinators_runs_on is a read on ALLOWED, not on HOST_ONLY, registered with Tauri, and calls runs_on::coordinators off the async threads", () => {
    expect(allowed).toContain("read coordinators_runs_on = commands::coordinators_runs_on [st] ();");
    expect(allowed.match(/\bcoordinators_runs_on\b/g)).toHaveLength(2);
    expect(hostOnly.length).toBeGreaterThan(100);
    expect(hostOnly).not.toMatch(/"coordinators_runs_on"/);
    expect(handler).toMatch(/commands::coordinators_runs_on\b/);
    const cmd = command("coordinators_runs_on");
    expect(cmd).toContain("pub async fn coordinators_runs_on(st: State<'_, AppState>) -> R<gizai_core::runs_on::CoordinatorsLine> {");
    expect(cmd).toContain("off(&st, |st| gizai_core::runs_on::coordinators(&st.db).map_err(e)).await");
    expect(coreFn("coordinators")).toContain("pub fn coordinators(db: &Db) -> Result<CoordinatorsLine> {");
    // serialised as the card's names: line, counts, n
    const at = runsOnRs.indexOf("pub struct CoordinatorsLine");
    expect(runsOnRs.slice(runsOnRs.lastIndexOf("#[serde", at), at)).toContain('rename_all = "camelCase"');
    expect(runsOnRs.slice(at, runsOnRs.indexOf("}", at))).toMatch(/pub line: Option<RunsOn>,[\s\S]*pub counts: Vec<LineCount>,/);
    const lc = runsOnRs.indexOf("pub struct LineCount");
    expect(runsOnRs.slice(lc, runsOnRs.indexOf("}", lc))).toMatch(/pub line: RunsOn,\s*pub n: usize,/);
  });

  it("reloads when a chat, an agent or a setting changes (a conversation's own Runs on, a Coordinator's form, Settings → Defaults)", () => {
    expect(READS.coordinators_runs_on).toEqual(["chat_threads", "actors", "settings"]);
  });
});

describe("setCoordinatorsRunsOn", () => {
  it("is in src/api.ts as the card gives it, and calls set_coordinators_runs_on with the line", async () => {
    expect(apiTs).toContain('export const setCoordinatorsRunsOn = (r: T.RunsOn): Promise<void> => invoke<void>("set_coordinators_runs_on", { runsOn: r });');
    invoked.length = 0;
    expect(await api.setCoordinatorsRunsOn(LINE)).toBeNull();
    expect(invoked).toEqual([["set_coordinators_runs_on", { runsOn: LINE }]]);
  });

  it("set_coordinators_runs_on is on HOST_ONLY with set_runs_on_defaults and set_chief_runs_on, not on ALLOWED, and registered with Tauri", () => {
    expect(hostOnly).toMatch(/"set_coordinators_runs_on"/);
    expect(hostOnly).toMatch(/"set_runs_on_defaults"/);
    expect(hostOnly).toMatch(/"set_chief_runs_on"/);
    expect(allowed).not.toMatch(/\bset_coordinators_runs_on\b/);
    expect(handler).toMatch(/commands::set_coordinators_runs_on\b/);
  });

  it("calls runs_on::set_coordinators as you, and tells the window the settings, the agents and the chats changed", () => {
    const cmd = command("set_coordinators_runs_on");
    expect(cmd).toContain("pub async fn set_coordinators_runs_on<Rt: Runtime>(app: AppHandle<Rt>, st: State<'_, AppState>, runs_on: gizai_core::runs_on::RunsOn) -> R<()> {");
    expect(cmd).toContain("gizai_core::runs_on::set_coordinators(&st.db, &st.you_id, runs_on)");
    for (const t of ["settings", "actors", "chat_threads"]) expect(cmd).toContain(`changed(&app, "${t}");`);
    // in one write: the coordinators line, every Coordinator on Default, each Coordinator conversation's own Runs on cleared;
    // it refuses as set_chief does (clean_in, the chat's CLIs only), before it changes anything
    const fn = coreFn("set_coordinators");
    expect(fn).toContain("pub fn set_coordinators(db: &Db, actor: &str, line: RunsOn) -> Result<RunsOn> {");
    expect(fn.match(/db\.write\(/g)).toHaveLength(1);
    expect(fn).toContain('clean_in(c, line, "Coordinators", true)?');
    expect(fn.indexOf("clean_in(")).toBeLessThan(fn.indexOf("settings::set_in("));
    expect(fn).toContain("d.coordinators = line.clone();");
    expect(fn).toContain("runs_on_default=1");
    expect(fn).toContain("UPDATE chat_threads SET cli=NULL");
    expect(coreFn("set_chief")).toContain('clean_in(c, line, "The Chief", true)?');
  });
});
