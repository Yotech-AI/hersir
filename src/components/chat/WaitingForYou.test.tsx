// HT-12 QA: the blocks under "Waiting for you" (Figma frames 25 and 12) and the pill above the text box.
// - Each of the seven kinds renders from a fixture with its head line, its card, its text and its buttons (a call that waits
//   for Approve is the eighth fixture: an approval with Discard and Approve); nothing waits: no section and no pill.
// - The buttons call what Hersir has today: a ready answer goes as the answer to its item, Answer opens #/chat?item=<id>, ×
//   dismisses; Approve and Discard the call; Done, continue continues the run as the card's Run panel does
//   (continue_after_run_for_me) and leaves a note line; Clear hold, Merge and Send back (a comment, then In progress) each
//   leave theirs; Open in terminal opens one in the card's worktree, else the folder picker. A failure says why in the
//   block, and writes no note.
// - HT-70: under its text each block has one row: on the left its links (each card as a chip, with its open pull request
//   as a link; WaitingLinks.test.tsx clicks them), on the right its actions in one order, the main one last as the
//   primary. The chips take the place of Open card.
// - The pill: "3 waiting for you · 1 of 3", up and down within the list.
// Rendered to HTML on the server; the clicks are the handlers of the elements a block returns (a block is called as a
// function with useState a stand-in, usePending runs the call at once).
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { EditorFolder, PullRequest, Waiting, WaitingLink } from "../../types";

const h = vi.hoisted(() => ({
  calls: [] as [string, unknown[]][], fail: {} as Record<string, string>,
  // useState as a stand-in while a block is called as a function: its values by call order, kept between calls
  direct: false, slots: [] as unknown[], at: 0,
  beside: null as null | ((id: string) => void), went: [] as unknown[], terminals: [] as unknown[][], folders: null as EditorFolder[] | null,
  copied: [] as string[],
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
  return { ...R, useState, useEffect, default: { ...R, useState, useEffect } };
});
// the api: every call kept in order; what Send back reads answers as a card of shop-api's team
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const answers: Record<string, unknown> = {
    getTask: { id: "t7", projectId: "p2" }, getProject: { id: "p2", teamId: "team1" },
    getTeam: { id: "team1", states: [{ id: "s-todo", category: "ready" }, { id: "s-prog", category: "in_progress" }, { id: "s-rev", category: "review" }] },
    listTasks: [{ id: "x1", stateId: "s-prog", sortKey: "a0" }, { id: "x2", stateId: "s-prog", sortKey: "a5" }, { id: "x3", stateId: "s-todo", sortKey: "z9" },
      { id: "t7", stateId: "s-prog", sortKey: "zz" }],
  };
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => {
      h.calls.push([k, a]);
      return h.fail[k] ? Promise.reject(new Error(h.fail[k])) : Promise.resolve(answers[k] ?? null);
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

const { WaitingForYou, WaitingPill } = await import("./WaitingForYou");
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
  deploy: { id: "deploy:t8", kind: "deploy", project: { id: "p5", name: "docs" }, card: { id: "DOCS-9", title: "Release notes" }, title: "docs is ready to deploy",
    since: NOW - 3 * 60 * MIN, links: [link("DOCS-9", "Release notes")] },
};
const ALL = Object.values(W);
const sent: [string, string][] = [];
const onAnswer = async (item: string, text: string) => { sent.push([item, text]); };

beforeEach(() => {
  Object.assign(h, { calls: [], fail: {}, direct: false, slots: [], at: 0, beside: null, went: [], terminals: [], folders: null, copied: [] });
  busy.runs = []; busy.acts = []; sent.length = 0;
  vi.stubGlobal("navigator", { clipboard: { writeText: (t: string) => { h.copied.push(t); return Promise.resolve(); } } });
});

// ---- the HTML ----
const html = (list: Waiting[], step = 0) => renderToStaticMarkup(<WaitingForYou list={list} step={step} onAnswer={onAnswer} />).replace(/<!-- -->/g, "");
/** Each block's HTML, in order. */
const blocksOf = (s: string) => s.split('<section class="waiting-block').slice(1);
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

describe("each kind renders from a fixture, with its buttons", () => {
  it("question: its project asks, the question in full, the quiet line, its cards as chips, the ready answers and Answer as the primary", () => {
    const b = one(W.question!);
    expect(b).toContain("<b>website asks</b>");
    expect(textOf(b)).toContain("The footer links to three pages that are gone. Delete them, or keep them?");
    expect(chipsOf(b)).toEqual(["SITE-44 · Tidy the footer links", "SITE-45 · Footer copy"]);
    expect(pullsOf(b)).toEqual(["Pull request #316"]);
    expect(buttonsOf(b)).toEqual(["Dismiss website asks", "Delete the pages", "Keep them, take the links out", "Answer"]);
    expect(primaryOf(b)).toEqual(["Answer"]);
    // HT-70: the quiet line moved from the buttons to under the text
    expect(b).toContain('<p class="wf-quiet">or type your own answer below</p>');
    expect(b.indexOf("or type your own answer below")).toBeLessThan(b.indexOf('class="wf-foot"'));
  });

  it("approval the Chief asks: Answer and ×, no ready answers when it has none", () => {
    const b = one(W.approval!);
    expect(b).toContain("<b>shop-api asks for your OK</b>");
    expect(chipsOf(b)).toEqual(["API-40 · Orders endpoint"]);
    expect(buttonsOf(b)).toEqual(["Dismiss shop-api asks for your OK", "Answer"]);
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

  it("review: the id, QA and how long, the pull request's line, its card's chip with its pull request, Send back and Merge as the primary", () => {
    const b = one(W.review!);
    expect(b).toContain("<b>shop-api is ready for your review</b>");
    expect(b).toContain('<p class="wf-line">API-41 · QA passed · 38 min</p>');
    // HT-70: the card's title is on its chip now, not in a bold line of its own
    expect(b).not.toContain("wf-card-title");
    expect(chipsOf(b)).toEqual(["API-41 · Refunds through the payment provider"]);
    expect(pullsOf(b)).toEqual(["Pull request #212"]);
    expect(b).toContain('<p class="wf-line wf-pull">#212 · +182 −40 · 6 files</p>');
    expect(textOf(b)).toContain("4 screenshots");
    expect(buttonsOf(b)).toEqual(["Send back", "Merge"]);
    expect(primaryOf(b)).toEqual(["Merge"]);
    // without a pull request GitHub could say, or QA's verdict: the lines it has
    const bare = one({ ...W.review!, pullRequest: undefined, screenshots: undefined, links: [link("API-41", "Refunds through the payment provider")] });
    expect(bare).toContain('<p class="wf-line">API-41 · 38 min</p>');
    expect(bare).not.toContain("wf-pull");
    expect(chipsOf(bare)).toEqual(["API-41 · Refunds through the payment provider"]);
    expect(bare).not.toContain("screenshot");
  });

  it("deploy: its id and wait, the title, and its card's chip; no buttons", () => {
    const b = one(W.deploy!);
    expect(b).toContain("<b>docs is ready to deploy</b>");
    expect(b).toContain('<p class="wf-line">DOCS-9 · 3 h</p>');
    expect(chipsOf(b)).toEqual(["DOCS-9 · Release notes"]);
    expect(buttonsOf(b)).toEqual([]);
    expect(b).not.toContain("wf-buttons");
  });

  it("all of them in one section, in the list's order, each with its place; the one up and down are at is marked", () => {
    const s = html(ALL, 2);
    expect(s.startsWith('<section class="waiting-for-you" aria-label="Waiting for you"><h3 class="wf-title">Waiting for you</h3>')).toBe(true);
    const bs = blocksOf(s);
    expect(bs.map((b) => /<b>([^<]*)<\/b>/.exec(b)![1])).toEqual(ALL.map((w) => w.title));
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
  const MAIN: Record<string, string | null> = { question: "Answer", approval: "Answer", call: "Approve", permission: "Allow (off)", run_for_me: "Done, continue",
    hold: "Clear hold", review: "Merge", deploy: null };

  it("every kind: the row after the text, the links first, then the actions; the main action last and the only primary", () => {
    for (const [kind, w] of Object.entries(W)) {
      const b = one(w);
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
      expect(chipsOf(b)).toEqual(w.links.map((l) => w8.cardChip(l.card)));
      expect(pullsOf(b)).toEqual(w.links.filter((l) => l.pullRequest).map((l) => `Pull request #${l.pullRequest!.number}`));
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

  it("Merge says where it merges: GitHub, or Bitbucket for a Bitbucket pull request", () => {
    const title = (w: Waiting) => (find(draw(w), "Merge").props.title as string);
    expect(title(W.review!)).toBe("Merges its pull request on GitHub; the card moves on");
    const bb = PR(9, "bitbucket", { added: 1, files: 1 });
    expect(title({ ...W.review!, pullRequest: bb, links: [link("API-41", "Refunds", bb)] })).toBe("Merges its pull request on Bitbucket; the card moves on");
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
  it("a ready answer goes as the answer to its item; Answer opens the chat at it; × dismisses it", async () => {
    await click(draw(W.question!), "Keep them, take the links out");
    expect(sent).toEqual([["m1", "Keep them, take the links out"]]);
    await click(draw(W.question!), "Answer");
    expect(h.went).toEqual([{ page: "chat", item: "m1" }]);
    await click(draw(W.question!), "Dismiss website asks");
    expect(called()).toEqual([["dismissItem", "m1"]]);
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

  it("Merge merges by HT-26's mergeCard, then the note line; one that fails says why and writes none", async () => {
    await click(draw(W.review!), "Merge");
    expect(called()).toEqual([["mergeCard", "t7"], ["waitingDone", "t7", "merged"]]);
    h.calls = []; h.slots = [];
    h.fail.mergeCard = "The checks failed on #212.";
    await click(draw(W.review!), "Merge");
    expect(called()).toEqual([["mergeCard", "t7"]]);
    expect(renderToStaticMarkup(<>{draw(W.review!)}</>)).toContain('role="alert">The checks failed on #212.</p>');
  });

  it("Send back asks what should change, then comments and moves the card to the end of In progress, then the note line", async () => {
    await click(draw(W.review!), "Send back");
    expect(called()).toEqual([]);
    let form = draw(W.review!);
    const box = elements(form).find((e) => e.type === "textarea")!;
    expect(box.props["aria-label"]).toBe("What should change");
    expect(buttons(form).map((b) => `${flat(b.props.children).trim()}${b.props.disabled ? " (off)" : ""}`)).toEqual(["Cancel", "Send back (off)"]);
    (box.props.onChange as (e: unknown) => void)({ target: { value: "  Round refunds to the cent.  " } });
    form = draw(W.review!);
    await click(form, "Send back");
    const moved = called().find(([k]) => k === "moveTask")!;
    expect(called().map(([k]) => k)).toEqual(["getTask", "getProject", "getTeam", "addComment", "listTasks", "moveTask", "waitingDone"]);
    expect(called().find(([k]) => k === "addComment")).toEqual(["addComment", "t7", "Round refunds to the cent."]);
    expect(moved.slice(0, 3)).toEqual(["moveTask", "t7", "s-prog"]);
    expect(String(moved[3]) > "a5").toBe(true);
    expect(called().at(-1)).toEqual(["waitingDone", "t7", "sent_back"]);
    // Cancel puts the buttons back
    (find(draw(W.review!), "Cancel").props.onClick as () => void)();
    expect(buttons(draw(W.review!)).map((b) => flat(b.props.children).trim())).toEqual(["Send back", "Merge"]);
  });

  it("while Send back asks what should change, the links stay and the comment takes the place of the actions", async () => {
    await click(draw(W.review!), "Send back");
    const s = renderToStaticMarkup(<>{draw(W.review!)}</>).replace(/<!-- -->/g, "");
    expect(chipsOf(s)).toEqual(["API-41 · Refunds through the payment provider"]);
    // the row has the links only; Cancel and Send back are the comment's own, under it
    const foot = s.indexOf('class="wf-foot"');
    expect(foot).toBeGreaterThan(-1);
    expect(foot).toBeLessThan(s.indexOf("<textarea"));
    expect(s.slice(foot, s.indexOf("<textarea"))).not.toContain("wf-buttons");
    expect(buttonsOf(s.slice(s.indexOf("<textarea")))).toEqual(["Cancel", "Send back (off)"]);
  });

  it("a card to deploy has no buttons, only its links; a Chief item no note line", async () => {
    expect(buttons(draw(W.deploy!))).toEqual([]);
    expect(linksOf(draw(W.deploy!))).toEqual(W.deploy!.links);
    await click(draw(W.approval!), "Dismiss shop-api asks for your OK");
    expect(called()).toEqual([["dismissItem", "m2"]]);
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
    expect(ALL.map((w) => w8.cardIdOf(w))).toEqual([null, null, null, null, "t5", "t6", "t7", "t8"]);
    expect(ALL.map((w) => w8.callIdOf(w))).toEqual([null, null, "pa9", null, null, null, null, null]);
    expect(ALL.map((w) => w8.isChiefItem(w))).toEqual([true, true, false, false, false, false, false, false]);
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
