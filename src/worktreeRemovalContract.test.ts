// HT-162 QA: Stop on Settings → Data's removal is the command `cancel_worktree_removal()`, with no arguments. src/api.ts
// sends it by that name (cancelWorktreeRemoval) and gets the removal back, or null; src/types.ts's WorktreeRemoval has
// `stopped`; the command is registered with Tauri and is on HOST_ONLY in src-tauri/src/remote/dispatch.rs, never on
// ALLOWED, beside HT-116's start_worktree_removal and worktree_removal.
import { afterEach, describe, expect, it, vi } from "vitest";
import typesTs from "./types.ts?raw";
import apiTs from "./api.ts?raw";
import libRs from "../src-tauri/src/lib.rs?raw";
import commandsRs from "../src-tauri/src/commands.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";

const invoked: [string, unknown][] = [];
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args?: unknown) => { invoked.push([cmd, args]); return Promise.resolve(null); } }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const api = await import("./api");

/** The names in dispatch.rs's `pub const <name>: &[&str] = &[ … ];`, without comments. */
function list(name: string): string[] {
  const at = dispatchRs.indexOf(`pub const ${name}: &[&str] = &[`);
  expect(at, `${name} in dispatch.rs`).toBeGreaterThan(-1);
  const body = dispatchRs.slice(at, dispatchRs.indexOf("];", at)).split("= &[")[1]!;
  return body.split("\n").map((l) => l.replace(/\/\/.*$/, "")).join("\n").match(/"([a-z0-9_]+)"/g)!.map((s) => s.slice(1, -1));
}

afterEach(() => { invoked.length = 0; });

describe("HT-162: cancel_worktree_removal", () => {
  it("api.ts sends it by its name, with no arguments, and returns what the backend answers", async () => {
    expect(await api.cancelWorktreeRemoval()).toBeNull();
    expect(invoked).toEqual([["cancel_worktree_removal", undefined]]);
    expect(apiTs).toContain('invoke<T.WorktreeRemoval | null>("cancel_worktree_removal")');
  });

  it("types.ts's WorktreeRemoval has stopped", () => {
    const t = typesTs.slice(typesTs.indexOf("export type WorktreeRemoval = {"));
    expect(t.slice(0, t.indexOf("};"))).toMatch(/\bstopped\?: boolean;/);
  });

  it("is a Tauri command, registered, and on HOST_ONLY only", () => {
    expect(commandsRs).toMatch(/#\[tauri::command\]\s*pub async fn cancel_worktree_removal\(st: State<'_, AppState>\) -> R<Option<crate::worktrees::RemovalJob>>/);
    expect(libRs).toContain("commands::cancel_worktree_removal");
    const host = list("HOST_ONLY");
    expect(host).toEqual(expect.arrayContaining(["start_worktree_removal", "worktree_removal", "cancel_worktree_removal"]));
    expect(host.filter((c) => c === "cancel_worktree_removal")).toHaveLength(1);
    expect(dispatchRs.slice(dispatchRs.indexOf("\nremote_commands! {"))).not.toMatch(/\b(read|write) cancel_worktree_removal\b/);
  });
});
