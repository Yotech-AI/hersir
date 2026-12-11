// HT-6 QA: the contract of the one chat you write in, read on both sides as text (Vite's ?raw), so a change on one side without
// the other fails here: later cards build on it word for word. mainChat() calls the Tauri command main_chat, which takes
// nothing, is registered and which another device may call too; it answers a chat, through chat::main_chat off the main
// thread. It reloads with the other chats. sendChat sends the chat's id or null, and an earlier chat's refusal has the words the
// card gives.
import { describe, expect, it, vi } from "vitest";
import { READS } from "./lib/tables";
import libRs from "../src-tauri/src/lib.rs?raw";
import commandsRs from "../src-tauri/src/commands.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import appChatRs from "../src-tauri/src/chat.rs?raw";
import chatRs from "../crates/gizai-core/src/chat.rs?raw";
import apiTs from "./api.ts?raw";

const invoked: [string, unknown][] = [];
const chat = { id: "c1", title: "Chat with the Chief" };
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args?: unknown) => { invoked.push([cmd, args]); return Promise.resolve(cmd === "main_chat" ? chat : "c1"); } }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const api = await import("./api");
const REFUSED = "This is an earlier chat. Write in the chat with the Chief.";

describe("mainChat", () => {
  it("calls main_chat with nothing and answers the chat", async () => {
    invoked.length = 0;
    expect(await api.mainChat()).toEqual(chat);
    expect(invoked).toEqual([["main_chat", undefined]]);
    expect(apiTs).toContain('export const mainChat = () => invoke<T.ChatThread>("main_chat");');
  });

  it("is registered with Tauri, and the command takes nothing and answers a chat off the main thread", () => {
    const handler = /generate_handler!\[([\s\S]*?)\]\)/.exec(libRs)?.[1] ?? "";
    expect(handler).toMatch(/commands::main_chat\b/);
    expect(commandsRs).toContain("pub async fn main_chat(st: State<'_, AppState>) -> R<gizai_core::chat::ChatThread> { off(&st, chat::main_chat).await }");
  });

  it("is on the list another device may call", () => {
    expect(dispatchRs).toContain("read main_chat = commands::main_chat [st] ();");
  });

  it("is read again when the chats change, as a chat read on its own is", () => {
    expect(READS.main_chat).toEqual(READS.get_chat_thread);
    expect(READS.main_chat).toContain("chat_threads");
  });

  it("keeps the chat under the setting main_chat, with no migration", () => {
    expect(chatRs).toContain('pub const MAIN_CHAT: &str = "main_chat";');
    expect(chatRs).toContain("pub fn main_thread(db: &Db, you: &str, agent_id: &str) -> Result<(String, bool)>");
    const migrations = import.meta.glob("../crates/gizai-core/migrations/*.sql", { query: "?raw", import: "default", eager: true });
    expect(Object.values(migrations).filter((sql) => String(sql).includes("main_chat"))).toEqual([]);
  });
});

describe("sendChat", () => {
  it("names the chat, or null for the main chat, with the Runs on picked", async () => {
    invoked.length = 0;
    await api.sendChat("c1", "Hello");
    await api.sendChat(null, "Hello", "cc2", ["/a.txt"]);
    expect(invoked).toEqual([["send_chat", { threadId: "c1", text: "Hello", cli: null, files: [] }],
                             ["send_chat", { threadId: null, text: "Hello", cli: "cc2", files: ["/a.txt"] }]]);
  });

  it("is refused in an earlier chat with the card's words", () => {
    expect(appChatRs).toContain(`pub const EARLIER_CHAT: &str = "${REFUSED}";`);
  });
});
