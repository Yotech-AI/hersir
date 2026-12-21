// HT-12 QA: the contract of waiting(), read on both sides as text (Vite's ?raw), so a change on one side without the other
// fails here: HT-17 and HT-19 fill `permission` by it, word for word. waiting() and waitingDone(cardId, done) call Tauri
// commands that are registered and that another device may call too; the type is the card's; it lives in waiting.rs, out
// of chat.rs; the window reads it again when what it joins changes.
import { describe, expect, it, vi } from "vitest";
import { READS } from "./lib/tables";
import typesTs from "./types.ts?raw";
import libRs from "../src-tauri/src/lib.rs?raw";
import commandsRs from "../src-tauri/src/commands.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import waitingRs from "../src-tauri/src/waiting.rs?raw";
import chatRs from "../src-tauri/src/chat.rs?raw";

const invoked: [string, unknown][] = [];
const entry = { id: "review:t7", kind: "review", card: { id: "API-41", title: "Refunds" }, title: "shop-api is ready for your review", since: 1 };
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args?: unknown) => {
  invoked.push([cmd, args]);
  return Promise.resolve(cmd === "waiting" ? [entry] : null);
} }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const api = await import("./api");

describe("waiting()", () => {
  it("calls waiting with nothing; waitingDone names the card and what was done", async () => {
    invoked.length = 0;
    expect(await api.waiting()).toEqual([entry]);
    for (const done of ["merged", "sent_back", "continued", "cleared"] as const) await api.waitingDone("t7", done);
    expect(invoked).toEqual([["waiting", undefined], ...["merged", "sent_back", "continued", "cleared"].map((done) => ["waiting_done", { cardId: "t7", done }])]);
  });

  it("is the card's type, word for word", () => {
    const type = /export type Waiting = \{([\s\S]*?)\n\};/.exec(typesTs)?.[1] ?? "";
    // HT-70: its comments, // and /** */, left out
    const fields = type.replace(/\/\*[\s\S]*?\*\//g, "").split("\n").map((l) => l.replace(/\/\/.*$/, "").trim()).filter(Boolean);
    expect(fields).toEqual([
      "id: string;",
      "kind: WaitingKind;",
      "project?: { id: string; name: string };",
      "card?: CardRef;",
      "title: string;",
      "text?: string;",
      "answers?: string[];",
      // HT-81: an ask's ready answer recommended, 1 for the first, null when none
      "recommended?: number | null;",
      // Chief questions: an ask's questions, when it asks more than plain answers
      "questions?: AskQuestion[];",
      "commands?: string[];",
      "pullRequest?: PullRequest;",
      "screenshots?: number;",
      "since: number;",
      // HT-70: every card it is about, each with its open pull request, or null
      "links: { card: CardRef; pullRequest: PullRequest | null }[];",
    ]);
    // HT-70: card and pullRequest stay as they were; a pull request gets its link and where it is
    expect(typesTs).toContain("export type CardRef = { id: string; title: string };");
    const pr = /export type PullRequest = \{([\s\S]*?)\};/.exec(typesTs)?.[1] ?? "";
    expect(pr.replace(/\s+/g, " ").trim()).toBe(
      'number: number; title: string; added: number; removed: number; files: number; qa?: string; url: string; provider: "github" | "bitbucket";');
    // HT-93: no deploy kind: a card in Deploy no longer waits for you
    expect(typesTs).toContain('export type WaitingKind = "question" | "approval" | "permission" | "run_for_me" | "hold" | "review";');
    expect(typesTs).not.toMatch(/WaitingKind = [^;]*"deploy"/);
  });

  it("the Rust side sends the same names: camelCase, and what an entry doesn't have left out", () => {
    expect(waitingRs).toMatch(/#\[serde\(rename_all = "camelCase"\)\]\npub struct Waiting \{/);
    for (const field of ["pub id: String", "pub kind: String", "pub project: Option<Named>", "pub card: Option<CardRef>", "pub title: String",
      "pub text: Option<String>", "pub answers: Option<Vec<String>>", "pub commands: Option<Vec<String>>", "pub pull_request: Option<PullRequest>",
      // HT-81: Some(None) for an ask without one (null), None (left out) for every other entry
      "pub recommended: Option<Option<i64>>",
      "pub screenshots: Option<u64>", "pub since: i64",
      // Chief questions: left out for a plain ask and every other entry
      "pub questions: Option<Vec<gizai_core::chat::Question>>"]) expect(waitingRs).toContain(field);
    for (const field of ["pub number: u64", "pub title: String", "pub added: u64", "pub removed: u64", "pub files: u64", "pub qa: Option<String>"])
      expect(waitingRs).toContain(field);
    expect(waitingRs.match(/#\[serde\(skip_serializing_if = "Option::is_none"\)\]/g)?.length).toBe(10);
    // HT-70: links always (empty when about no card), each link's pull request null when there is none; a pull request's url
    // and provider always
    expect(waitingRs).toContain("pub links: Vec<Link>,");
    expect(waitingRs).toMatch(/#\[serde\(rename_all = "camelCase"\)\]\npub struct Link \{\n    pub card: CardRef,\n    pub pull_request: Option<PullRequest>,\n\}/);
    expect(waitingRs).toMatch(/pub qa: Option<String>,\n(\s*\/\/\/.*\n)*\s*pub url: String,\n(\s*\/\/\/.*\n)*\s*pub provider: String,\n\}/);
  });

  it("lives in waiting.rs, out of chat.rs", () => {
    expect(waitingRs).toContain("pub async fn waiting(st: &AppState) -> Result<Vec<Waiting>, String>");
    expect(chatRs).not.toMatch(/struct Waiting\b|fn waiting\(/);
    expect(libRs).toMatch(/^pub mod waiting;$/m);
  });

  it("both commands are registered with Tauri, and take and answer what api.ts says", () => {
    const handler = /generate_handler!\[([\s\S]*?)\]\)/.exec(libRs)?.[1] ?? "";
    expect(handler).toMatch(/commands::waiting\b,/);
    expect(handler).toMatch(/commands::waiting_done\b/);
    expect(commandsRs).toContain("pub async fn waiting(st: State<'_, AppState>) -> R<Vec<crate::waiting::Waiting>>");
    expect(commandsRs).toContain("pub async fn waiting_done(st: State<'_, AppState>, card_id: String, done: String) -> R<()>");
  });

  it("another device may call them: waiting is a read, waiting_done a write about its card", () => {
    expect(dispatchRs).toContain("read waiting = commands::waiting [st] ();");
    expect(dispatchRs).toContain("write waiting_done = commands::waiting_done [st] (card_id: String, done: String) @ Task(card_id);");
  });

  it("is read again when what it joins changes: the Chief's messages, the calls, the cards and their runs", () => {
    for (const t of ["chat_messages", "chat_threads", "pending_actions", "tasks", "runs", "projects"]) expect(READS.waiting).toContain(t);
  });
});

// HT-19 QA: answerPermission(runId, requestId, answer) calls answer_permission, registered with Tauri, that another device
// may call as a write about its run, unless it has Board and chat only (an answer lets a run go on, as Continue does).
describe("answerPermission (HT-19)", () => {
  it("calls answer_permission with the run, the question and the answer", async () => {
    invoked.length = 0;
    for (const a of ["allow", "always", "deny"] as const) await api.answerPermission("run-1", "toolu_9", a);
    expect(invoked).toEqual(["allow", "always", "deny"].map((answer) => ["answer_permission", { runId: "run-1", requestId: "toolu_9", answer }]));
    expect(typesTs).toContain('export type PermissionAnswer = "allow" | "always" | "deny";');
  });

  // With HT-17 (#432) one command answers both: the Chief's or a Coordinator's question first (asks::has), otherwise
  // the agent's run on a card (runs::answer).
  it("is registered with Tauri, takes what api.ts sends, and goes to the Chief's answer that asks, else through runs::answer", () => {
    const handler = /generate_handler!\[([\s\S]*?)\]\)/.exec(libRs)?.[1] ?? "";
    expect(handler).toMatch(/commands::answer_permission\b/);
    expect(handler.match(/commands::answer_permission\b/g)).toHaveLength(1);
    expect(commandsRs).toContain("pub async fn answer_permission(st: State<'_, AppState>, run_id: String, request_id: String, answer: String) -> R<()>");
    expect(commandsRs).toContain("crate::waiting::answer_permission(st, &run_id, &request_id, &answer)");
    expect(waitingRs).toContain(
      "    if crate::asks::has(st, run_id) {\n" +
      "        crate::asks::answer(st, run_id, request_id, answer)\n" +
      "    } else {\n" +
      "        crate::runs::answer(st, run_id, request_id, answer)\n" +
      "    }");
  });

  it("another device may call it as a write about its run, but not one with Board and chat only", () => {
    expect(dispatchRs).toContain("write answer_permission = commands::answer_permission [st] (run_id: String, request_id: String, answer: String) @ Run(run_id);");
    const refused = /pub const BOARD_REFUSED: &\[&str\] = &\[([\s\S]*?)\];/.exec(dispatchRs)?.[1] ?? "";
    expect(refused).toContain('"answer_permission"');
  });

  it("a run's question is a permission entry, its id permission:<run id>:<request id>", () => {
    expect(waitingRs).toContain('id: format!("permission:{}:{}", a.run_id, a.ask.request_id),');
    expect(waitingRs).toContain('kind: "permission".into(),');
    expect(waitingRs).toContain("for a in crate::runs::open_asks(st) {");
  });
});
