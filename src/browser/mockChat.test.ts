// Browser mode's demo chat (mockChat.ts): a conversation with the Chief to see the chat's screens without a backend. Its
// questions wait until answered: an answer sent for one folds it and shows as your message.
import { describe, expect, it, vi } from "vitest";
import type { ChatItem, ChatPage, ChatStatus, ChatThread, EditorFolder, PendingAction, Waiting } from "../types";

vi.mock("@tauri-apps/api/event", () => ({ emit: () => Promise.resolve() }));

const load = async () => { vi.resetModules(); return (await import("./mockChat")).chatAnswer; };

describe("browser mode's demo chat", () => {
  it("has a main chat whose messages hold a waiting question and a call that waits for your OK", async () => {
    const answer = await load();
    const chat = await answer("main_chat", {}) as ChatThread;
    const page = await answer("chat_messages_page", { threadId: chat.id }) as ChatPage;
    const asks = page.messages.filter((m) => m.item?.waiting);
    expect(asks.length).toBeGreaterThan(0);
    expect(page.messages.some((m) => m.role === "tool")).toBe(true);
    expect((await answer("pending_actions", { threadId: chat.id }) as PendingAction[]).length).toBe(1);
    // Waiting for you: the Chief's waiting ask, then a Coordinator's, the oldest first
    expect((await answer("waiting", {}) as Waiting[]).map((w) => [w.id, w.title])).toEqual([[asks[0]!.id, "The Chief asks"], ["demo-coord-ask", "KADE's Coordinator asks"]]);
  });

  it("an answer sent for a question folds it and adds your message", async () => {
    const answer = await load();
    const chat = await answer("main_chat", {}) as ChatThread;
    const before = (await answer("chat_messages_page", { threadId: chat.id }) as ChatPage).messages;
    const ask = before.find((m) => m.item?.waiting)!;
    await answer("send_chat", { threadId: chat.id, text: "Merge it", files: [], answersItem: ask.id });
    const item = await answer("chat_item", { id: ask.id }) as ChatItem;
    expect(item).toMatchObject({ waiting: false, answer: "Merge it" });
    expect((await answer("waiting", {}) as Waiting[]).map((w) => w.id)).toEqual(["demo-coord-ask"]);
    const after = (await answer("chat_messages_page", { threadId: chat.id }) as ChatPage).messages;
    expect(after.at(-1)).toMatchObject({ role: "user", bodyMd: "Merge it" });
  });

  // T3 Code's file links: an answer names a file in code, which is in the Kade portal's folder in the Editor's folders, so
  // its link shows and opens
  it("names a file in code that the Editor's folders hold, and reads it", async () => {
    const answer = await load();
    const chat = await answer("main_chat", {}) as ChatThread;
    const page = await answer("chat_messages_page", { threadId: chat.id }) as ChatPage;
    expect(page.messages.some((m) => m.bodyMd?.includes("`app/Exports/InvoiceCsv.php`"))).toBe(true);
    const [kade] = await answer("editor_folders", {}) as EditorFolder[];
    expect(kade).toMatchObject({ kind: "project", projectId: "01a1b19a-2be5-77c9-94a7-49c1eb4154a3" });
    expect(await answer("editor_versions", { folder: kade!.id, paths: ["app/Exports/InvoiceCsv.php", "app/Nope.php"] })).toEqual(["demo", ""]);
    expect(await answer("editor_read", { folder: kade!.id, path: "app/Exports/InvoiceCsv.php" })).toMatchObject({ readOnly: true, text: expect.stringContaining("class InvoiceCsv") });
    // the Editor tab's status bar shows the folder's branch
    expect(await answer("editor_git", { folder: kade!.id })).toEqual({ branch: "main", files: {}, uncommitted: 0 });
  });

  // as the backend: send_chat answers with the chat's id (not the message's, which the page took for another chat), and
  // the Chief answers until you stop it; Stop leaves the note the backend leaves (src-tauri/src/chat.rs)
  it("a message sent starts an answer, which Stop ends with the note Stop leaves", async () => {
    const answer = await load();
    const chat = await answer("main_chat", {}) as ChatThread;
    expect(await answer("chat_live", {})).toEqual([]);
    expect(await answer("send_chat", { threadId: chat.id, text: "Go on", files: [] })).toBe(chat.id);
    expect((await answer("chat_live", {}) as ChatStatus[]).map((l) => l.threadId)).toEqual([chat.id]);
    await answer("stop_chat", { threadId: chat.id });
    expect(await answer("chat_live", {})).toEqual([]);
    const after = (await answer("chat_messages_page", { threadId: chat.id }) as ChatPage).messages;
    expect(after.slice(-2)).toMatchObject([{ role: "user", bodyMd: "Go on" }, { role: "system", bodyMd: "Stopped." }]);
  });
});
