// HT-84 QA: the main chat's line of a pull request the PR check found merged (HT-83, meta.kind "merged"), such as "HT
// Coordinator merged HT-61 · #459" or "HT-61 was merged on GitHub · #459", shows its identifier as a card chip (which opens
// the card beside the chat, Ctrl+click or Cmd+click its page: ItemChip, clicked in WaitingLinks.test.tsx) and its #459 as a
// link that opens the pull request in the browser. Other notes, HT-12's "You merged API-41" among them, stay plain text.
// Rendered to HTML on the server; the click is the handler of the link the line returns (the note's part has no hooks).
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { ChatMessage, ChatNoteMeta } from "../../types";

const h = vi.hoisted(() => ({ opened: [] as string[] }));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (url: string) => { h.opened.push(url); return Promise.resolve(); } }));

const { MessageGroup } = await import("./ChatMessage");
const { ItemChip } = await import("../MarkdownView");
const { mergedParts } = await import("../../lib/chatBlocks");

const URL_GH = "https://github.com/Yotech-AI/hersir/pull/459";
const merged = (bodyMd: string, meta: Partial<ChatNoteMeta> = {}): ChatMessage => ({ id: "m1", threadId: "c1", role: "system", bodyMd, createdAt: 0,
  meta: { kind: "merged", card: "t61", identifier: "HT-61", number: 459, url: URL_GH, provider: "github", by: "HT Coordinator", ...meta } });
const group = (m: ChatMessage) => ({ g: { side: "system" as const, key: m.id, at: 0, items: [m] } });
const render = (m: ChatMessage) => renderToStaticMarkup(<MessageGroup {...group(m)} />).replace(/<!-- -->/g, "");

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
/** The parts of a note's line as it draws them (MessageGroup and its MergedText called as functions). */
function partsOf(m: ChatMessage): El[] {
  const tree = (MessageGroup as unknown as { type: (p: object) => ReactNode }).type(group(m));
  const text = elements(tree).find((e) => typeof e.type === "function" && "m" in e.props)!;
  return elements((text.type as (p: object) => ReactNode)(text.props));
}

beforeEach(() => { h.opened = []; });

describe("the merged line in the main chat (HT-84)", () => {
  it("a Coordinator's merge: the card as a chip, #459 as a link to the pull request on GitHub", () => {
    expect(render(merged("HT Coordinator merged HT-61 · #459"))).toBe(
      '<div class="chat-note">' + /<svg[^>]*lucide-info[\s\S]*?<\/svg>/.exec(render(merged("x")))![0]
      + '<span><span>HT Coordinator merged </span><a class="item-chip kind-task" href="hersir:task/HT-61">HT-61</a><span> · </span>'
      + `<a class="note-pull" href="${URL_GH}" title="Open pull request #459 on GitHub">#459</a></span></div>`);
  });

  it("a merge outside Hersir, on Bitbucket: the chip first, and the link says Bitbucket", () => {
    const url = "https://bitbucket.org/acme/billing/pull-requests/12";
    const html = render(merged("BILL-3 was merged on Bitbucket · #12", { identifier: "BILL-3", card: "t3", number: 12, url, provider: "bitbucket", by: null }));
    expect(html).toContain('<span><a class="item-chip kind-task" href="hersir:task/BILL-3">BILL-3</a><span> was merged on Bitbucket · </span>'
      + `<a class="note-pull" href="${url}" title="Open pull request #12 on Bitbucket">#12</a></span>`);
  });

  it("the chip is a card's chip (it opens the card beside the chat); #459 opens the pull request in the browser, not the chat's link", () => {
    const parts = partsOf(merged("HT Coordinator merged HT-61 · #459"));
    const chip = parts.find((e) => e.type === ItemChip)!;
    expect([chip.props.kind, chip.props.itemKey]).toEqual(["task", "HT-61"]);
    const link = parts.find((e) => e.type === "a")!;
    let prevented = false, stopped = false;
    (link.props.onClick as (e: unknown) => void)({ preventDefault: () => { prevented = true; }, stopPropagation: () => { stopped = true; } });
    expect(h.opened).toEqual([URL_GH]);
    expect([prevented, stopped]).toEqual([true, true]);
  });

  it("without a link, #459 stays text; without the identifier or the number in the text, the line is its text", () => {
    expect(render(merged("HT Coordinator merged HT-61 · #459", { url: undefined }))).toContain('<span><span>HT Coordinator merged </span><a class="item-chip kind-task" href="hersir:task/HT-61">HT-61</a><span> · </span><span>#459</span></span>');
    expect(render(merged("Something else was merged", {}))).toContain("<span><span>Something else was merged</span></span>");
  });

  it("other notes stay plain text: HT-12's You merged API-41 (waiting_done), and a merged kind's words in another note", () => {
    const done: ChatMessage = { id: "m2", threadId: "c1", role: "system", bodyMd: "You merged API-41", createdAt: 0, meta: { kind: "waiting_done" } };
    expect(render(done)).toContain("<span>You merged API-41</span>");
    expect(render(done)).not.toContain("item-chip");
    const plain: ChatMessage = { id: "m3", threadId: "c1", role: "system", bodyMd: "HT Coordinator merged HT-61 · #459", createdAt: 0 };
    expect(render(plain)).toContain("<span>HT Coordinator merged HT-61 · #459</span>");
  });
});

describe("mergedParts: the merged line cut into its parts", () => {
  it("the identifier as the card and the last #number after it as the pull request; the rest as text", () => {
    expect(mergedParts("HT Coordinator merged HT-61 · #459", "HT-61", 459)).toEqual([
      { kind: "text", text: "HT Coordinator merged " }, { kind: "card", text: "HT-61" }, { kind: "text", text: " · " }, { kind: "pull", text: "#459" }]);
    expect(mergedParts("HT-61 was merged on GitHub · #459", "HT-61", 459)).toEqual([
      { kind: "card", text: "HT-61" }, { kind: "text", text: " was merged on GitHub · " }, { kind: "pull", text: "#459" }]);
  });

  it("what isn't in the text stays text; a #number before the card isn't the pull request", () => {
    expect(mergedParts("HT Coordinator merged HT-61", "HT-61", 459)).toEqual([{ kind: "text", text: "HT Coordinator merged " }, { kind: "card", text: "HT-61" }]);
    expect(mergedParts("Merged · #459", null, 459)).toEqual([{ kind: "text", text: "Merged · " }, { kind: "pull", text: "#459" }]);
    expect(mergedParts("#459 HT-61", "HT-61", 459)).toEqual([{ kind: "text", text: "#459 " }, { kind: "card", text: "HT-61" }]);
    expect(mergedParts("Plain", undefined, undefined)).toEqual([{ kind: "text", text: "Plain" }]);
    expect(mergedParts("", "HT-61", 459)).toEqual([]);
  });
});
