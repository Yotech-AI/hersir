// HT-7 QA: the contract of what the Chief asks you in the main chat, read on both sides as text (Vite's ?raw), so a change on
// one side without the other fails here: later cards build on it word for word. waitingItems() and dismissItem(id) call Tauri
// commands that are registered and that another device may call too; sendChat names what the message answers only when it
// answers something, so a computer with an older Hersir still takes the rest.
import { describe, expect, it, vi } from "vitest";
import { READS } from "./lib/tables";
import type { ChatItem } from "./types";
import libRs from "../src-tauri/src/lib.rs?raw";
import commandsRs from "../src-tauri/src/commands.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import chatRs from "../crates/gizai-core/src/chat.rs?raw";
import migration from "../crates/gizai-core/migrations/0028_waiting_items.sql?raw";

const invoked: [string, unknown][] = [];
// HT-81: one ask, closed by the HT Coordinator that asked it, with its recommendation
const closedItem = { id: "m2", threadId: "c2", bodyMd: "Merge HT-76?", createdAt: 2, kind: "approval", title: "Merge HT-76", taskIds: [], tasks: [],
  answers: ["Merge", "Wait"], answeredAt: null, dismissedAt: 3, waiting: false, answer: null, recommended: 1,
  closed: { by: "HT Coordinator", reason: "You merged HT-76, so this no longer matters" } };
const item = { id: "m1", threadId: "c1", bodyMd: "CSV or JSON?", createdAt: 1, kind: "question", title: "Format", taskIds: ["t1"], tasks: ["KADE-1"],
  answers: ["CSV", "JSON"], answeredAt: null, dismissedAt: null, waiting: true };
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args?: unknown) => {
  invoked.push([cmd, args]);
  return Promise.resolve(cmd === "waiting_items" ? [item] : cmd === "chat_item" ? closedItem : cmd === "send_chat" ? "c1" : null);
} }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const api = await import("./api");

describe("what the Chief asks you", () => {
  it("waitingItems calls waiting_items with nothing, dismissItem names the item", async () => {
    invoked.length = 0;
    expect(await api.waitingItems()).toEqual([item]);
    await api.dismissItem("m1");
    expect(invoked).toEqual([["waiting_items", undefined], ["dismiss_item", { id: "m1" }]]);
  });

  it("sendChat names what the message answers, and leaves it out when it answers nothing", async () => {
    invoked.length = 0;
    await api.sendChat("c1", "JSON", null, [], "m1");
    await api.sendChat("c1", "Hello");
    await api.sendChat("c1", "Hello", null, [], "");
    expect(invoked).toEqual([["send_chat", { threadId: "c1", text: "JSON", cli: null, files: [], answersItem: "m1" }],
                             ["send_chat", { threadId: "c1", text: "Hello", cli: null, files: [] }],
                             ["send_chat", { threadId: "c1", text: "Hello", cli: null, files: [] }]]);
    // HT-23: the picks of the pills for the projects named with @ go along, beside what it answers; none: left out
    invoked.length = 0;
    const picks = [{ project: "SITE", runsOn: { cli: "claude_code", model: "opus", effort: "high" } }];
    await api.sendChat("c1", "JSON", null, [], "m1", picks);
    await api.sendChat("c1", "Hello", null, [], undefined, picks);
    await api.sendChat("c1", "Hello", null, [], undefined, []);
    expect(invoked).toEqual([["send_chat", { threadId: "c1", text: "JSON", cli: null, files: [], answersItem: "m1", picks }],
                             ["send_chat", { threadId: "c1", text: "Hello", cli: null, files: [], picks }],
                             ["send_chat", { threadId: "c1", text: "Hello", cli: null, files: [] }]]);
  });

  it("both commands are registered with Tauri, and take and answer what api.ts says", () => {
    const handler = /generate_handler!\[([\s\S]*?)\]\)/.exec(libRs)?.[1] ?? "";
    expect(handler).toMatch(/commands::waiting_items\b/);
    expect(handler).toMatch(/commands::dismiss_item\b/);
    expect(commandsRs).toContain("pub async fn waiting_items(st: State<'_, AppState>) -> R<Vec<gizai_core::chat::ChatItem>>");
    expect(commandsRs).toContain("pub async fn dismiss_item(st: State<'_, AppState>, id: String) -> R<()>");
    // HT-23 adds `picks` after it
    expect(commandsRs).toMatch(/pub async fn send_chat\([^)]*from_device: Option<gizai_core::chat::SentFrom>, answers_item: Option<String>,\s+picks: Option<Vec<gizai_core::runs_on::Pick>>\) -> R<String>/);
  });

  it("another device may call them, and send_chat takes the item from one", () => {
    expect(dispatchRs).toContain("read waiting_items = commands::waiting_items [st] ();");
    expect(dispatchRs).toContain("write dismiss_item = commands::dismiss_item [st] (id: String) @ Item(id);");
    expect(dispatchRs).toMatch(/write send_chat = commands::send_chat \[st\] \([^)]*answers_item: Option<String>, picks: Option<Vec<gizai_core::runs_on::Pick>>\) @ Chat\(thread_id\);/);
  });

  it("is read again when a message changes: a new one, an answer, or ×", () => {
    expect(READS.waiting_items).toContain("chat_messages");
  });

  it("is kept on the Chief's message, in the columns the card names", () => {
    for (const column of ["kind", "task_ids_json", "answered_at", "dismissed_at", "answers_json"])
      expect(migration).toMatch(new RegExp(`ALTER TABLE chat_messages ADD COLUMN ${column}\\b`));
  });

  it("an answer to what has one already is refused in plain words", () => {
    expect(chatRs).toContain('"You answered this already."');
  });

  // ---- HT-81: chatItem(id), one ask waiting or not ----

  it("chatItem names the ask by its id and gives it back with answer, closed and recommended", async () => {
    invoked.length = 0;
    const got: ChatItem = await api.chatItem("m2");
    expect(got).toEqual(closedItem);
    expect(invoked).toEqual([["chat_item", { id: "m2" }]]);
  });

  it("chat_item is registered with Tauri, takes the id and answers one ChatItem, and another device may read it", () => {
    const handler = /generate_handler!\[([\s\S]*?)\]\)/.exec(libRs)?.[1] ?? "";
    expect(handler).toMatch(/commands::chat_item\b/);
    expect(commandsRs).toContain("pub async fn chat_item(st: State<'_, AppState>, id: String) -> R<gizai_core::chat::ChatItem>");
    expect(dispatchRs).toContain("read chat_item = commands::chat_item [st] (id: String);");
    expect(dispatchRs).not.toMatch(/HOST_ONLY[^;]*"chat_item"/);
  });

  it("chat_item is read again when a message changes, and its answer may wait in the queue", () => {
    expect(READS.chat_item).toEqual(expect.arrayContaining(["chat_messages", "chat_threads"]));
  });

  it("the ask's JSON has answer, closed and recommended, from the message and its meta, with no migration", () => {
    expect(chatRs).toMatch(/pub struct ChatItem \{[\s\S]*?pub answer: Option<String>,/);
    expect(chatRs).toMatch(/pub struct Ask \{[\s\S]*?pub recommended: Option<i64>,[\s\S]*?pub closed: Option<Closed>,/);
    expect(chatRs).toMatch(/pub struct Closed \{\s*pub by: String,\s*pub reason: String,\s*\}/);
    // a closed or recommended ask needs no column of its own: 0028's columns, and the meta beside the title
    for (const column of ["recommended", "closed"]) expect(migration).not.toMatch(new RegExp(`ADD COLUMN ${column}\\b`));
  });
});
