// HT-166 QA: Settings → Data's hint to install sccache asks the command `sccache_hint()`, with no arguments. src/api.ts
// sends it by that name (sccacheHint) and gets a boolean back (src/types.ts's SccacheHint); the command is registered
// with Tauri and is on HOST_ONLY in src-tauri/src/remote/dispatch.rs (it looks at the host's PATH and its projects'
// folders), never on ALLOWED nor in remote_commands!.
import { afterEach, describe, expect, it, vi } from "vitest";
import typesTs from "./types.ts?raw";
import apiTs from "./api.ts?raw";
import libRs from "../src-tauri/src/lib.rs?raw";
import commandsRs from "../src-tauri/src/commands.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";

const invoked: [string, unknown][] = [];
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args?: unknown) => { invoked.push([cmd, args]); return Promise.resolve(true); } }));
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

describe("HT-166: sccache_hint", () => {
  it("api.ts sends it by its name, with no arguments, and returns what the backend answers", async () => {
    expect(await api.sccacheHint()).toBe(true);
    expect(invoked).toEqual([["sccache_hint", undefined]]);
    expect(apiTs).toContain('invoke<T.SccacheHint>("sccache_hint")');
  });

  it("types.ts's SccacheHint is a boolean", () => {
    expect(typesTs).toMatch(/export type SccacheHint = boolean;/);
  });

  it("is a Tauri command with no arguments but the state, registered, and on HOST_ONLY only", () => {
    expect(commandsRs).toMatch(/#\[tauri::command\]\s*pub async fn sccache_hint\(st: State<'_, AppState>\) -> R<bool>/);
    expect(libRs).toMatch(/commands::sccache_hint\b/);
    const host = list("HOST_ONLY");
    expect(host.filter((c) => c === "sccache_hint")).toHaveLength(1);
    expect(dispatchRs.slice(dispatchRs.indexOf("\nremote_commands! {"))).not.toMatch(/\b(read|write) sccache_hint\b/);
  });
});
