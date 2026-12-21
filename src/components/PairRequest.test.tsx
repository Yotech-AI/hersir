// HT-148 QA: the computer's question when a signed-in phone picks it ("Add iPhone to PC?"), word for word as the card has
// it: the two numbers the phone shows too, Add and Not this phone; Add sends remote_pair_request_answer with add true, Not
// this phone (and Escape or a click outside, AskBox's onClose) with add false. Rendered to markup (react-dom/server); the
// buttons' handlers are called from the rendered elements, with AskBox caught by a mock.
import { createElement, isValidElement, type ReactElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PairRequest } from "../types";

const answered: [string, boolean][] = [];
vi.mock("../api", () => ({
  remotePairRequestAnswer: async (id: string, add: boolean) => { answered.push([id, add]); return {}; },
  onRemoteChanged: async () => () => {},
}));
type AskProps = { id: string; title: string; onClose: () => void; children: ReactNode; actions: ReactNode };
let asked: AskProps | null = null;
vi.mock("./AskBox", async () => {
  const real = await vi.importActual<typeof import("./AskBox")>("./AskBox");
  return { AskBox: (p: AskProps) => { asked = p; return createElement(real.AskBox, p); } };
});

const { PairRequestAsk, PairRequests } = await import("./PairRequest");

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/\s+/g, " ").trim();
const request: PairRequest = { id: "req-1", deviceId: "phone-1", name: "iPhone (Safari)", numbers: ["047", "912"], expiresAt: Date.now() + 120_000 };

/** The buttons in AskBox's actions: their words and their onClick. */
function buttons(): { label: string; onClick: () => void; primary: boolean }[] {
  const out: { label: string; onClick: () => void; primary: boolean }[] = [];
  const walk = (n: ReactNode) => {
    if (Array.isArray(n)) { n.forEach(walk); return; }
    if (!isValidElement(n)) return;
    const e = n as ReactElement<{ children?: ReactNode; onClick?: () => void; className?: string }>;
    if (e.type === "button") out.push({ label: String(e.props.children), onClick: e.props.onClick!, primary: !!e.props.className?.includes("primary") });
    else walk(e.props.children);
  };
  walk(asked!.actions);
  return out;
}

beforeEach(() => { answered.length = 0; asked = null; });

describe("Add iPhone to PC? (HT-148)", () => {
  it("asks with the phone's name and the computer's, the same two numbers the phone shows, Not this phone and Add", () => {
    const html = renderToStaticMarkup(createElement(PairRequestAsk, { request, host: "PC", onDone: () => {} }));
    expect(asked!.title).toBe("Add iPhone (Safari) to PC?");
    expect(html).toContain('role="dialog"');
    expect(html).toContain("<h2 id=\"pair-request-q\">Add iPhone (Safari) to PC?</h2>");
    const t = text(html);
    expect(t.startsWith("Add iPhone (Safari) to PC? 047 912 Check that the phone shows these two numbers.")).toBe(true);
    expect(t.endsWith("Not this phone Add")).toBe(true);
    expect(html.match(/class="pair-number"/g)).toHaveLength(2);
    expect(buttons().map((b) => [b.label, b.primary])).toEqual([["Not this phone", false], ["Add", true]]);
  });

  it("Add answers add true; Not this phone, Escape and a click outside answer add false", async () => {
    for (const [which, add] of [["Add", true], ["Not this phone", false], ["close", false]] as const) {
      answered.length = 0;
      let done = 0;
      renderToStaticMarkup(createElement(PairRequestAsk, { request, host: "PC", onDone: () => { done++; } }));
      if (which === "close") asked!.onClose();
      else buttons().find((b) => b.label === which)!.onClick();
      await vi.waitFor(() => expect(done).toBe(1));
      expect(answered).toEqual([["req-1", add]]);
    }
  });

  it("shows nothing while no phone asks", () => {
    expect(renderToStaticMarkup(createElement(PairRequests, { host: "PC" }))).toBe("");
  });
});
