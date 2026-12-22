// HT-12 QA: the blocks under "Waiting for you" (Figma frames 25 and 12) and the pill above the text box.
// - Each of the six kinds renders from a fixture with its head line, its card, its text and its buttons (a call that waits
//   for Approve is the seventh fixture: an approval with Discard and Approve); nothing waits: no section and no pill.
//   HT-93: no deploy kind: a card in Deploy no longer waits for you, so it has no block.
// - The buttons call what Hersir has today: a ready answer goes as the answer to its item, Answer opens #/chat?item=<id>, ×
//   dismisses; Approve and Discard the call; Done, continue continues the run as the card's Run panel does
//   (continue_after_run_for_me) and leaves a note line; Clear hold, Merge and Send back (a comment, then the builder's column
//   and agent: HT-114, lib/sendBack) each
//   leave theirs; Open in terminal opens one in the card's worktree, else the folder picker. A failure says why in the
//   block, and writes no note.
// - HT-70: under its text each block has one row: on the left its links (each card as a chip, with its open pull request
//   as a link; WaitingLinks.test.tsx clicks them), on the right its actions in one order, the main one last as the
//   primary. The chips take the place of Open card.
// - The pill: "3 waiting for you · 1 of 3", up and down within the list.
// - HT-84 QA: the cards to review are one block, "Ready for review" with "3 cards", where the oldest of them would be: a row
//   per card, the oldest first, in the look of HT-29's pull request row (the title opens the card beside the chat, Ctrl+click
//   its page; #459 with GitHub's or Bitbucket's icon opens the pull request; the identifier, "branch → base", its checks or
//   QA's verdict, Conflicts, the lines, files and screenshots), Send back and Merge on the right (Open on Bitbucket in
//   Merge's place on Bitbucket; Merge off, with why, on conflicts or failed checks), "No pull request" with Open card and
//   Send back for a card without one, 5 rows then "and N more", and Hide for later hiding each of its cards. Its rows have
//   no links row of chips (WaitingHide.test.tsx has the pill and hiding in the real chat).
// - HT-82 QA (changed on purpose): what the Chief or a Coordinator asks (question, approval) is its ask block (AskBlock), as in
//   the chat: its head with who asks and its cards, its text, its ready answers as numbered rows and Type your own answer; no
//   Answer button, no "or type your own answer below". A ready answer goes as the answer to its item through the block's
//   AskContext; its clicks, keys and folds are in AskBlock.test.tsx, and in the real chat in ChatVirtual.test.tsx.
// Rendered to HTML on the server; the clicks are the handlers of the elements a block returns (a block is called as a
// function with useState a stand-in, usePending runs the call at once).
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { EditorFolder, PullRequest, PullRow, Waiting, WaitingLink } from "../../types";

const h = vi.hoisted(() => ({
  calls: [] as [string, unknown[]][], fail: {} as Record<string, string>,
  // useState as a stand-in while a block is called as a function: its values by call order, kept between calls
  direct: false, slots: [] as unknown[], at: 0,
  beside: null as null | ((id: string) => void), went: [] as unknown[], terminals: [] as unknown[][], folders: null as EditorFolder[] | null,
  copied: [] as string[],
  // HT-114: answers of the api that a test changes (listRuns, taskActivity, getTeam), over the ones below
  over: {} as Record<string, unknown>,
  // HT-84: what a row opened: a pull request in the browser, a card beside the chat or its page
  opened: [] as string[],
}));
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    if (!h.direct) return R.useState(init as never);
    const i = h.at++;
    if (!(i in h.slots)) h.slots[i] = typeof init === "function" ? (init as () => unknown)() : init;
    return [h.slots[i], (v: unknown) => { h.slots[i] = typeof v === "function" ? (v as (x: unknown) => unknown)(h.slots[i]) : v; }];
  }) as typeof R.useState;
  // HT-57: Commands asks your shell in an effect (useUserShell); called as a function, effects don't run
  const useEffect = ((effect: Parameters<typeof R.useEffect>[0], deps?: Parameters<typeof R.useEffect>[1]) =>
    (h.direct ? undefined : R.useEffect(effect, deps))) as typeof R.useEffect;
  // HT-82: an ask's block under Waiting for you (WaitingAsk) keeps its AskContext with useMemo
  const useMemo = ((f: () => unknown, deps: Parameters<typeof R.useMemo>[1]) => (h.direct ? f() : R.useMemo(f, deps))) as typeof R.useMemo;
  return { ...R, useState, useEffect, useMemo, default: { ...R, useState, useEffect, useMemo } };
});
// the api: every call kept in order; what Send back reads answers as a card of shop-api's team. HT-114: My team's board
// (Backlog, Research, Design, To do, In progress, Testing, Review), the card's runs (Backend Agent's in In progress, then
// QA's) and its moves (To do → In progress as Backend Agent's run started, In progress → Testing, Testing → Review)
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const T = 1_797_000_000_000, M = 60_000;
  const moved = (at: number, from: string, to: string) => ({ at, table: "tasks", op: "update", diff: { column: [from, to] } });
  const agent = (actorId: string, name: string, roleKey: string) => ({ actorId, name, kind: "agent", roleKey, status: "active" });
  const answers: Record<string, unknown> = {
    getTask: { id: "t7", projectId: "p2", stateName: "Review", assigneeId: "a-qa" }, getProject: { id: "p2", teamId: "team1" },
    getTeam: { id: "team1", states: [
      { id: "s-backlog", name: "Backlog", category: "backlog", sortKey: "a0" }, { id: "s-res", name: "Research", category: "in_progress", sortKey: "a1" },
      { id: "s-des", name: "Design", category: "in_progress", sortKey: "a2" }, { id: "s-todo", name: "To do", category: "ready", sortKey: "a3" },
      { id: "s-prog", name: "In progress", category: "in_progress", sortKey: "a4" }, { id: "s-test", name: "Testing", category: "testing", sortKey: "a5" },
      { id: "s-rev", name: "Review", category: "review", sortKey: "a6" }],
    members: [agent("a-be", "Backend Agent", "backend"), agent("a-rd", "R&D Agent", "research"), agent("a-qa", "QA Agent", "qa")] },
    listRuns: [
      { id: "r2", agentId: "a-qa", agentName: "QA Agent", createdAt: T + 40 * M, startedAt: T + 40 * M, endedAt: T + 50 * M },
      { id: "r1", agentId: "a-be", agentName: "Backend Agent", createdAt: T + M, startedAt: T + M, endedAt: T + 30 * M },
    ],
    taskActivity: [moved(T + M, "To do", "In progress"), moved(T + 30 * M, "In progress", "Testing"), moved(T + 50 * M, "Testing", "Review")],
    listTasks: [{ id: "x1", stateId: "s-prog", sortKey: "a0" }, { id: "x2", stateId: "s-prog", sortKey: "a5" }, { id: "x3", stateId: "s-todo", sortKey: "z9" },
      { id: "t7", stateId: "s-prog", sortKey: "zz" }],
  };
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => {
      h.calls.push([k, a]);
      return h.fail[k] ? Promise.reject(new Error(h.fail[k])) : Promise.resolve((k in h.over ? h.over[k] : answers[k]) ?? null);
    };
  }
  return out;
});
const busy = vi.hoisted(() => ({ runs: [] as Promise<unknown>[], acts: [] as string[] }));
vi.mock("../../lib/usePending", () => ({
  usePending: () => ({ busy: null, act: (k: string, call: () => Promise<unknown>, onError: (e: unknown) => void) => {
    busy.acts.push(k); busy.runs.push(call().catch((e) => { onError(e); return undefined; }));
  } }),
}));
vi.mock("../../lib/besideChat", async (orig) => ({ ...(await orig<object>()), useBesideChat: () => h.beside }));
vi.mock("../../router", async (orig) => ({ ...(await orig<object>()), go: (r: unknown) => { h.went.push(r); } }));
vi.mock("../../lib/chatTerminal", async (orig) => ({ ...(await orig<object>()),
  openChatTerminal: (...a: unknown[]) => { h.terminals.push(a); return Promise.resolve(null); } }));
vi.mock("./OpenInTerminal", async (orig) => ({ ...(await orig<object>()), useEditorFolders: () => h.folders }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (url: string) => { h.opened.push(`url ${url}`); return Promise.resolve(); } }));
vi.mock("../../lib/chatSide", async (orig) => ({ ...(await orig<object>()), openCardTab: (id: string) => { h.opened.push(`beside ${id}`); } }));
vi.mock("../../lib/openItem", async (orig) => ({ ...(await orig<object>()),
  openItem: (kind: string, id: string) => { h.opened.push(`page ${kind} ${id}`); return Promise.resolve(); } }));

const { WaitingForYou, WaitingPill, WaitingSheet } = await import("./WaitingForYou");
const { BusyButton } = await import("../BusyButton");
const w8 = await import("../../lib/waiting");

const NOW = Date.now();
const MIN = 60_000;
/** HT-70: pull requests as waiting() gives them on a link (lines and files 0 when GitHub or Bitbucket didn't say). */
const PR = (number: number, provider: "github" | "bitbucket", o: Partial<PullRequest> = {}): PullRequest => ({ number, title: `PR ${number}`, added: 0, removed: 0,
  files: 0, url: provider === "github" ? `https://github.com/acme/shop/pull/${number}` : `https://bitbucket.org/acme/billing/pull-requests/${number}`, provider, ...o });
const REVIEW_PR = PR(212, "github", { title: "Refunds", added: 182, removed: 40, files: 6, qa: "passed" });
const link = (id: string, title: string, pullRequest: PullRequest | null = null): WaitingLink => ({ card: { id, title }, pullRequest });
const W: Record<string, Waiting> = {
  // a question about two cards: the first with its open pull request on GitHub, the second without one
  question: { id: "m1", kind: "question", project: { id: "p1", name: "website" }, card: { id: "SITE-44", title: "Tidy the footer links" }, title: "website asks",
    text: "The footer links to three pages that are gone. Delete them, or keep them?", answers: ["Delete the pages", "Keep them, take the links out"], since: 1,
    links: [link("SITE-44", "Tidy the footer links", PR(316, "github")), link("SITE-45", "Footer copy")] },
  approval: { id: "m2", kind: "approval", project: { id: "p2", name: "shop-api" }, card: { id: "API-40", title: "Orders endpoint" }, title: "shop-api asks for your OK",
    text: "Can I add a column to orders?", since: 2, links: [link("API-40", "Orders endpoint")] },
  call: { id: "call:pa9", kind: "approval", title: "The Chief waits for your OK", text: "Add to the note Chief/Notes", since: 3, links: [] },
  permission: { id: "permission:q1", kind: "permission", project: { id: "p1", name: "website" }, card: { id: "WEB-41", title: "Hero image" },
    title: "The Frontend Agent wants to run a command for WEB-41", text: "npm install sharp", since: 4, links: [link("WEB-41", "Hero image")] },
  run_for_me: { id: "run_for_me:t5", kind: "run_for_me", project: { id: "p2", name: "shop-api" }, card: { id: "API-38", title: "Postgres driver" },
    title: "shop-api asks you to run a command", text: "libpq is missing.", commands: ["sudo apt install libpq-dev"], since: 5,
    links: [link("API-38", "Postgres driver", PR(7, "bitbucket"))] },
  hold: { id: "hold:t6", kind: "hold", project: { id: "p4", name: "billing" }, card: { id: "BILL-3", title: "Pay out" }, title: "billing has a card on hold",
    text: "Which bank?", since: 6, links: [link("BILL-3", "Pay out", PR(12, "github"))] },
  review: { id: "review:t7", kind: "review", project: { id: "p2", name: "shop-api" }, card: { id: "API-41", title: "Refunds through the payment provider" },
    title: "shop-api is ready for your review", pullRequest: REVIEW_PR, screenshots: 4,
    since: NOW - 38 * MIN, links: [link("API-41", "Refunds through the payment provider", REVIEW_PR)] },
};
const ALL = Object.values(W);
const sent: [string, string][] = [];
const onAnswer = async (item: string, text: string) => { sent.push([item, text]); };

beforeEach(() => {
  Object.assign(h, { calls: [], fail: {}, direct: false, slots: [], at: 0, beside: null, went: [], terminals: [], folders: null, copied: [], opened: [], over: {} });
  busy.runs = []; busy.acts = []; sent.length = 0;
  vi.stubGlobal("navigator", { clipboard: { writeText: (t: string) => { h.copied.push(t); return Promise.resolve(); } } });
});

// ---- the HTML ----
const html = (list: Waiting[], step = 0) => renderToStaticMarkup(<WaitingForYou list={list} step={step} onAnswer={onAnswer} />).replace(/<!-- -->/g, "");
/** Each block's HTML, in order. */
const blocksOf = (s: string) => s.split(/<section class="(?:waiting-block|ask-block)/).slice(1);
const textOf = (s: string) => s.replace(/<[^>]+>/g, "").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&").trim();
/** The buttons of a block: their text, or their aria-label when they have none; "(off)" after one that is disabled. */
const buttonsOf = (s: string) => [...s.matchAll(/<button([^>]*)>([\s\S]*?)<\/button>/g)].map(([, attrs, inner]) => {
  const label = textOf(inner!) || /aria-label="([^"]*)"/.exec(attrs!)?.[1] || "";
  return /\sdisabled=""/.test(attrs!) ? `${label} (off)` : label;
});
const primaryOf = (s: string) => [...s.matchAll(/<button[^>]*class="btn sm primary"[^>]*>([\s\S]*?)<\/button>/g)].map(([, inner]) => textOf(inner!));
const one = (w: Waiting) => blocksOf(html([w]))[0]!;
/** HT-70: the chips of a block's links row, and its pull request links, by their text. */
const chipsOf = (s: string) => [...s.matchAll(/<a class="item-chip kind-task"[^>]*>([\s\S]*?)<\/a>/g)].map(([, inner]) => textOf(inner!));
const pullsOf = (s: string) => [...s.matchAll(/<a class="wf-pull-link"[^>]*>([\s\S]*?)<\/a>/g)].map(([, inner]) => textOf(inner!));
/** HT-84: the rows of the block Ready for review, each one's HTML, in order. */
const rowsOf = (s: string) => s.split('<li class="pr-row wf-review-row').slice(1).map((r) => r.slice(0, r.indexOf("</li>")));
/** HT-84: the facts under a row's title, by their text: the identifier, "branch → base", its standing, Conflicts, lines... */
const factsOf = (row: string) => {
  const sub = row.slice(row.indexOf('<div class="pr-sub">') + '<div class="pr-sub">'.length);
  const out: string[] = [];
  let depth = 0, from = 0;
  for (const m of sub.matchAll(/<(\/?)(span|div)[^>]*>/g)) {
    if (m[1] && m[2] === "div" && depth === 0) break;
    if (!m[1] && m[2] === "span") { if (depth === 0) from = m.index!; depth++; }
    if (m[1] && m[2] === "span") { depth--; if (depth === 0) out.push(textOf(sub.slice(from, m.index! + m[0].length))); }
  }
  return out;
};

describe("each kind renders from a fixture, with its buttons", () => {
  // HT-82 changed these two on purpose: an ask is its ask block (AskBlock), the same as in the chat. Until its ask is read
  // (chatItem) its head says who asks and Question or Approval.
  it("question: its ask block: who asks, Question, its cards as chips, the question in full, the ready answers as numbered rows, Type your own answer", () => {
    const b = one({ ...W.question!, recommended: 2 });
    // the first block, where up and down are: its place and marked current
    expect(b.slice(0, b.indexOf(">") + 1)).toBe(' current" aria-label="Question" aria-current="true" data-waiting="0">');
    expect(b).toContain('<b class="ask-title">The Chief asks</b><span class="ask-who">Question</span>');
    expect(b).toContain("lucide-circle-question-mark");
    expect(textOf(b)).toContain("The footer links to three pages that are gone. Delete them, or keep them?");
    expect(b).toContain('<div class="ask-text"><div class="prose"><p>The footer links to three pages that are gone. Delete them, or keep them?</p></div></div>');
    expect(chipsOf(b)).toEqual(["SITE-44 · Tidy the footer links", "SITE-45 · Footer copy"]);
    expect(pullsOf(b)).toEqual(["Pull request #316"]);
    expect(buttonsOf(b)).toEqual(["Dismiss The Chief asks", "1Delete the pages", "2Keep them, take the links outRecommended", "Type your own answer"]);
    expect([...b.matchAll(/<span class="ask-n" aria-hidden="true">(\d)<\/span>/g)].map(([, n]) => n)).toEqual(["1", "2"]);
    expect(b.match(/ask-pick/g)).toHaveLength(1);
    // no Answer, no quiet line and no primary: the rows are the answers
    expect(primaryOf(b)).toEqual([]);
    expect(b).not.toContain("or type your own answer below");
    expect(b).not.toContain("wf-foot");
    // its cards in its head, then its text, then the rows
    expect(b.indexOf('class="wf-links"')).toBeLessThan(b.indexOf('class="ask-text"'));
    expect(b.indexOf('class="ask-text"')).toBeLessThan(b.indexOf('class="ask-rows"'));
  });

  it("approval the Chief asks: its block with the shield, Type your own answer and ×, no rows when it has no ready answers", () => {
    const b = one(W.approval!);
    expect(b).toContain('<b class="ask-title">The Chief asks</b><span class="ask-who">Approval</span>');
    expect(b).toContain("lucide-shield-check");
    expect(chipsOf(b)).toEqual(["API-40 · Orders endpoint"]);
    expect(buttonsOf(b)).toEqual(["Dismiss The Chief asks", "Type your own answer"]);
    expect(b).not.toContain('class="ask-n" aria-hidden="true">1<');
  });

  it("a Coordinator's question says that Coordinator asks", () => {
    const b = one({ ...W.question!, project: { id: "p9", name: "Hersir trimmed" }, title: "HT's Coordinator asks" });
    expect(b).toContain('<b class="ask-title">HT Coordinator asks</b><span class="ask-who">Question</span>');
    expect(buttonsOf(b)[0]).toBe("Dismiss HT Coordinator asks");
  });

  it("a call that waits for Approve: its preview line, Discard and Approve as the primary; no × and no Answer", () => {
    const b = one(W.call!);
    expect(b).toContain("<b>The Chief waits for your OK</b>");
    expect(b).toContain('<p class="wf-text">Add to the note Chief/Notes</p>');
    expect(buttonsOf(b)).toEqual(["Discard", "Approve"]);
    expect(primaryOf(b)).toEqual(["Approve"]);
    expect(b).not.toContain("wf-links");
  });

  it("permission (frame 12): the command in a monospace box, the quiet line, Deny, Always allow and Allow as the primary", () => {
    const b = one(W.permission!);
    expect(b).toContain("<b>The Frontend Agent wants to run a command for WEB-41</b>");
    expect(b).toContain('<pre class="wf-command mono">npm install sharp</pre>');
    expect(textOf(b)).toContain("Asked by your CLI's own rules. Hersir adds none.");
    // HT-17 and HT-19: an id without its run and question (permission:q1) can't be answered, so its buttons are off (the
    // wired ones are under "HT-17: Allow, Always allow and Deny" and HT-19's own describe below)
    expect(chipsOf(b)).toEqual(["WEB-41 · Hero image"]);
    expect(buttonsOf(b)).toEqual(["Deny (off)", "Always allow (off)", "Allow (off)"]);
    expect(primaryOf(b)).toEqual(["Allow"]);
    // with its commands given as a list, each in its own box
    expect(one({ ...W.permission!, commands: ["rm -rf dist"] })).toContain('<code class="mono">rm -rf dist</code>');
  });

  it("run this for me: why, the command with Copy, the sudo line, Open in terminal and Done, continue as the primary", () => {
    const b = one(W.run_for_me!);
    expect(b).toContain("<b>shop-api asks you to run a command</b>");
    expect(b).toContain('<p class="wf-text">libpq is missing.</p>');
    expect(b).toContain('<code class="mono">sudo apt install libpq-dev</code>');
    expect(textOf(b)).toContain("Agents can't run sudo. Hersir never runs it for you.");
    expect(chipsOf(b)).toEqual(["API-38 · Postgres driver"]);
    expect(buttonsOf(b)).toEqual(["Copy", "Open in terminal", "Done, continue"]);
    expect(primaryOf(b)).toEqual(["Done, continue"]);
    // without sudo the quiet line leaves sudo out
    expect(textOf(one({ ...W.run_for_me!, commands: ["npm ci"] }))).toContain("Hersir never runs it for you.");
    expect(textOf(one({ ...W.run_for_me!, commands: ["npm ci"] }))).not.toContain("sudo");
  });

  it("hold: why, its card's chip and Clear hold as the primary", () => {
    const b = one(W.hold!);
    expect(b).toContain("<b>billing has a card on hold</b>");
    expect(b).toContain('<p class="wf-text">Which bank?</p>');
    expect(chipsOf(b)).toEqual(["BILL-3 · Pay out"]);
    expect(buttonsOf(b)).toEqual(["Clear hold"]);
    expect(primaryOf(b)).toEqual(["Clear hold"]);
  });

  // HT-84: a card to review is a row of the block Ready for review (more in "HT-84: the cards to review as one block")
  it("review: a row of Ready for review: its title, #212 with GitHub's icon, the id, QA, lines, files and screenshots, Send back and Merge as the primary", () => {
    const b = one(W.review!);
    expect(b).toContain('<b>Ready for review<span class="wf-head-count">1 card</span></b>');
    const row = rowsOf(b)[0]!;
    expect(row).toContain('<button type="button" class="pr-title" title="Open API-41 beside the chat">Refunds through the payment provider</button>');
    expect(row).toMatch(/<a class="pr-num" href="https:\/\/github.com\/acme\/shop\/pull\/212" title="Open pull request #212 on GitHub"><svg[^>]*lucide-github[^>]*>[\s\S]*?<\/svg>#212<\/a>/);
    expect(factsOf(row)).toEqual(["API-41", "QA passed", "+182−40", "6 files", "4 screenshots"]);
    // HT-84: no links row of chips: the title and #212 are the links
    expect(chipsOf(b)).toEqual([]);
    expect(b).not.toContain("wf-foot");
    expect(buttonsOf(row)).toEqual(["Refunds through the payment provider", "Send back", "Merge"]);
    expect(primaryOf(b)).toEqual(["Merge"]);
    // without a pull request: No pull request, Open card and Send back, and no screenshots it hasn't
    const bare = rowsOf(one({ ...W.review!, pullRequest: undefined, screenshots: undefined, links: [link("API-41", "Refunds through the payment provider")] }))[0]!;
    expect(factsOf(bare)).toEqual(["API-41", "No pull request"]);
    expect(bare).not.toContain("pr-num");
    expect(bare).not.toContain("screenshot");
    expect(buttonsOf(bare)).toEqual(["Refunds through the payment provider", "Open card", "Send back"]);
  });

  it("all of them in one section, in the list's order, each with its place; the one up and down are at is marked", () => {
    const s = html(ALL, 2);
    expect(s.startsWith('<section class="waiting-for-you" aria-label="Waiting for you"><h3 class="wf-title">Waiting for you</h3>')).toBe(true);
    const bs = blocksOf(s);
    // HT-84: the card to review is in the block Ready for review
    // HT-82: an ask's block says who asks until its ask is read
    expect(bs.map((b) => /<b(?: class="ask-title")?>([^<]*)(<span[^>]*>[^<]*<\/span>)?<\/b>/.exec(b)![1]))
      .toEqual(ALL.map((w) => (w.kind === "review" ? "Ready for review" : w.id === "m1" || w.id === "m2" ? "The Chief asks" : w.title)));
    expect(bs.map((b) => /data-waiting="(\d+)"/.exec(b)![1])).toEqual(ALL.map((_, i) => String(i)));
    expect(bs.map((b) => b.startsWith(' current"'))).toEqual(ALL.map((_, i) => i === 2));
    expect(bs[2]).toContain('aria-current="true"');
  });

  it("nothing waits: no section, and no pill", () => {
    expect(html([])).toBe("");
    expect(WaitingForYou({ list: [], step: 0, onAnswer })).toBeNull();
    expect(WaitingPill({ count: 0, step: 0, onStep: () => {} })).toBeNull();
  });
});

// HT-70 QA: one row under each block's text: its links on the left, its actions on the right in one order, the main one last
describe("HT-70: each block has its links on the left and its actions on the right, the main one last", () => {
  // HT-82: an ask's block has no row of links and actions: its links are in its head, its rows under its text (above)
  const MAIN: Record<string, string | null> = { question: "Type your own answer", approval: "Type your own answer", call: "Approve", permission: "Allow (off)", run_for_me: "Done, continue",
    hold: "Clear hold", review: "Merge" };

  it("every kind: the row after the text, the links first, then the actions; the main action last and the only primary", () => {
    for (const [kind, w] of Object.entries(W)) {
      const b = one(w);
      // HT-84: a card to review is a row of its own block, its links in the row and its actions on the right, Merge last
      if (kind === "question" || kind === "approval") {
        expect(b).not.toContain('class="wf-foot"');
        expect(b.indexOf('class="wf-links"'), kind).toBeLessThan(b.indexOf('class="ask-rows"'));
        expect(buttonsOf(b).at(-1), kind).toBe(MAIN[kind]);
        expect(primaryOf(b), kind).toEqual([]);
        continue;
      }
      if (kind === "review") {
        expect(b).not.toContain('class="wf-foot"');
        expect(buttonsOf(rowsOf(b)[0]!).at(-1)).toBe(MAIN.review);
        expect(primaryOf(b)).toEqual([MAIN.review]);
        continue;
      }
      const [foot, links, actions] = ['class="wf-foot"', 'class="wf-links"', 'class="wf-buttons"'].map((c) => b.indexOf(c));
      expect(foot, kind).toBeGreaterThan(-1);
      if (w.links.length) expect(links, kind).toBeGreaterThan(foot);
      else expect(links, kind).toBe(-1);
      const main = MAIN[kind];
      if (main === null) { expect(actions, kind).toBe(-1); continue; }
      expect(actions, kind).toBeGreaterThan(Math.max(foot, links));
      expect(buttonsOf(b).at(-1), kind).toBe(main);
      expect(primaryOf(b), kind).toEqual([main.replace(" (off)", "")]);
      // nothing but the actions after them: no button of the block comes later
      expect(buttonsOf(b.slice(actions)).at(-1), kind).toBe(main);
    }
  });

  it("each card is a chip with its title, and its open pull request a link with its provider's icon; a card without one only its chip", () => {
    for (const w of ALL) {
      const b = one(w);
      // HT-84: a card to review has no chips: its row's title and #number are its links
      const links = w.kind === "review" ? [] : w.links;
      expect(chipsOf(b)).toEqual(links.map((l) => w8.cardChip(l.card)));
      expect(pullsOf(b)).toEqual(links.filter((l) => l.pullRequest).map((l) => `Pull request #${l.pullRequest!.number}`));
    }
    const q = one(W.question!);
    // SITE-44 with GitHub's #316, then SITE-45 alone
    const items = q.split("<li>").slice(1);
    expect(items).toHaveLength(2);
    expect(items[0]).toContain('<a class="item-chip kind-task" href="hersir:task/SITE-44"><span class="wf-chip-text">SITE-44 · Tidy the footer links</span></a>');
    expect(items[0]).toMatch(/<a class="wf-pull-link" href="https:\/\/github.com\/acme\/shop\/pull\/316" title="Open pull request #316 on GitHub"><svg[^>]*lucide-github/);
    expect(items[1]).toContain("SITE-45 · Footer copy");
    expect(items[1]).not.toContain("wf-pull-link");
    // Bitbucket's: its link, its tooltip and its own icon (not GitHub's)
    const r = one(W.run_for_me!);
    expect(r).toContain('<a class="wf-pull-link" href="https://bitbucket.org/acme/billing/pull-requests/7" title="Open pull request #7 on Bitbucket">');
    expect(/<a class="wf-pull-link"[\s\S]*?<\/a>/.exec(r)![0]).not.toContain("lucide-github");
    expect(/<a class="wf-pull-link"[\s\S]*?<\/a>/.exec(r)![0]).toContain("<svg");
  });

  it("no block has Open card any more, nor the old card line", () => {
    const s = html(ALL);
    expect(buttonsOf(s)).not.toContain("Open card");
    expect(s).not.toContain("wf-card");
    expect(s).not.toContain("Open the card beside the chat");
  });

  // HT-84: Hersir merges on GitHub only: a Bitbucket row has Open on Bitbucket in Merge's place
  it("Merge says it merges on GitHub; a Bitbucket pull request has Open on Bitbucket in Merge's place", () => {
    expect(find(drawRow(W.review!), "Merge").props.title).toBe("Merges its pull request on GitHub; the card moves on");
    const bb = PR(9, "bitbucket", { added: 1, files: 1 });
    const row = drawRow({ ...W.review!, pullRequest: bb, links: [link("API-41", "Refunds", bb)] });
    expect(() => find(row, "Merge")).toThrow(/no button Merge/);
    expect(find(row, "Open on Bitbucket").props.title).toBe("Hersir merges on GitHub only: merge it on Bitbucket");
  });

  it("the words of a chip and a pull request's link (lib/waiting)", () => {
    expect(w8.cardChip({ id: "HT-55", title: "  The Chief chat shows no reply " })).toBe("HT-55 · The Chief chat shows no reply");
    expect(w8.cardChip({ id: "HT-55", title: " " })).toBe("HT-55");
    expect(w8.pullLink(316)).toBe("Pull request #316");
    expect([w8.pullLinkTitle(316, "github"), w8.pullLinkTitle(7, "bitbucket")]).toEqual(["Open pull request #316 on GitHub", "Open pull request #7 on Bitbucket"]);
  });
});

// ---- the clicks: a block called as a function ----
type El = ReactElement<Record<string, unknown>>;
function elements(node: ReactNode): El[] {
  const out: El[] = [];
  const walk = (n: unknown) => {
    if (Array.isArray(n)) { n.forEach(walk); return; }
    if (!n || typeof n !== "object" || !("props" in n)) return;
    const el = n as El;
    out.push(el);
    walk(el.props.children);
  };
  walk(node);
  return out;
}
const flat = (n: unknown): string => Array.isArray(n) ? n.map(flat).join("") : typeof n === "string" || typeof n === "number" ? String(n)
  : n && typeof n === "object" && "props" in n ? flat((n as El).props.children) : "";
/** The block of `w` as it draws now, with useState's values kept from the last draw. */
function draw(w: Waiting): ReactNode {
  const block = elements(WaitingForYou({ list: [w], step: 0, onAnswer }) as ReactNode).find((e) => typeof e.type === "function" && "w" in e.props)!;
  h.direct = true; h.at = 0;
  try { return (block.type as (p: object) => ReactNode)(block.props); } finally { h.direct = false; }
}
/** HT-84: the block of the cards to review in `list`, as it draws now (its useState from slot 0; effects don't run, so its rows
 *  are as waiting() gave them until a test hands a row what pullRequestsFor read). */
function drawBlock(list: Waiting[], onHide?: (w: Waiting) => void): ReactNode {
  const block = elements(WaitingForYou({ list, step: 0, onAnswer, onHide }) as ReactNode).find((e) => typeof e.type === "function" && "items" in e.props)!;
  h.direct = true; h.at = 0;
  try { return (block.type as (p: object) => ReactNode)(block.props); } finally { h.direct = false; }
}
/** HT-84: the rows of a block as it draws, as elements. */
const rowEls = (block: ReactNode) => elements(block).filter((e) => typeof e.type === "function" && "w" in e.props && "read" in e.props);
/** HT-84: row `i` of the block of `list` as it draws now, `read` what pullRequestsFor gave for it (each row its own useState). */
function drawRow(w: Waiting | Waiting[], read?: PullRow, i = 0): ReactNode {
  const list = Array.isArray(w) ? w : [w];
  const row = rowEls(drawBlock(list))[i]!;
  h.direct = true; h.at = 50 + 10 * i;
  try { return (row.type as (p: object) => ReactNode)({ ...row.props, ...(read ? { read } : {}) }); } finally { h.direct = false; }
}
/** HT-84: a row as HTML. */
const rowHtml = (tree: ReactNode) => renderToStaticMarkup(<ul>{tree}</ul>).replace(/<!-- -->/g, "");
/** A component element in a tree, called as a function (OpenTerminal, Commands). */
function inner(tree: ReactNode, type: string): ReactNode {
  const el = elements(tree).find((e) => typeof e.type === "function" && (e.type as { name: string }).name === type);
  if (!el) throw new Error(`no ${type}`);
  h.direct = true; h.at = 100;
  try { return (el.type as (p: object) => ReactNode)(el.props); } finally { h.direct = false; }
}
const buttons = (tree: ReactNode) => elements(tree).filter((e) => e.type === "button" || e.type === BusyButton);
const find = (tree: ReactNode, label: string) => {
  const b = buttons(tree).find((e) => flat(e.props.children).trim() === label || e.props["aria-label"] === label);
  if (!b) throw new Error(`no button ${label}: ${buttons(tree).map((e) => flat(e.props.children)).join(", ")}`);
  return b;
};
const at = { currentTarget: { getBoundingClientRect: () => ({ left: 40, bottom: 300 }) } };
const click = async (tree: ReactNode, label: string) => {
  (find(tree, label).props.onClick as (e: unknown) => void)(at);
  await Promise.all(busy.runs);
  await new Promise((r) => setTimeout(r, 0));
};
const called = () => h.calls.map(([k, a]) => [k, ...a]);
/** HT-70: the links a block hands its links row (WaitingLinks). */
const linksOf = (tree: ReactNode) => elements(tree).find((e) => "links" in e.props)?.props.links;

describe("the buttons call what Hersir has today", () => {
  // HT-82 changed this on purpose: the ask's block (AskBlock) has the rows, Type your own answer and ×; here, what Waiting
  // for you hands it. Its clicks: AskBlock.test.tsx, and the chat around it ChatVirtual.test.tsx.
  it("an ask is its ask block, handed its id, who asks, its answers, its pick, its links and its place; a ready answer goes as the answer to its item", async () => {
    const hide: Waiting[] = [];
    const el = elements(WaitingForYou({ list: [W.call!, { ...W.question!, recommended: 2 }], step: 1, onAnswer, onHide: (w) => hide.push(w) }) as ReactNode)
      .find((e) => typeof e.type === "function" && "w" in e.props && (e.props.w as Waiting).id === "m1")!;
    h.direct = true; h.at = 0;
    let tree: El;
    try { tree = (el.type as (p: object) => El)(el.props); } finally { h.direct = false; }
    const block = tree.props.children as El;
    expect(block.props).toMatchObject({ id: "m1", who: "The Chief asks", text: W.question!.text, links: W.question!.links, at: 1, current: true,
      seed: { kind: "question", answers: ["Delete the pages", "Keep them, take the links out"], recommended: 2, waiting: true } });
    // a ready answer: as the answer to the item, through the block's AskContext
    await (tree.props.value as { onAnswer: (id: string, t: string) => Promise<void> }).onAnswer("m1", "Keep them, take the links out");
    expect(sent).toEqual([["m1", "Keep them, take the links out"]]);
    // Hide for later hides this entry
    (block.props.onHide as () => void)();
    expect(hide.map((w) => w.id)).toEqual(["m1"]);
    expect(called()).toEqual([]);
  });

  it("Approve and Discard decide the call, by its pending action's id", async () => {
    await click(draw(W.call!), "Approve");
    await click(draw(W.call!), "Discard");
    expect(called()).toEqual([["approvePendingAction", "pa9"], ["discardPendingAction", "pa9"]]);
  });

  it("Done, continue continues the run as the card's Run panel does, then the note line", async () => {
    await click(draw(W.run_for_me!), "Done, continue");
    expect(called()).toEqual([["continueAfterRunForMe", "t5"], ["waitingDone", "t5", "continued"]]);
  });

  it("Done, continue that fails says why in the block and writes no note", async () => {
    h.fail.continueAfterRunForMe = "The card has no run to continue.";
    await click(draw(W.run_for_me!), "Done, continue");
    expect(called()).toEqual([["continueAfterRunForMe", "t5"]]);
    expect(renderToStaticMarkup(<>{draw(W.run_for_me!)}</>)).toContain('<p class="wf-error" role="alert">The card has no run to continue.</p>');
  });

  it("Copy puts the command on the clipboard", async () => {
    const list = inner(draw(W.run_for_me!), "Commands");
    (find(list, "Copy").props.onClick as () => void)();
    await new Promise((r) => setTimeout(r, 0));
    expect(h.copied).toEqual(["sudo apt install libpq-dev"]);
  });

  it("Open in terminal opens one in the card's worktree beside the chat, else the folder picker", async () => {
    h.folders = [{ id: "f-card", kind: "card", taskId: "t5", path: "/w/API-38" } as EditorFolder, { id: "f-other", kind: "card", taskId: "t9", path: "/w/x" } as EditorFolder];
    await click(inner(draw(W.run_for_me!), "OpenTerminal"), "Open in terminal");
    expect(h.terminals).toEqual([["f-card", true]]);
    h.folders = [];
    h.slots = [];
    const open = inner(draw(W.run_for_me!), "OpenTerminal");
    await click(open, "Open in terminal");
    expect(h.terminals).toHaveLength(1);
    expect(elements(inner(draw(W.run_for_me!), "OpenTerminal")).some((e) => e.props.title === "Open terminal in")).toBe(true);
  });

  it("Clear hold takes the hold off as the card's Properties do, then the note line; there is no Open card (its chip opens it)", async () => {
    await click(draw(W.hold!), "Clear hold");
    expect(called()).toEqual([["updateTask", "t6", { hold: "" }], ["waitingDone", "t6", "cleared"]]);
    expect(() => find(draw(W.hold!), "Open card")).toThrow(/no button Open card/);
    expect(linksOf(draw(W.hold!))).toEqual(W.hold!.links);
  });

  // HT-84: Merge and Send back are each row's own
  it("Merge merges by HT-26's mergeCard, then the note line; one that fails says why under its row and writes none", async () => {
    await click(drawRow(W.review!), "Merge");
    expect(called()).toEqual([["mergeCard", "t7"], ["waitingDone", "t7", "merged"]]);
    h.calls = []; h.slots = [];
    h.fail.mergeCard = "The checks failed on #212.";
    await click(drawRow(W.review!), "Merge");
    expect(called()).toEqual([["mergeCard", "t7"]]);
    const row = rowHtml(drawRow(W.review!));
    expect(row).toContain('<p class="wf-error wf-row-error" role="alert">The checks failed on #212.</p>');
    // under the row: in its own <li>, after its buttons
    expect(row.indexOf("wf-row-error")).toBeGreaterThan(row.indexOf('class="pr-end wf-buttons"'));
    expect(row.indexOf("wf-row-error")).toBeLessThan(row.indexOf("</li>"));
  });

  // HT-114 changed this on purpose: Send back reads the card's runs and moves, comments, assigns its builder, then moves it
  it("Send back asks what should change, then comments, assigns Backend Agent and moves the card to the end of In progress, never Research, then the note line", async () => {
    await click(drawRow(W.review!), "Send back");
    expect(called()).toEqual([]);
    let form = drawRow(W.review!);
    const box = elements(form).find((e) => e.type === "textarea")!;
    expect(box.props["aria-label"]).toBe("What should change in API-41");
    expect(buttons(form).map((b) => `${flat(b.props.children).trim()}${b.props.disabled ? " (off)" : ""}`)).toEqual(["Cancel", "Send back (off)"]);
    (box.props.onChange as (e: unknown) => void)({ target: { value: "  Round refunds to the cent.  " } });
    form = drawRow(W.review!);
    await click(form, "Send back");
    const moved = called().find(([k]) => k === "moveTask")!;
    expect(called().map(([k]) => k)).toEqual(["getTask", "listRuns", "taskActivity", "getProject", "getTeam", "addComment", "updateTask", "listTasks", "moveTask", "waitingDone"]);
    expect(called().find(([k]) => k === "updateTask")).toEqual(["updateTask", "t7", { assigneeId: "a-be" }]);
    expect(called().find(([k]) => k === "addComment")).toEqual(["addComment", "t7", "Round refunds to the cent."]);
    expect(moved.slice(0, 3)).toEqual(["moveTask", "t7", "s-prog"]);
    expect(String(moved[3]) > "a5").toBe(true);
    expect(called().at(-1)).toEqual(["waitingDone", "t7", "sent_back"]);
    // Cancel puts the buttons back
    (find(drawRow(W.review!), "Cancel").props.onClick as () => void)();
    expect(buttons(drawRow(W.review!)).map((b) => flat(b.props.children).trim())).toEqual(["Send back", "Merge"]);
  });

  it("while Send back asks what should change, the row's title and facts stay and the comment takes the place of its actions, under it", async () => {
    await click(drawRow(W.review!), "Send back");
    const s = rowHtml(drawRow(W.review!));
    expect(s).toContain('class="pr-title"');
    expect(s).toContain('class="pr-num"');
    // the row's buttons are gone; Cancel and Send back are the comment's own, under the row's facts
    expect(s).not.toContain('class="pr-end wf-buttons"');
    expect(s.indexOf('<div class="wf-back wf-row-back">')).toBeGreaterThan(s.indexOf('class="pr-sub"'));
    expect(buttonsOf(s.slice(s.indexOf("<textarea")))).toEqual(["Cancel", "Send back (off)"]);
    // Escape closes it too
    const box = elements(drawRow(W.review!)).find((e) => e.type === "textarea")!;
    (box.props.onKeyDown as (e: unknown) => void)({ key: "Escape" });
    expect(rowHtml(drawRow(W.review!))).not.toContain("<textarea");
  });

  // HT-114: Send back's title and placeholder come from where it goes (read with useOnCards: its useState is the row's third)
  const SLOT_TO = 52;
  const backend = { column: { id: "s-prog", name: "In progress", category: "in_progress", sortKey: "a4" }, agentName: "Backend Agent", agentId: "a-be", off: null };
  it("HT-114: Send back's title and the comment's placeholder name the column and the agent", async () => {
    drawRow(W.review!);
    expect([h.slots[50], h.slots[51], h.slots[SLOT_TO]], "err, back and where it goes, not read yet").toEqual([null, null, undefined]);
    expect(find(drawRow(W.review!), "Send back").props.title).toBe("Back to its builder with your comment");
    h.slots[SLOT_TO] = backend;
    expect(find(drawRow(W.review!), "Send back").props.title).toBe("Back to In progress, to Backend Agent, with your comment");
    await click(drawRow(W.review!), "Send back");
    const box = elements(drawRow(W.review!)).find((e) => e.type === "textarea")!;
    expect(box.props.placeholder).toBe("What should change? The card goes back to In progress, to Backend Agent, with your comment.");
    // paused: the column, and no one assigned
    h.slots[SLOT_TO] = { ...backend, agentId: null, off: "paused" };
    expect(elements(drawRow(W.review!)).find((e) => e.type === "textarea")!.props.placeholder)
      .toBe("What should change? The card goes back to In progress with your comment. Backend Agent is paused, so no one is assigned.");
  });

  it("HT-114: a card without a building run: Send back says so under the row, asks nothing and posts nothing", async () => {
    drawRow(W.review!);
    h.slots[SLOT_TO] = null;
    expect(find(drawRow(W.review!), "Send back").props.title).toBe("This card has no builder's run yet; move it with Move to.");
    await click(drawRow(W.review!), "Send back");
    const row = rowHtml(drawRow(W.review!));
    expect(row).not.toContain("<textarea");
    expect(row).toContain('<p class="wf-error wf-row-error" role="alert">This card has no builder&#x27;s run yet; move it with Move to.</p>');
    expect(called()).toEqual([]);
  });

  it("HT-114: pressed before it was read, on a card without a building run: nothing posted or moved, the line under the row, no note line", async () => {
    h.over.listRuns = [{ id: "r2", agentId: "a-qa", agentName: "QA Agent", createdAt: 1, startedAt: 1, endedAt: 2 }];
    await click(drawRow(W.review!), "Send back");
    (elements(drawRow(W.review!)).find((e) => e.type === "textarea")!.props.onChange as (e: unknown) => void)({ target: { value: "Fix it." } });
    await click(drawRow(W.review!), "Send back");
    expect(called().map(([k]) => k)).toEqual(["getTask", "listRuns", "taskActivity", "getProject", "getTeam"]);
    expect(rowHtml(drawRow(W.review!))).toContain("This card has no builder&#x27;s run yet; move it with Move to.");
  });

  it("HT-114: its builder paused: the comment, then the same column (In progress), and no one assigned", async () => {
    // the team as the api answers it, with Backend Agent paused
    const team = await (await import("../../api")).getTeam("team1") as { members: { actorId: string; status: string }[] };
    h.calls = [];
    h.over.getTeam = { ...team, members: team.members.map((m) => (m.actorId === "a-be" ? { ...m, status: "paused" } : m)) };
    await click(drawRow(W.review!), "Send back");
    (elements(drawRow(W.review!)).find((e) => e.type === "textarea")!.props.onChange as (e: unknown) => void)({ target: { value: "Fix it." } });
    await click(drawRow(W.review!), "Send back");
    expect(called().map(([k]) => k)).toEqual(["getTask", "listRuns", "taskActivity", "getProject", "getTeam", "addComment", "listTasks", "moveTask", "waitingDone"]);
    expect(called().find(([k]) => k === "moveTask")!.slice(0, 3)).toEqual(["moveTask", "t7", "s-prog"]);
  });

  // HT-82: × on an ask's block dismisses it and writes no note line (AskBlock.test.tsx clicks it); the approval's block is one
  it("a Chief item no note line: an approval is its ask block too", () => {
    const el = elements(WaitingForYou({ list: [W.approval!], step: 0, onAnswer }) as ReactNode).find((e) => typeof e.type === "function" && "w" in e.props)!;
    expect((el.type as { name: string }).name).toBe("WaitingAsk");
    expect(called()).toEqual([]);
  });
});

// HT-17 QA: what the CLI of the Chief's or a Coordinator's answer asks, as waiting() gives it (`waiting::ask_entry`)
describe("HT-17: Allow, Always allow and Deny answer the CLI's question", () => {
  const chief: Waiting = { id: "permission:run-7:fake-ask-1", kind: "permission", title: "The Chief asks to run a command", commands: ["npm test"], since: 9,
    links: [] };
  const coordinator: Waiting = { id: "permission:run-8:fake-ask-2", kind: "permission", project: { id: "p9", name: "Hersir trimmed" },
    title: "HT's Coordinator asks to use WebFetch", text: "WebFetch https://docs.rs", since: 10, links: [] };

  it("the Chief's question: its head line, the command, and the three buttons on, Allow the primary", () => {
    const b = one(chief);
    expect(b).toContain("<b>The Chief asks to run a command</b>");
    expect(b).toContain('<code class="mono">npm test</code>');
    // the command's own Copy, then the three answers
    expect(buttonsOf(b)).toEqual(["Copy", "Deny", "Always allow", "Allow"]);
    expect(primaryOf(b)).toEqual(["Allow"]);
  });

  it("a Coordinator's question names its project's key in its head line and shows what for", () => {
    const b = one(coordinator);
    expect(b).toContain("<b>HT&#x27;s Coordinator asks to use WebFetch</b>");
    expect(b).toContain('<pre class="wf-command mono">WebFetch https://docs.rs</pre>');
    expect(buttonsOf(b)).toEqual(["Deny", "Always allow", "Allow"]);
  });

  it("each button sends its answer for the question's run and request", async () => {
    await click(draw(chief), "Allow");
    await click(draw(chief), "Always allow");
    await click(draw(coordinator), "Deny");
    expect(called()).toEqual([
      ["answerPermission", "run-7", "fake-ask-1", "allow"],
      ["answerPermission", "run-7", "fake-ask-1", "always"],
      ["answerPermission", "run-8", "fake-ask-2", "deny"],
    ]);
    expect(busy.acts).toEqual(["allow", "always", "deny"]);
  });

  it("an answer that fails says why in the block", async () => {
    h.fail.answerPermission = "This answer has ended, so it no longer waits for yours";
    await click(draw(chief), "Allow");
    expect(renderToStaticMarkup(<>{draw(chief)}</>)).toContain('<p class="wf-error" role="alert">This answer has ended, so it no longer waits for yours</p>');
  });

  it("permissionOf reads the run and the request from the id; a request id keeps its colons; anything else is null", () => {
    expect(w8.permissionOf(chief)).toEqual({ runId: "run-7", requestId: "fake-ask-1" });
    expect(w8.permissionOf({ id: "permission:r1:a:b", kind: "permission" })).toEqual({ runId: "r1", requestId: "a:b" });
    for (const id of ["permission:q1", "permission::x", "permission:r1:", "permission:", "call:pa9"]) {
      expect(w8.permissionOf({ id, kind: "permission" }), id).toBeNull();
    }
    expect(w8.permissionOf({ id: "permission:r1:x", kind: "approval" })).toBeNull();
  });
});

describe("the pill above the text box", () => {
  const pill = (count: number, step: number) => {
    const to: number[] = [];
    const tree = WaitingPill({ count, step, onStep: (n) => to.push(n) }) as ReactNode;
    return { tree, to, html: renderToStaticMarkup(<>{tree}</>).replace(/<!-- -->/g, "") };
  };

  it("says how many wait and which one you are at, 30 high as the card says", () => {
    const { html: s } = pill(3, 0);
    expect(textOf(s)).toBe("3 waiting for you1 of 3");
    expect(s).toContain('<div class="waiting-pill" role="group" aria-label="Waiting for you">');
    expect(buttonsOf(s)).toEqual(["3 waiting for you", "Previous (off)", "Next"]);
    expect(buttonsOf(pill(3, 2).html)).toEqual(["3 waiting for you", "Previous", "Next (off)"]);
    expect(textOf(pill(3, 2).html)).toContain("3 of 3");
    expect(buttonsOf(pill(1, 0).html)).toEqual(["1 waiting for you", "Previous (off)", "Next (off)"]);
  });

  it("up and down step to the one before and after; the count goes to the one you are at", () => {
    const p = pill(3, 1);
    for (const label of ["Previous", "Next", "3 waiting for you"]) (find(p.tree, label).props.onClick as () => void)();
    expect(p.to).toEqual([0, 2, 1]);
  });
});

describe("what lib/waiting reads for them", () => {
  it("a card's entry names its card, a call its pending action; a Chief item is neither", () => {
    expect(ALL.map((w) => w8.cardIdOf(w))).toEqual([null, null, null, null, "t5", "t6", "t7"]);
    expect(ALL.map((w) => w8.callIdOf(w))).toEqual([null, null, "pa9", null, null, null, null]);
    expect(ALL.map((w) => w8.isChiefItem(w))).toEqual([true, true, false, false, false, false, false]);
    // HT-93: deploy is no card's kind any more (waiting() sends none)
    expect(w8.cardIdOf({ id: "deploy:t8", kind: "deploy" as string as Waiting["kind"] })).toBeNull();
    expect(w8.cardIdOf({ id: "review:", kind: "review" })).toBeNull();
    expect(w8.callIdOf({ id: "call:" })).toBeNull();
  });

  it("the pill's words, and up and down within the list", () => {
    expect([w8.waitingCount(3), w8.waitingStep(0, 3), w8.waitingStep(5, 3), w8.waitingStep(-1, 3)]).toEqual(["3 waiting for you", "1 of 3", "3 of 3", "1 of 3"]);
    expect([w8.nextStep(0, -1, 3), w8.nextStep(0, 1, 3), w8.nextStep(2, 1, 3), w8.nextStep(4, 0, 3), w8.nextStep(1, 1, 0)]).toEqual([0, 1, 2, 2, 0]);
  });

  it("a review's lines: id, QA and how long it waited; the pull request's numbers", () => {
    expect(w8.reviewLine({ card: { id: "API-41", title: "" }, pullRequest: { ...PR(1, "github"), files: 1, qa: "failed" }, since: NOW - 90 * MIN }, NOW))
      .toBe("API-41 · QA failed · 1 h");
    expect([0, 59_000, 5 * MIN, 25 * 60 * MIN, 49 * 60 * MIN].map((ago) => w8.waitedFor(NOW - ago, NOW))).toEqual(["just now", "just now", "5 min", "1 day", "2 days"]);
    expect(w8.pullLine({ ...PR(7, "github"), added: 1, files: 1 })).toBe("#7 · +1 −0 · 1 file");
    expect(w8.runForMeNote(["cd x && sudo make install"])).toBe("Agents can't run sudo. Hersir never runs it for you.");
    expect(w8.runForMeNote(["echo pseudo thing"])).toBe("Hersir never runs it for you.");
  });
});

// HT-19 QA: an agent run's question whether a tool may run, as waiting.rs makes it (`permission:<run id>:<request id>`,
// "<agent> asks to run a command" with the command, or "<agent> asks to use <tool>" with what for): its Allow, Always allow
// and Deny answer it by its run and question (answerPermission), so the run goes on.
describe("HT-19: an agent run's question", () => {
  const ask: Waiting = { id: "permission:run-42:toolu_01:a", kind: "permission", project: { id: "p1", name: "website" },
    card: { id: "WEB-41", title: "Hero image" }, title: "Backend Agent asks to run a command", commands: ["gh pr view 12"], since: 7,
    links: [link("WEB-41", "Hero image")] };
  const write: Waiting = { id: "permission:run-43:req-9", kind: "permission", card: { id: "WEB-42", title: "Footer" },
    title: "QA Agent asks to use Write", text: "Write /w/WEB-42/src/a.rs", since: 8, links: [link("WEB-42", "Footer")] };

  it("names the agent and the card, shows the command, and its three buttons can be clicked, Allow as the primary", () => {
    const b = one(ask);
    expect(b).toContain("<b>Backend Agent asks to run a command</b>");
    // HT-70: the card is a chip in the links row now
    expect(b).toContain('<a class="item-chip kind-task" href="hersir:task/WEB-41"><span class="wf-chip-text">WEB-41 · Hero image</span></a>');
    expect(b).toContain('<code class="mono">gh pr view 12</code>');
    expect(buttonsOf(b)).toEqual(["Copy", "Deny", "Always allow", "Allow"]);
    expect(primaryOf(b)).toEqual(["Allow"]);
    // a tool that isn't a command: what it is for, in the monospace box
    const w = one(write);
    expect(w).toContain("<b>QA Agent asks to use Write</b>");
    expect(w).toContain('<pre class="wf-command mono">Write /w/WEB-42/src/a.rs</pre>');
    expect(chipsOf(w)).toEqual(["WEB-42 · Footer"]);
    expect(buttonsOf(w)).toEqual(["Deny", "Always allow", "Allow"]);
  });

  it("Allow, Always allow and Deny each answer it by its run and its question, and write no note line", async () => {
    await click(draw(ask), "Allow");
    await click(draw(ask), "Always allow");
    await click(draw(ask), "Deny");
    expect(called()).toEqual([["answerPermission", "run-42", "toolu_01:a", "allow"], ["answerPermission", "run-42", "toolu_01:a", "always"],
      ["answerPermission", "run-42", "toolu_01:a", "deny"]]);
    expect(busy.acts).toEqual(["allow", "always", "deny"]);
  });

  it("an answer that fails (the run ended meanwhile) says why in the block", async () => {
    h.fail.answerPermission = "This run has ended, so it no longer waits for an answer";
    await click(draw(write), "Allow");
    expect(called()).toEqual([["answerPermission", "run-43", "req-9", "allow"]]);
    expect(renderToStaticMarkup(<>{draw(write)}</>)).toContain('<p class="wf-error" role="alert">This run has ended, so it no longer waits for an answer</p>');
  });

  it("permissionOf reads the run id up to the first colon and the request id as the rest; anything else is no run's question", () => {
    expect(w8.permissionOf(ask)).toEqual({ runId: "run-42", requestId: "toolu_01:a" });
    expect(w8.permissionOf(write)).toEqual({ runId: "run-43", requestId: "req-9" });
    for (const id of ["permission:q1", "permission::q1", "permission:r1:", "permission:", "call:r1:q1"]) expect(w8.permissionOf({ id, kind: "permission" })).toBeNull();
    expect(w8.permissionOf({ id: "permission:r1:q1", kind: "approval" })).toBeNull();
    expect(ALL.map((x) => w8.permissionOf(x))).toEqual(ALL.map(() => null));
  });
});

// HT-84 QA: the cards to review as one block, "Ready for review", with a row per card (Figma's pull request row of HT-29)
describe("HT-84: the cards to review as one block", () => {
  /** Card n to review (t<n>, API-<n>), waiting since n, as waiting() gives it: without a pull request unless `o` has one. */
  const rev = (n: number, o: Partial<Waiting> = {}): Waiting => ({ id: `review:t${n}`, kind: "review", project: { id: "p2", name: "shop-api" },
    card: { id: `API-${n}`, title: `Card ${n}` }, title: "shop-api is ready for your review", since: n, links: [link(`API-${n}`, `Card ${n}`)], ...o });
  /** Card n's pull request as pullRequestsFor reads it: open on GitHub, its checks and QA passed, no conflicts. */
  const pull = (n: number, o: Partial<PullRow> = {}): PullRow => ({ taskId: `t${n}`, identifier: `API-${n}`, title: `Its pull request ${n}`,
    url: `https://github.com/acme/shop/pull/${400 + n}`, number: 400 + n, provider: "github", branch: `hersir/api-${n}`, base: "main", state: "open",
    checks: "passed", conflicts: false, qa: "passed", additions: 10, deletions: 2, files: 3, ...o });
  const headOf = (s: string) => /<b>Ready for review<span class="wf-head-count">([^<]*)<\/span><\/b>/.exec(s)?.[1] ?? null;
  const labelsOf = (s: string) => [...s.matchAll(/<li class="pr-row wf-review-row[^"]*" aria-label="([^"]*)"/g)].map(([, l]) => l);

  it("3 cards to review are one block where the oldest of them would be: Ready for review, 3 cards, a row per card, the oldest first", () => {
    const list = [{ ...W.hold!, since: 1 }, rev(2), { ...W.question!, since: 3 }, rev(4), rev(5)];
    const s = html(list);
    const bs = blocksOf(s);
    expect(bs).toHaveLength(3);
    // HT-82: the question is its ask block, labelled by its ask (Question until it is read)
    expect(bs.map((b) => /aria-label="([^"]*)"/.exec(b)![1])).toEqual(["billing has a card on hold", "Ready for review", "Question"]);
    expect(bs.map((b) => /data-waiting="(\d+)"/.exec(b)![1])).toEqual(["0", "1", "2"]);
    expect(headOf(bs[1]!)).toBe("3 cards");
    expect(labelsOf(bs[1]!)).toEqual(["API-2 Card 2", "API-4 Card 4", "API-5 Card 5"]);
    expect(rowsOf(s).map((r) => /class="pr-title"[^>]*>([^<]*)</.exec(r)![1])).toEqual(["Card 2", "Card 4", "Card 5"]);
    // the other blocks have no rows; one card: "1 card"
    expect(rowsOf(bs[0]! + bs[2]!)).toEqual([]);
    expect(headOf(html([rev(7)]))).toBe("1 card");
    expect([w8.cardCount(1), w8.cardCount(3), w8.READY_FOR_REVIEW]).toEqual(["1 card", "3 cards", "Ready for review"]);
  });

  it("a GitHub row: the card's title, #number with GitHub's icon, the identifier, branch → base, its standing, lines and files; Merge the primary", () => {
    const row = rowHtml(drawRow(rev(4, { screenshots: 2 }), pull(4)));
    // the card's own title, not the pull request's
    expect(row).toContain('<button type="button" class="pr-title" title="Open API-4 beside the chat">Card 4</button>');
    expect(row).toMatch(/<a class="pr-num" href="https:\/\/github.com\/acme\/shop\/pull\/404" title="Open pull request #404 on GitHub"><svg[^>]*lucide-github[^>]*>[\s\S]*?<\/svg>#404<\/a>/);
    expect(factsOf(row)).toEqual(["API-4", "hersir/api-4 → main", "QA passed", "+10−2", "3 files", "2 screenshots"]);
    expect(buttonsOf(row)).toEqual(["Card 4", "Send back", "Merge"]);
    expect(row).toContain('<button class="btn sm primary" title="Merges its pull request on GitHub; the card moves on">');
    // its checks while they run, or once they failed; QA's verdict
    expect(factsOf(rowHtml(drawRow(rev(4), pull(4, { checks: "running" }))))).toContain("Checks running");
    expect(factsOf(rowHtml(drawRow(rev(4), pull(4, { checks: null, qa: "failed" }))))).toContain("QA failed");
  });

  it("a Bitbucket row: #number with Bitbucket's icon, and Open on Bitbucket in Merge's place, which opens the pull request", async () => {
    const bb = pull(4, { provider: "bitbucket", url: "https://bitbucket.org/acme/billing/pull-requests/9", number: 9 });
    const row = rowHtml(drawRow(rev(4), bb));
    const num = /<a class="pr-num"[\s\S]*?<\/a>/.exec(row)![0];
    expect(num).toContain('href="https://bitbucket.org/acme/billing/pull-requests/9" title="Open pull request #9 on Bitbucket"');
    expect(num).toContain("<svg");
    expect(num).not.toContain("lucide-github");
    expect(buttonsOf(row)).toEqual(["Card 4", "Send back", "Open on Bitbucket"]);
    expect(primaryOf(row)).toEqual(["Open on Bitbucket"]);
    await click(drawRow(rev(4), bb), "Open on Bitbucket");
    expect(h.opened).toEqual(["url https://bitbucket.org/acme/billing/pull-requests/9"]);
    expect(called()).toEqual([]);
  });

  it("conflicts: Conflicts in the failed colour, and Merge off with why in its title; failed checks turn it off too", () => {
    const row = rowHtml(drawRow(rev(4), pull(4, { conflicts: true })));
    expect(row).toMatch(/<span class="pr-standing failed pr-conflicts"><svg[^>]*lucide-circle-x[^>]*>[\s\S]*?<\/svg>Conflicts<\/span>/);
    expect(factsOf(row)).toEqual(["API-4", "hersir/api-4 → main", "QA passed", "Conflicts", "+10−2", "3 files"]);
    const why = "It has conflicts with its base: send it back, or fix them first";
    expect(buttonsOf(row)).toEqual(["Card 4", "Send back", "Merge (off)"]);
    expect(row).toContain(`<span class="wf-merge" title="${why}"><button class="btn sm primary" title="${why}" disabled="">`);
    // failed checks
    const failed = rowHtml(drawRow(rev(4), pull(4, { checks: "failed" })));
    expect(factsOf(failed)).toContain("Checks failed");
    expect(buttonsOf(failed).at(-1)).toBe("Merge (off)");
    expect(failed).toContain('title="Its checks failed: send it back, or fix them first" disabled=""');
    // no Conflicts mark while it isn't known, nor when there are none
    for (const conflicts of [null, false]) expect(rowHtml(drawRow(rev(4), pull(4, { conflicts })))).not.toContain("Conflicts");
    // Send back stays on
    expect(buttonsOf(row)).toContain("Send back");
  });

  it("a card without a pull request: its title and identifier, No pull request, Open card and Send back", async () => {
    const row = rowHtml(drawRow(rev(4), pull(4, { number: null, url: "", branch: "", base: "", checks: null, qa: null, additions: null, deletions: null, files: null })));
    expect(row).toContain(">Card 4</button>");
    expect(row).not.toContain("pr-num");
    expect(factsOf(row)).toEqual(["API-4", "No pull request"]);
    expect(buttonsOf(row)).toEqual(["Card 4", "Open card", "Send back"]);
    expect(row).not.toContain("Merge");
    // nor one in what waiting() gave
    const bare = rowHtml(drawRow(rev(4)));
    expect(factsOf(bare)).toEqual(["API-4", "No pull request"]);
    expect(buttonsOf(bare)).toEqual(["Card 4", "Open card", "Send back"]);
    await click(drawRow(rev(4)), "Open card");
    expect(h.opened).toEqual(["beside API-4"]);
  });

  it("the title opens the card beside the chat, Ctrl+click its page; #number opens the pull request in the browser", () => {
    const main = elements(drawRow(rev(4), pull(4))).find((e) => typeof e.type === "function" && "onOpen" in e.props)!;
    const tree = (main.type as (p: object) => ReactNode)(main.props);
    const title = elements(tree).find((e) => e.props.className === "pr-title")!;
    const num = elements(tree).find((e) => e.props.className === "pr-num")!;
    const ev = (o: object = {}) => ({ ctrlKey: false, metaKey: false, preventDefault() {}, stopPropagation() {}, ...o });
    (title.props.onClick as (e: unknown) => void)(ev());
    (title.props.onClick as (e: unknown) => void)(ev({ ctrlKey: true }));
    (num.props.onClick as (e: unknown) => void)(ev());
    expect(h.opened).toEqual(["beside API-4", "page task API-4", "url https://github.com/acme/shop/pull/404"]);
  });

  it("Send back opens the comment field under that row only; the other rows keep their buttons", async () => {
    // card t7: the one the api's In progress column leaves out (the others stay)
    const list = [rev(2), rev(7)];
    await click(drawRow(list, undefined, 1), "Send back");
    expect(rowHtml(drawRow(list, undefined, 1))).toContain('<textarea class="input" aria-label="What should change in API-7"');
    expect(rowHtml(drawRow(list, undefined, 0))).not.toContain("<textarea");
    expect(buttons(drawRow(list, undefined, 0)).map((b) => flat(b.props.children).trim())).toEqual(["Open card", "Send back"]);
    // sending it moves that card only
    (elements(drawRow(list, undefined, 1)).find((e) => e.type === "textarea")!.props.onChange as (e: unknown) => void)({ target: { value: "Not yet" } });
    await click(drawRow(list, undefined, 1), "Send back");
    expect(called().find(([k]) => k === "addComment")).toEqual(["addComment", "t7", "Not yet"]);
    expect(called().at(-1)).toEqual(["waitingDone", "t7", "sent_back"]);
  });

  it("Merge per row merges that card", async () => {
    const list = [rev(2, { pullRequest: PR(402, "github") }), rev(4, { pullRequest: PR(404, "github") })];
    await click(drawRow(list, undefined, 1), "Merge");
    expect(called()).toEqual([["mergeCard", "t4"], ["waitingDone", "t4", "merged"]]);
  });

  it("6 rows: the first 5, then and 1 more, which shows them all", async () => {
    const six = [1, 2, 3, 4, 5, 6].map((n) => rev(n));
    const s = html(six);
    expect(headOf(s)).toBe("6 cards");
    expect(labelsOf(s)).toEqual([1, 2, 3, 4, 5].map((n) => `API-${n} Card ${n}`));
    expect(s).toContain('<button type="button" class="btn ghost sm pr-more">and 1 more</button>');
    expect(rowEls(drawBlock(six))).toHaveLength(5);
    await click(drawBlock(six), "and 1 more");
    expect(rowEls(drawBlock(six)).map((e) => (e.props.w as Waiting).id)).toEqual(six.map((w) => w.id));
    expect(() => find(drawBlock(six), "and 1 more")).toThrow(/no button and 1 more/);
    // 5 rows: no more
    expect(html(six.slice(0, 5))).not.toContain("pr-more");
  });

  it("Hide for later in the block's head hides each of its cards", async () => {
    const hid: string[] = [];
    const list = [{ ...W.hold!, since: 1 }, rev(2), rev(4), rev(5)];
    const s = html(list);
    expect(buttonsOf(blocksOf(s)[1]!.split('<ul class="wf-review-rows"')[0]!)).toEqual([]);
    const block = drawBlock(list, (w) => hid.push(w.id));
    await click(block, "Hide for later");
    expect(hid).toEqual(["review:t2", "review:t4", "review:t5"]);
  });
});

describe("HT-84: what lib/waiting reads for the block", () => {
  const rev = (n: number): Waiting => ({ id: `review:t${n}`, kind: "review", title: `Review ${n}`, since: n, links: [] });
  const hold = (n: number): Waiting => ({ id: `hold:t${n}`, kind: "hold", title: `Hold ${n}`, since: n, links: [] });

  it("waitBlocks: each entry a block, the cards to review one block where the oldest of them is; blockOf finds an entry's block", () => {
    const blocks = w8.waitBlocks([hold(1), rev(2), hold(3), rev(4)]);
    expect(blocks.map((b) => [b.id, b.reviews, b.items.map((w) => w.id)])).toEqual([
      ["hold:t1", false, ["hold:t1"]], [w8.REVIEWS_BLOCK, true, ["review:t2", "review:t4"]], ["hold:t3", false, ["hold:t3"]]]);
    expect(["hold:t1", "review:t4", "review:t2", "hold:t3", "m9"].map((id) => w8.blockOf(blocks, id))).toEqual([0, 1, 1, 2, -1]);
    expect(w8.waitBlocks([])).toEqual([]);
    expect(w8.waitBlocks([hold(1)]).map((b) => b.reviews)).toEqual([false]);
  });

  it("shownOf: the cards to review all show while any of them isn't hidden, and none while all are", () => {
    const list = [hold(1), rev(2), rev(4)];
    const ids = (ws: Waiting[]) => ws.map((w) => w.id);
    expect(ids(w8.shownOf(list, []))).toEqual(["hold:t1", "review:t2", "review:t4"]);
    expect(ids(w8.shownOf(list, [{ id: "review:t2", since: 2 }, { id: "review:t4", since: 4 }]))).toEqual(["hold:t1"]);
    // a card that reached Review since shows the block again, with all its cards
    expect(ids(w8.shownOf([...list, rev(6)], [{ id: "review:t2", since: 2 }, { id: "review:t4", since: 4 }]))).toEqual(["hold:t1", "review:t2", "review:t4", "review:t6"]);
    // the other blocks as before
    expect(ids(w8.shownOf(list, [{ id: "hold:t1", since: 1 }]))).toEqual(["review:t2", "review:t4"]);
  });

  it("mergeOff: why Merge is off (conflicts, failed checks of an open pull request), else null", () => {
    expect(w8.mergeOff({ conflicts: true, checks: "passed", state: "open" })).toBe("It has conflicts with its base: send it back, or fix them first");
    expect(w8.mergeOff({ conflicts: false, checks: "failed", state: "open" })).toBe("Its checks failed: send it back, or fix them first");
    expect(w8.mergeOff({ conflicts: null, checks: "failed", state: "draft" })).toBe("Its checks failed: send it back, or fix them first");
    expect(w8.mergeOff({ conflicts: true, checks: "failed", state: "open" })).toBe("It has conflicts with its base: send it back, or fix them first");
    for (const r of [{ conflicts: false, checks: "passed", state: "open" }, { conflicts: null, checks: "running", state: "open" }, { conflicts: null, checks: null, state: "open" }]) {
      expect(w8.mergeOff(r), JSON.stringify(r)).toBeNull();
    }
    expect([w8.NO_PULL_REQUEST, w8.OPEN_ON_BITBUCKET]).toEqual(["No pull request", "Open on Bitbucket"]);
  });
});

// Jeffrey's boss (2026-12-21): on a computer what waits floats in the chat's bottom right corner, over the chat, instead of at
// its end: the pill is its head, with a button that folds it to the head; the block up and down are at is open and every
// other block is one row (its kind's icon, its title, its card and the first words of its text) that steps to it.
describe("the corner: a row per block, the one you are at open", () => {
  const corner = (list: Waiting[], step = 0, steps: number[] = []) => renderToStaticMarkup(
    <WaitingForYou list={list} step={step} onAnswer={onAnswer} onStep={(n) => steps.push(n)} />).replace(/<!-- -->/g, "");
  const rowsIn = (s: string) => s.split('<button type="button" class="wf-row"').slice(1).map((r) => r.slice(0, r.indexOf("</button>")));

  it("only the block it is at is open; the others are rows in their place, each with its kind's icon, title and line", () => {
    const s = corner(ALL, 5);
    expect(blocksOf(s)).toHaveLength(1);
    expect(blocksOf(s)[0]).toContain('aria-label="billing has a card on hold"');
    const rows = rowsIn(s);
    expect(rows.map((r) => /data-waiting="(\d+)"/.exec(r)![1])).toEqual(["0", "1", "2", "3", "4", "6"]);
    expect(rows.map((r) => /<b>([^<]*)<\/b>/.exec(r)![1])).toEqual(["The Chief asks", "The Chief asks", "The Chief waits for your OK",
      "The Frontend Agent wants to run a command for WEB-41", "shop-api asks you to run a command", "Ready for review · 1 card"]);
    expect(rows.map((r) => textOf(/<span class="wf-row-line">([\s\S]*?)<\/span>/.exec(r)?.[1] ?? ""))).toEqual([
      "SITE-44 · The footer links to three pages that are gone. Delete them, or keep them?", "API-40 · Can I add a column to orders?",
      "Add to the note Chief/Notes", "WEB-41 · npm install sharp", "API-38 · libpq is missing.", "API-41"]);
    expect(rows.map((r) => /lucide-([a-z-]+)/.exec(r)![1])).toEqual(
      ["message-circle-question-mark", "shield-check", "shield-check", "key-round", "terminal", "git-pull-request"]);
    // the block in the row's place, the open one between them
    expect(s.indexOf('data-waiting="4"')).toBeLessThan(s.indexOf('data-waiting="5"'));
    expect(s.indexOf('data-waiting="5"')).toBeLessThan(s.indexOf('data-waiting="6"'));
  });

  it("a click on a row steps to its block", () => {
    const steps: number[] = [];
    const out = WaitingForYou({ list: [W.hold!, W.run_for_me!], step: 0, onAnswer, onStep: (n) => steps.push(n) }) as ReactElement<{ children: ReactNode }>;
    const find = (n: ReactNode): ReactElement<{ onClick: () => void; className?: string }> | null => {
      if (Array.isArray(n)) { for (const x of n) { const f = find(x); if (f) return f; } return null; }
      if (!n || typeof n !== "object" || !("props" in n)) return null;
      const el = n as ReactElement<{ className?: string; children?: ReactNode; onClick: () => void }>;
      if (el.type === "button" && el.props.className === "wf-row") return el;
      // a row is drawn by a component of its own (no hooks); the open block isn't looked into
      if (typeof el.type === "function") return "onStep" in el.props ? find((el.type as (p: unknown) => ReactNode)(el.props)) : null;
      return find(el.props.children);
    };
    find(out.props.children)!.props.onClick();
    expect(steps).toEqual([1]);
  });

  it("without onStep, as on the phone, every block is open as before", () => {
    expect(blocksOf(html(ALL, 5))).toHaveLength(ALL.length);
    expect(html(ALL, 5)).not.toContain("wf-row");
  });

  it("the pill's last button folds it to its head, and unfolds it again", () => {
    let folds = 0;
    const pill = (folded: boolean) => renderToStaticMarkup(
      <WaitingPill count={3} step={0} onStep={() => {}} folded={folded} onFold={() => { folds++; }} />).replace(/<!-- -->/g, "");
    expect(pill(false)).toContain('<button type="button" class="btn ghost sm icon-only wf-fold" aria-label="Fold" title="Fold" aria-expanded="true">');
    expect(pill(true)).toContain('<button type="button" class="btn ghost sm icon-only wf-fold" aria-label="Show what waits" title="Show what waits" aria-expanded="false">');
    expect(pill(false).endsWith("</button></div>")).toBe(true);
    // a minus, as a window's: two chevrons pointing at each other read as a close X at this size
    expect(pill(false)).toContain("lucide-minus");
    expect(pill(false)).not.toContain("lucide-chevrons-down-up");
    expect(pill(true)).toContain("lucide-chevrons-up-down");
    expect(renderToStaticMarkup(<WaitingPill count={3} step={0} onStep={() => {}} />)).not.toContain("wf-fold");
    expect(folds).toBe(0);
  });

  it("it is as wide as the room beside the chat's column, 300 to 360, and starts folded with less", () => {
    // the column is 808 wide with 24 of padding; the corner is 16 from the edge
    expect(w8.cornerWidth(1600, 808)).toBe(360);
    expect(w8.cornerWidth(1520, 808)).toBe(356);
    // a 1710 wide Mac with the side bar open: 1462 beside it
    expect(w8.cornerWidth(1462, 806)).toBe(328);
    expect(w8.cornerWidth(1408, 808)).toBe(300);
    expect(w8.cornerWidth(1406, 808)).toBeNull();
    expect(w8.cornerWidth(900, 852)).toBeNull();
    // it never comes nearer than 8 to the column's text, whose right edge is 24 inside the column
    for (const [pane, col] of [[1600, 808], [1520, 808], [1462, 806], [1408, 808]]) {
      const left = pane - 16 - w8.cornerWidth(pane, col)!, text = (pane + col) / 2 - 24;
      expect(left - text, `${pane}`).toBeGreaterThanOrEqual(8);
    }
  });

  it("a question whether a tool may run that holds up an answer (the Chief's, a Coordinator's) has no card; an agent run's has", () => {
    const ask = (o: Partial<Waiting>): Waiting => ({ id: "permission:r1:q1", kind: "permission", title: "The Chief asks to use Read", since: 1, links: [], ...o });
    expect(w8.holdsAnswer(ask({}))).toBe(true);
    expect(w8.holdsAnswer(ask({ title: "HT's Coordinator asks to use Read", project: { id: "p1", name: "HT" } }))).toBe(true);
    expect(w8.holdsAnswer(ask({ title: "Backend Agent asks to run a command", card: { id: "HT-1", title: "Card" } }))).toBe(false);
    expect(w8.holdsAnswer({ kind: "question" })).toBe(false);
  });

  it("the sheet above the text box: its block, with its buttons and Hide for later, and no place among the blocks", () => {
    const w: Waiting = { id: "permission:r1:q1", kind: "permission", title: "The Chief asks to use Read", text: "Read /work/SKILL.md", since: 1, links: [] };
    const out = renderToStaticMarkup(<WaitingSheet w={w} onHide={() => {}} />).replace(/<!-- -->/g, "");
    expect(out.startsWith('<section class="waiting-block waiting-sheet" aria-label="The Chief asks to use Read">')).toBe(true);
    expect(out).not.toContain("data-waiting");
    for (const b of ["Hide for later", "Deny", "Always allow", "Allow"]) expect(out, b).toContain(`${b}</button>`);
    expect(out).toContain("Read /work/SKILL.md");
  });
});
