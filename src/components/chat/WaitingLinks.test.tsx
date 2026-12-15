// HT-70 QA: the row of links under a block of Waiting for you, and under a Question or an Approval in the chat.
// - A chip's click opens the card beside the chat; Ctrl+click (Cmd+click on macOS) its page; without the chat beside, its
//   page. "Pull request #316" opens its link in the browser (openUrl), with GitHub's or Bitbucket's icon.
// - A Question or Approval message in the chat shows the same links under its text: the cards it names, in its order, as
//   they are now (getTask), each with its open pull request (pullRequestsFor, open or draft only); without ids, its
//   identifiers with no title; a card that is gone is left out. A message that asks nothing has none.
// - HT-82 QA (changed on purpose): such a message is its ask block (AskBlock) in place of HT-7's line above it: the links are
//   in the block's head, above its text. A Coordinator's ask_you call under its answer in the main chat (HT-81) is the block
//   of the ask it made, with what the call said it asked; any other call stays its tool card.
// Rendered to HTML on the server; the clicks are the handlers of the elements a component returns.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatAsk, ChatMessage, PullRow, WaitingLink } from "../../types";

const h = vi.hoisted(() => ({
  opened: [] as string[], items: [] as [string, string][], beside: null as null | ((id: string) => void), besideTo: [] as string[],
  calls: [] as [string, unknown[]][], tasks: {} as Record<string, { identifier: string; title: string }>, rows: [] as unknown[],
  loads: [] as { key: string; load: () => Promise<unknown> }[], links: null as unknown,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (url: string) => { h.opened.push(url); return Promise.resolve(); } }));
vi.mock("../../lib/openItem", () => ({ openItem: (kind: string, key: string) => { h.items.push([kind, key]); return Promise.resolve(); } }));
vi.mock("../../lib/besideChat", async (orig) => ({ ...(await orig<object>()), useBesideChat: () => h.beside }));
vi.mock("../ItemHoverCard", async (orig) => ({ ...(await orig<object>()), useItemHover: () => ({ chip: {}, card: null, hide: () => {} }) }));
vi.mock("../../lib/keys", async (orig) => ({ ...(await orig<object>()), modClick: (e: { ctrlKey: boolean; metaKey: boolean }) => e.ctrlKey || e.metaKey }));
// the api: getTask answers from h.tasks (else fails: the card is gone), pullRequestsFor with h.rows; the rest never answers
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  out.getTask = (id: string) => { h.calls.push(["getTask", [id]]); return h.tasks[id] ? Promise.resolve(h.tasks[id]) : Promise.reject(new Error(`task ${id}`)); };
  out.pullRequestsFor = (ids: string[]) => { h.calls.push(["pullRequestsFor", [ids]]); return Promise.resolve(h.rows); };
  return out;
});
// useOnCards: keeps what it was asked to load, and answers with h.links (else its none)
vi.mock("./ChatBlocks", async (orig) => ({ ...(await orig<object>()),
  useOnCards: (key: string, load: () => Promise<unknown>, none: unknown) => { if (key) h.loads.push({ key, load }); return h.links ?? none; } }));

const { WaitingLinks, AskLinks } = await import("./WaitingLinks");
const { MessageGroup } = await import("./ChatMessage");

beforeEach(() => {
  Object.assign(h, { opened: [], items: [], beside: null, besideTo: [], calls: [], tasks: {}, rows: [], loads: [], links: null });
});

const github316 = { number: 316, title: "The Chief chat shows no reply", added: 0, removed: 0, files: 0, url: "https://github.com/acme/hersir/pull/316",
  provider: "github" as const };
const bitbucket7 = { number: 7, title: "Pay out", added: 3, removed: 1, files: 1, url: "https://bitbucket.org/acme/billing/pull-requests/7",
  provider: "bitbucket" as const };
const LINKS: WaitingLink[] = [
  { card: { id: "HT-55", title: "The Chief chat shows no reply" }, pullRequest: github316 },
  { card: { id: "BILL-1", title: "Pay out" }, pullRequest: bitbucket7 },
  { card: { id: "HT-56", title: "Export" }, pullRequest: null },
];
const html = (n: ReactNode) => renderToStaticMarkup(<>{n}</>).replace(/<!-- -->/g, "");

// ---- the elements of a component called as a function ----
type El = ReactElement<Record<string, unknown>>;
function elements(node: unknown): El[] {
  const out: El[] = [];
  const walk = (n: unknown) => {
    if (Array.isArray(n)) { n.forEach(walk); return; }
    if (!n || typeof n !== "object" || !("props" in n)) return;
    out.push(n as El);
    walk((n as El).props.children);
  };
  walk(node);
  return out;
}
/** The tree of a memo component, or a plain one, called with `props`. */
const call = (c: unknown, props: object): ReactNode => {
  const f = (typeof c === "function" ? c : (c as { type: unknown }).type) as (p: object) => ReactNode;
  return f(props);
};
/** The tree of each `name` element in `tree`, called as a function (ItemChip, PullLink). */
const each = (tree: ReactNode, name: string) => elements(tree)
  .filter((e) => typeof e.type === "function" && (e.type as { name: string }).name === name).map((e) => call(e.type, e.props));
const anchor = (tree: ReactNode) => elements(tree).find((e) => e.type === "a")!;
const click = (a: El, mod: Partial<{ ctrlKey: boolean; metaKey: boolean }> = {}) =>
  (a.props.onClick as (e: unknown) => void)({ preventDefault: () => {}, stopPropagation: () => {}, ctrlKey: false, metaKey: false, ...mod });

describe("the links row", () => {
  it("each card as a chip, its open pull request as a link with its provider's icon; a card without one only its chip", () => {
    const s = html(<WaitingLinks links={LINKS} />);
    expect(s.startsWith('<ul class="wf-links" aria-label="Cards and pull requests"><li>')).toBe(true);
    const items = s.split("<li>").slice(1);
    expect(items).toHaveLength(3);
    expect(items[0]).toContain('<a class="item-chip kind-task" href="hersir:task/HT-55"><span class="wf-chip-text">HT-55 · The Chief chat shows no reply</span></a>');
    expect(items[0]).toMatch(/<a class="wf-pull-link" href="https:\/\/github.com\/acme\/hersir\/pull\/316" title="Open pull request #316 on GitHub"><svg[^>]*lucide-github[^>]*>[\s\S]*<\/svg>Pull request #316<\/a>/);
    expect(items[1]).toContain('<a class="wf-pull-link" href="https://bitbucket.org/acme/billing/pull-requests/7" title="Open pull request #7 on Bitbucket"><svg class="icon sm"');
    expect(items[1]).toContain("Pull request #7</a>");
    expect(items[1]).not.toContain("lucide-github");
    expect(items[2]).toContain("HT-56 · Export");
    expect(items[2]).not.toContain("wf-pull-link");
  });

  it("nothing when it is about no card", () => {
    expect(html(<WaitingLinks links={[]} />)).toBe("");
  });

  it("a chip opens its card beside the chat; Ctrl+click its page; without the chat beside, its page", () => {
    h.beside = (id) => h.besideTo.push(id);
    const chip = () => anchor(each(call(WaitingLinks, { links: LINKS }), "ItemChip")[0]);
    click(chip());
    expect(h.besideTo).toEqual(["HT-55"]);
    expect(h.items).toEqual([]);
    click(chip(), { ctrlKey: true });
    click(chip(), { metaKey: true });
    expect(h.besideTo).toEqual(["HT-55"]);
    expect(h.items).toEqual([["task", "HT-55"], ["task", "HT-55"]]);
    h.beside = null;
    click(chip());
    expect(h.items).toHaveLength(3);
    expect(h.opened, "a chip never opens the browser").toEqual([]);
  });

  it("a pull request's link opens it in the browser, GitHub's and Bitbucket's alike, and nothing else", () => {
    h.beside = (id) => h.besideTo.push(id);
    const pulls = each(call(WaitingLinks, { links: LINKS }), "PullLink");
    expect(pulls).toHaveLength(2);
    for (const p of pulls) click(anchor(p));
    expect(h.opened).toEqual([github316.url, bitbucket7.url]);
    expect([h.besideTo, h.items]).toEqual([[], []]);
  });
});

describe("a Question or an Approval in the chat shows the same links", () => {
  const ask = (o: Partial<ChatAsk> = {}): ChatAsk => ({ kind: "question", title: "Which format?", taskIds: ["t1", "t2"], tasks: ["HT-55", "HT-56"],
    answers: [], waiting: true, ...o });
  const message = (item: ChatAsk | null): ChatMessage => ({ id: "m1", threadId: "c1", role: "agent", authorId: "lead", authorName: "Chief",
    bodyMd: "CSV or JSON?", createdAt: 0, item });
  const render = (m: ChatMessage) => html(<MessageGroup g={{ side: "agent", key: "g", at: 0, author: "Chief", items: [m] }} agentRole="lead" />);

  // HT-82 changed this on purpose: the message is its ask block, with the links in its head, above the text
  it("in its block's head, above its text, the links of the cards it names", () => {
    h.links = LINKS.slice(0, 1);
    const s = render(message(ask()));
    expect(s).not.toContain("msg-ask");
    expect(s).toContain('<div class="chat-msg agent"><section class="ask-block" aria-label="Which format?">');
    expect(s).toContain('<b class="ask-title">Which format?</b><span class="ask-who">Question · The Chief asks</span><ul class="wf-links" aria-label="Cards and pull requests">');
    expect(s.indexOf('class="wf-links"')).toBeLessThan(s.indexOf("CSV or JSON?"));
    expect(s).toContain('<div class="ask-text"><div class="prose"><p>CSV or JSON?</p></div></div>');
    expect(s).toContain("HT-55 · The Chief chat shows no reply");
    expect(s).toContain("Pull request #316");
    // an approval too
    expect(render(message(ask({ kind: "approval" })))).toContain('class="wf-links"');
  });

  // HT-82 QA: a Coordinator's answer in the main chat with its ask_you call (HT-81: the copy of the call, its result naming
  // the ask by item.id): the ask's block under the answer's text, with what the call said it asked
  it("a Coordinator's ask_you call under its answer is the block of its ask; a refused one and other calls stay tool cards", () => {
    const META = { kind: "coordinator", project: "HT", thread: "ht-thread" };
    const answer: ChatMessage = { id: "a1", threadId: "c1", role: "agent", authorId: "coord", authorName: "HT Coordinator", bodyMd: "HT-61 is merged.",
      createdAt: 0, meta: META } as ChatMessage;
    const call = (o: Partial<ChatMessage> = {}, result: unknown = JSON.stringify({ ok: true, item: { id: "ask-9", title: "Close HT-62?", kind: "question",
      tasks: ["HT-62"], answers: ["Close it", "Keep it open"], recommended: 1 } })): ChatMessage =>
      ({ id: "t1", threadId: "c1", role: "tool", authorName: "HT Coordinator", toolName: "mcp__hersir__ask_you", bodyMd: null, createdAt: 1, meta: META,
        tool: { input: { title: "Close HT-62?" }, result, isError: false }, ...o }) as ChatMessage;
    const group = (items: ChatMessage[]) => html(<MessageGroup g={{ side: "agent", key: "g", at: 0, author: "HT Coordinator", items, coordinator: "HT" }} agentRole="lead" />);
    const s = group([answer, call()]);
    expect(s).toContain('<section class="ask-block" aria-label="Close HT-62?">');
    expect(s).toContain('<b class="ask-title">Close HT-62?</b><span class="ask-who">Question · HT Coordinator asks</span>');
    expect(s.indexOf("HT-61 is merged.")).toBeLessThan(s.indexOf('class="ask-block"'));
    expect([...s.matchAll(/<span class="ask-words">([^<]*)<\/span>/g)].map(([, w]) => w)).toEqual(["Close it", "Keep it open", "Type your own answer"]);
    expect(s.match(/ask-pick">Recommended</g)).toHaveLength(1);
    expect(s.indexOf("Recommended")).toBeLessThan(s.indexOf("Keep it open"));
    // start_chat, the tool's other name, too
    expect(group([answer, call({ toolName: "mcp__hersir__start_chat" })])).toContain('class="ask-block"');
    // a refused call, one without its result, or another tool: no block
    expect(group([answer, call({ tool: { input: {}, isError: false } } as Partial<ChatMessage>)])).not.toContain("ask-block");
    expect(group([answer, call({ tool: { input: {}, result: "no", isError: true } } as Partial<ChatMessage>)])).not.toContain("ask-block");
    expect(group([answer, call({ toolName: "mcp__hersir__create_task" })])).not.toContain("ask-block");
    // the Chief's own ask_you call in its answer is no block: its ask is the message it posted
    expect(html(<MessageGroup g={{ side: "agent", key: "g", at: 0, author: "Chief", items: [{ ...answer, meta: null, authorName: "Chief" }, { ...call(), meta: null }] }}
      agentRole="lead" />)).not.toContain("ask-block");
  });

  // HT-82 QA: in a Coordinator's own conversation (CoordinatorChat, through MessageGroup) its ask is the same block, saying
  // that Coordinator asks
  it("in a Coordinator's own conversation, its ask is the same block: Question · HT Coordinator asks", () => {
    const own: ChatMessage = { ...message(ask({ answers: ["Close it", "Keep it"], recommended: 2 })), authorId: "coord", authorName: "HT Coordinator" };
    const s = html(<MessageGroup g={{ side: "agent", key: "g", at: 0, author: "HT Coordinator", items: [own] }} agentRole="coordinator" />);
    expect(s).toContain('<b class="ask-title">Which format?</b><span class="ask-who">Question · HT Coordinator asks</span>');
    expect([...s.matchAll(/<span class="ask-words">([^<]*)<\/span>/g)].map(([, w]) => w)).toEqual(["Close it", "Keep it", "Type your own answer"]);
    expect(s.indexOf("Recommended")).toBeGreaterThan(s.indexOf("Keep it"));
  });

  it("a message that asks nothing has no links, and asks for none", () => {
    h.links = LINKS;
    expect(render(message(null))).not.toContain("wf-links");
    expect(h.loads).toEqual([]);
    // a question about no card asks for nothing
    h.links = null;
    expect(html(<AskLinks ask={{ taskIds: [], tasks: [] }} />)).toBe("");
    expect(h.loads).toEqual([]);
  });

  it("loads each card it names by its id, as it is now, in its order, each with its open pull request; one that is gone is left out", async () => {
    h.tasks = { t1: { identifier: "HT-55", title: "The Chief chat shows no reply (renamed)" }, t2: { identifier: "HT-56", title: "Export" },
      t4: { identifier: "BILL-1", title: "Pay out" } };
    const row = (identifier: string, number: number | null, state: string, provider = "github", url = `https://github.com/acme/hersir/pull/${number}`) =>
      ({ taskId: identifier, identifier, title: identifier, url, number, provider, branch: "b", base: "main", state, checks: null, conflicts: null, qa: null,
        additions: null, deletions: null, files: null }) as unknown as PullRow;
    h.rows = [row("HT-55", 316, "open"), row("HT-56", 320, "merged"), row("BILL-1", 7, "draft", "bitbucket", "https://bitbucket.org/acme/billing/pull-requests/7")];
    html(<AskLinks ask={{ taskIds: ["t2", "t3", "t1", "t4"], tasks: ["HT-56", "HT-9", "HT-55", "BILL-1"] }} />);
    expect(h.loads).toHaveLength(1);
    const links = await h.loads[0]!.load();
    expect(h.calls).toEqual([["getTask", ["t2"]], ["getTask", ["t3"]], ["getTask", ["t1"]], ["getTask", ["t4"]], ["pullRequestsFor", [["t2", "t3", "t1", "t4"]]]]);
    expect(links).toEqual([
      { card: { id: "HT-56", title: "Export" }, pullRequest: null },
      { card: { id: "HT-55", title: "The Chief chat shows no reply (renamed)" }, pullRequest: { number: 316, title: "HT-55", added: 0, removed: 0, files: 0,
        url: "https://github.com/acme/hersir/pull/316", provider: "github" } },
      { card: { id: "BILL-1", title: "Pay out" }, pullRequest: { number: 7, title: "BILL-1", added: 0, removed: 0, files: 0,
        url: "https://bitbucket.org/acme/billing/pull-requests/7", provider: "bitbucket" } },
    ]);
  });

  it("without ids, its identifiers with no title, each with its open pull request", async () => {
    h.rows = [{ identifier: "HT-9", number: 12, state: "open", url: "https://github.com/acme/hersir/pull/12", provider: "github", title: "x",
      additions: 5, deletions: 2, files: 1, qa: "passed" } as unknown as PullRow];
    html(<AskLinks ask={{ taskIds: [], tasks: ["HT-9", "HT-10"] }} />);
    const links = await h.loads[0]!.load();
    expect(h.calls).toEqual([["pullRequestsFor", [["HT-9", "HT-10"]]]]);
    expect(links).toEqual([
      { card: { id: "HT-9", title: "" }, pullRequest: { number: 12, title: "x", added: 5, removed: 2, files: 1, qa: "passed", url: "https://github.com/acme/hersir/pull/12",
        provider: "github" } },
      { card: { id: "HT-10", title: "" }, pullRequest: null },
    ]);
    // a chip without a title shows its identifier alone
    expect(html(<WaitingLinks links={links as WaitingLink[]} />)).toContain('<span class="wf-chip-text">HT-10</span>');
  });
});
