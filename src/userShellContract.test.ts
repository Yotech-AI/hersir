// HT-57 QA: the contract of your shell's name, read on both sides as text (Vite's ?raw), word for word as the card gives it:
// `userShell(): Promise<string>` in src/api.ts calls the Tauri command `user_shell`, a read on ALLOWED (another device may
// call it), never on HOST_ONLY, registered with Tauri. It answers the file name of `os::user_shell`'s program, off the async
// threads. And the prompt tells an agent its commands are for bash.
import { describe, expect, it, vi } from "vitest";
import libRs from "../src-tauri/src/lib.rs?raw";
import commandsRs from "../src-tauri/src/commands.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import osRs from "../crates/gizai-agents/src/os.rs?raw";
import promptRs from "../crates/gizai-agents/src/prompt.rs?raw";
import apiTs from "./api.ts?raw";

const invoked: [string, unknown][] = [];
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args?: unknown) => { invoked.push([cmd, args]); return Promise.resolve("fish"); } }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const api = await import("./api");

describe("userShell", () => {
  it("is in src/api.ts as the card gives it, and calls user_shell with nothing", async () => {
    expect(apiTs).toContain('export const userShell = (): Promise<string> => invoke<string>("user_shell");');
    invoked.length = 0;
    expect(await api.userShell()).toBe("fish");
    expect(invoked).toEqual([["user_shell", undefined]]);
  });

  it("user_shell is on ALLOWED as a read with no arguments, and not on HOST_ONLY", () => {
    const allowed = dispatchRs.slice(dispatchRs.indexOf("remote_commands! {"), dispatchRs.indexOf("pub const HOST_ONLY"));
    expect(allowed).toContain("read user_shell = commands::user_shell [] () plain;");
    expect(allowed.match(/\buser_shell\b/g)).toHaveLength(2);
    const hostOnly = /pub const HOST_ONLY: &\[&str\] = &\[([\s\S]*?)\];/.exec(dispatchRs)?.[1] ?? "";
    expect(hostOnly.length).toBeGreaterThan(100);
    expect(hostOnly).not.toMatch(/"user_shell"/);
  });

  it("is registered with Tauri, and answers the file name of os::user_shell's program off the async threads", () => {
    const handler = /generate_handler!\[([\s\S]*?)\]\)/.exec(libRs)?.[1] ?? "";
    expect(handler).toMatch(/commands::user_shell\b/);
    const cmd = commandsRs.slice(commandsRs.indexOf("pub async fn user_shell"));
    expect(cmd.startsWith("pub async fn user_shell() -> String {")).toBe(true);
    expect(cmd.slice(0, cmd.indexOf("\n}"))).toContain(
      "tauri::async_runtime::spawn_blocking(|| gizai_agents::os::user_shell_name(&crate::runs::command_path())).await.unwrap_or_default()");
    const name = osRs.slice(osRs.indexOf("pub fn user_shell_name"));
    expect(name.startsWith("pub fn user_shell_name(path: &OsStr) -> String {")).toBe(true);
    expect(name.slice(0, name.indexOf("\n}"))).toContain("let (shell, _) = user_shell(path);");
  });

  it("the prompt says the commands to run are for bash", () => {
    const runForMe = promptRs.slice(promptRs.indexOf("pub const RUN_FOR_ME"), promptRs.indexOf("\";", promptRs.indexOf("pub const RUN_FOR_ME")));
    expect(runForMe.replace(/\\\n/g, "").replace(/\s+/g, " ")).toContain(
      "Write each one for bash: Hersir wraps it in `bash -c` when the user's shell is another one, such as fish.");
  });
});
