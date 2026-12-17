// GA-434 QA: links to Hersir items are written as hersir:task/GA-12 (the @ picker, a chip's href), and every reader of
// the window, Remote and the phone (they share src/lib/itemLinks.ts) takes hersir: and the older gizai: alike, so a
// chat message with either shows the card's chip. A run's last words leave out its result line, HERSIR_RESULT or the
// older GIZAI_RESULT, and a run without one says HERSIR_RESULT.
// GA-447 QA: the self-test's probes (src/selftest.ts) look for hersir: links only; one that looks for gizai: finds no chip,
// and its start in scripts/ui-test.sh fails, which CI doesn't run.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { ITEM_KINDS, itemLink, parseItemUrl, splitItemLinks } from "../lib/itemLinks";
import { linkedCards } from "../lib/chatOpen";
import { viewUrl } from "../lib/markdown";
import { lastAgentText, runReason } from "../lib/runs";
import selftest from "../selftest.ts?raw";
import type { Run, SeqEvent } from "../types";

vi.mock("react-dom", async (orig) => {
  const real = await orig<typeof import("react-dom")>();
  const createPortal = (children: unknown) => children;
  return { ...real, default: { ...real, createPortal }, createPortal };
});
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  return out;
});
const { MarkdownView, LinkedText } = await import("./MarkdownView");

const CHIP = '<a class="item-chip kind-task" href="hersir:task/GA-12">GA-12 - Fix the login</a>';

describe("a link to a Hersir item (GA-434)", () => {
  it("is written as hersir:<kind>/<key> for every kind, and reads back", () => {
    for (const kind of ITEM_KINDS) {
      const link = itemLink({ kind, key: "K 1", label: "The item", text: "The item" });
      expect(link).toBe(`[The item](hersir:${kind}/K%201)`);
      const [part] = splitItemLinks(link);
      expect(part).toEqual({ link: { kind, key: "K 1", label: "The item" } });
    }
  });

  it("is read alike as hersir: and as the older gizai:, for every kind", () => {
    for (const kind of ITEM_KINDS) {
      expect(parseItemUrl(`hersir:${kind}/GA-12`)).toEqual({ kind, key: "GA-12" });
      expect(parseItemUrl(` gizai:${kind}/GA-12 `)).toEqual({ kind, key: "GA-12" });
    }
    for (const url of ["hersir:board/x", "hersirs:task/GA-1", "xhersir:task/GA-1", "hersir:task/", "hersir:task/GA-1/x", "hersir:task/GA-1?x", "https://hersir.dev/task/GA-1"]) {
      expect(parseItemUrl(url), url).toBeNull();
    }
  });

  it("is cut out of plain text with either name, in order", () => {
    expect(splitItemLinks("See [GA-12 - Fix the login](hersir:task/GA-12) and [old](gizai:task/GA-3).")).toEqual([
      { text: "See " },
      { link: { kind: "task", key: "GA-12", label: "GA-12 - Fix the login" } },
      { text: " and " },
      { link: { kind: "task", key: "GA-3", label: "old" } },
      { text: "." },
    ]);
  });

  it("opens the card beside the chat with either name, each card once", () => {
    expect(linkedCards("[a](hersir:task/GA-12), [b](gizai:task/ga-3), [c](hersir:task/GA-12) and [d](hersir:project/GA)")).toEqual(["GA-12", "GA-3"]);
    expect(linkedCards("Made [KADE-7 - Export](hersir:task/KADE-7).")).toEqual(["KADE-7"]);
  });

  it("is kept where Markdown is shown, as a link to the item; other targets stay safe", () => {
    expect(viewUrl("hersir:task/GA-12")).toBe("hersir:task/GA-12");
    expect(viewUrl(" gizai:task/GA-12 ")).toBe("gizai:task/GA-12");
    expect(viewUrl("hersir:board/1")).toBe("");
    expect(viewUrl("javascript:alert(1)")).toBe("");
  });

  it("shows as the card's chip in a chat message, written as hersir: or as gizai: by an older Hersir", () => {
    for (const scheme of ["hersir", "gizai"]) {
      const md = `Look at [GA-12 - Fix the login](${scheme}:task/GA-12) please`;
      expect(renderToStaticMarkup(<MarkdownView md={md} />), scheme).toContain(CHIP);
      expect(renderToStaticMarkup(<LinkedText text={md} />), scheme).toContain(CHIP);
    }
  });
});

describe("the self-test's item links (GA-447)", () => {
  const lines = selftest.split("\n");
  /** The lines that write or look for an item link with the older name, gizai:task/… or, in a pattern, gizai:task\/…. */
  const older = (text: string[]) => text.flatMap((l, i) => (/gizai:/i.test(l) ? [`src/selftest.ts:${i + 1}: ${l.trim().slice(0, 140)}`] : []));

  it("are hersir: ones, none the older gizai:", () => {
    expect(older(lines)).toEqual([]);
    // the probes still look for links: the editor's, the chat's, the memory note's and the chat's cards
    for (const link of ["\\]\\(hersir:task\\/", "\\]\\(hersir:project\\/", "^hersir:task\\/", '"hersir:task/', '"hersir:project/', 'href="hersir:task/'])
      expect(lines.some((l) => l.includes(link)), link).toBe(true);
  });

  it("one that comes back is caught, as a pattern, a chip's address or a template", () => {
    const back = ["  /\\]\\(gizai:task\\/[A-Z]+\\)/.test(stored)", '  chip("gizai:project/KADE")?.click();', "  q(`a[href=\"gizai:${kind}/1\"]`)", "  out.gizai = 1;"];
    expect(older(back)).toHaveLength(3);
  });
});

describe("a run's result line (GA-434)", () => {
  const text = (seq: number, t: string): SeqEvent => ({ seq, event: { kind: "text", text: t } });

  it("is left out of the agent's last words, HERSIR_RESULT or GIZAI_RESULT", () => {
    expect(lastAgentText([text(1, "Refunds work.\nHERSIR_RESULT: {\"outcome\":\"ready_for_testing\"}")])).toBe("Refunds work.");
    expect(lastAgentText([text(1, "Refunds work.\nGIZAI_RESULT: {\"outcome\":\"ready_for_testing\"}")])).toBe("Refunds work.");
    // a text that is only the result line: the words before it
    expect(lastAgentText([text(1, "Tested."), text(2, "HERSIR_RESULT: {\"outcome\":\"qa_pass\"}")])).toBe("Tested.");
  });

  it("is named HERSIR_RESULT when a run ended without one", () => {
    const run = { id: "r1", agentId: "a", agentName: "Backend Agent", trigger: "manual", status: "succeeded", createdAt: 0, costUsdMicros: 0,
      inputTokens: 0, outputTokens: 0, logPath: "/x.jsonl", outcome: "no_result" } as Run;
    expect(runReason(run)).toBe("It ended without reporting a result (no HERSIR_RESULT line), so the card went back for another try or on hold.");
  });
});
