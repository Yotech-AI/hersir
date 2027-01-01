// HT-187 QA: the contract of a chat's background jobs, read on both sides as text (Vite's ?raw), so a change on one side without
// the other fails here: the chat's screen builds on it word for word. chatJobs() and stopChatJob(threadId, jobId) call Tauri
// commands that are registered, and that another device may call too, as it may stop an answer.
import { describe, expect, it, vi } from "vitest";
import type { ChatJob } from "./types";
import libRs from "../src-tauri/src/lib.rs?raw";
import commandsRs from "../src-tauri/src/commands.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import keptRs from "../src-tauri/src/chat/kept.rs?raw";

const job: ChatJob = { threadId: "c1", jobId: "b1", what: "Watch CI", startedAt: 5 };
const invoked: [string, unknown][] = [];
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args?: unknown) => {
  invoked.push([cmd, args]);
  return Promise.resolve(cmd === "chat_jobs" ? [job] : null);
} }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const api = await import("./api");

describe("a chat's background jobs", () => {
  it("chatJobs calls chat_jobs with nothing, stopChatJob names the chat and the job", async () => {
    invoked.length = 0;
    expect(await api.chatJobs()).toEqual([job]);
    await api.stopChatJob("c1", "b1");
    expect(invoked).toEqual([["chat_jobs", undefined], ["stop_chat_job", { threadId: "c1", jobId: "b1" }]]);
  });

  it("both commands are registered with Tauri, and take and answer what api.ts says", () => {
    const handler = /generate_handler!\[([\s\S]*?)\]\)/.exec(libRs)?.[1] ?? "";
    expect(handler).toMatch(/commands::chat_jobs\b/);
    expect(handler).toMatch(/commands::stop_chat_job\b/);
    expect(commandsRs).toContain("pub async fn chat_jobs(st: State<'_, AppState>) -> R<Vec<chat::ChatJob>>");
    expect(commandsRs).toContain("pub async fn stop_chat_job(st: State<'_, AppState>, thread_id: String, job_id: String) -> R<()>");
  });

  it("a job has the four fields of the contract, in camelCase", () => {
    expect(keptRs).toMatch(/#\[serde\(rename_all = "camelCase"\)\]\s*pub struct ChatJob \{/);
    const fields = /pub struct ChatJob \{([\s\S]*?)\n\}/.exec(keptRs)?.[1] ?? "";
    expect([...fields.matchAll(/pub (\w+): (\w+)/g)].map((m) => [m[1], m[2]]))
      .toEqual([["thread_id", "String"], ["job_id", "String"], ["what", "String"], ["started_at", "i64"]]);
  });

  it("another device may read them, and stop one as it may stop the chat's answer", () => {
    expect(dispatchRs).toContain("read chat_jobs = commands::chat_jobs [st] ();");
    expect(dispatchRs).toContain("write stop_chat_job = commands::stop_chat_job [st] (thread_id: String, job_id: String) @ Chat(thread_id);");
    expect(dispatchRs).toContain("write stop_chat = commands::stop_chat [st] (thread_id: String) @ Chat(thread_id);");
  });
});
