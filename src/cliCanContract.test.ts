// HT-100 QA: the contract of card 1 of the plan for every coding CLI (docs/research/every-coding-cli.md, 7.1 and 7.4) with
// the screens' card, read on both sides as text (Vite's ?raw), word for word as the card gives it, so a change on one side
// without the other fails here. src/types.ts has CliKind (without Gemini) and CliCan; CliStatus (list_clis, save_clis) gets
// can, login and loginHint, ChatCli (chat_clis) gets can. CliCan's keys are gizai_agents::wire::Abilities' fields in
// camelCase, in their order, and the Rust CliStatus and ChatCli carry them under the same names. wire.rs has the plan's names
// (Turn, Asks, McpServer, Out, Wire, Abilities), which the cards after this one count on. No Tauri command is added or
// removed: the four CLI commands are where they were.
import { describe, expect, it } from "vitest";
import typesTs from "./types.ts?raw";
import apiTs from "./api.ts?raw";
import libRs from "../src-tauri/src/lib.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import clisRs from "../src-tauri/src/clis.rs?raw";
import chatRs from "../src-tauri/src/chat.rs?raw";
import wireRs from "../crates/gizai-agents/src/wire.rs?raw";
import type { ChatCli, CliCan, CliKind, CliStatus } from "./types";

/** The text of the Rust item that starts with `head`, to its closing brace at the start of a line. */
const item = (src: string, head: string) => {
  const at = src.indexOf(head);
  expect(at, head).toBeGreaterThan(-1);
  return src.slice(at, src.indexOf("\n}", at) + 2);
};
/** The `pub` fields of a Rust struct's text, in order. */
const fields = (struct: string) => [...struct.matchAll(/^\s*pub (\w+):/gm)].map((m) => m[1]);
const camel = (s: string) => s.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());

describe("src/types.ts", () => {
  it("has CliKind and CliCan word for word as the card gives them, Gemini out", () => {
    expect(typesTs).toContain(
      'export type CliKind = "claude_code" | "codex" | "opencode" | "grok" | "muse" | "antigravity" | "acp" | "other";');
    expect(typesTs).not.toMatch(/"gemini"/);
    expect(typesTs).toContain(`/** What a kind of CLI can do as Hersir drives it (gizai_agents::wire::Abilities). */
export type CliCan = {
  chat: boolean; asks: boolean; alwaysAllow: boolean; textAsWritten: boolean; says: boolean;
  context: boolean; limits: boolean; cost: boolean; models: boolean;
};`);
  });

  it("gives CliStatus can, login and loginHint, and ChatCli can", () => {
    const status = /export type CliStatus = Cli & \{([\s\S]*?)\n\};/.exec(typesTs)?.[1] ?? "";
    expect(status).toContain("can: CliCan;");
    expect(status).toContain('login: "yes" | "no" | "unknown";');
    expect(status).toContain("loginHint: string | null;");
    const chatCli = /export type ChatCli = \{([^}]*)\};/.exec(typesTs)?.[1] ?? "";
    expect(chatCli).toMatch(/\bcan: CliCan\b/);
    // the types as the screens use them (this file doesn't build if they change)
    const can: CliCan = { chat: true, asks: true, alwaysAllow: true, textAsWritten: true, says: true, context: true, limits: true, cost: true, models: true };
    const kind: CliKind = "codex";
    const s: CliStatus = { id: "c", name: "Codex", kind, command: "", env: [], args: "", can, login: "unknown", loginHint: "codex login" };
    const c: ChatCli = { id: "c", name: "Codex", kind, problem: null, can };
    expect([s.can, c.can]).toEqual([can, can]);
  });

  it("list_clis, save_clis and chat_clis answer those types; find_clis answers the CLIs it found, as before", () => {
    expect(apiTs).toContain('export const listClis = () => invoke<T.CliStatus[]>("list_clis");');
    expect(apiTs).toContain('export const saveClis = (clis: T.Cli[]) => invoke<T.CliStatus[]>("save_clis", { clis });');
    expect(apiTs).toContain('export const findClis = () => invoke<T.Cli[]>("find_clis");');
    expect(apiTs).toContain('export const chatClis = () => invoke<T.ChatCli[]>("chat_clis");');
  });
});

describe("the Rust side", () => {
  const abilities = item(wireRs, "pub struct Abilities {");

  it("Abilities' fields in camelCase are CliCan's keys, in their order", () => {
    expect(wireRs.slice(0, wireRs.indexOf("pub struct Abilities {"))).toMatch(/#\[serde\(rename_all = "camelCase"\)\]\s*$/);
    const cliCan = /export type CliCan = \{([\s\S]*?)\};/.exec(typesTs)?.[1] ?? "";
    const keys = [...cliCan.matchAll(/(\w+): boolean;/g)].map((m) => m[1]);
    expect(keys).toEqual(["chat", "asks", "alwaysAllow", "textAsWritten", "says", "context", "limits", "cost", "models"]);
    expect(fields(abilities).map(camel)).toEqual(keys);
    expect(abilities.match(/: bool,/g)).toHaveLength(keys.length);
  });

  it("CliStatus and ChatCli carry them under the screens' names", () => {
    const status = item(clisRs, "pub struct CliStatus {");
    expect(clisRs.slice(0, clisRs.indexOf("pub struct CliStatus {"))).toMatch(/#\[serde\(rename_all = "camelCase"\)\]\s*$/);
    expect(status).toMatch(/pub can: Abilities,/);
    expect(status).toMatch(/pub login: &'static str,/);
    expect(status).toMatch(/pub login_hint: Option<&'static str>,/);
    expect(fields(status).map(camel)).toEqual(expect.arrayContaining(["can", "login", "loginHint"]));
    const chatCli = item(chatRs, "pub struct ChatCli {");
    expect(chatRs.slice(0, chatRs.indexOf("pub struct ChatCli {"))).toMatch(/#\[serde\(rename_all = "camelCase"\)\]\s*$/);
    expect(chatCli).toMatch(/pub can: gizai_agents::wire::Abilities,/);
    expect(fields(chatCli)).toEqual(["id", "name", "kind", "problem", "can"]);
  });

  it("wire.rs has the plan's names, which the cards after this one count on", () => {
    expect(fields(item(wireRs, "pub struct Turn {")))
      .toEqual(["prompt", "session", "instructions", "model", "effort", "cwd", "dirs", "mcp", "asks", "ephemeral"]);
    expect(item(wireRs, "pub enum Asks {").match(/^\s{4}(\w+),$/gm)?.map((v) => v.trim())).toEqual(["Chat,", "Deny,"]);
    expect(wireRs).toContain(
      "pub struct McpServer { pub name: String, pub command: String, pub args: Vec<String>, pub env: Vec<(String, String)> }");
    // Out and Wire take the event as a parameter that is ChatEvent unless named, so `Out` and `Wire` read as in the plan
    expect(fields(item(wireRs, "pub struct Out<E = ChatEvent> {"))).toEqual(["events", "write", "close"]);
    const wire = item(wireRs, "pub trait Wire<E = ChatEvent>: Send + 'static {");
    expect(wire).toContain("fn open(&mut self) -> Vec<String>;");
    expect(wire).toContain("fn line(&mut self, line: &str) -> Out<E>;");
    expect(wire).toContain("fn answer(&mut self, request_id: &str, answer: Answer) -> Option<String>;");
    expect(wire).toContain("fn say(&mut self, uuid: &str, text: &str) -> Option<String>;");
    expect(wire).toContain("fn stop(&mut self) -> Vec<String>;");
    expect(wire).toContain("fn finish(&mut self) -> Vec<E>;");
  });

  it("adds and removes no Tauri command: the four CLI commands are where they were", () => {
    const allowed = dispatchRs.slice(dispatchRs.indexOf("remote_commands! {"), dispatchRs.indexOf("pub const HOST_ONLY"));
    const hostOnly = /pub const HOST_ONLY: &\[&str\] = &\[([\s\S]*?)\];/.exec(dispatchRs)?.[1] ?? "";
    expect(allowed).toContain("read list_clis = commands::list_clis [st] ();");
    expect(allowed).toContain("read chat_clis = commands::chat_clis [st] ();");
    expect(hostOnly).toMatch(/"save_clis", "find_clis"/);
    const handler = /generate_handler!\[([\s\S]*?)\]\)/.exec(libRs)?.[1] ?? "";
    for (const c of ["list_clis", "save_clis", "find_clis", "chat_clis"]) expect(handler).toMatch(new RegExp(`commands::${c}\\b`));
  });
});
